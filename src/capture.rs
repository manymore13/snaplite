use crate::platform::{self, WindowRect};
use tiny_skia::{Pixmap, PremultipliedColorU8};
use xcap::Monitor;

pub struct CapturedScreen {
    /// Premultiplied RGBA pixmap of the captured monitor (physical pixels).
    pub pixmap: Pixmap,
    /// Monitor top-left X in physical screen coordinates.
    pub monitor_x: i32,
    /// Monitor top-left Y in physical screen coordinates.
    pub monitor_y: i32,
    /// Monitor width in physical pixels.
    pub width: u32,
    /// Monitor height in physical pixels.
    pub height: u32,
    /// Display scale factor (e.g., 1.0, 1.25, 1.5, 2.0).
    pub scale_factor: f32,
    /// Detected visible top-level windows in monitor-local physical pixels (topmost first).
    pub windows: Vec<WindowRect>,
}

impl CapturedScreen {
    pub fn capture_active_monitor() -> Result<Self, String> {
        let monitors = Monitor::all().map_err(|e| format!("Failed to enumerate monitors: {e}"))?;
        if monitors.is_empty() {
            return Err("No monitors detected".to_string());
        }

        let cursor = platform::cursor_position();

        // Pick the monitor containing the cursor, falling back to primary, then first.
        let selected = if let Some((cx, cy)) = cursor {
            monitors
                .iter()
                .find(|m| {
                    let x = m.x().unwrap_or(0);
                    let y = m.y().unwrap_or(0);
                    let w = m.width().unwrap_or(0) as i32;
                    let h = m.height().unwrap_or(0) as i32;
                    cx >= x && cx < x + w && cy >= y && cy < y + h
                })
                .or_else(|| monitors.iter().find(|m| m.is_primary().unwrap_or(false)))
                .unwrap_or(&monitors[0])
        } else {
            monitors
                .iter()
                .find(|m| m.is_primary().unwrap_or(false))
                .unwrap_or(&monitors[0])
        };

        let monitor_x = selected.x().unwrap_or(0);
        let monitor_y = selected.y().unwrap_or(0);
        let scale_factor = selected.scale_factor().unwrap_or(1.0).max(1.0);

        let rgba = selected
            .capture_image()
            .map_err(|e| format!("Failed to capture monitor: {e}"))?;

        let width = rgba.width();
        let height = rgba.height();
        let mut pixmap =
            Pixmap::new(width, height).ok_or_else(|| "Failed to allocate screen pixmap".to_string())?;

        // Convert straight RGBA to premultiplied RGBA (screen pixels are opaque, alpha = 255).
        let src = rgba.as_raw();
        let dst = pixmap.pixels_mut();
        for (i, px) in dst.iter_mut().enumerate() {
            let base = i * 4;
            let r = src[base];
            let g = src[base + 1];
            let b = src[base + 2];
            *px = PremultipliedColorU8::from_rgba(r, g, b, 255)
                .unwrap_or(PremultipliedColorU8::TRANSPARENT);
        }

        let bounds = WindowRect::new(monitor_x, monitor_y, width as i32, height as i32);
        let windows = platform::detect_visible_windows(bounds);

        Ok(Self {
            pixmap,
            monitor_x,
            monitor_y,
            width,
            height,
            scale_factor,
            windows,
        })
    }

    /// Sample RGB color at monitor-local physical pixel coordinates.
    pub fn pixel_rgb(&self, x: i32, y: i32) -> (u8, u8, u8) {
        let cx = x.clamp(0, self.width.saturating_sub(1) as i32) as u32;
        let cy = y.clamp(0, self.height.saturating_sub(1) as i32) as u32;
        let idx = (cy * self.width + cx) as usize;
        let px = self.pixmap.pixels()[idx];
        (px.red(), px.green(), px.blue())
    }
}
