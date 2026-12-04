use serde::Serialize;
use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_Status, CM_PROB_DISABLED, CR_SUCCESS, DICS_DISABLE, DICS_ENABLE,
    DICS_FLAG_GLOBAL, DIF_PROPERTYCHANGE, DIGCF_PRESENT, DN_HAS_PROBLEM,
    SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SP_CLASSINSTALL_HEADER, SP_DEVINFO_DATA,
    SP_PROPCHANGE_PARAMS, SetupDiCallClassInstaller, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
    SetupDiGetDeviceRegistryPropertyW, SetupDiSetClassInstallParamsW,
};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ACCESS_DENIED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

// GUID_DEVCLASS_MONITOR: {4d36e96e-e325-11ce-bfc1-08002be10318}
const GUID_DEVCLASS_MONITOR: GUID = GUID {
    data1: 0x4d36e96e,
    data2: 0xe325,
    data3: 0x11ce,
    data4: [0xbf, 0xc1, 0x08, 0x00, 0x2b, 0xe1, 0x03, 0x18],
};

#[derive(Serialize)]
pub struct MonitorDevice {
    pub instance_id: String,
    pub name: String,
    pub enabled: bool,
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn get_reg_prop(h_dev_info: isize, dev_info: &SP_DEVINFO_DATA, prop: u32) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut req_size = 0u32;
    let ok = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            h_dev_info,
            dev_info,
            prop,
            null_mut(),
            buf.as_mut_ptr() as *mut u8,
            (buf.len() * 2) as u32,
            &mut req_size,
        )
    };
    if ok != 0 {
        let s = from_wide(&buf);
        if !s.trim().is_empty() {
            return Some(s);
        }
    }
    None
}

pub fn list_monitors() -> Result<Vec<MonitorDevice>, String> {
    let h_dev_info = unsafe {
        SetupDiGetClassDevsW(
            &GUID_DEVCLASS_MONITOR,
            null_mut(),
            null_mut(),
            DIGCF_PRESENT,
        )
    };
    if h_dev_info == INVALID_HANDLE_VALUE as isize {
        return Err("Failed to enumerate monitor devices.".to_string());
    }

    let mut monitors = Vec::new();
    let mut index = 0u32;
    loop {
        let mut dev_info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
        dev_info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        if unsafe { SetupDiEnumDeviceInfo(h_dev_info, index, &mut dev_info) } == 0 {
            break;
        }
        index += 1;

        let mut id_buf = [0u16; 512];
        let mut req_size = 0u32;
        if unsafe {
            SetupDiGetDeviceInstanceIdW(
                h_dev_info,
                &dev_info,
                id_buf.as_mut_ptr(),
                id_buf.len() as u32,
                &mut req_size,
            )
        } == 0
        {
            continue;
        }
        let instance_id = from_wide(&id_buf);

        let name = get_reg_prop(h_dev_info, &dev_info, SPDRP_FRIENDLYNAME)
            .or_else(|| get_reg_prop(h_dev_info, &dev_info, SPDRP_DEVICEDESC))
            .unwrap_or_else(|| instance_id.clone());

        let mut status = 0u32;
        let mut problem = 0u32;
        let cr = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, dev_info.DevInst, 0) };
        let enabled = !(cr == CR_SUCCESS && (status & DN_HAS_PROBLEM) != 0 && problem == CM_PROB_DISABLED);

        monitors.push(MonitorDevice {
            instance_id,
            name,
            enabled,
        });
    }

    unsafe { SetupDiDestroyDeviceInfoList(h_dev_info) };
    Ok(monitors)
}

fn try_direct_toggle(instance_id: &str, enable: bool) -> Result<(), u32> {
    let h_dev_info = unsafe {
        SetupDiGetClassDevsW(&GUID_DEVCLASS_MONITOR, null_mut(), null_mut(), DIGCF_PRESENT)
    };
    if h_dev_info == INVALID_HANDLE_VALUE as isize {
        return Err(unsafe { GetLastError() });
    }

    let mut index = 0u32;
    let mut result = Err(0u32);
    loop {
        let mut dev_info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
        dev_info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
        if unsafe { SetupDiEnumDeviceInfo(h_dev_info, index, &mut dev_info) } == 0 {
            break;
        }
        index += 1;

        let mut id_buf = [0u16; 512];
        if unsafe {
            SetupDiGetDeviceInstanceIdW(
                h_dev_info,
                &dev_info,
                id_buf.as_mut_ptr(),
                id_buf.len() as u32,
                null_mut(),
            )
        } == 0
        {
            continue;
        }

        if from_wide(&id_buf).eq_ignore_ascii_case(instance_id) {
            let params = SP_PROPCHANGE_PARAMS {
                ClassInstallHeader: SP_CLASSINSTALL_HEADER {
                    cbSize: size_of::<SP_CLASSINSTALL_HEADER>() as u32,
                    InstallFunction: DIF_PROPERTYCHANGE,
                },
                StateChange: if enable { DICS_ENABLE } else { DICS_DISABLE },
                Scope: DICS_FLAG_GLOBAL,
                HwProfile: 0,
            };

            let ok1 = unsafe {
                SetupDiSetClassInstallParamsW(
                    h_dev_info,
                    &dev_info,
                    &params.ClassInstallHeader,
                    size_of::<SP_PROPCHANGE_PARAMS>() as u32,
                )
            };
            if ok1 == 0 {
                result = Err(unsafe { GetLastError() });
                break;
            }
            let ok2 = unsafe { SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, h_dev_info, &dev_info) };
            if ok2 == 0 {
                result = Err(unsafe { GetLastError() });
            } else {
                result = Ok(());
            }
            break;
        }
    }

    unsafe { SetupDiDestroyDeviceInfoList(h_dev_info) };
    result
}

pub fn set_monitor_enabled(instance_id: &str, enable: bool) -> Result<String, String> {
    match try_direct_toggle(instance_id, enable) {
        Ok(()) => Ok(if enable {
            "Monitor enabled".to_string()
        } else {
            "Monitor disabled".to_string()
        }),
        Err(err) if err == ERROR_ACCESS_DENIED => {
            // Elevate via pnputil with UAC prompt
            let verb = to_wide("runas");
            let file = to_wide("pnputil.exe");
            let action = if enable { "/enable-device" } else { "/disable-device" };
            let params = to_wide(&format!("{action} \"{instance_id}\""));

            let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
            sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = SEE_MASK_NOCLOSEPROCESS;
            sei.lpVerb = verb.as_ptr();
            sei.lpFile = file.as_ptr();
            sei.lpParameters = params.as_ptr();
            sei.nShow = SW_HIDE;

            let ok = unsafe { ShellExecuteExW(&mut sei) };
            if ok == 0 {
                return Err("UAC elevation was cancelled or failed.".to_string());
            }
            if !sei.hProcess.is_null() {
                unsafe {
                    WaitForSingleObject(sei.hProcess, INFINITE);
                    CloseHandle(sei.hProcess);
                }
            }
            Ok(if enable {
                "Monitor enabled (elevated)".to_string()
            } else {
                "Monitor disabled (elevated)".to_string()
            })
        }
        Err(err) => Err(format!("Failed to toggle monitor (Win32 error {err}).")),
    }
}
