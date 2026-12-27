//! The two things the app touches in the registry, both for the current user
//! only: the taskbar theme (read) and "Start with Windows" (read and write).

use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

const THEME: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_NAME: PCWSTR = w!("SpeedMonitorProMax");

/// True when the taskbar is light and needs dark text.
pub fn light_taskbar() -> bool {
    let (mut value, mut size) = (0u32, 4u32);
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            THEME,
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    result == NO_ERROR && value != 0
}

fn startup_command() -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    (result == NO_ERROR).then(|| String::from_utf16_lossy(&buffer[..end]))
}

fn this_exe() -> Option<String> {
    Some(format!("\"{}\"", std::env::current_exe().ok()?.display()))
}

pub fn starts_with_windows() -> bool {
    startup_command().is_some()
}

pub fn set_start_with_windows(on: bool) -> Result<()> {
    if !on {
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME) }.ok();
    }
    let command = HSTRING::from(this_exe().ok_or_else(Error::from_thread)?);
    let bytes = (command.len() as u32 + 1) * 2; // with the terminating zero
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, RUN_NAME, REG_SZ.0, Some(command.as_ptr().cast()), bytes)
    }
    .ok()
}

/// If the .exe was moved since "Start with Windows" was turned on, point the
/// entry at its new place.
pub fn repair_startup_path() {
    if let (Some(saved), Some(exe)) = (startup_command(), this_exe())
        && saved != exe
    {
        let _ = set_start_with_windows(true);
    }
}
