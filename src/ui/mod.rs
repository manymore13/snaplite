pub mod magnifier;
pub mod overlay;
pub mod pin;
pub mod settings;
pub mod toolbar;

use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Transform};

/// WeChat signature green `#07C160`.
pub fn wechat_green() -> Color {
    Color::from_rgba8(0x07, 0xC1, 0x60, 0xFF)
}

/// Axis-aligned selection rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl SelRect {
    pub fn from_points(x1: i32, y1: i32, x2: i32, y2: i32, max_w: i32, max_h: i32) -> Self {
        let lx = x1.min(x2).clamp(0, max_w);
        let ly = y1.min(y2).clamp(0, max_h);
        let rx = x1.max(x2).clamp(0, max_w);
        let by = y1.max(y2).clamp(0, max_h);
        Self {
            x: lx,
            y: ly,
            w: (rx - lx).max(0),
            h: (by - ly).max(0),
        }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn is_valid(&self) -> bool {
        self.w >= 4 && self.h >= 4
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x as f32
            && px <= self.right() as f32
            && py >= self.y as f32
            && py <= self.bottom() as f32
    }

    pub fn clamp_to_bounds(&mut self, max_w: i32, max_h: i32) {
        self.w = self.w.clamp(1, max_w.max(1));
        self.h = self.h.clamp(1, max_h.max(1));
        self.x = self.x.clamp(0, (max_w - self.w).max(0));
        self.y = self.y.clamp(0, (max_h - self.h).max(0));
    }
}

/// Build a rounded rectangle `tiny_skia::Path`.
pub fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    if r > 0.0 {
        pb.quad_to(x + w, y, x + w, y + r);
    }
    pb.line_to(x + w, y + h - r);
    if r > 0.0 {
        pb.quad_to(x + w, y + h, x + w - r, y + h);
    }
    pb.line_to(x + r, y + h);
    if r > 0.0 {
        pb.quad_to(x, y + h, x, y + h - r);
    }
    pb.line_to(x, y + r);
    if r > 0.0 {
        pb.quad_to(x, y, x + r, y);
    }
    pb.close();
    pb.finish()
}

pub fn fill_rounded_rect(target: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        target.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Fast copy from `tiny_skia::Pixmap` (premultiplied RGBA) to `softbuffer` (`0x00RRGGBB`).
pub fn blit_pixmap_to_softbuffer(pixmap: &Pixmap, dst: &mut [u32]) {
    let pixels = pixmap.pixels();
    let len = dst.len().min(pixels.len());
    for i in 0..len {
        let p = pixels[i];
        dst[i] = ((p.red() as u32) << 16) | ((p.green() as u32) << 8) | (p.blue() as u32);
    }
}
