//! The window's icon: the title bar and task bar on Windows and Linux, and the Dock on a Mac.
//!
//! eframe sets the Mac's Dock icon from this too, and replaces the app bundle's icon with it (without one it uses egui's own logo).
//! So a Mac gets the picture with the margin macOS expects, which looks the same as the bundle's icon. The files are made by
//! `scripts/make-icons.sh` from `assets/icon`. Android has its own launcher icon and does not use this.

#[cfg(not(target_os = "android"))]
pub fn window_icon() -> Option<eframe::egui::IconData> {
    decode(PNG)
}

#[cfg(all(target_os = "macos", not(target_os = "android")))]
const PNG: &[u8] = include_bytes!("../../../assets/icon/sonostune-mac-512.png");
#[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
const PNG: &[u8] = include_bytes!("../../../assets/icon/sonostune-256.png");

/// None when the picture can't be read: the window then opens with the system's own icon.
#[cfg(not(target_os = "android"))]
fn decode(png: &[u8]) -> Option<eframe::egui::IconData> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.to_rgba8();
    Some(eframe::egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gui::theme::{ACCENT, INK, PAPER};

    const WINDOWS_AND_LINUX: &[u8] = include_bytes!("../../../assets/icon/sonostune-256.png");
    const MAC: &[u8] = include_bytes!("../../../assets/icon/sonostune-mac-512.png");

    fn pixel(icon: &eframe::egui::IconData, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * icon.width + x) * 4) as usize;
        [icon.rgba[at], icon.rgba[at + 1], icon.rgba[at + 2], icon.rgba[at + 3]]
    }
    fn rgb(c: eframe::egui::Color32) -> [u8; 4] {
        [c.r(), c.g(), c.b(), 255]
    }

    #[test]
    fn both_pictures_are_square_and_the_right_size() {
        let plain = decode(WINDOWS_AND_LINUX).unwrap();
        assert_eq!((plain.width, plain.height), (256, 256));
        assert_eq!(plain.rgba.len(), 256 * 256 * 4);
        let mac = decode(MAC).unwrap();
        assert_eq!((mac.width, mac.height), (512, 512));
    }

    #[test]
    fn the_colours_are_the_windows_colours() {
        let plain = decode(WINDOWS_AND_LINUX).unwrap();
        assert_eq!(pixel(&plain, 128, 128), rgb(ACCENT), "the middle bar");
        assert_eq!(pixel(&plain, 90, 128), rgb(PAPER), "the bar next to it");
        assert_eq!(pixel(&plain, 10, 128), rgb(INK), "the background");
        assert_eq!(pixel(&plain, 0, 0)[3], 0, "the rounded corner is see-through");
    }

    #[test]
    fn the_mac_picture_has_the_margin_macos_expects() {
        let mac = decode(MAC).unwrap();
        // 100 of 1024 on each side: 50 pixels here
        assert_eq!(pixel(&mac, 20, 256)[3], 0, "inside the margin");
        assert_eq!(pixel(&mac, 256, 20)[3], 0);
        assert_eq!(pixel(&mac, 60, 256), rgb(INK), "just inside the rounded square");
        assert_eq!(pixel(&mac, 256, 256), rgb(ACCENT));
    }

    #[test]
    fn a_picture_that_is_not_a_png_gives_no_icon() {
        assert!(decode(b"not a picture").is_none());
        assert!(decode(&[]).is_none());
        assert!(decode(&WINDOWS_AND_LINUX[..40]).is_none(), "cut off");
    }

    #[test]
    fn the_drawings_use_the_themes_colours() {
        for svg in [include_str!("../../../assets/icon/icon.svg"), include_str!("../../../assets/icon/icon-small.svg")] {
            for c in [INK, PAPER, ACCENT] {
                let hex = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
                assert!(svg.contains(&hex), "{hex} is missing from a drawing");
            }
        }
        // the phone's launcher icon uses the same background
        let background = include_str!("../../../android/app/src/main/res/values/ic_launcher_background.xml");
        assert!(background.contains(&format!("#{:02X}{:02X}{:02X}", INK.r(), INK.g(), INK.b())));
    }
}
