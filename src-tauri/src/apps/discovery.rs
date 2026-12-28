use super::{App, Inventory};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use windows::{
    core::HSTRING,
    Management::Deployment::PackageManager,
    Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives},
        System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
    },
};
use winreg::{enums::*, RegKey};
fn new(id: String, name: String, location: String, source: &str) -> App {
    App {
        id,
        steam_id: None,
        name,
        location,
        source: source.into(),
        drive: String::new(),
        last: None,
        evidence: String::new(),
        scope: "Current user".into(),
        method: "Windows Settings".into(),
        icon: String::new(),
        command: String::new(),
        publisher: String::new(),
        version: String::new(),
        date: String::new(),
        bytes: None,
    }
}
fn now() -> u64 {
    crate::millis(SystemTime::now()).unwrap_or_default()
}
fn launch(a: &mut App, t: u64, from: &str) {
    if t > 946684800000 && t <= now() && t > a.last.unwrap_or_default() {
        a.last = Some(t);
        a.evidence = from.into()
    }
}
fn rot(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='m' | 'A'..='M' => (c as u8 + 13) as char,
            'n'..='z' | 'N'..='Z' => (c as u8 - 13) as char,
            _ => c,
        })
        .collect()
}
fn history() -> HashMap<String, u64> {
    let mut out = HashMap::new();
    let Ok(k)=RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\Count") else{return out};
    for (key, v) in k.enum_values().flatten() {
        if v.bytes.len() != 72 {
            continue;
        }
        let time = (u64::from_le_bytes(v.bytes[60..68].try_into().unwrap()) / 10000)
            .saturating_sub(11644473600000);
        if time == 0 || time > now() {
            continue;
        }
        let mut key = rot(&key).to_lowercase();
        for (guid, var) in [
            ("{6d809377-6af0-444b-8957-a3773f02200e}", "ProgramFiles"),
            (
                "{7c5a40ef-a0fb-4bfc-874a-c0f2e0b9fa8e}",
                "ProgramFiles(x86)",
            ),
            ("{f1b32785-6fba-4fcf-9d55-7b8e7f157091}", "LOCALAPPDATA"),
            ("{3eb685db-65f9-4cf6-a03a-e3ef65729f3d}", "APPDATA"),
        ] {
            if key.starts_with(guid) {
                if let Ok(val) = std::env::var(var) {
                    key = key.replacen(guid, &val.to_lowercase(), 1)
                }
            }
        }
        out.entry(key)
            .and_modify(|x: &mut u64| *x = (*x).max(time))
            .or_insert(time);
    }
    out
}
fn packages(data: &mut Inventory, h: &HashMap<String, u64>) -> windows::core::Result<()> {
    let manager = PackageManager::new()?;
    for p in manager.FindPackagesByUserSecurityId(&HSTRING::new())? {
        if p.IsFramework().unwrap_or(true) || p.IsResourcePackage().unwrap_or(true) {
            continue;
        }
        let Ok(entries) = p.GetAppListEntries() else {
            continue;
        };
        if entries.Size().unwrap_or(0) == 0 {
            continue;
        }
        let Ok(id) = p.Id() else { continue };
        let mut a = new(
            format!("package/{}", id.FullName()?),
            p.DisplayName().unwrap_or_default().to_string(),
            p.InstalledPath().unwrap_or_default().to_string(),
            "Packaged",
        );
        if a.name.is_empty() || a.name.starts_with("ms-resource:") {
            a.name = id.Name()?.to_string()
        }
        a.publisher = p.PublisherDisplayName().unwrap_or_default().to_string();
        if let Ok(v) = id.Version() {
            a.version = format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision)
        }
        for entry in entries {
            if let Ok(key) = entry.AppUserModelId() {
                if let Some(&t) = h.get(&key.to_string().to_lowercase()) {
                    launch(&mut a, t, "Windows UserAssist (app ID)")
                }
            }
        }
        data.items.push(a)
    }
    Ok(())
}
fn field<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    s.lines().find_map(|l| {
        let mut fields = l.split('"');
        (fields.nth(1)? == k).then(|| fields.nth(1)).flatten()
    })
}
fn steam(data: &mut Inventory, dir: &Path) {
    let Ok(files) = dir.read_dir() else { return };
    for f in files.flatten() {
        let path = f.path();
        if path.extension().is_none_or(|x| x != "acf")
            || !f
                .metadata()
                .is_ok_and(|m| m.len() < 2_000_000 && crate::plain(&m))
        {
            continue;
        }
        let Ok(s) = fs::read_to_string(&path) else {
            continue;
        };
        let (Some(id), Some(name), Some(folder)) = (
            field(&s, "appid"),
            field(&s, "name"),
            field(&s, "installdir"),
        ) else {
            continue;
        };
        let Ok(game) = id.parse::<u32>() else {
            continue;
        };
        if game == 0
            || game.to_string() != id
            || path.file_name() != Some(std::ffi::OsStr::new(&format!("appmanifest_{game}.acf")))
            || folder.is_empty()
            || name.trim().is_empty()
            || folder.contains(['/', '\\', ':'])
            || folder.starts_with('.')
            || name == "Steamworks Common Redistributables"
        {
            continue;
        }
        let location = dir.join("common").join(folder);
        if !location.is_dir() {
            continue;
        }
        let suffix = format!("/Steam App {id}");
        let loc = location.display().to_string();
        let a = if let Some(a) = data.items.iter_mut().find(|a| {
            a.id.ends_with(&suffix) || a.location.trim_end_matches('\\').eq_ignore_ascii_case(&loc)
        }) {
            a
        } else {
            let mut a = new(
                format!("steam/{id}/{loc}"),
                name.into(),
                loc.clone(),
                "Steam",
            );
            a.scope = "Library".into();
            a.method = "Steam".into();
            data.items.push(a);
            data.items.last_mut().unwrap()
        };
        a.location = loc;
        a.steam_id = Some(game);
        a.name = name.into();
        a.source = "Steam".into();
        a.method = "Steam".into();
        if let Some(t) = field(&s, "LastPlayed").and_then(|v| v.parse::<u64>().ok()) {
            launch(a, t.saturating_mul(1000), "Steam LastPlayed")
        }
        if let Some(n) = field(&s, "SizeOnDisk")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|n| *n > 0)
        {
            a.bytes = Some(n)
        }
    }
}
pub(super) fn uninstall_uri(a: &App) -> Result<String, String> {
    let id = a
        .steam_id
        .filter(|n| *n != 0)
        .ok_or("Missing Steam app ID.")?;
    let folder = Path::new(&a.location);
    let common = folder.parent().ok_or("Invalid library path.")?;
    let manifest = common
        .parent()
        .ok_or("Invalid library path.")?
        .join(format!("appmanifest_{id}.acf"));
    let changed = "Steam library changed or is unavailable. Refresh the list.";
    if !folder.is_dir()
        || !manifest
            .symlink_metadata()
            .is_ok_and(|m| crate::plain(&m) && m.len() < 2_000_000)
    {
        return Err(changed.into());
    }
    let text = fs::read_to_string(manifest).map_err(|_| changed)?;
    if field(&text, "appid") != Some(id.to_string().as_str())
        || field(&text, "name") != Some(a.name.as_str())
        || field(&text, "installdir") != folder.file_name().and_then(|n| n.to_str())
    {
        return Err(changed.into());
    }
    Ok(format!("steam://uninstall/{id}"))
}
fn drive(path: &str) -> String {
    let b = path.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        path[..2].to_ascii_uppercase()
    } else {
        String::new()
    }
}
fn icon(a: &App) -> String {
    let s = a.icon.trim_matches('"');
    s.to_ascii_lowercase()
        .find(".exe")
        .map(|i| s[..i + 4].to_string())
        .unwrap_or_default()
}
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn epic_title(folder: &str) -> String {
    let mut title = String::new();
    let mut prev = ' ';
    for c in folder.chars() {
        if (prev.is_lowercase() && c.is_uppercase()) || (prev.is_alphabetic() && c.is_ascii_digit())
        {
            title.push(' ');
        }
        title.push(c);
        prev = c;
    }
    title
}
fn epic_match(dir: &Path) -> bool {
    let store = dir.join(".egstore");
    if !store
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && crate::plain(&m))
    {
        return false;
    }
    let Ok(mut files) = store.read_dir() else {
        return false;
    };
    files.any(|f| {
        f.is_ok_and(|f| {
            f.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("manifest"))
                && f.metadata()
                    .is_ok_and(|m| m.is_file() && crate::plain(&m) && m.len() > 0)
        })
    })
}
#[test]
fn epic_folder_title() {
    assert_eq!(epic_title("OrcsMustDie3"), "Orcs Must Die 3");
    assert_eq!(epic_title("Brotato"), "Brotato");
}
fn portable(data: &mut Inventory, roots: &[PathBuf]) {
    let mut known = HashSet::new();
    for a in &data.items {
        let path = icon(a);
        let parent = Path::new(&path)
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        for p in [a.location.trim_matches('"').to_string(), parent] {
            if !p.is_empty() {
                known.insert(p.trim_end_matches('\\').to_lowercase());
            }
        }
    }
    for root in roots {
        let Ok(entries) = root.read_dir() else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !entry
                .metadata()
                .is_ok_and(|m| m.is_dir() && crate::plain(&m))
            {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let lower = name.to_lowercase();
            if name.starts_with(['.', '$'])
                || matches!(
                    lower.as_str(),
                    "windows"
                        | "users"
                        | "windowsapps"
                        | "wpsystem"
                        | "programdata"
                        | "system volume information"
                        | "program files"
                        | "program files (x86)"
                        | "downloads"
                        | "perflogs"
                        | "intel"
                        | "amd"
                        | "steamapps"
                )
            {
                continue;
            }
            let loc = dir.display().to_string();
            if known.contains(&loc.to_lowercase()) {
                continue;
            }
            let Ok(files) = dir.read_dir() else { continue };
            let epic = epic_match(&dir);
            let mut found = false;
            for file in files.flatten() {
                let p = file.path();
                if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
                    || !file
                        .metadata()
                        .is_ok_and(|m| m.is_file() && crate::plain(&m))
                {
                    continue;
                }
                let stem = norm(&p.file_stem().unwrap().to_string_lossy());
                if stem.len() < 3
                    || ["unins", "setup", "helper", "crash", "update", "install"]
                        .iter()
                        .any(|w| stem.starts_with(w))
                {
                    continue;
                }
                if epic
                    || norm(&name) == stem
                    || norm(&name)
                        .strip_prefix(&stem)
                        .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
                {
                    found = true;
                    break;
                }
            }
            if found && known.insert(loc.to_lowercase()) {
                let mut app = if epic {
                    new(
                        format!("folder/{loc}"),
                        epic_title(&name),
                        loc,
                        "Epic Games",
                    )
                } else {
                    new(format!("folder/{loc}"), name, loc, "Folder match")
                };
                app.scope = "Local drive".into();
                app.method = "Manual review".into();
                data.items.push(app)
            }
        }
    }
}
fn xbox(data: &mut Inventory, root: &Path) {
    let Ok(files) = root.join("XboxGames").read_dir() else {
        return;
    };
    for f in files.flatten() {
        let content = f.path().join("Content");
        if !content.join("MicrosoftGame.config").is_file() {
            continue;
        }
        let name = f.file_name().to_string_lossy().to_string();
        let loc = content.display().to_string();
        if let Some(a) = data
            .items
            .iter_mut()
            .find(|a| a.source == "Packaged" && norm(&a.name) == norm(&name))
        {
            a.location = loc;
            a.source = "Xbox".into();
        } else {
            let mut app = new(format!("xbox/{loc}"), name, loc, "Xbox");
            app.scope = "Library".into();
            data.items.push(app)
        }
    }
}
fn app_id(a: &App) -> Option<&'static str> {
    if a.source != "Registry" {
        return None;
    }
    Some(match norm(&a.name).as_str() {
        "steam" => "valve.steam.client",
        "discord" => "com.squirrel.discord.discord",
        "googlechrome" => "chrome",
        "microsoftvisualstudiocode" | "microsoftvisualstudiocodeuser" => {
            "microsoft.visualstudiocode"
        }
        "nvidiaapp" => "com.nvidia.nvapp",
        "goggalaxy" => "gogcom.galaxyclient.main",
        "warp" => "dev.warp.warp",
        _ => return None,
    })
}
pub(super) fn expand(mut data: Inventory) -> Inventory {
    let h = history();
    if h.is_empty() {
        data.warnings
            .push("Windows launch history is unavailable.".into())
    }
    let init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let before = data.items.len();
    if packages(&mut data, &h).is_err() || before == data.items.len() {
        data.warnings
            .push("Packaged app inventory is unavailable or incomplete.".into())
    }
    if init {
        unsafe { RoUninitialize() }
    }
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = vec![];
    for n in 0..26 {
        if mask & (1 << n) == 0 {
            continue;
        }
        let letter = format!("{}:", (b'A' + n) as char);
        let root = PathBuf::from(format!("{letter}\\"));
        if unsafe { GetDriveTypeW(&HSTRING::from(root.as_os_str())) } != 3 {
            continue;
        }
        data.drives.push(letter);
        xbox(&mut data, &root);
        for suffix in [
            "SteamLibrary",
            "Steam",
            r"Program Files (x86)\Steam",
            r"Program Files\Steam",
            r"Games\Steam",
        ] {
            steam(&mut data, &root.join(suffix).join("steamapps"))
        }
        for suffix in [
            "",
            "Programs",
            "Apps",
            "Portable",
            "PortableApps",
            "Games",
            "GOG Games",
            "Epic Games",
            r"Program Files\Epic Games",
            r"Program Files (x86)\Epic Games",
            r"Games\Epic Games",
            "Program Files",
            "Program Files (x86)",
        ] {
            roots.push(root.join(suffix))
        }
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA") {
        roots.push(Path::new(&p).join("Programs"))
    }

    if let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam") {
        if let Ok(path) = k.get_value::<String, _>("SteamPath") {
            let path = path.replace("/", r"\");
            if data.drives.contains(&drive(&path)) {
                if let Ok(body) =
                    fs::read_to_string(Path::new(&path).join(r"steamapps\libraryfolders.vdf"))
                {
                    for entry in body.lines().filter_map(|line| field(line, "path")) {
                        let entry = entry.replace(r"\\", r"\");
                        if data.drives.contains(&drive(&entry)) {
                            steam(&mut data, &Path::new(&entry).join("steamapps"))
                        }
                    }
                }
            }
        }
    }
    portable(&mut data, &roots);
    for a in &mut data.items {
        let exe = icon(a);
        a.location = a.location.trim_matches('"').to_string();
        if a.location.is_empty() {
            let file = super::executable(&a.command).map(|p| p.0).unwrap_or(&exe);
            if !drive(file).is_empty() {
                if let Some(dir) = Path::new(file).parent() {
                    a.location = dir.display().to_string()
                }
            }
        }
        a.drive = drive(&a.location);
        if a.drive.is_empty() {
            a.drive = drive(&exe)
        }
        if a.drive.is_empty() {
            if let Some((path, _)) = super::executable(&a.command) {
                a.drive = drive(path)
            }
        }
        if let Some(&t) = app_id(a).and_then(|id| h.get(id)) {
            launch(a, t, "Windows UserAssist (app ID)")
        }
        if let Some(&t) = h.get(&exe.to_lowercase()) {
            launch(a, t, "Windows UserAssist (executable)")
        }
        if !a.location.is_empty() {
            let folder = a.location.trim_end_matches('\\').to_lowercase();
            for (key, &t) in &h {
                if let Some((parent, file)) = key.rsplit_once('\\') {
                    if parent == folder
                        && file.ends_with(".exe")
                        && norm(&file[..file.len() - 4]) == norm(&a.name)
                    {
                        launch(a, t, "Windows UserAssist (name and folder)")
                    }
                }
            }
        }
    }
    data
}
#[test]
fn discovery() {
    assert_eq!(rot("Grfg.rkr"), "Test.exe");
    assert_eq!(field("\"LastPlayed\"\t\"123\"", "LastPlayed"), Some("123"));
    let data = expand(super::read().unwrap());
    for a in data.items.iter().filter(|a| a.steam_id.is_some()) {
        assert_eq!(
            uninstall_uri(a).unwrap(),
            format!("steam://uninstall/{}", a.steam_id.unwrap())
        );
        let mut changed = a.clone();
        changed.name.push_str(" changed");
        assert!(uninstall_uri(&changed).is_err());
    }

    assert_eq!(
        data.items
            .iter()
            .map(|a| &a.id)
            .collect::<HashSet<_>>()
            .len(),
        data.items.len()
    );
    println!("drives {:?}, warnings {:?}", data.drives, data.warnings);
    for a in data.items.iter().filter(|a| a.source == "Epic Games") {
        println!("Epic folder {} {}", a.name, a.location);
    }
    for src in [
        "Registry",
        "Steam",
        "Packaged",
        "Xbox",
        "Epic Games",
        "Folder match",
    ] {
        let apps: Vec<_> = data.items.iter().filter(|a| a.source == src).collect();
        println!(
            "{src}: {} with launches {}",
            apps.len(),
            apps.iter().filter(|a| a.last.is_some()).count()
        )
    }
    assert!(data.items.iter().all(|a| a.last.is_none_or(|t| t <= now())))
}
