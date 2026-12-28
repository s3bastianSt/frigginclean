use serde_json::{json, Value};
fn source(repo: &str) -> bool {
    repo == "s3bastianSt/frigginclean"
}
fn version(tag: &str) -> Option<[u32; 3]> {
    let parts = tag
        .trim_start_matches('v')
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    parts.try_into().ok()
}
#[tauri::command]
pub async fn check_release(repo: String) -> Result<Value, String> {
    if !source(&repo) {
        return Err("Use the GitHub owner and repository, for example owner/FrigginClean.".into());
    }
    tauri::async_runtime::spawn_blocking(move||{
let script=format!(r#"
$ErrorActionPreference='Stop'
try {{
$r=Invoke-RestMethod -Uri 'https://api.github.com/repos/{repo}/releases/latest' -UserAgent 'FrigginClean' -TimeoutSec 12
if($r.prerelease -or $r.draft){{exit 2}}
[Console]::Write($r.tag_name)
}} catch {{if($_.Exception.Response.StatusCode.value__ -eq 404){{exit 4}};exit 3}}
"#);
let out=crate::network::powershell(&script)?;
if out.status.code()==Some(4){return Err("No public release is available yet.".into())}
if !out.status.success(){return Err("GitHub is unavailable or rate-limited. Try again later.".into())}
let tag=String::from_utf8_lossy(&out.stdout);
let latest=version(tag.trim()).ok_or("Unsupported version tag. Expected v1.2.3.")?;
let installed=version(env!("CARGO_PKG_VERSION")).ok_or("Invalid installed version.")?;
Ok(json!({"tag":tag.trim(),"newer":latest>installed}))
}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub fn release_page(repo: String) -> Result<(), String> {
    use windows::{
        core::{w, HSTRING},
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    if !source(&repo) {
        return Err("Invalid repository.".into());
    }
    let url = HSTRING::from(format!("https://github.com/{repo}/releases/latest"));
    let code =
        unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL) }.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err("Cannot open the browser.".into())
    }
}
#[test]
fn release_versions() {
    assert!(version("v1.10.0") > version("1.9.9"));
    assert!(version("v1.2.3-beta").is_none());
    assert!(source("s3bastianSt/frigginclean"));
    assert!(!source("example/../FrigginClean"));
}
