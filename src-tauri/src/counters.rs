use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Write},
    os::windows::io::FromRawHandle,
};
use windows::core::HSTRING;
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::PIPE_ACCESS_INBOUND, System::Pipes::*,
};

fn pipe_name(key: &str) -> String {
    format!(r"\\.\pipe\FrigginClean-Health-{key}")
}
fn export(key: &str) -> Option<()> {
    if key.len() != 32 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let result = super::network::powershell(concat!(
        include_str!("counters.ps1"),
        r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$rows=@(foreach($d in Get-PhysicalDisk){Read-Counters $d})
ConvertTo-Json -InputObject $rows -Compress
"#
    ))
    .ok()?;
    if !result.status.success() || result.stdout.len() > 65536 {
        return None;
    }
    let mut pipe = std::fs::OpenOptions::new()
        .write(true)
        .open(pipe_name(key))
        .ok()?;
    pipe.write_all(&result.stdout).ok()
}
pub fn helper() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--health-counters") {
        std::process::exit(if args.len() == 2 && export(&args[1]).is_some() {
            0
        } else {
            1
        })
    }
}
#[tauri::command]
pub async fn retry_counters() -> Result<Vec<Value>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        read_counters(|key| super::drivers::run_admin(format!("--health-counters {key}")))
    })
    .await
    .map_err(|e| e.to_string())?
}
fn read_counters(run: impl FnOnce(&str) -> Result<u32, String>) -> Result<Vec<Value>, String> {
    let key = format!(
        "{:032x}",
        windows::core::GUID::new()
            .map_err(|e| e.to_string())?
            .to_u128()
    );
    let name = HSTRING::from(pipe_name(&key));
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND,
            PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            65536,
            0,
            std::ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err("Could not open the local diagnostic channel.".into());
    }
    let mut pipe = unsafe { File::from_raw_handle(handle) };
    if run(&key)? != 0 {
        return Err("Windows could not read drive counters as administrator.".into());
    }
    let mut data = vec![0; 65536];
    let count = pipe.read(&mut data).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data[..count])
        .map_err(|_| "Invalid drive counter response.".to_string())
}
#[test]
fn local_counter_channel() {
    let rows = read_counters(|key| {
        let mut pipe = std::fs::OpenOptions::new()
            .write(true)
            .open(pipe_name(key))
            .unwrap();
        pipe.write_all(br#"[{"reason":"denied"}]"#).unwrap();
        Ok(0)
    })
    .unwrap();
    assert_eq!(rows[0]["reason"], "denied");
}
