//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image, wins};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    // From here on a key may be a plain path, which this is not, whatever it ends with.
    if key.starts_with(apps::IN_FILE) {
        return apps::icon(key, SIZE.load(Relaxed));
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| ext == "exe" && !apps::has_icon(key)).and_then(wins::icon);
    own.or_else(|| apps::icon(key, SIZE.load(Relaxed))).or_else(|| apps::sender_icon(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_icon_in_a_file_of_icons() {
        let dir = std::env::temp_dir().join(format!("smooth-icon-{}.ico", std::process::id()));
        // One picture of 16×16 in 32 bits, all white, with its mask.
        let mut b = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
        b.extend((40u32 + 1024 + 64).to_le_bytes());
        b.extend(22u32.to_le_bytes());
        for n in [40u32, 16, 32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            b.extend(n.to_le_bytes());
        }
        b.resize(b.len() + 1024, 255);
        b.resize(b.len() + 64, 0);
        std::fs::write(&dir, b).unwrap();
        let p = load(&format!("{}0|{}", apps::IN_FILE, dir.display()), None);
        let _ = std::fs::remove_file(&dir);
        assert!(p.is_some());
    }
}
