//! NeoWindows power profiles: Windows power mode, the built-in screen's
//! refresh rate and brightness, and (on saver) closing chosen programs.
//! Saver comes on by itself on battery and Performance on the charger; a
//! pick by hand holds until the charger next comes or goes. Settings are in data\profiles.toml.

use std::sync::Mutex;

use serde::Deserialize;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
    GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CDS_TYPE, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT,
    DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows::core::{BOOL, GUID, PCWSTR, s, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Performance,
    Balanced,
    Saver,
}

pub const ALL: [Profile; 3] = [Profile::Performance, Profile::Balanced, Profile::Saver];

impl Profile {
    fn key(self) -> &'static str {
        match self {
            Profile::Performance => "performance",
            Profile::Balanced => "balanced",
            Profile::Saver => "saver",
        }
    }

    fn from_key(k: &str) -> Option<Profile> {
        ALL.into_iter().find(|p| p.key() == k)
    }

    /// Windows' power mode (the slider on top of the Balanced plan).
    fn overlay(self) -> GUID {
        match self {
            Profile::Performance => GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
            Profile::Balanced => GUID::from_u128(0),
            Profile::Saver => GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
        }
    }
}

#[derive(Deserialize, Clone)]
#[serde(default)]
struct Settings {
    /// Percent.
    brightness: u8,
    /// Hz; 0 is the highest the screen has.
    refresh: u32,
    /// Program file names to close. "!name.exe" ends it by force.
    close: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { brightness: 70, refresh: 0, close: Vec::new() }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct File {
    auto: bool,
    performance: Settings,
    balanced: Settings,
    saver: Settings,
}

impl Default for File {
    fn default() -> Self {
        File {
            auto: true,
            performance: Settings { brightness: 100, ..Settings::default() },
            balanced: Settings::default(),
            saver: Settings { brightness: 40, refresh: 60, close: Vec::new() },
        }
    }
}

const DEFAULT_FILE: &str = "# NeoWindows guc profilleri. brightness: yuzde. refresh: Hz (0 = en yuksek).
# close: kapatilacak programlar, ornek [\"Steam.exe\", \"!inatci.exe\"] (! = zorla kapat).
auto = true

[performance]
brightness = 100
refresh = 0

[balanced]
brightness = 70
refresh = 0

[saver]
brightness = 40
refresh = 60
close = []
";

fn settings_file() -> File {
    let path = crate::config::data_dir().join("profiles.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
            crate::log::debug(&format!("profiles.toml: {e}"));
            File::default()
        }),
        Err(_) => {
            let _ = std::fs::write(&path, DEFAULT_FILE);
            File::default()
        }
    }
}

struct State {
    current: Profile,
    on_ac: Option<bool>,
    loaded: bool,
}

static STATE: Mutex<State> =
    Mutex::new(State { current: Profile::Balanced, on_ac: None, loaded: false });
/// One apply at a time.
static APPLYING: Mutex<()> = Mutex::new(());

fn state_file() -> std::path::PathBuf {
    crate::config::data_dir().join("profile.txt")
}

fn lock() -> std::sync::MutexGuard<'static, State> {
    let mut st = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !st.loaded {
        st.loaded = true;
        let text = std::fs::read_to_string(state_file()).unwrap_or_default();
        if let Some(p) = text.lines().next().and_then(Profile::from_key) {
            st.current = p;
        }
    }
    st
}

fn save(st: &State) {
    let _ = std::fs::write(state_file(), st.current.key());
}

pub fn current() -> Profile {
    lock().current
}

/// The user picked a profile.
pub fn choose(p: Profile) {
    let mut st = lock();
    st.current = p;
    save(&st);
    drop(st);
    apply(p);
}

/// Called at the start and whenever Windows reports a power change.
pub fn power_changed() {
    let mut status = SYSTEM_POWER_STATUS::default();
    // 0 is battery, 1 is the charger, 255 unknown.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() || status.ACLineStatus > 1 {
        return;
    }
    let ac = status.ACLineStatus == 1;
    if !settings_file().auto {
        return;
    }
    let mut st = lock();
    if st.on_ac == Some(ac) {
        return;
    }
    st.on_ac = Some(ac);
    let p = if ac { Profile::Performance } else { Profile::Saver };
    st.current = p;
    save(&st);
    drop(st);
    apply(p);
}

fn apply(p: Profile) {
    std::thread::spawn(move || {
        let _one = APPLYING.lock().unwrap_or_else(|e| e.into_inner());
        // A newer pick has its own thread.
        if current() != p {
            return;
        }
        let file = settings_file();
        let set = match p {
            Profile::Performance => &file.performance,
            Profile::Balanced => &file.balanced,
            Profile::Saver => &file.saver,
        };
        power_mode(p);
        refresh_rate(set.refresh);
        brightness(set.brightness);
        if p == Profile::Saver {
            close_programs(&set.close);
        }
    });
}

fn power_mode(p: Profile) -> bool {
    type Set = unsafe extern "system" fn(GUID) -> u32;
    unsafe {
        let Ok(lib) = LoadLibraryW(w!("powrprof.dll")) else { return false };
        let Some(f) = GetProcAddress(lib, s!("PowerSetActiveOverlayScheme")) else { return false };
        let set: Set = std::mem::transmute(f);
        set(p.overlay()) == 0
    }
}

fn brightness(percent: u8) -> bool {
    use crate::controls::display::{Display, Screen};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let d = Display::new();
    d.chosen() == Some(Screen::BuiltIn) && d.set_brightness(f32::from(percent.min(100)) / 100.0)
}

/// The GDI name (\\.\DISPLAY1) of the laptop's own panel.
fn built_in_screen() -> Option<[u16; 32]> {
    unsafe {
        let (mut paths_n, mut modes_n) = (0u32, 0u32);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_n, &mut modes_n).ok().ok()?;
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_n as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_n as usize];
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths_n, paths.as_mut_ptr(), &mut modes_n, modes.as_mut_ptr(), None)
            .ok()
            .ok()?;
        // Embedded DisplayPort, embedded UDI, or "internal".
        let path = paths.iter().take(paths_n as usize).find(|p| {
            let t = p.targetInfo.outputTechnology.0;
            t == 11 || t == 13 || t as u32 == 0x8000_0000
        })?;
        let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        (DisplayConfigGetDeviceInfo(&mut name.header) == 0).then_some(name.viewGdiDeviceName)
    }
}

/// The rate to use from what the screen has: the highest for 0, else the
/// lowest that is at least `wanted`.
fn pick_rate(have: &[u32], wanted: u32) -> Option<u32> {
    let max = have.iter().copied().max()?;
    if wanted == 0 {
        return Some(max);
    }
    Some(have.iter().copied().filter(|&h| h >= wanted).min().unwrap_or(max))
}

/// Sets the built-in panel's refresh rate (not saved: a restart undoes it).
fn refresh_rate(wanted: u32) -> Option<u32> {
    let name = built_in_screen()?;
    let device = PCWSTR(name.as_ptr());
    let blank = || DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        let mut now = blank();
        if !EnumDisplaySettingsW(device, ENUM_CURRENT_SETTINGS, &mut now).as_bool() {
            return None;
        }
        let mut have = Vec::new();
        for i in 0.. {
            let mut m = blank();
            if !EnumDisplaySettingsW(device, ENUM_DISPLAY_SETTINGS_MODE(i), &mut m).as_bool() {
                break;
            }
            if m.dmPelsWidth == now.dmPelsWidth && m.dmPelsHeight == now.dmPelsHeight && m.dmDisplayFrequency > 1 {
                have.push(m.dmDisplayFrequency);
            }
        }
        let rate = pick_rate(&have, wanted)?;
        if rate != now.dmDisplayFrequency {
            now.dmDisplayFrequency = rate;
            now.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
            if ChangeDisplaySettingsExW(device, Some(&now), None, CDS_TYPE(0), None) != DISP_CHANGE_SUCCESSFUL {
                return None;
            }
        }
        Some(rate)
    }
}

unsafe extern "system" fn close_window(hwnd: HWND, pid: LPARAM) -> BOOL {
    unsafe {
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner == pid.0 as u32 && IsWindowVisible(hwnd).as_bool() {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    true.into()
}

/// Asks the listed programs to close; only "!name" ones are ended by force.
fn close_programs(names: &[String]) {
    if names.is_empty() {
        return;
    }
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..len]);
            if let Some(n) = names.iter().find(|n| n.trim_start_matches('!').eq_ignore_ascii_case(&exe)) {
                if n.starts_with('!') {
                    if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, e.th32ProcessID) {
                        let _ = TerminateProcess(h, 0);
                        let _ = CloseHandle(h);
                    }
                } else {
                    let _ = EnumWindows(Some(close_window), LPARAM(e.th32ProcessID as isize));
                }
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
}

#[cfg(test)]
mod tests {
    use super::pick_rate;

    #[test]
    fn a_rate_is_picked_from_what_the_screen_has() {
        assert_eq!(pick_rate(&[60, 144], 0), Some(144));
        assert_eq!(pick_rate(&[48, 60, 144], 60), Some(60));
        assert_eq!(pick_rate(&[120, 144], 60), Some(120));
        assert_eq!(pick_rate(&[], 60), None);
    }
}
