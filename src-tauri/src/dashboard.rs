use serde_json::{json, Value};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
#[tauri::command]
pub fn vitals() -> Result<Value, String> {
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    unsafe {
        if GlobalMemoryStatusEx(&mut mem) == 0
            || GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0
        {
            return Err("Windows performance counters unavailable.".into());
        }
    }
    Ok(
        json!({"memory":mem.ullTotalPhys,"available":mem.ullAvailPhys,"idle":ticks(idle),"ticks":ticks(kernel)+ticks(user)}),
    )
}
#[tauri::command]
pub async fn machine() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(||{
 let key=RegKey::predef(HKEY_LOCAL_MACHINE);
 let cpu=key.open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").and_then(|k|k.get_value::<String,_>("ProcessorNameString")).unwrap_or_default();
 let win=key.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").ok();
 let value=|name:&str|win.as_ref().and_then(|k|k.get_value::<String,_>(name).ok()).unwrap_or_default();
 let build=value("CurrentBuildNumber");
 let mut os=value("ProductName");
 if build.parse::<u32>().unwrap_or_default()>=22000 {os=os.replace("Windows 10","Windows 11")}
 json!({"cpu":cpu.trim(),"os":format!("{} {}",os,value("DisplayVersion")),"system":std::env::var("SystemDrive").unwrap_or_default()})
}).await.map_err(|e|e.to_string())
}
#[tauri::command]
pub async fn available_updates() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        use std::{
            io::Read,
            os::windows::process::CommandExt,
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        let path =
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("WinGet unavailable")?)
                .join(r"Microsoft\WindowsApps\winget.exe");
        let mut child = Command::new(path)
            .args(["upgrade", "--source", "winget", "--disable-interactivity"])
            .creation_flags(0x08000000)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut pipe = child.stdout.take().unwrap();
        let reader = std::thread::spawn(move || {
            let mut b = Vec::new();
            pipe.read_to_end(&mut b).map(|_| b)
        });
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err("WinGet did not complete.".into());
                }
                break;
            }
            if start.elapsed() > Duration::from_secs(30) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("WinGet timed out.".into());
            }
            std::thread::sleep(Duration::from_millis(100))
        }
        let bytes = reader
            .join()
            .map_err(|_| "WinGet failed")?
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes);
        let mut lines = text.lines();
        lines
            .find(|line| line.trim().starts_with("----------"))
            .ok_or("No readable WinGet table.")?;
        let mut rows = vec![];
        for line in lines {
            if line
                .split_whitespace()
                .next()
                .is_some_and(|s| s.parse::<usize>().ok() == Some(rows.len()))
            {
                return Ok(rows);
            }
            if !line.trim().is_empty() {
                rows.push(line.to_string())
            }
        }
        Err("Could not verify the WinGet count.".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
