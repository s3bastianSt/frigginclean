use std::ptr::{null, null_mut};
use windows::{
    core::{w, Interface, BSTR},
    Win32::{
        Foundation::VARIANT_BOOL,
        System::{Com::*, UpdateAgent::*},
    },
};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
#[derive(serde::Serialize)]
pub struct Device {
    id: String,
    name: String,
    class: String,
    manufacturer: String,
    provider: String,
    version: String,
    date: String,
    inf: String,
    code: Option<u32>,
    service: String,
    started: bool,
    switchable: bool,
    radio: bool,
    event: Option<String>,
    hardware: Vec<String>,
}
struct Devices(HDEVINFO);
impl Drop for Devices {
    fn drop(&mut self) {
        unsafe {
            SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}
fn property(set: &Devices, info: &SP_DEVINFO_DATA, key: u32) -> Vec<String> {
    let mut buf = [0u16; 4096];
    let mut bytes = 0;
    // SetupAPI returns byte lengths, including the terminating NUL for each string.
    let ok = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            set.0,
            info,
            key,
            null_mut(),
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            &mut bytes,
        )
    };
    if ok == 0 {
        return vec![];
    }
    buf[..bytes as usize / 2]
        .split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}
fn bluetooth_event() -> Option<String> {
    use windows_sys::Win32::System::EventLog::*;
    struct Event(EVT_HANDLE);
    impl Drop for Event {
        fn drop(&mut self) {
            unsafe {
                EvtClose(self.0);
            }
        }
    }
    // Read only the newest BTHUSB event 6 from the past 24 hours.
    let mut buf = vec![0u16; 16384];
    unsafe {
        let query=EvtQuery(0,w!("System").as_ptr(),w!("*[System[Provider[@Name='BTHUSB'] and EventID=6 and TimeCreated[timediff(@SystemTime) <= 86400000]]]").as_ptr(),EvtQueryChannelPath|EvtQueryReverseDirection);
        if query == 0 {
            return None;
        }
        let query = Event(query);
        let (mut event, mut count) = (0, 0);
        if EvtNext(query.0, 1, &mut event, 1000, 0, &mut count) == 0 || count != 1 {
            return None;
        }
        let event = Event(event);
        let mut bytes = 0;
        if EvtRender(
            0,
            event.0,
            EvtRenderEventXml,
            (buf.len() * 2) as u32,
            buf.as_mut_ptr().cast(),
            &mut bytes,
            &mut count,
        ) == 0
        {
            return None;
        }
    }
    let xml = String::from_utf16_lossy(buf.split(|&v| v == 0).next()?);
    let doc = roxmltree::Document::parse(&xml).ok()?;
    let stamp = doc
        .descendants()
        .find(|node| node.tag_name().name() == "TimeCreated")?
        .attribute("SystemTime")?;
    Some(stamp.to_owned())
}
fn inventory() -> Result<Vec<Device>, String> {
    let raw = unsafe {
        SetupDiGetClassDevsW(null(), null(), null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES)
    };
    if raw == -1 {
        return Err(format!(
            "Device enumeration failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let set = Devices(raw);
    let mut rows = vec![];
    let mut event = None;
    for index in 0.. {
        let mut info = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(set.0, index, &mut info) } == 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(259) {
                break;
            }
            return Err(format!("Device enumeration interrupted: {err}"));
        }
        let mut id = [0u16; 512];
        if unsafe {
            SetupDiGetDeviceInstanceIdW(set.0, &info, id.as_mut_ptr(), id.len() as u32, null_mut())
        } == 0
        {
            continue;
        }
        let id = String::from_utf16_lossy(id.split(|&v| v == 0).next().unwrap_or_default());
        let prop = |key| {
            property(&set, &info, key)
                .into_iter()
                .next()
                .unwrap_or_default()
        };
        let mut name = prop(SPDRP_FRIENDLYNAME);
        if name.is_empty() {
            name = prop(SPDRP_DEVICEDESC)
        }
        if name.is_empty() {
            name = id.clone()
        }
        let path = prop(SPDRP_DRIVER);
        let k = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(format!(r"SYSTEM\CurrentControlSet\Control\Class\{path}"))
            .ok();
        let get = |v: &str| {
            k.as_ref()
                .and_then(|k| k.get_value::<String, _>(v).ok())
                .unwrap_or_default()
        };
        let (mut flags, mut problem) = (0, 0);
        let code = (unsafe { CM_Get_DevNode_Status(&mut flags, &mut problem, info.DevInst, 0) }
            == CR_SUCCESS)
            .then_some(problem);
        let mut hardware = property(&set, &info, SPDRP_HARDWAREID);
        hardware.extend(property(&set, &info, SPDRP_COMPATIBLEIDS));
        let service = prop(SPDRP_SERVICE);
        let radio = prop(SPDRP_CLASS).eq_ignore_ascii_case("Bluetooth")
            && (service.eq_ignore_ascii_case("BTHUSB")
                || id.starts_with("USB\\")
                || id.starts_with("PCI\\"));
        let stamp = if radio && problem == 31 {
            event.get_or_insert_with(bluetooth_event).clone()
        } else {
            None
        };
        rows.push(Device {
            service,
            radio,
            switchable: can_switch(&prop(SPDRP_CLASS), code, flags),
            started: code == Some(0) && flags & DN_STARTED != 0,
            event: stamp,
            id,
            name,
            class: prop(SPDRP_CLASS),
            manufacturer: prop(SPDRP_MFG),
            provider: get("ProviderName"),
            version: get("DriverVersion"),
            date: get("DriverDate"),
            inf: get("InfPath"),
            code,
            hardware,
        });
    }
    Ok(rows)
}
#[tauri::command]
pub async fn drivers() -> Result<Vec<Device>, String> {
    tauri::async_runtime::spawn_blocking(inventory)
        .await
        .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
pub struct Offer {
    id: String,
    revision: i32,
    license: Option<String>,
    title: String,
    hardware: String,
    model: String,
}
#[derive(serde::Serialize)]
pub struct Search {
    offers: Vec<Offer>,
    partial: bool,
}
const QUERY:&str="(IsInstalled=0 and IsHidden=0 and Type='Driver') or (IsInstalled=0 and IsHidden=0 and Type='Driver' and DeploymentAction='OptionalInstallation')";
fn search(online: bool) -> windows::core::Result<Search> {
    // All COM objects are created and released inside this worker's apartment.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        let _apartment = Apartment;
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        let finder = session.CreateUpdateSearcher()?;
        finder.SetOnline(VARIANT_BOOL(if online { -1 } else { 0 }))?;
        let result = finder.Search(&BSTR::from(QUERY))?;
        let code = result.ResultCode()?;
        if code != orcSucceeded && code != orcSucceededWithErrors {
            return Err(windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                "Windows Update search did not complete.",
            ));
        }
        let updates = result.Updates()?;
        let mut offers = vec![];
        for index in 0..updates.Count()? {
            let update = updates.get_Item(index)?;
            let driver = update.cast::<IWindowsDriverUpdate>().ok();
            let identity = update.Identity()?;
            offers.push(Offer {
                id: identity.UpdateID()?.to_string(),
                revision: identity.RevisionNumber()?,
                license: if update.EulaAccepted()?.0 == 0 {
                    Some(update.EulaText()?.to_string())
                } else {
                    None
                },
                title: update.Title()?.to_string(),
                hardware: driver
                    .as_ref()
                    .and_then(|d| d.DriverHardwareID().ok())
                    .unwrap_or_default()
                    .to_string(),
                model: driver
                    .as_ref()
                    .and_then(|d| d.DriverModel().ok())
                    .unwrap_or_default()
                    .to_string(),
            })
        }
        Ok(Search {
            offers,
            partial: code != orcSucceeded,
        })
    }
}
#[tauri::command]
pub async fn driver_updates() -> Result<Search, String> {
    tauri::async_runtime::spawn_blocking(||search(true).map_err(|e|format!("Windows Update search failed ({:#010X}). Check your connection and Windows Update settings.",e.code().0))).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub fn driver_settings(manager: bool) -> Result<(), String> {
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let target = if manager {
        w!("devmgmt.msc")
    } else {
        w!("ms-settings:windowsupdate-optionalupdates")
    };
    let result = unsafe { ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL) };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows could not open this view (Shell code {}).",
            result.0 as isize
        ))
    }
}
#[test]
fn devices() {
    let list = inventory().unwrap();
    println!(
        "{} devices, {} versions, {} issues, {} disabled, {} unknown",
        list.len(),
        list.iter().filter(|d| !d.version.is_empty()).count(),
        list.iter()
            .filter(|d| matches!(d.code,Some(v) if v!=0&&v!=22))
            .count(),
        list.iter().filter(|d| d.code == Some(22)).count(),
        list.iter().filter(|d| d.code.is_none()).count()
    );
    for d in list.iter().filter(|d| d.radio) {
        println!(
            "{} started={} code={:?} event={:?}",
            d.name, d.started, d.code, d.event
        )
    }
    assert!(!list.is_empty());
    assert_eq!(
        list.len(),
        list.iter()
            .map(|d| &d.id)
            .collect::<std::collections::HashSet<_>>()
            .len()
    );
}
#[test]
#[ignore]
fn cached_updates() {
    let result = search(false).unwrap();
    println!(
        "{} cached offers, partial {}",
        result.offers.len(),
        result.partial
    )
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn install_one(id: &str, rev: i32, accepted: bool) -> windows::core::Result<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        let _apartment = Apartment;
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        let finder = session.CreateUpdateSearcher()?;
        finder.SetOnline(VARIANT_BOOL(-1))?;
        let result = finder.Search(&BSTR::from(QUERY))?;
        if result.ResultCode()? != orcSucceeded {
            return Ok(10);
        }
        let updates = result.Updates()?;
        for n in 0..updates.Count()? {
            let u = updates.get_Item(n)?;
            let key = u.Identity()?;
            if key.UpdateID()?.to_string() != id || key.RevisionNumber()? != rev {
                continue;
            }
            let install = session.CreateUpdateInstaller()?;
            if install.RebootRequiredBeforeInstallation()?.0 != 0 {
                return Ok(11);
            }
            if install.IsBusy()?.0 != 0 {
                return Ok(12);
            }
            let needs_terms = u.EulaAccepted()?.0 == 0;
            if needs_terms && (!accepted || u.EulaText()?.is_empty()) {
                return Ok(13);
            }
            let text=windows::core::HSTRING::from(format!("Download and install this driver from Windows Update?\n\n{}\n\nSave your work first. A restart may be needed.{}",u.Title()?,if needs_terms{"\nThis also accepts the license shown in FrigginClean."}else{""}));
            if MessageBoxW(
                null_mut(),
                text.as_ptr(),
                w!("FrigginClean - Confirm driver installation").as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND,
            ) != IDYES
            {
                return Ok(14);
            }
            if needs_terms {
                u.AcceptEula()?
            }
            let one: IUpdateCollection =
                CoCreateInstance(&UpdateCollection, None, CLSCTX_INPROC_SERVER)?;
            one.Add(&u)?;
            if u.IsDownloaded()?.0 == 0 {
                let downloader = session.CreateUpdateDownloader()?;
                downloader.SetUpdates(&one)?;
                let download = downloader.Download()?.GetUpdateResult(0)?;
                if download.ResultCode()? != orcSucceeded {
                    return Ok(failure(download.HResult()?, 15));
                }
            }
            install.SetUpdates(&one)?;
            let done = install.Install()?.GetUpdateResult(0)?;
            if done.ResultCode()? != orcSucceeded {
                return Ok(failure(done.HResult()?, 16));
            }
            return Ok(if done.RebootRequired()?.0 != 0 {
                3010
            } else {
                0
            });
        }
        Ok(17)
    }
}
fn failure(hr: i32, default: u32) -> u32 {
    if hr < 0 {
        hr as u32
    } else {
        default
    }
}
pub fn helper() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--device-state") {
        let code = match args.as_slice() {
            [_, action, key] if matches!(action.as_str(), "on" | "off") => {
                apply_state(key, action == "on")
            }
            _ => 18,
        };
        std::process::exit(code as i32)
    }
    if args.first().map(String::as_str) != Some("--install-driver") {
        return;
    }
    let code = match args.as_slice() {
        [_, id, r, terms] if valid_id(id) && matches!(terms.as_str(), "0" | "1") => {
            if let Ok(rev) = r.parse::<i32>() {
                install_one(id, rev, terms == "1").unwrap_or_else(|e| failure(e.code().0, 16))
            } else {
                18
            }
        }
        _ => 18,
    };
    std::process::exit(code as i32)
}
pub(crate) fn run_admin(args: String) -> Result<u32, String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
        UI::Shell::*,
    };
    let path = windows::core::HSTRING::from(
        std::env::current_exe()
            .map_err(|e| e.to_string())?
            .as_os_str(),
    );
    let params = windows::core::HSTRING::from(args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas").as_ptr(),
        lpFile: path.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: 1,
        ..Default::default()
    };
    let mut code = 0;
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return Err(format!(
                "Administrator approval failed or was cancelled: {}",
                std::io::Error::last_os_error()
            ));
        }
        if info.hProcess.is_null() {
            return Err("Cannot verify administrator action.".into());
        }
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == 0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0;
        CloseHandle(info.hProcess);
        if !ok {
            return Err("Cannot verify administrator action.".into());
        }
    }
    Ok(code)
}
fn can_switch(class: &str, code: Option<u32>, flags: u32) -> bool {
    code == Some(22)
        || (code.is_some()
            && flags & DN_DISABLEABLE != 0
            && matches!(
                class.to_ascii_lowercase().as_str(),
                "bluetooth"
                    | "net"
                    | "media"
                    | "audioendpoint"
                    | "camera"
                    | "image"
                    | "printer"
                    | "printqueue"
                    | "ports"
                    | "sensor"
                    | "usbdevice"
                    | "modem"
                    | "wpd"
            ))
}
fn token(id: &str) -> String {
    id.as_bytes().iter().map(|b| format!("{b:02x}")).collect()
}
fn target(key: &str, enable: bool) -> Option<Device> {
    inventory()
        .ok()?
        .into_iter()
        .find(|d| d.switchable && (d.code == Some(22)) == enable && token(&d.id) == key)
}
fn apply_state(key: &str, enable: bool) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let Some(d) = target(key, enable) else {
        return 19;
    };
    let action = if enable { "Enable" } else { "Disable" };
    let text=windows::core::HSTRING::from(format!("{action} this device?\n\n{}\n{}\n\nConnected peripherals, audio or network access may stop working. This setting persists after restart.",d.name,d.id));
    unsafe {
        if MessageBoxW(
            null_mut(),
            text.as_ptr(),
            w!("FrigginClean - Device settings").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING | MB_SETFOREGROUND,
        ) != IDYES
        {
            return 14;
        }
        if target(key, enable).is_none() {
            return 19;
        }
        let mut node = 0;
        let id = windows::core::HSTRING::from(d.id);
        if CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) != CR_SUCCESS {
            return 19;
        }
        let result = if enable {
            CM_Enable_DevNode(node, 0)
        } else {
            CM_Disable_DevNode(node, CM_DISABLE_PERSIST)
        };
        match result {
            CR_SUCCESS => 0,
            CR_NEED_RESTART => 3010,
            n => 10000 + n,
        }
    }
}
#[tauri::command]
pub async fn device_state(id: String, enable: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move||{
let key=token(&id);
let item=target(&key,enable).ok_or("Device is unavailable, protected or changed. Refresh devices.")?;
match run_admin(format!("--device-state {} {key}",if enable{"on"}else{"off"}))?{
0=>{
for _ in 0..5{
std::thread::sleep(std::time::Duration::from_millis(300));
if let Some(d)=inventory()?.into_iter().find(|d|d.id==id){
if !enable&&d.code==Some(22){return Ok(format!("{} disabled.",item.name))}
if enable&&d.code==Some(0)&&d.started{return Ok(format!("{} enabled and started.",item.name))}
}
}
Err("Windows accepted the request but the requested state is not confirmed. Refresh devices and check the problem code.".into())
}
14=>Err("Change cancelled.".into()),19=>Err("Device status changed. Refresh devices.".into()),
3010=>Ok("Restart Windows to complete the device change.".into()),
c if (10000..10100).contains(&c)=>Err(format!("Windows rejected the change (CONFIGRET 0x{:02X}). Open Device Manager for details.",c-10000)),
_=>Err("Device change could not be verified.".into())
}
}).await.map_err(|e|e.to_string())?
}
#[test]
fn switch_rules() {
    assert!(can_switch("Bluetooth", Some(31), DN_DISABLEABLE));
    assert!(can_switch("Bluetooth", Some(22), 0));
    assert!(!can_switch("DiskDrive", Some(0), DN_DISABLEABLE));
    assert!(!can_switch("Bluetooth", Some(0), 0));
    for d in inventory().unwrap().iter().filter(|d| d.radio) {
        println!("{} switchable {}", d.name, d.switchable);
        if d.switchable {
            assert_eq!(target(&token(&d.id), d.code == Some(22)).unwrap().id, d.id)
        }
    }
}
fn elevated(id: String, revision: i32, accepted: bool) -> Result<bool, String> {
    if !valid_id(&id) || revision < 0 {
        return Err("Invalid update identity.".into());
    }
    let code = run_admin(format!(
        "--install-driver {id} {revision} {}",
        u8::from(accepted)
    ))?;
    match code {
        0 => Ok(false),
        3010 => Ok(true),
        10 => Err("Incomplete update search. Check again.".into()),
        11 => Err("Restart Windows before installing more updates.".into()),
        12 => Err("Windows Update is busy. Try again later.".into()),
        13 => Err("License terms unavailable or not accepted. Use Windows Update.".into()),
        14 => Err("Installation cancelled.".into()),
        15 => Err("Download did not complete.".into()),
        16 => Err("Windows could not confirm installation. Check update history.".into()),
        17 => Err("This driver offer changed or expired. Check again.".into()),
        _ => Err(format!(
            "Windows Update returned 0x{code:08X}. Check update history."
        )),
    }
}
#[tauri::command]
pub async fn install_driver(id: String, revision: i32, accepted: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || elevated(id, revision, accepted))
        .await
        .map_err(|e| e.to_string())?
}
#[test]
fn restrict_ids() {
    assert!(valid_id("12345678-1234-1234-1234-123456789012"));
    assert!(!valid_id("12345678-1234-1234-1234-123456789012 --more"));
    assert!(!valid_id("bad"))
}
#[test]
#[ignore]
fn online_offers() {
    let result = search(true).unwrap();
    println!(
        "{} online offers, partial {}",
        result.offers.len(),
        result.partial
    )
}
