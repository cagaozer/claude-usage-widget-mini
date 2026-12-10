// SPDX-License-Identifier: GPL-3.0-or-later
//! Whether Windows is in dark mode, for the "Match system" theme.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

/// `AppsUseLightTheme` is 0 in dark mode; any other value, or no value, means light.
fn dark_from_apps_use_light(v: Option<u32>) -> bool {
    v == Some(0)
}

/// The system's apps theme. Light if the setting can't be read.
pub fn system_is_dark() -> bool {
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    dark_from_apps_use_light((status == ERROR_SUCCESS).then_some(data))
}

/// True when a `WM_SETTINGCHANGE` string says the colour scheme changed.
fn is_color_change(setting: Option<&str>) -> bool {
    setting == Some("ImmersiveColorSet")
}

/// Decodes the `WM_SETTINGCHANGE` lParam (a nul-terminated string or null).
///
/// # Safety
/// `lparam` must be zero or a valid nul-terminated UTF-16 string, as Windows
/// guarantees for this message.
pub unsafe fn is_color_change_message(lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    let s = PCWSTR(lparam as *const u16).to_string().ok();
    is_color_change(s.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_zero_means_dark() {
        assert!(dark_from_apps_use_light(Some(0)));
        assert!(!dark_from_apps_use_light(Some(1)));
        assert!(!dark_from_apps_use_light(Some(7)));
        assert!(!dark_from_apps_use_light(None));
    }

    #[test]
    fn only_immersive_color_set_is_a_theme_change() {
        assert!(is_color_change(Some("ImmersiveColorSet")));
        assert!(!is_color_change(Some("intl")));
        assert!(!is_color_change(Some("")));
        assert!(!is_color_change(None));
    }

    #[test]
    fn null_lparam_is_not_a_theme_change() {
        assert!(!unsafe { is_color_change_message(0) });
    }

    #[test]
    fn string_lparam_is_decoded() {
        let yes: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        let no: Vec<u16> = "Environment\0".encode_utf16().collect();
        assert!(unsafe { is_color_change_message(yes.as_ptr() as isize) });
        assert!(!unsafe { is_color_change_message(no.as_ptr() as isize) });
    }

    #[test]
    fn reading_the_registry_does_not_panic() {
        let _ = system_is_dark();
    }
}
