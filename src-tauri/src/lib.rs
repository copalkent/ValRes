mod display;
mod monitors;

use std::ffi::OsStr;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager, State, WindowEvent,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F10, VK_F11,
    VK_F8, VK_F9,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetMessageW, PostThreadMessageW, SetForegroundWindow, ShowWindow, MSG, SW_RESTORE,
    WM_APP, WM_HOTKEY,
};

const WM_UPDATE_HOTKEY: u32 = WM_APP + 1;

struct AppState {
    stretch_target: Arc<Mutex<(u32, u32)>>,
    hotkey_label: Arc<Mutex<String>>,
    hotkey_thread_id: Arc<Mutex<u32>>,
    custom_resolutions: Arc<Mutex<Vec<(u32, u32)>>>,
    custom_res_path: PathBuf,
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn ensure_single_instance() -> bool {
    let title = to_wide("ValRes");
    let hwnd = unsafe { FindWindowW(null_mut(), title.as_ptr()) };
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
        return false;
    }
    true
}

fn load_custom_resolutions(path: &PathBuf) -> Vec<(u32, u32)> {
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(list) = serde_json::from_str::<Vec<(u32, u32)>>(&data) {
            return list;
        }
    }
    Vec::new()
}

fn persist_custom_resolutions(path: &PathBuf, list: &[(u32, u32)]) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(list) {
        let _ = fs::write(path, json);
    }
}

fn parse_hotkey(label: &str) -> (u32, u32) {
    match label {
        "F8" => (MOD_NOREPEAT, VK_F8 as u32),
        "F9" => (MOD_NOREPEAT, VK_F9 as u32),
        "F10" => (MOD_NOREPEAT, VK_F10 as u32),
        "F11" => (MOD_NOREPEAT, VK_F11 as u32),
        "Ctrl+Shift+R" => (MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT, b'R' as u32),
        _ => (MOD_NOREPEAT, VK_F9 as u32),
    }
}

fn start_hotkey_listener(
    stretch_target: Arc<Mutex<(u32, u32)>>,
    hotkey_label: Arc<Mutex<String>>,
    hotkey_thread_id: Arc<Mutex<u32>>,
) {
    std::thread::spawn(move || {
        let tid = unsafe { GetCurrentThreadId() };
        *hotkey_thread_id.lock().unwrap() = tid;

        let (mods, vk) = parse_hotkey(&hotkey_label.lock().unwrap());
        unsafe { RegisterHotKey(null_mut(), 1, mods, vk) };

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
            if msg.message == WM_HOTKEY {
                let (target_w, target_h) = *stretch_target.lock().unwrap();
                if let Some((cur_w, cur_h, _)) = display::get_current_resolution() {
                    if cur_w == 1920 && cur_h == 1080 {
                        let _ = display::set_resolution(target_w, target_h);
                    } else {
                        let _ = display::set_resolution(1920, 1080);
                    }
                }
            } else if msg.message == WM_UPDATE_HOTKEY {
                unsafe { UnregisterHotKey(null_mut(), 1) };
                let (mods, vk) = parse_hotkey(&hotkey_label.lock().unwrap());
                unsafe { RegisterHotKey(null_mut(), 1, mods, vk) };
            }
        }
        unsafe { UnregisterHotKey(null_mut(), 1) };
    });
}

#[tauri::command]
fn get_resolutions(state: State<AppState>) -> Result<display::DisplayState, String> {
    let custom = state.custom_resolutions.lock().unwrap();
    display::get_display_state(&custom)
}

#[tauri::command]
fn apply_resolution(width: u32, height: u32, state: State<AppState>) -> Result<String, String> {
    if !(width == 1920 && height == 1080) {
        *state.stretch_target.lock().unwrap() = (width, height);
    }
    display::set_resolution(width, height)
}

#[tauri::command]
fn save_custom_resolution(width: u32, height: u32, state: State<AppState>) -> Result<String, String> {
    if width < 640 || height < 480 {
        return Err("Resolution must be at least 640 x 480.".to_string());
    }
    let mut list = state.custom_resolutions.lock().unwrap();
    if !list.contains(&(width, height)) {
        list.push((width, height));
        persist_custom_resolutions(&state.custom_res_path, &list);
    }
    Ok(format!("Saved custom resolution {width} x {height}"))
}

#[tauri::command]
fn remove_custom_resolution(width: u32, height: u32, state: State<AppState>) -> Result<String, String> {
    let mut list = state.custom_resolutions.lock().unwrap();
    list.retain(|&item| item != (width, height));
    persist_custom_resolutions(&state.custom_res_path, &list);
    Ok(format!("Removed {width} x {height}"))
}

#[tauri::command]
fn set_stretch_target(width: u32, height: u32, state: State<AppState>) -> String {
    *state.stretch_target.lock().unwrap() = (width, height);
    format!("Hotkey stretch target set to {width} x {height}")
}

#[tauri::command]
fn get_hotkey_config(state: State<AppState>) -> (String, u32, u32) {
    let key = state.hotkey_label.lock().unwrap().clone();
    let (w, h) = *state.stretch_target.lock().unwrap();
    (key, w, h)
}

#[tauri::command]
fn set_hotkey(key: String, state: State<AppState>) -> String {
    *state.hotkey_label.lock().unwrap() = key.clone();
    let tid = *state.hotkey_thread_id.lock().unwrap();
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_UPDATE_HOTKEY, 0, 0) };
    }
    format!("Hotkey updated to {key}")
}

#[tauri::command]
fn list_monitors() -> Result<Vec<monitors::MonitorDevice>, String> {
    monitors::list_monitors()
}

#[tauri::command]
fn toggle_monitor(instance_id: String, enable: bool) -> Result<String, String> {
    monitors::set_monitor_enabled(&instance_id, enable)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if !ensure_single_instance() {
        return;
    }

    let stretch_target = Arc::new(Mutex::new((1440, 1080)));
    let hotkey_label = Arc::new(Mutex::new("F9".to_string()));
    let hotkey_thread_id = Arc::new(Mutex::new(0u32));

    start_hotkey_listener(
        Arc::clone(&stretch_target),
        Arc::clone(&hotkey_label),
        Arc::clone(&hotkey_thread_id),
    );

    tauri::Builder::default()
        .setup(move |app| {
            let app_data = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let custom_res_path = app_data.join("custom_resolutions.json");
            let custom_list = load_custom_resolutions(&custom_res_path);

            app.manage(AppState {
                stretch_target,
                hotkey_label,
                hotkey_thread_id,
                custom_resolutions: Arc::new(Mutex::new(custom_list)),
                custom_res_path,
            });

            let show_i = MenuItem::with_id(app, "show", "Show ValRes", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_resolutions,
            apply_resolution,
            save_custom_resolution,
            remove_custom_resolution,
            set_stretch_target,
            get_hotkey_config,
            set_hotkey,
            list_monitors,
            toggle_monitor
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
