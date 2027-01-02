#![windows_subsystem = "windows"]
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(serde::Serialize, Clone)]
struct Item {
    id: usize,
    path: String,
    bytes: u64,
    age_ms: u64,
    eligible: bool,
    blocked: Option<String>,
    modified: u64,
    created: Option<u64>,
    #[serde(skip)]
    stamp: SystemTime,
    #[serde(skip)]
    birth: Option<SystemTime>,
}
#[derive(Default, serde::Serialize)]
struct Report {
    items: Vec<Item>,
    skipped: usize,
    generation: u32,
}
#[derive(Default)]
struct Snapshot {
    root: PathBuf,
    report: Report,
}
type Cache = Arc<Mutex<Snapshot>>;
fn plain(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        !m.is_symlink()
    }
}
fn millis(t: SystemTime) -> Option<u64> {
    Some(t.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}
fn eligible(age_ms: u64) -> bool {
    age_ms > 45 * 86_400_000
}
fn inspect(path: &Path, id: usize, now: SystemTime) -> Option<Item> {
    let m = path.symlink_metadata().ok()?;
    if !plain(&m) || !m.is_file() {
        return None;
    }
    let stamp = m.modified().ok()?;
    let birth = m.created().ok();
    let age_ms = now.duration_since(stamp).unwrap_or_default().as_millis() as u64;
    Some(Item {
        id,
        path: path.to_str()?.into(),
        bytes: m.len(),
        age_ms,
        eligible: eligible(age_ms)
            && birth.is_some_and(|t| {
                eligible(now.duration_since(t).unwrap_or_default().as_millis() as u64)
            }),
        blocked: None,
        modified: millis(stamp)?,
        created: birth.and_then(millis),
        stamp,
        birth,
    })
}
fn collect(root: &Path, days: u32, generation: u32) -> Report {
    let mut r = Report {
        generation,
        ..Default::default()
    };
    let now = SystemTime::now();
    for entry in walkdir::WalkDir::new(root)
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|e| e.metadata().map_or(true, |m| plain(&m)))
    {
        match entry {
            Ok(e) if e.file_type().is_file() => match inspect(e.path(), r.items.len(), now) {
                Some(mut i) if i.age_ms >= days as u64 * 86_400_000 => {
                    if i.eligible {
                        i.blocked = access(e.path(), false).err();
                        i.eligible = i.blocked.is_none();
                    }
                    r.items.push(i)
                }
                None => r.skipped += 1,
                _ => {}
            },
            Err(_) => r.skipped += 1,
            _ => {}
        }
    }
    r
}
#[tauri::command]
async fn scan(
    source: Option<String>,
    days: u32,
    state: tauri::State<'_, Cache>,
) -> Result<Report, String> {
    if !matches!(days, 0 | 30 | 90) {
        return Err("Invalid age filter".into());
    }
    let cache = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut s = cache.lock().unwrap();
        let source = source.as_deref().unwrap_or("temp");
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing local profile")?);
        let root = match source {
            "temp" => std::env::temp_dir(),
            "chrome" => base.join(r"Google\Chrome\User Data"),
            "edge" => base.join(r"Microsoft\Edge\User Data"),
            "brave" => base.join(r"BraveSoftware\Brave-Browser\User Data"),
            "firefox" => base.join(r"Mozilla\Firefox\Profiles"),
            _ => return Err("Unknown source".into()),
        };
        if !root.is_absolute()
            || root.parent().is_none()
            || !root
                .symlink_metadata()
                .is_ok_and(|m| plain(&m) && m.is_dir())
        {
            return Err("Invalid temp folder".to_string());
        }
        let generation = s.report.generation + 1;
        let report = if source == "temp" {
            collect(&root, days, generation)
        } else {
            let mut all = Report {
                generation,
                ..Default::default()
            };
            for profile in root.read_dir().map_err(|e| e.to_string())?.flatten() {
                let path = profile.path().join(if source == "firefox" {
                    r"cache2\entries"
                } else {
                    r"Cache\Cache_Data"
                });
                if !path
                    .ancestors()
                    .all(|p| p.symlink_metadata().is_ok_and(|m| plain(&m) && m.is_dir()))
                {
                    continue;
                }
                let r = collect(&path, days, generation);
                all.skipped += r.skipped;
                for mut i in r.items {
                    i.id = all.items.len();
                    all.items.push(i)
                }
            }
            all
        };
        s.root = root;
        s.report = Report {
            items: report.items.clone(),
            ..report
        };
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(windows)]
fn owners(path: &Path) -> String {
    use windows::{
        core::{HSTRING, PCWSTR, PWSTR},
        Win32::System::RestartManager::*,
    };
    let mut key = [0u16; 33];
    let mut session = 0;
    let name = HSTRING::from(path.as_os_str());
    let mut apps = [RM_PROCESS_INFO::default(); 16];
    let (mut needed, mut count, mut reasons) = (0, apps.len() as u32, 0);
    // Buffers live through each synchronous call. This session only queries file owners.
    unsafe {
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())).is_err() {
            return String::new();
        }
        let ok = RmRegisterResources(session, Some(&[PCWSTR(name.as_ptr())]), None, None).is_ok()
            && RmGetList(
                session,
                &mut needed,
                &mut count,
                Some(apps.as_mut_ptr()),
                &mut reasons,
            )
            .is_ok();
        let _ = RmEndSession(session);
        if !ok {
            return String::new();
        }
    }
    apps.iter()
        .take(count as usize)
        .map(|a| {
            let end = a
                .strAppName
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(a.strAppName.len());
            format!(
                "{} (PID {})",
                String::from_utf16_lossy(&a.strAppName[..end]),
                a.Process.dwProcessId
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
fn access(path: &Path, details: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Request DELETE access without setting delete-on-close or changing file content.
        if let Err(e) = std::fs::OpenOptions::new()
            .access_mode(0x10000)
            .share_mode(7)
            .open(path)
        {
            return Err(match e.raw_os_error(){
Some(32|33)=>{let who=if details{owners(path)}else{String::new()};
format!("File in use by {} (Windows {}). Close the application and retry.",if who.is_empty(){"another process"}else{&who},e.raw_os_error().unwrap())},
Some(5)=>"Access denied (Windows 5). Check delete permissions on the file and its folder.".into(),
Some(2|3)=>"File or folder no longer exists. Scan again.".into(),
_=>format!("Cannot obtain delete access: {e}")
});
        }
    }
    Ok(())
}
#[derive(serde::Serialize, Default)]
struct Outcome {
    done: Vec<usize>,
    failed: Vec<(usize, String)>,
}
fn move_one(root: &Path, i: &Item) -> Result<(), String> {
    let p = Path::new(&i.path);
    p.symlink_metadata()
        .map_err(|e| format!("Cannot read file metadata: {e}"))?;
    if !unchanged(root, i) {
        return Err("File metadata or folder path changed, or the path is no longer accessible. Scan again.".into());
    }
    access(p, true)?;
    trash::delete(p).map_err(|e| {
        access(p, true)
            .err()
            .unwrap_or_else(|| format!("Recycle Bin operation failed: {e}"))
    })
}
fn unchanged(root: &Path, item: &Item) -> bool {
    let path = Path::new(&item.path);
    if !path.starts_with(root)
        || !path
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(root))
            .all(|p| p.symlink_metadata().is_ok_and(|m| plain(&m) && m.is_dir()))
    {
        return false;
    }
    inspect(path, item.id, SystemTime::now())
        .is_some_and(|i| i.bytes == item.bytes && i.stamp == item.stamp && i.birth == item.birth)
}
#[tauri::command]
async fn recycle(
    ids: Vec<usize>,
    generation: u32,
    state: tauri::State<'_, Cache>,
) -> Result<Outcome, String> {
    let cache = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let s = cache.lock().unwrap();
        if generation != s.report.generation {
            return Err("Scan expired".to_string());
        }
        let mut result = Outcome::default();
        for id in ids {
            let Some(i) = s.report.items.get(id) else {
                return Err("Unknown file ID".into());
            };
            match move_one(&s.root, i) {
                Ok(()) => result.done.push(id),
                Err(reason) => result.failed.push((id, reason)),
            }
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn open_item(
    id: usize,
    generation: u32,
    reveal: bool,
    state: tauri::State<'_, Cache>,
) -> Result<(), String> {
    let s = state.lock().unwrap();
    let i = s
        .report
        .items
        .get(id)
        .filter(|i| generation == s.report.generation && unchanged(&s.root, i))
        .ok_or("File changed or unavailable. Scan again.")?;
    #[cfg(windows)]
    {
        if reveal {
            std::process::Command::new("explorer.exe")
                .arg("/select,")
                .arg(&i.path)
                .spawn()
                .map_err(|_| "Could not open Explorer.")?;
            return Ok(());
        }
        let ext = Path::new(&i.path)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "txt" | "log" | "json" | "xml" | "csv" | "ini" | "md" | "tmp" | "conf"
        ) {
            std::process::Command::new("notepad.exe")
                .arg(&i.path)
                .spawn()
                .map_err(|_| "Could not start Notepad.")?;
            return Ok(());
        }
        if matches!(
            ext.as_str(),
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp"
        ) {
            use windows::{
                core::{w, HSTRING},
                Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            };
            let result = unsafe {
                ShellExecuteW(
                    None,
                    w!("open"),
                    &HSTRING::from(&i.path),
                    None,
                    None,
                    SW_SHOWNORMAL,
                )
            };
            if result.0 as isize > 32 {
                return Ok(());
            }
        }
    }
    Err("Cannot open this file directly. Use Show in Explorer.".into())
}
mod apps;
mod counters;
mod dashboard;
mod drivers;
mod network;
mod releases;
mod startup;
mod storage;
mod tweaks;
fn main() {
    counters::helper();
    network::helper();
    drivers::helper();
    tauri::Builder::default()
        .manage(Cache::default())
        .manage(storage::State::default())
        .manage(apps::State::default())
        .invoke_handler(tauri::generate_handler![
            dashboard::available_updates,
            dashboard::machine,
            releases::check_release,
            releases::release_page,
            dashboard::vitals,
            scan,
            recycle,
            open_item,
            apps::inventory,
            apps::uninstall,
            apps::settings,
            apps::open_folder,
            apps::removal_status,
            startup::startup_list,
            startup::startup_set,
            startup::startup_settings,
            drivers::drivers,
            drivers::device_state,
            drivers::driver_updates,
            drivers::install_driver,
            drivers::driver_settings,
            tweaks::tweaks,
            tweaks::tweak_settings,
            network::network,
            network::network_ping,
            network::dns_benchmark,
            network::health,
            counters::retry_counters,
            network::check_filesystem,
            network::network_tool,
            network::dns_change,
            network::host_entries,
            network::restart_adapter,
            storage::storage_drives,
            storage::storage_scan,
            storage::storage_duplicates,
            storage::recycle_copy,
            storage::storage_pick,
            storage::storage_cancel,
            storage::storage_clear,
            storage::storage_page,
            storage::folder_action,
            storage::storage_reveal
        ])
        .run(tauri::generate_context!())
        .expect("Startup failed")
}
#[test]
fn filters_and_changes() {
    let root = std::env::temp_dir().join(format!("fc-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    for d in [1, 30, 89, 90] {
        let f = std::fs::File::create(root.join(d.to_string())).unwrap();
        f.set_modified(SystemTime::now() - std::time::Duration::from_secs(d * 86400))
            .unwrap();
    }
    assert_eq!(collect(&root, 0, 0).items.len(), 4);
    assert_eq!(collect(&root, 30, 1).items.len(), 3);
    let r = collect(&root, 90, 2);
    assert_eq!(r.items.len(), 1);
    let i = &r.items[0];
    assert!(unchanged(&root, i));
    assert!(!unchanged(&root.join("other"), i));
    std::fs::write(&i.path, "changed").unwrap();
    assert!(!unchanged(&root, i));
    for d in [1, 30, 89, 90] {
        std::fs::remove_file(root.join(d.to_string())).unwrap()
    }
    std::fs::remove_dir(root).unwrap()
}

#[test]
fn strictly_older_than_45_days() {
    let limit = 45 * 86_400_000;
    assert!(!eligible(limit - 1));
    assert!(!eligible(limit));
    assert!(eligible(limit + 1));
}
#[test]
#[ignore]
fn diagnose_access() {
    for path in std::env::split_paths(&std::env::var_os("FC_PROBE_PATHS").unwrap()) {
        println!("{}: {:?}", path.display(), access(&path, true))
    }
}
