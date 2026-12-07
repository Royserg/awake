//! Tray icon variant for the current taskbar or menu bar background.

use tauri::image::Image;

/// Glyph color of a tray icon variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glyph {
    /// For dark backgrounds.
    White,
    /// For light backgrounds, and the macOS template image.
    Black,
}

/// macOS uses only the alpha of a template image and tints it for the menu bar
/// appearance, so one black variant works for light and dark menu bars.
pub(crate) const IS_TEMPLATE: bool = cfg!(target_os = "macos");

/// Glyph for the current system tray background. Cheap enough for each refresh.
pub(crate) fn current_glyph() -> Glyph {
    #[cfg(windows)]
    {
        glyph_for_system_light_theme(read_system_uses_light_theme())
    }
    #[cfg(target_os = "macos")]
    {
        Glyph::Black
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Glyph::White
    }
}

pub(crate) fn icon(awake: bool, glyph: Glyph) -> Image<'static> {
    let bytes: &[u8] = match (awake, glyph) {
        (true, Glyph::White) => include_bytes!("../icons-tray/on-white.png"),
        (true, Glyph::Black) => include_bytes!("../icons-tray/on-black.png"),
        (false, Glyph::White) => include_bytes!("../icons-tray/off-white.png"),
        (false, Glyph::Black) => include_bytes!("../icons-tray/off-black.png"),
    };
    Image::from_bytes(bytes).expect("Failed to decode tray icon")
}

/// Maps `SystemUsesLightTheme` (taskbar theme, not the app theme) to a glyph.
/// A missing or unreadable value means dark, the Windows default.
#[cfg(any(windows, test))]
fn glyph_for_system_light_theme(value: Option<u32>) -> Glyph {
    match value {
        Some(0) | None => Glyph::White,
        Some(_) => Glyph::Black,
    }
}

#[cfg(windows)]
fn read_system_uses_light_theme() -> Option<u32> {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: `value` and `size` are valid for the call; RRF_RT_REG_DWORD limits the data to 4 bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_taskbar_selects_black_glyph() {
        assert_eq!(glyph_for_system_light_theme(Some(1)), Glyph::Black);
    }

    #[test]
    fn dark_or_missing_taskbar_value_selects_white_glyph() {
        assert_eq!(glyph_for_system_light_theme(Some(0)), Glyph::White);
        assert_eq!(glyph_for_system_light_theme(None), Glyph::White);
    }
}
