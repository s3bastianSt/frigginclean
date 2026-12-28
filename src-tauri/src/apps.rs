use std::sync::Mutex;
#[cfg(windows)]
mod discovery;
#[derive(Clone, PartialEq, serde::Serialize)]
struct App {
    steam_id: Option<u32>,
    id: String,
    source: String,
    drive: String,
    last: Option<u64>,
    evidence: String,
    #[serde(skip)]
    icon: String,
    name: String,
    publisher: String,
    version: String,
    scope: String,
    location: String,
    date: String,
    bytes: Option<u64>,
    method: String,
    #[serde(skip)]
    command: String,
}
#[derive(Default, serde::Serialize)]
pub struct Inventory {
    items: Vec<App>,
    skipped: usize,
    drives: Vec<String>,
    warnings: Vec<String>,
}
#[derive(Default)]
pub struct Session {
    raw: Vec<App>,
    shown: Vec<App>,
    pending: std::collections::HashMap<String, App>,
}
pub type State = Mutex<Session>;

fn product(code: &str) -> bool {
    code.len() == 38
        && code.bytes().enumerate().all(|(i, b)| match i {
            0 => b == b'{',
            37 => b == b'}',
            9 | 14 | 19 | 24 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}
#[cfg(windows)]
fn executable(command: &str) -> Option<(&str, &str)> {
    let command = command.trim();
    let (file, args) = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"')?
    } else {
        command.split_at(command.to_ascii_lowercase().find(".exe")? + 4)
    };
    let path = std::path::Path::new(file);
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    let args = args.trim();
    if !path.is_absolute()
        || file.starts_with('\\')
        || !name.ends_with(".exe")
        || !matches!(
            args.to_ascii_lowercase().as_str(),
            "" | "/currentuser" | "/uninstall" | "--uninstall" | "-uninstall"
        )
    {
        return None;
    }
    if !(name.starts_with("unins")
        || name.contains("uninstall")
        || !args.is_empty() && name == "setup.exe")
    {
        return None;
    }
    Some((file, args))
}
#[cfg(windows)]
fn read() -> Result<Inventory, String> {
    use winreg::{enums::*, RegKey};
    let mut result = Inventory::default();
    let mut roots = 0;
    for (root, scope, view) in [
        (HKEY_CURRENT_USER, "Current user", KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, "All users", KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, "All users", KEY_WOW64_32KEY),
    ] {
        let base = match RegKey::predef(root).open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_READ | view,
        ) {
            Ok(b) => b,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    result.skipped += 1
                }
                continue;
            }
        };
        roots += 1;
        for key in base.enum_keys() {
            let Ok(code) = key else {
                result.skipped += 1;
                continue;
            };
            let Ok(k) = base.open_subkey_with_flags(&code, KEY_READ | view) else {
                result.skipped += 1;
                continue;
            };
            let get = |v: &str| {
                k.get_value::<String, _>(v)
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            };
            let flag = |v: &str| k.get_value::<u32, _>(v).unwrap_or_default() != 0;
            let name = get("DisplayName");
            if name.is_empty() || flag("SystemComponent") || !get("ParentKeyName").is_empty() {
                continue;
            }
            let mut command = get("UninstallString");
            let method = if flag("NoRemove") {
                "Restricted"
            } else if flag("WindowsInstaller") && product(&code) {
                command = code.clone();
                "Windows Installer"
            } else if executable(&command)
                .is_some_and(|(file, _)| std::path::Path::new(file).is_file())
            {
                "App uninstaller"
            } else {
                "Windows Settings"
            };
            result.items.push(App {
                steam_id: None,
                id: format!("{scope}/{view}/{code}"),
                name,
                source: "Registry".into(),
                icon: get("DisplayIcon"),
                drive: String::new(),
                evidence: String::new(),
                last: None,
                publisher: get("Publisher"),
                version: get("DisplayVersion"),
                scope: scope.into(),
                location: get("InstallLocation"),
                date: get("InstallDate"),
                bytes: k
                    .get_value::<u32, _>("EstimatedSize")
                    .ok()
                    .filter(|n| *n > 0)
                    .map(|n| u64::from(n) * 1024),
                method: method.into(),
                command,
            })
        }
    }
    if roots == 0 {
        return Err("Cannot read the installed software registry.".into());
    }
    Ok(result)
}
#[cfg(not(windows))]
fn read() -> Result<Inventory, String> {
    Err("Windows only".into())
}

#[tauri::command]
pub async fn inventory(state: tauri::State<'_, State>) -> Result<Inventory, String> {
    let mut data = tauri::async_runtime::spawn_blocking(read)
        .await
        .map_err(|e| e.to_string())??;
    let mut snapshot = data.items.clone();
    #[cfg(windows)]
    {
        data = tauri::async_runtime::spawn_blocking(move || discovery::expand(data))
            .await
            .map_err(|e| e.to_string())?;
    }
    for game in data.items.iter().filter(|i| i.steam_id.is_some()) {
        snapshot.retain(|a| a.id != game.id);
        snapshot.push(game.clone());
    }
    let mut session = state.lock().unwrap();
    session.raw = snapshot;
    session.shown = data.items.clone();
    Ok(data)
}
#[cfg(windows)]
fn launch(app: &App) -> Result<(), String> {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    if app.steam_id.is_some() {
        let uri = discovery::uninstall_uri(app)?;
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
        return if code > 32 {
            Ok(())
        } else {
            Err(format!("Steam could not open the uninstall request (Shell code {code}). Start Steam and retry."))
        };
    }
    let (exe, args) = match app.method.as_str() {
        "Windows Installer" if product(&app.command) => (
            std::env::var("SystemRoot").map_err(|_| "Windows directory unknown")?
                + r"\System32\msiexec.exe",
            format!("/x {}", app.command),
        ),
        "App uninstaller" => {
            let (file, args) = executable(&app.command).ok_or("Unsupported uninstaller")?;
            (file.into(), args.into())
        }
        _ => return Err("Use Windows Settings for this entry.".into()),
    };
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(exe),
            &HSTRING::from(args),
            None,
            SW_SHOWNORMAL,
        )
    }
    .0 as isize;
    if code <= 32 {
        return Err(format!(
            "Windows could not start the uninstaller (Shell code {code}). Try Windows Settings."
        ));
    }
    Ok(())
}
#[tauri::command]
pub async fn uninstall(id: String, state: tauri::State<'_, State>) -> Result<(), String> {
    let expected = state
        .lock()
        .unwrap()
        .raw
        .iter()
        .find(|i| i.id == id)
        .cloned()
        .ok_or("Refresh the app list.")?;
    let pending = expected.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if expected.steam_id.is_none() && !read()?.items.contains(&expected) {
            return Err("App details changed. Refresh before continuing.".into());
        }
        #[cfg(windows)]
        {
            launch(&expected)
        }
        #[cfg(not(windows))]
        {
            Err("Windows only".into())
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    state.lock().unwrap().pending.insert(id, pending);
    Ok(())
}
#[tauri::command]
pub fn settings() -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::{
            core::w,
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        if unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                w!("ms-settings:appsfeatures"),
                None,
                None,
                SW_SHOWNORMAL,
            )
        }
        .0 as isize
            > 32
        {
            return Ok(());
        }
    }
    Err("Cannot open Windows Settings.".into())
}
#[test]
#[cfg(windows)]
fn inventory_and_commands() {
    assert!(product("{12345678-1234-1234-1234-123456789012}"));
    assert!(!product("{12345678-1234-1234-1234-123456789012} /q"));
    assert!(executable(r#""C:\Program Files\App\unins000.exe""#).is_some());
    for cmd in [
        r"uninstall.exe",
        r"C:\app\uninstall.exe /silent",
        r"C:\Windows\cmd.exe",
        r"\\host\app\uninstall.exe",
    ] {
        assert!(executable(cmd).is_none())
    }
    assert!(executable(r#""F:\Apps\Uninstall Example.exe" /currentuser"#).is_some());
    let list = read().unwrap();
    println!(
        "Current user uninstallers: {}",
        list.items
            .iter()
            .filter(|a| a.command.ends_with("/currentuser") && a.method == "App uninstaller")
            .count()
    );
    println!(
        "{} apps, {} direct, {} skipped",
        list.items.len(),
        list.items
            .iter()
            .filter(|a| matches!(a.method.as_str(), "App uninstaller" | "Windows Installer"))
            .count(),
        list.skipped
    );
    assert!(list.items.iter().all(|a| !a.name.is_empty()))
}

#[tauri::command]
pub async fn open_folder(id: String, state: tauri::State<'_, State>) -> Result<(), String> {
    let loc = state
        .lock()
        .unwrap()
        .shown
        .iter()
        .find(|i| i.id == id)
        .ok_or("Refresh the app list.")?
        .location
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = std::path::Path::new(&loc);
        if !path.is_absolute() || loc.starts_with('\\') || !path.is_dir() {
            return Err("Local installation folder unavailable. Refresh the list.".to_string());
        }
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
fn check_removal(a: &App) -> Result<String, String> {
    if let Some(game) = a.steam_id {
        let folder = std::path::Path::new(&a.location);
        let common = folder.parent().ok_or("Unknown library")?;
        let base = common.parent().ok_or("Unknown library")?;
        if !common.is_dir() {
            return Err("Steam library offline or inaccessible.".into());
        }
        let manifest = base.join(format!("appmanifest_{game}.acf"));
        if manifest.try_exists().map_err(|e| e.to_string())? {
            return Ok("present".into());
        }
        return Ok(if folder.try_exists().map_err(|e| e.to_string())? {
            "remaining"
        } else {
            "removed"
        }
        .into());
    }
    let current = read()?;
    if current.items.iter().any(|i| i.id == a.id) {
        return Ok("present".into());
    }
    if current.skipped > 0 {
        return Err("Registry scan incomplete. Check Windows Settings.".into());
    }
    Ok("unregistered".into())
}
#[tauri::command]
pub async fn removal_status(id: String, state: tauri::State<'_, State>) -> Result<String, String> {
    let app = state
        .lock()
        .unwrap()
        .pending
        .get(&id)
        .cloned()
        .ok_or("No uninstall request found.")?;
    tauri::async_runtime::spawn_blocking(move || check_removal(&app))
        .await
        .map_err(|e| e.to_string())?
}
#[test]
#[cfg(windows)]
fn installed_check() {
    let data = discovery::expand(read().unwrap());
    for a in &data.items {
        if a.steam_id.is_some() {
            assert_eq!(check_removal(a).unwrap(), "present")
        }
        if a.name.contains("Path TD") {
            println!(
                "Path TD: {}, location exists: {}",
                a.method,
                std::path::Path::new(&a.location).is_dir()
            )
        }
    }
}
#[cfg(windows)]
#[test]
fn steam_removal_evidence() {
    let base = std::env::temp_dir().join(format!("fc-library-test-{}", std::process::id()));
    std::fs::create_dir(&base).unwrap();
    let common = base.join("common");
    let folder = common.join("Example");
    let a = App {
        steam_id: Some(42),
        location: folder.display().to_string(),
        id: String::new(),
        source: String::new(),
        drive: String::new(),
        last: None,
        evidence: String::new(),
        icon: String::new(),
        name: String::new(),
        publisher: String::new(),
        version: String::new(),
        scope: String::new(),
        date: String::new(),
        bytes: None,
        method: String::new(),
        command: String::new(),
    };
    assert!(check_removal(&a).is_err());
    std::fs::create_dir(&common).unwrap();
    assert_eq!(check_removal(&a).unwrap(), "removed");
    std::fs::create_dir(&folder).unwrap();
    assert_eq!(check_removal(&a).unwrap(), "remaining");
    let manifest = base.join("appmanifest_42.acf");
    std::fs::write(&manifest, "example").unwrap();
    assert_eq!(check_removal(&a).unwrap(), "present");
    std::fs::remove_file(manifest).unwrap();
    std::fs::remove_dir(folder).unwrap();
    std::fs::remove_dir(common).unwrap();
    std::fs::remove_dir(base).unwrap();
}
