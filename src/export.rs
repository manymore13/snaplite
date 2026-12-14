use crate::config::AppConfig;
use arboard::{Clipboard, ImageData};
use chrono::Local;
use image::{DynamicImage, RgbaImage};
use rfd::FileDialog;
use std::borrow::Cow;
use std::path::PathBuf;
use tiny_skia::Pixmap;

/// Convert a `tiny_skia::Pixmap` (premultiplied RGBA) into straight RGBA bytes.
pub fn pixmap_to_straight_rgba(pixmap: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity((pixmap.width() * pixmap.height() * 4) as usize);
    for px in pixmap.pixels() {
        let a = px.alpha();
        if a == 255 {
            out.push(px.red());
            out.push(px.green());
            out.push(px.blue());
            out.push(255);
        } else if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            let r = ((px.red() as u32 * 255) / a as u32).min(255) as u8;
            let g = ((px.green() as u32 * 255) / a as u32).min(255) as u8;
            let b = ((px.blue() as u32 * 255) / a as u32).min(255) as u8;
            out.push(r);
            out.push(g);
            out.push(b);
            out.push(a);
        }
    }
    out
}

pub fn copy_pixmap_to_clipboard(pixmap: &Pixmap) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard init failed: {e}"))?;
    let rgba = pixmap_to_straight_rgba(pixmap);
    let data = ImageData {
        width: pixmap.width() as usize,
        height: pixmap.height() as usize,
        bytes: Cow::Owned(rgba),
    };
    clipboard
        .set_image(data)
        .map_err(|e| format!("Clipboard set_image failed: {e}"))
}

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("Clipboard init failed: {e}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Clipboard set_text failed: {e}"))
}

pub fn save_pixmap_with_dialog(pixmap: &Pixmap, config: &AppConfig) -> Result<Option<PathBuf>, String> {
    let timestamp = Local::now().format("%Y%m%d_%H%M%S");
    let ext = if config.default_format.eq_ignore_ascii_case("jpg")
        || config.default_format.eq_ignore_ascii_case("jpeg")
    {
        "jpg"
    } else {
        "png"
    };
    let default_name = format!("SnapLite_{timestamp}.{ext}");
    let save_dir = config.resolved_save_dir();

    let Some(path) = FileDialog::new()
        .set_directory(&save_dir)
        .set_file_name(&default_name)
        .add_filter("PNG Image", &["png"])
        .add_filter("JPEG Image", &["jpg", "jpeg"])
        .save_file()
    else {
        return Ok(None);
    };

    let rgba = pixmap_to_straight_rgba(pixmap);
    let img = RgbaImage::from_raw(pixmap.width(), pixmap.height(), rgba)
        .ok_or_else(|| "Failed to construct RGBA image buffer".to_string())?;

    let is_jpg = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));

    if is_jpg {
        DynamicImage::ImageRgba8(img)
            .to_rgb8()
            .save(&path)
            .map_err(|e| format!("Failed to save JPEG: {e}"))?;
    } else {
        img.save(&path)
            .map_err(|e| format!("Failed to save PNG: {e}"))?;
    }

    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::PremultipliedColorU8;

    #[test]
    fn straight_rgba_conversion_preserves_opaque_pixels() {
        let mut pm = Pixmap::new(2, 2).unwrap();
        pm.pixels_mut()[0] = PremultipliedColorU8::from_rgba(12, 34, 56, 255).unwrap();
        let raw = pixmap_to_straight_rgba(&pm);
        assert_eq!(&raw[0..4], &[12, 34, 56, 255]);
    }
}
