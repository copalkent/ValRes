use serde::Serialize;
use std::collections::HashSet;
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsW, EnumDisplaySettingsW, CDS_NORESET, CDS_RESET, CDS_UPDATEREGISTRY,
    DEVMODEW, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS,
};

pub const QUICK_LIST: &[(&str, u32, u32)] = &[
    ("1920 x 1080", 1920, 1080),
    ("2560 x 1440", 2560, 1440),
    ("1920 x 1440", 1920, 1440),
    ("1620 x 1080", 1620, 1080),
    ("1568 x 1080", 1568, 1080),
    ("1440 x 1080", 1440, 1080),
    ("1600 x 1080", 1600, 1080),
    ("1280 x 1080", 1280, 1080),
    ("1350 x 1080", 1350, 1080),
    ("1280 x 1024", 1280, 1024),
    ("1080 x 1080", 1080, 1080),
    ("1280 x 960", 1280, 960),
    ("1024 x 768", 1024, 768),
    ("800 x 1080", 800, 1080),
];

#[derive(Serialize)]
pub struct ResolutionItem {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub aspect: String,
    pub category: String,
    pub max_hz: u32,
    pub active: bool,
    pub custom: bool,
}

#[derive(Serialize)]
pub struct DisplayState {
    pub current_width: u32,
    pub current_height: u32,
    pub current_hz: u32,
    pub resolutions: Vec<ResolutionItem>,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

pub fn aspect_ratio_label(width: u32, height: u32) -> String {
    let d = gcd(width, height);
    format!("{}:{}", width / d, height / d)
}

pub fn classify_resolution(width: u32, height: u32, cur_w: u32, cur_h: u32) -> &'static str {
    if width == cur_w && height == cur_h {
        return "native";
    }
    if height == cur_h && width < cur_w {
        return "stretched";
    }
    let cur_ratio = cur_w as f64 / cur_h as f64;
    let cand_ratio = width as f64 / height as f64;
    if cand_ratio > cur_ratio + 0.01 {
        return "wide";
    }
    if (cand_ratio - cur_ratio).abs() <= 0.01 && width > cur_w && height > cur_h {
        return "high";
    }
    "low"
}

fn new_devmode() -> DEVMODEW {
    let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
    dm.dmSize = size_of::<DEVMODEW>() as u16;
    dm
}

pub fn get_current_resolution() -> Option<(u32, u32, u32)> {
    let mut dm = new_devmode();
    let ok = unsafe { EnumDisplaySettingsW(null_mut(), ENUM_CURRENT_SETTINGS, &mut dm) };
    if ok != 0 {
        Some((dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency))
    } else {
        None
    }
}

pub fn get_supported_resolutions() -> HashSet<(u32, u32)> {
    let mut set = HashSet::new();
    let mut dm = new_devmode();
    let mut i = 0u32;
    while unsafe { EnumDisplaySettingsW(null_mut(), i, &mut dm) } != 0 {
        set.insert((dm.dmPelsWidth, dm.dmPelsHeight));
        i += 1;
    }
    set
}

pub fn get_max_refresh_rate(width: u32, height: u32) -> u32 {
    let mut best = 0u32;
    let mut dm = new_devmode();
    let mut i = 0u32;
    while unsafe { EnumDisplaySettingsW(null_mut(), i, &mut dm) } != 0 {
        if dm.dmPelsWidth == width && dm.dmPelsHeight == height && dm.dmDisplayFrequency > best {
            best = dm.dmDisplayFrequency;
        }
        i += 1;
    }
    if best > 1 {
        best
    } else {
        0
    }
}

pub fn get_display_state(custom_list: &[(u32, u32)]) -> Result<DisplayState, String> {
    let (cur_w, cur_h, cur_hz) =
        get_current_resolution().ok_or_else(|| "Could not read current display settings.".to_string())?;
    let supported = get_supported_resolutions();

    let mut resolutions = Vec::new();
    let mut seen = HashSet::new();

    for &(label, w, h) in QUICK_LIST {
        if supported.contains(&(w, h)) || (w == cur_w && h == cur_h) {
            seen.insert((w, h));
            resolutions.push(ResolutionItem {
                label: label.to_string(),
                width: w,
                height: h,
                aspect: aspect_ratio_label(w, h),
                category: classify_resolution(w, h, cur_w, cur_h).to_string(),
                max_hz: get_max_refresh_rate(w, h),
                active: w == cur_w && h == cur_h,
                custom: false,
            });
        }
    }

    for &(w, h) in custom_list {
        if !seen.contains(&(w, h)) {
            seen.insert((w, h));
            resolutions.push(ResolutionItem {
                label: format!("{w} x {h}"),
                width: w,
                height: h,
                aspect: aspect_ratio_label(w, h),
                category: classify_resolution(w, h, cur_w, cur_h).to_string(),
                max_hz: get_max_refresh_rate(w, h),
                active: w == cur_w && h == cur_h,
                custom: true,
            });
        }
    }

    Ok(DisplayState {
        current_width: cur_w,
        current_height: cur_h,
        current_hz: cur_hz,
        resolutions,
    })
}

fn rollback_pending_registry_mode(width: u32, height: u32, frequency: u32) {
    let mut dm = new_devmode();
    dm.dmPelsWidth = width;
    dm.dmPelsHeight = height;
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    if frequency > 1 {
        dm.dmDisplayFrequency = frequency;
        dm.dmFields |= DM_DISPLAYFREQUENCY;
    }
    let res = unsafe { ChangeDisplaySettingsW(&mut dm, CDS_UPDATEREGISTRY | CDS_NORESET) };
    if res == 0 {
        unsafe { ChangeDisplaySettingsW(null_mut(), CDS_RESET) };
    }
}

pub fn set_resolution(width: u32, height: u32) -> Result<String, String> {
    let (orig_w, orig_h, orig_hz) = get_current_resolution().ok_or_else(|| {
        "Could not read the current display settings, so the resolution change was not attempted."
            .to_string()
    })?;

    let refresh_rate = get_max_refresh_rate(width, height);
    let mut dm = new_devmode();
    dm.dmPelsWidth = width;
    dm.dmPelsHeight = height;
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    if refresh_rate > 0 {
        dm.dmDisplayFrequency = refresh_rate;
        dm.dmFields |= DM_DISPLAYFREQUENCY;
    }

    let mut res = unsafe { ChangeDisplaySettingsW(&mut dm, CDS_UPDATEREGISTRY | CDS_NORESET) };
    if res != 0 && refresh_rate > 0 {
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        res = unsafe { ChangeDisplaySettingsW(&mut dm, CDS_UPDATEREGISTRY | CDS_NORESET) };
    }

    if res != 0 {
        return Err(format!(
            "Error code {res}. Try running as Administrator, or that resolution isn't registered with your GPU driver."
        ));
    }

    let reset_res = unsafe { ChangeDisplaySettingsW(null_mut(), CDS_RESET) };
    if reset_res == 0 {
        Ok(format!("Now running {width} x {height}"))
    } else {
        rollback_pending_registry_mode(orig_w, orig_h, orig_hz);
        Err(format!(
            "Error code {reset_res}. Try running as Administrator, or that resolution isn't registered with your GPU driver."
        ))
    }
}
