use serde_json::{json, Value};
use std::{fs, io::Write, os::windows::process::CommandExt, path::PathBuf, process::Command};
type Result<T> = std::result::Result<T, String>;
fn command(exe: &str) -> Command {
    let mut buf = [0u16; 32768];
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } as usize;
    assert!(n > 0 && n < buf.len());
    use std::os::windows::ffi::OsStringExt;
    let mut c = Command::new(PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])).join(exe));
    c.creation_flags(0x08000000);
    c
}
fn scan() -> Result<Value> {
    let out = powershell(include_str!("network.ps1"))?;
    if !out.status.success() {
        return Err(format!(
            "Windows network query failed. {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("Invalid Windows network inventory: {e}"))
}
fn setting(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "auto" => Some(("autotuninglevel", "normal")),
        "rss" => Some(("rss", "enabled")),
        _ => None,
    }
}
fn eligible(v: &Value, key: &str, undo: bool) -> bool {
    let Some((_, target)) = setting(key) else {
        return false;
    };
    v["safe"] == true
        && v[key]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(if undo { target } else { "disabled" }))
        && if key == "auto" {
            v["uniform"] == true
        } else {
            undo || (v["cards"][0]["rss"] == true
                && v["cards"][0]["queues"].as_u64().unwrap_or_default() > 0)
        }
}
fn backup(key: &str) -> Result<PathBuf> {
    setting(key).ok_or("Unsupported setting")?;
    let dir =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Local data folder unavailable")?)
            .join("local.frigginclean.desktop/network");
    Ok(dir.join(format!("{key}.json")))
}
fn saved(key: &str) -> bool {
    backup(key)
        .ok()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|v| v["key"] == key && v["before"] == "Disabled" && v["verified"] == true)
}
fn change(key: &str, undo: bool) -> Result<Value> {
    let (param, target) = setting(key).ok_or("Unknown network action")?;
    let path = backup(key)?;
    let before = scan()?;
    if !eligible(&before, key, undo) || (undo && !saved(key)) {
        return Err("Configuration changed or recovery unavailable. Analyze again.".into());
    }
    if !undo {
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let record = json!({"key":key,"before":"Disabled","verified":true,"time":std::time::SystemTime::now()});
        let mut file = fs::File::create_new(&path)
            .map_err(|e| format!("Cannot reserve a new backup at {}: {e}", path.display()))?;
        file.write_all(record.to_string().as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
    }
    let result = super::drivers::run_admin(format!(
        "--network {key} {}",
        if undo { "restore" } else { "apply" }
    ));
    let after = scan()?;
    let unchanged = after[key] == before[key];
    if (!undo && (unchanged || result.is_err() || result == Ok(1)))
        || (undo && after[key] == "Disabled")
    {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    let code = result?;
    if code != 0
        || !after[key]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(if undo { "disabled" } else { target }))
        || (key == "auto" && after["uniform"] != true)
    {
        return Err(format!(
            "Could not verify {param} (helper code {code}). Analyze again before retrying."
        ));
    }
    Ok(after)
}
pub fn helper() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("--network") {
        return;
    }
    let code = match args.as_slice() {
        [_, flag, id, preset, old, auto]
            if flag == "dns"
                && dns_valid(id, preset, old)
                && matches!(auto.as_str(), "true" | "false") =>
        {
            let servers = match preset.as_str() {
                "cloudflare" => "'1.1.1.1','1.0.0.1'",
                "google" => "'8.8.8.8','8.8.4.4'",
                "quad9" => "'9.9.9.9','149.112.112.112'",
                _ => "",
            };
            let script=format!("$id=[guid]'{id}'\n$expected='{old}'\n$wasAuto=${auto}\n$newServers=@({servers})\n{}",include_str!("dns.ps1"));
            powershell(&script)
                .ok()
                .and_then(|o| o.status.code())
                .unwrap_or(6)
        }
        [_, key, mode] if matches!(mode.as_str(), "apply" | "restore") => {
            let undo = mode == "restore";
            if let Some((param, target)) =
                setting(key).filter(|_| scan().is_ok_and(|v| eligible(&v, key, undo)) && saved(key))
            {
                let value = if undo { "disabled" } else { target };
                if command("netsh.exe")
                    .args([
                        "interface",
                        "tcp",
                        "set",
                        "global",
                        &format!("{param}={value}"),
                    ])
                    .output()
                    .is_ok_and(|o| o.status.success())
                {
                    0
                } else {
                    2
                }
            } else {
                1
            }
        }
        [_, id] if guid(id) => {
            let script = format!("$id=[guid]'{id}'\n{}", include_str!("restart.ps1"));
            powershell(&script)
                .ok()
                .and_then(|o| o.status.code())
                .unwrap_or(6)
        }
        _ => 3,
    };
    std::process::exit(code)
}
#[tauri::command]
pub async fn network(key: Option<String>, undo: bool) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK
            .try_lock()
            .map_err(|_| "Network analysis already running")?;
        let mut v = match key {
            None => scan()?,
            Some(k) => change(&k, undo)?,
        };
        for k in ["auto", "rss"] {
            let has = saved(k);
            v["actions"][k] = if has && eligible(&v, k, true) {
                json!("restore")
            } else if !has && eligible(&v, k, false) {
                json!("apply")
            } else {
                Value::Null
            };
        }
        Ok(v)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
fn conservative_network() {
    let mut v = json!({"safe":true,"uniform":true,"auto":"Normal","rss":"Disabled","cards":[{"rss":true,"queues":2}]});
    assert!(!eligible(&v, "auto", false));
    assert!(eligible(&v, "rss", false));
    v["cards"][0]["queues"] = Value::Null;
    assert!(!eligible(&v, "rss", false));
    v["auto"] = json!("Disabled");
    assert!(eligible(&v, "auto", false));
    v["uniform"] = json!(false);
    assert!(!eligible(&v, "auto", false));
    v["safe"] = json!(false);
    v["rss"] = json!("Enabled");
    assert!(!eligible(&v, "rss", true));
    assert!(!eligible(&v, "dns", false));
}

#[test]
#[ignore]
fn local_network_read_only() {
    let v = scan().unwrap();
    assert!(v["cards"].is_array());
    println!(
        "Auto {} RSS {} Active {}",
        v["auto"],
        v["rss"],
        v["cards"].as_array().unwrap().len()
    );
}

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub(crate) fn powershell(script: &str) -> Result<std::process::Output> {
    let mut child = command(r"WindowsPowerShell\v1.0\powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    let drain = |mut pipe: Box<dyn std::io::Read + Send>| {
        std::thread::spawn(move || {
            let mut b = vec![];
            let _ = pipe.read_to_end(&mut b);
            b
        })
    };
    let stdout = drain(Box::new(child.stdout.take().unwrap()));
    let stderr = drain(Box::new(child.stderr.take().unwrap()));
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Ok(std::process::Output {
                status,
                stdout: stdout.join().unwrap_or_default(),
                stderr: stderr.join().unwrap_or_default(),
            });
        }
        if start.elapsed().as_secs() > 30 {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Windows network query timed out. Try again.".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(50))
    }
}
fn guid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
#[tauri::command]
pub async fn restart_adapter(id: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move||{
 let _g=LOCK.try_lock().map_err(|_|"Network check in progress.")?;
 if !guid(&id){return Err("Invalid adapter ID.".into())}
 match super::drivers::run_admin(format!("--network {id}"))?{
 0=>Ok(()),4=>Err("Adapter unavailable or remote session detected. Analyze again.".into()),
 5=>Err("Adapter restarted but link did not return within 15 seconds. Check Wi-Fi or cable.".into()),
 _=>Err("Windows could not verify the restart. Check adapter status in Network settings.".into())
 }
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn network_ping(local: bool, target: Option<String>) -> Result<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let ip = target.as_deref().unwrap_or("1.1.1.1").trim();
        if ip.parse::<std::net::IpAddr>().is_err()
            && (ip.len() > 253
                || !ip.split('.').all(|part| {
                    !part.is_empty()
                        && part.len() <= 63
                        && !part.starts_with('-')
                        && !part.ends_with('-')
                        && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                }))
        {
            return Err(
                "Enter a hostname such as google.de or an IP address without a URL path.".into(),
            );
        }
        let out = powershell(&format!(
            "$target='{ip}'\n$local={}\n{}",
            u8::from(local),
            include_str!("ping.ps1")
        ))?;
        serde_json::from_slice(&out.stdout).map_err(|_| {
            if local {
                "Could not query the IPv4 gateway."
            } else {
                "Could not resolve or ping this host. Check the name and your connection."
            }
            .to_string()
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
#[test]
fn adapter_identity() {
    assert!(guid("12345678-1234-1234-abcd-0123456789ab"));
    assert!(!guid("12345678-1234-1234-abcd-0123456789a'"));
    assert!(!guid("*"));
}

#[tauri::command]
pub async fn network_tool(tool: String) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || match tool.as_str() {
        "flush" => {
            let out = command("ipconfig.exe")
                .arg("/flushdns")
                .output()
                .map_err(|e| e.to_string())?;
            if out.status.success() {
                Ok(())
            } else {
                Err("Windows could not flush DNS. Administrator rights may be required.".into())
            }
        }
        "hosts" => {
            let mut cmd = command("notepad.exe");
            let path = PathBuf::from(cmd.get_program())
                .with_file_name("drivers")
                .join("etc")
                .join("hosts");
            cmd.arg(path).spawn().map(|_| ()).map_err(|e| e.to_string())
        }
        _ => Err("Unknown tool.".into()),
    })
    .await
    .map_err(|e| e.to_string())?
}

fn dns_valid(id: &str, preset: &str, old: &str) -> bool {
    guid(id)
        && matches!(preset, "cloudflare" | "google" | "quad9" | "automatic")
        && old.len() < 512
        && old
            .split(',')
            .all(|ip| ip.parse::<std::net::Ipv4Addr>().is_ok())
}
#[tauri::command]
pub async fn dns_change(id: String, preset: String, old: String, auto: bool) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK
            .try_lock()
            .map_err(|_| "Network operation in progress.")?;
        if !dns_valid(&id, &preset, &old) {
            return Err("Refresh the adapter details first.".into());
        }
        match super::drivers::run_admin(format!("--network dns {id} {preset} {old} {auto}"))? {
            0 => Ok(()),
            3 => Err("Adapter or DNS changed, or a policy applies. Analyze again.".into()),
            5 => Err("DNS change failed. Previous settings restored.".into()),
            6 => Err("DNS could not be verified. Check Windows DNS settings.".into()),
            _ => Err("Windows could not read DNS configuration.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn host_entries() -> Result<Vec<(String, String)>> {
    tauri::async_runtime::spawn_blocking(|| {
        let path = PathBuf::from(command("notepad.exe").get_program())
            .with_file_name("drivers")
            .join("etc")
            .join("hosts");
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mut rows = Vec::new();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let mut words = line.split('#').next().unwrap_or("").split_whitespace();
            if let Some(ip) = words
                .next()
                .and_then(|s| s.parse::<std::net::IpAddr>().ok())
            {
                for name in words {
                    rows.push((name.to_owned(), ip.to_string()));
                }
            }
        }
        Ok(rows)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn health() -> Result<Value> {
    tauri::async_runtime::spawn_blocking(|| {
        let out = powershell(concat!(include_str!("counters.ps1"), "\n", include_str!("health.ps1")))?;
        let mut data: Value = serde_json::from_slice(&out.stdout)
            .map_err(|_| "Windows hardware inventory unavailable.".to_string())?;
        #[cfg(target_arch="x86_64")]
        {
            use std::is_x86_feature_detected as has;
            let mut features = Vec::new();
            macro_rules! detect {
                ($($name:tt),*) => { $(if has!($name) { features.push($name.to_ascii_uppercase()); })* }
            }
            detect!("sse","sse2","sse3","ssse3","sse4.1","sse4.2","avx","avx2","avx512f","fma","aes","bmi1","bmi2","sha");
            data["features"] = json!(features);
        }
        Ok(data)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn query(server: std::net::Ipv4Addr, name: &str, id: u16) -> Option<f64> {
    use std::{
        net::UdpSocket,
        time::{Duration, Instant},
    };
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect((server, 53)).ok()?;
    sock.set_read_timeout(Some(Duration::from_millis(1200)))
        .ok()?;
    let mut packet = id.to_be_bytes().to_vec();
    packet.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        packet.push(label.len() as u8);
        packet.extend(label.as_bytes())
    }
    packet.extend([0, 0, 1, 0, 1]);
    let mut reply = [0u8; 4096];
    let start = Instant::now();
    sock.send(&packet).ok()?;
    let n = sock.recv(&mut reply).ok()?;
    let elapsed = start.elapsed().as_secs_f64() * 1000.;
    if n <= packet.len()
        || reply[..2] != packet[..2]
        || reply[2] & 0x82 != 0x80
        || reply[3] & 15 != 0
        || reply[6..8] == [0, 0]
        || !reply[12..packet.len()].eq_ignore_ascii_case(&packet[12..])
    {
        return None;
    }
    Some(elapsed)
}
#[tauri::command]
pub async fn dns_benchmark() -> Result<Vec<Value>> {
    tauri::async_runtime::spawn_blocking(||{
let mut servers=vec![("Cloudflare","1.1.1.1".to_string()),("Google","8.8.8.8".to_string()),("Quad9","9.9.9.9".to_string())];
if let Ok(v)=scan(){
for card in v["cards"].as_array().into_iter().flatten().take(4){
if let Some(ip)=card["dns4"].as_str().and_then(|s|s.split(',').next()).filter(|s|s.parse::<std::net::Ipv4Addr>().is_ok()){
if let Some(pair)=servers.iter_mut().find(|p|p.1==ip){pair.0=match pair.0{"Google"=>"Google · current","Quad9"=>"Quad9 · current","Cloudflare"=>"Cloudflare · current",other=>other};}else{servers.push(("Current",ip.to_owned()))}
}
}}
let workers:Vec<_>=servers.into_iter().map(|(label,ip)|std::thread::spawn(move||{
let names=["example.com","wikipedia.org","github.com","mozilla.org","rust-lang.org","microsoft.com","cloudflare.com","google.com","iana.org","kernel.org"];
let mut times=vec![];
for (i,name) in names.iter().enumerate(){
if let Some(ms)=query(ip.parse().unwrap(),name,0x4610+i as u16){times.push(ms)}
std::thread::sleep(std::time::Duration::from_millis(125));
}
times.sort_by(f64::total_cmp);
let n=times.len();
let median=if n==0{None}else{Some((times[n/2]+times[(n-1)/2])/2.)};
json!({"label":label,"ip":ip,"count":n,"median":median,"min":times.first(),"max":times.last()})
})).collect();
workers.into_iter().map(|h|h.join().map_err(|_|"DNS measurement failed.".to_string())).collect::<Result<Vec<_>>>()
}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub fn check_filesystem(root: String) -> Result<()> {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let bytes = root.as_bytes();
    if bytes.len() != 3 || !bytes[0].is_ascii_uppercase() || &bytes[1..] != b":\\" {
        return Err("Invalid drive.".into());
    }
    let mut fsname = [0u16; 32];
    unsafe {
        windows::Win32::Storage::FileSystem::GetVolumeInformationW(
            &HSTRING::from(&root),
            None,
            None,
            None,
            None,
            Some(&mut fsname),
        )
        .map_err(|e| e.to_string())?;
    }
    if !String::from_utf16_lossy(&fsname)
        .trim_end_matches(char::from(0))
        .eq_ignore_ascii_case("NTFS")
    {
        return Err("Online checks require NTFS.".into());
    }
    let exe = HSTRING::from(command("cmd.exe").get_program());
    let checker = command("chkdsk.exe");
    let args = HSTRING::from(format!(
        "/d /k \"{}\" {}: /scan",
        checker.get_program().to_string_lossy(),
        bytes[0] as char
    ));
    let code =
        unsafe { ShellExecuteW(None, w!("runas"), &exe, &args, None, SW_SHOWNORMAL) }.0 as isize;
    if code <= 32 {
        return Err(
            "Windows could not start the check. Administrator approval is required.".into(),
        );
    }
    Ok(())
}
