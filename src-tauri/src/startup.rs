use std::io::ErrorKind;
use winreg::{enums::*, RegKey, RegValue};
#[derive(serde::Serialize)]
pub struct Entry {
    id: String,
    name: String,
    source: String,
    scope: String,
    details: String,
    enabled: Option<bool>,
    editable: bool,
    #[serde(skip)]
    key: String,
}
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
fn decode(v: &RegValue) -> Option<bool> {
    if v.vtype != REG_BINARY || v.bytes.len() != 12 || v.bytes[1..4] != [0; 3] {
        return None;
    }
    match v.bytes[0] {
        2 | 6 => Some(true),
        3 | 7 => Some(false),
        _ => None,
    }
}
fn status(base: &RegKey, key: &str, name: &str) -> (Option<bool>, bool) {
    match base.open_subkey(key).and_then(|k| k.get_raw_value(name)) {
        Ok(v) => (decode(&v), matches!(v.bytes.first(), Some(2 | 3))),
        Err(e) if e.kind() == ErrorKind::NotFound => (Some(true), true),
        _ => (None, false),
    }
}
fn tasks(xml: &str) -> Vec<(String, String)> {
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return vec![];
    };
    doc.descendants()
        .filter(|n| n.tag_name().name() == "StartupTask")
        .filter_map(|task| {
            let ext = task
                .ancestors()
                .find(|n| n.attribute("Category") == Some("windows.startupTask"))?;
            let id = task.attribute("TaskId")?;
            if id.is_empty() || id.contains('\\') {
                return None;
            }
            let exe = ext
                .ancestors()
                .find_map(|n| n.attribute("Executable"))
                .unwrap_or_default();
            Some((id.into(), exe.into()))
        })
        .collect()
}
fn packaged(entries: &mut Vec<Entry>) -> windows::core::Result<()> {
    use windows::{core::HSTRING, Management::Deployment::PackageManager};
    let manager = PackageManager::new()?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    for package in manager.FindPackagesByUserSecurityId(&HSTRING::new())? {
        if package.IsFramework().unwrap_or(true) || package.IsResourcePackage().unwrap_or(true) {
            continue;
        }
        let (Ok(path), Ok(id)) = (package.InstalledPath(), package.Id()) else {
            continue;
        };
        let Ok(family) = id.FamilyName() else {
            continue;
        };
        let manifest = std::path::PathBuf::from(path.to_string()).join("AppxManifest.xml");
        let Ok(xml) = std::fs::read_to_string(manifest) else {
            continue;
        };
        if !xml.contains("windows.startupTask") {
            continue;
        }
        let mut name = package.DisplayName().unwrap_or_default().to_string();
        if name.is_empty() || name.starts_with("ms-resource:") {
            name = id.Name().unwrap_or_default().to_string()
        }
        for (task, exe) in tasks(&xml) {
            let key = format!(
                r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\{family}\{task}"
            );
            let state = root
                .open_subkey(&key)
                .and_then(|k| k.get_value::<u32, _>("State"))
                .ok();
            let enabled = match state {
                Some(2 | 4) => Some(true),
                Some(0 | 1 | 3) => Some(false),
                _ => None,
            };
            let source = if matches!(state, Some(3 | 4)) {
                "Package / Policy"
            } else {
                "Packaged app"
            };
            entries.push(Entry {
                id: format!("package/{family}/{task}"),
                name: name.clone(),
                source: source.into(),
                scope: "Current user".into(),
                details: format!("{exe} · {family} · {task}"),
                key,
                enabled,
                editable: false,
            });
        }
    }
    Ok(())
}
fn list() -> Vec<Entry> {
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    let mut entries = classic();
    let init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let result = packaged(&mut entries);
    if init {
        unsafe { RoUninitialize() }
    }
    if let Err(e) = result {
        eprintln!("Package startup list unavailable: {e}")
    }
    entries.sort_by_cached_key(|e| (!e.editable, e.enabled != Some(true), e.name.to_lowercase()));
    entries
}
#[test]
fn task_manifest() {
    let xml = r#"<Package xmlns:u="urn:demo"><u:Extension Category="windows.startupTask" Executable="Test.exe"><u:StartupTask TaskId="active" Enabled="false"/></u:Extension></Package>"#;
    assert_eq!(tasks(xml), vec![("active".into(), "Test.exe".into())]);
}
fn classic() -> Vec<Entry> {
    let mut entries = vec![];
    for user in [true, false] {
        let base = RegKey::predef(if user {
            HKEY_CURRENT_USER
        } else {
            HKEY_LOCAL_MACHINE
        });
        let scope = if user { "Current user" } else { "All users" };
        for group in ["Run", "Run32", "StartupFolder"] {
            if user && group == "Run32" {
                continue;
            }
            let key = format!(r"{APPROVED}\{group}");
            let mut add = |name: String, details: String| {
                let (enabled, normal) = status(&base, &key, &name);
                entries.push(Entry {
                    id: format!("{scope}/{group}/{name}"),
                    name,
                    scope: scope.into(),
                    key: key.clone(),
                    source: if group == "StartupFolder" {
                        "Startup folder".into()
                    } else {
                        format!("Registry / {group}")
                    },
                    details,
                    enabled,
                    editable: user && normal && enabled.is_some(),
                })
            };
            if group == "StartupFolder" {
                let Some(root) = std::env::var_os(if user { "APPDATA" } else { "ProgramData" })
                else {
                    continue;
                };
                let path = std::path::PathBuf::from(root)
                    .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
                if let Ok(items) = path.read_dir() {
                    for f in items.flatten() {
                        let name = f.file_name().to_string_lossy().to_string();
                        if !name.eq_ignore_ascii_case("desktop.ini")
                            && f.file_type().is_ok_and(|t| t.is_file())
                        {
                            add(name, f.path().display().to_string())
                        }
                    }
                }
            } else {
                let view = if group == "Run32" {
                    KEY_WOW64_32KEY
                } else {
                    KEY_WOW64_64KEY
                };
                if let Ok(run) = base.open_subkey_with_flags(
                    r"Software\Microsoft\Windows\CurrentVersion\Run",
                    KEY_READ | view,
                ) {
                    for (name, _) in run.enum_values().flatten() {
                        if let Ok(cmd) = run.get_value::<String, _>(&name) {
                            if !cmd.trim().is_empty() {
                                add(name, cmd)
                            }
                        }
                    }
                }
            }
        }
    }
    entries.sort_by_cached_key(|e| (e.enabled != Some(true), e.name.to_lowercase()));
    entries
}
#[tauri::command]
pub async fn startup_list() -> Result<Vec<Entry>, String> {
    tauri::async_runtime::spawn_blocking(list)
        .await
        .map_err(|e| e.to_string())
}
fn value(enabled: bool) -> RegValue {
    let mut bytes = vec![0; 12];
    bytes[0] = if enabled { 2 } else { 3 };
    if !enabled {
        let ticks = (crate::millis(std::time::SystemTime::now()).unwrap_or_default()
            + 11644473600000)
            * 10000;
        bytes[4..].copy_from_slice(&ticks.to_le_bytes())
    }
    RegValue {
        vtype: REG_BINARY,
        bytes,
    }
}
#[tauri::command]
pub async fn startup_set(id: String, details: String, enabled: bool) -> Result<Vec<Entry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let item = classic()
            .into_iter()
            .find(|e| {
                e.id == id && e.details == details && e.editable && e.enabled == Some(!enabled)
            })
            .ok_or("Entry changed or managed by Windows. Refresh the list.")?;
        let base = RegKey::predef(HKEY_CURRENT_USER);
        let (k, _) = base
            .create_subkey_with_flags(&item.key, KEY_SET_VALUE)
            .map_err(|e| e.to_string())?;
        k.set_raw_value(&item.name, &value(enabled))
            .map_err(|e| e.to_string())?;
        let after = list();
        if !after
            .iter()
            .any(|e| e.id == id && e.enabled == Some(enabled))
        {
            return Err("Windows did not confirm the change. Refresh the list.".to_string());
        }
        Ok(after)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn startup_settings() -> Result<(), String> {
    use windows::{
        core::w,
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    if unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:startupapps"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    }
    .0 as isize
        > 32
    {
        Ok(())
    } else {
        Err("Cannot open Startup Apps in Windows Settings.".into())
    }
}
#[test]
fn startup_states() {
    for b in [true, false] {
        assert_eq!(decode(&value(b)), Some(b))
    }
    let mut v = value(true);
    v.bytes.clear();
    assert_eq!(decode(&v), None);
    let items = list();
    for a in items.iter().filter(|i| i.source.starts_with("Package")) {
        println!("{} {:?}", a.name, a.enabled);
        assert!(!a.editable)
    }
    assert!(items
        .windows(2)
        .all(|pair| pair[0].editable || !pair[1].editable));
    println!(
        "{} startup entries, {} editable, {} enabled",
        items.len(),
        items.iter().filter(|e| e.editable).count(),
        items.iter().filter(|e| e.enabled == Some(true)).count()
    );
    assert!(items
        .iter()
        .all(|e| !e.editable || e.scope == "Current user"))
}
