use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{ErrorKind, Write},
    path::Path,
    ptr::{null, null_mut},
    sync::Mutex,
    time::SystemTime,
};
use tauri::Manager;
use windows_sys::{
    core::GUID,
    Win32::{Foundation::LocalFree, System::Power::*, UI::WindowsAndMessaging::*},
};
use winreg::{enums::*, RegKey};
type Res<T> = Result<T, String>;
static LOCK: Mutex<()> = Mutex::new(());
const KEYS: &[(&str, &str, &str)] = &[
    (
        "glass",
        r"Windows\CurrentVersion\Themes\Personalize",
        "EnableTransparency",
    ),
    (
        "taskbar",
        r"Windows\CurrentVersion\Explorer\Advanced",
        "TaskbarAnimations",
    ),
    (
        "extensions",
        r"Windows\CurrentVersion\Explorer\Advanced",
        "HideFileExt",
    ),
    (
        "widgets",
        r"Windows\CurrentVersion\Explorer\Advanced",
        "TaskbarDa",
    ),
    (
        "promos",
        r"Windows\CurrentVersion\Explorer\Advanced",
        "ShowSyncProviderNotifications",
    ),
    (
        "tips",
        r"Windows\CurrentVersion\ContentDeliveryManager",
        "SubscribedContent-338389Enabled",
    ),
    (
        "locktips",
        r"Windows\CurrentVersion\ContentDeliveryManager",
        "SubscribedContent-338387Enabled",
    ),
    (
        "settingsTips",
        r"Windows\CurrentVersion\ContentDeliveryManager",
        "SubscribedContent-338393Enabled",
    ),
    (
        "welcome",
        r"Windows\CurrentVersion\ContentDeliveryManager",
        "SubscribedContent-310093Enabled",
    ),
    (
        "setup",
        r"Windows\CurrentVersion\UserProfileEngagement",
        "ScoobeSystemSettingEnabled",
    ),
    (
        "tailored",
        r"Windows\CurrentVersion\Privacy",
        "TailoredExperiencesWithDiagnosticDataEnabled",
    ),
    (
        "startAds",
        r"Windows\CurrentVersion\Explorer\Advanced",
        "Start_IrisRecommendations",
    ),
    ("ads", r"Windows\CurrentVersion\AdvertisingInfo", "Enabled"),
    (
        "capture",
        r"Windows\CurrentVersion\GameDVR",
        "HistoricalCaptureEnabled",
    ),
    ("game", r"GameBar", "AutoGameModeEnabled"),
];
fn reg(id: &str) -> Res<(String, &'static str)> {
    let (_, path, name) = KEYS
        .iter()
        .find(|r| r.0 == id)
        .ok_or("Unsupported preference")?;
    Ok((format!(r"Software\Microsoft\{path}"), name))
}
fn guid(g: &GUID) -> String {
    let tail = u64::from_be_bytes(g.data4);
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        g.data1,
        g.data2,
        g.data3,
        tail >> 48,
        tail & 0xffffffffffff
    )
}
fn plans() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for index in 0..128 {
        let mut g = GUID::default();
        let mut size = std::mem::size_of::<GUID>() as u32;
        let mut buf = [0u16; 512];
        unsafe {
            if PowerEnumerate(
                null_mut(),
                null(),
                null(),
                ACCESS_SCHEME,
                index,
                (&mut g as *mut GUID).cast(),
                &mut size,
            ) != 0
            {
                break;
            }
            let mut len = std::mem::size_of_val(&buf) as u32;
            let id = guid(&g);
            let name = if PowerReadFriendlyName(
                null_mut(),
                &g,
                null(),
                null(),
                buf.as_mut_ptr().cast(),
                &mut len,
            ) == 0
            {
                String::from_utf16_lossy(buf.split(|c| *c == 0).next().unwrap_or_default())
            } else {
                id.clone()
            };
            out.insert(id, name);
        }
    }
    out
}
fn active() -> Res<String> {
    let mut ptr = null_mut();
    unsafe {
        if PowerGetActiveScheme(null_mut(), &mut ptr) != 0 || ptr.is_null() {
            return Err("Cannot read active power plan.".into());
        }
        let id = guid(&*ptr);
        LocalFree(ptr.cast());
        Ok(id)
    }
}
fn animate(set: Option<bool>) -> Res<String> {
    let mut info = ANIMATIONINFO {
        cbSize: std::mem::size_of::<ANIMATIONINFO>() as u32,
        iMinAnimate: set.unwrap_or(false) as i32,
    };
    let (action, flags) = if set.is_some() {
        (SPI_SETANIMATION, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)
    } else {
        (SPI_GETANIMATION, 0)
    };
    if unsafe {
        SystemParametersInfoW(
            action,
            info.cbSize,
            (&mut info as *mut ANIMATIONINFO).cast(),
            flags,
        )
    } == 0
    {
        return Err("Windows could not access animation settings.".into());
    }
    Ok(info.iMinAnimate.to_string())
}
fn current(id: &str) -> Res<String> {
    if id == "power" {
        return active();
    }
    if id == "animation" {
        return animate(None);
    }
    let (path, name) = reg(id)?;
    match RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(path)
        .and_then(|k| k.get_raw_value(name))
    {
        Ok(v) if v.vtype == REG_DWORD && v.bytes.len() == 4 => {
            Ok(u32::from_le_bytes(v.bytes.try_into().unwrap()).to_string())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok("default".into()),
        _ => Err("Unknown value format or permission denied.".into()),
    }
}
fn valid(id: &str, v: &str) -> bool {
    match id {
        "power" => plans().contains_key(v),
        "animation" => matches!(v, "0" | "1"),
        _ => reg(id).is_ok() && matches!(v, "0" | "1" | "default"),
    }
}
fn write_setting(id: &str, v: &str) -> Res<()> {
    if !valid(id, v) {
        return Err("Unsupported setting or missing power plan.".into());
    }
    match id {
        "power" => {
            let g = GUID::from_u128(
                u128::from_str_radix(&v.replace("-", ""), 16).map_err(|e| e.to_string())?,
            );
            let err = unsafe { PowerSetActiveScheme(null_mut(), &g) };
            if err != 0 {
                return Err(format!("Windows rejected this power plan (code {err})."));
            }
        }
        "animation" => {
            animate(Some(v == "1"))?;
        }
        _ => {
            let (path, name) = reg(id)?;
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey_with_flags(path, KEY_SET_VALUE)
                .map_err(|e| e.to_string())?;
            if v == "default" {
                key.delete_value(name)
            } else {
                key.set_value(name, &u32::from(v == "1"))
            }
            .map_err(|e| e.to_string())?
        }
    }
    Ok(())
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Change {
    id: String,
    before: String,
    after: String,
}
#[derive(Serialize, Deserialize)]
struct Batch {
    time: u64,
    changes: Vec<Change>,
    undo: Option<u64>,
}
#[derive(Serialize)]
pub struct View {
    values: BTreeMap<String, String>,
    plans: BTreeMap<String, String>,
    history: Vec<Batch>,
    errors: Vec<String>,
}
fn history(dir: &Path) -> Res<Vec<Batch>> {
    let mut batches = vec![];
    if !dir.try_exists().map_err(|e| e.to_string())? {
        return Ok(batches);
    }
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = item.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let b: Batch = serde_json::from_slice(&bytes)
            .map_err(|_| format!("Invalid recovery record: {}", path.display()))?;
        batches.push(b)
    }
    batches.sort_by_key(|b| std::cmp::Reverse(b.time));
    Ok(batches)
}
fn save(dir: &Path, b: &Batch) -> Res<()> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(b).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{}.pending", b.time));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    f.write_all(&bytes)
        .and_then(|_| f.sync_all())
        .and_then(|_| {
            drop(f);
            let dest = dir.join(format!("{}.json", b.time));
            if dest.try_exists()? {
                return Err(std::io::Error::from(ErrorKind::AlreadyExists));
            }
            fs::rename(tmp, dest)
        })
        .map_err(|e| e.to_string())
}
fn view(dir: &Path, errors: Vec<String>) -> Res<View> {
    let values = KEYS
        .iter()
        .map(|k| k.0)
        .chain(["animation", "power"])
        .map(|id| {
            (
                id.to_string(),
                current(id).unwrap_or_else(|_| "unavailable".into()),
            )
        })
        .collect();
    Ok(View {
        values,
        plans: plans(),
        history: history(dir)?,
        errors,
    })
}
fn prepare(
    changes: &[Change],
    undo: Option<&Batch>,
    read: impl Fn(&str) -> Res<String>,
) -> Res<()> {
    let mut seen = HashSet::new();
    if changes.is_empty() {
        return Err("No changes selected.".into());
    }
    for c in changes {
        if !seen.insert(&c.id)
            || c.before == c.after
            || !valid(&c.id, &c.before)
            || !valid(&c.id, &c.after)
        {
            return Err(format!("Unsupported change for {}.", c.id));
        }
        if let Some(batch) = undo {
            if !batch
                .changes
                .iter()
                .any(|b| b.id == c.id && b.before == c.after && b.after == c.before)
            {
                return Err("Recovery values do not match the saved record.".into());
            }
        } else if c.after == "default" {
            return Err("Only recovery can remove a preference.".into());
        }
        if read(&c.id)? != c.before {
            return Err(format!(
                "{} changed outside FrigginClean. Refresh and review.",
                c.id
            ));
        }
    }
    Ok(())
}
fn apply(
    dir: &Path,
    b: &Batch,
    read: impl Fn(&str) -> Res<String>,
    write: impl Fn(&str, &str) -> Res<()>,
) -> Res<Vec<String>> {
    let old = history(dir)?;
    let undo = match b.undo {
        Some(t) => Some(
            old.iter()
                .find(|a| a.time == t)
                .ok_or("Recovery session not found.")?,
        ),
        None => None,
    };
    prepare(&b.changes, undo, &read)?;
    save(dir, b)?;
    let mut errors = vec![];
    for c in &b.changes {
        let result = (|| -> Res<()> {
            if read(&c.id)? != c.before {
                return Err("Preference changed. Skipped.".into());
            }
            write(&c.id, &c.after)?;
            if read(&c.id)? != c.after {
                return Err("Windows did not confirm the change.".into());
            }
            Ok(())
        })();
        if let Err(e) = result {
            errors.push(format!("{}: {e}", c.id))
        }
    }
    Ok(errors)
}
#[tauri::command]
pub async fn tweaks(app: tauri::AppHandle, changes: Vec<Change>, undo: Option<u64>) -> Res<View> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("recovery");
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK.lock().map_err(|_| "Settings lock unavailable.")?;
        let errors = if changes.is_empty() {
            vec![]
        } else {
            let b = Batch {
                time: crate::millis(SystemTime::now()).ok_or("Invalid clock")?,
                changes,
                undo,
            };
            apply(&dir, &b, current, write_setting)?
        };
        view(&dir, errors)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn tweak_settings(page: String) -> Res<()> {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let uri = match page.as_str() {
        "cleanup" => "ms-settings:storagesense",
        "env" => "SystemPropertiesAdvanced.exe",
        "dns" => "ms-settings:network-advancedsettings",
        "coffee" => "https://buymeacoffee.com/4rchtect",
        "nethelp" => "ms-contact-support://smc-to-emerald/NetworkAndInternetTroubleshooter",
        "troubleshoot" => "ms-settings:troubleshoot",
        "netstatus" => "ms-settings:network-status",
        "devices" => "devmgmt.msc",
        "hibernate" => "powercfg.cpl",
        "delivery" => "ms-settings:delivery-optimization-advanced",
        "storage" => "ms-settings:storagepolicies",
        "background" => "ms-settings:appsfeatures",
        "privacy" => "ms-settings:privacy-feedback",
        "index" => "ms-settings:search",
        "startup" => "ms-settings:startupapps",
        "power" => "ms-settings:powersleep",
        "game" => "ms-settings:gaming-gamemode",
        "capture" => "ms-settings:gaming-gamedvr",
        _ => return Err("Unknown settings page.".into()),
    };
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(uri),
            None,
            None,
            SW_SHOWNORMAL,
        )
    }
    .0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!("Cannot open Windows Settings ({code})."))
    }
}
#[test]
fn detect() {
    let map = plans();
    let id = active().unwrap();
    println!(
        "{} plans, active {:?}, animations {:?}",
        map.len(),
        map.get(&id),
        current("animation")
    );
    assert!(map.contains_key(&id));
    for (k, _, _) in KEYS {
        println!("{k}: {:?}", current(k))
    }
}
#[test]
fn roundtrip() {
    use std::cell::RefCell;
    let dir = std::env::temp_dir().join(format!("fc-test-tweaks-{}", std::process::id()));
    let state = RefCell::new("default".to_string());
    let read = |_: &str| Ok(state.borrow().clone());
    let write = |_: &str, v: &str| {
        assert!(!history(&dir)?.is_empty());
        state.replace(v.into());
        Ok(())
    };
    let mut batch = Batch {
        time: 1,
        changes: vec![Change {
            id: "ads".into(),
            before: "default".into(),
            after: "0".into(),
        }],
        undo: None,
    };
    assert!(apply(&dir, &batch, read, write).unwrap().is_empty());
    assert!(apply(&dir, &batch, read, write).is_err());
    batch.time = 2;
    batch.undo = Some(1);
    batch.changes[0].before = "0".into();
    batch.changes[0].after = "1".into();
    assert!(apply(&dir, &batch, read, write).is_err());
    batch.changes[0].after = "default".into();
    assert!(apply(&dir, &batch, read, write).unwrap().is_empty());
    assert_eq!(*state.borrow(), "default");
    assert!(!valid("other", "1"));
    for t in [1, 2] {
        fs::remove_file(dir.join(format!("{t}.json"))).unwrap()
    }
    fs::remove_dir(dir).unwrap()
}
#[test]
fn failed_backup_prevents_write_and_partial_changes_are_reported() {
    use std::cell::Cell;
    let dir = std::env::temp_dir().join(format!("fc-partial-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let batch = Batch {
        time: 3,
        changes: ["glass", "taskbar"]
            .into_iter()
            .map(|id| Change {
                id: id.into(),
                before: "1".into(),
                after: "0".into(),
            })
            .collect(),
        undo: None,
    };
    let writes = Cell::new(0);
    let read = |id: &str| {
        Ok(if id == "glass" && writes.get() > 0 {
            "0"
        } else {
            "1"
        }
        .to_owned())
    };
    let write = |id: &str, _: &str| {
        writes.set(writes.get() + 1);
        if id == "taskbar" {
            Err("denied".to_owned())
        } else {
            Ok(())
        }
    };
    let blocked = dir.join("3.pending");
    fs::write(&blocked, "test").unwrap();
    assert!(apply(&dir, &batch, read, write).is_err());
    assert_eq!(writes.get(), 0);
    fs::remove_file(blocked).unwrap();
    assert_eq!(
        apply(&dir, &batch, read, write).unwrap(),
        vec!["taskbar: denied"]
    );
    assert_eq!(history(&dir).unwrap()[0].changes, batch.changes);
    fs::remove_file(dir.join("3.json")).unwrap();
    fs::remove_dir(dir).unwrap();
}
