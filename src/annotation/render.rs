use crate::annotation::model::{Annotation, Rgba};
use cosmic_text::{Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache};
use std::sync::{Mutex, OnceLock};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PremultipliedColorU8, Rect, Stroke,
    Transform,
};

struct TextEngine {
    font_system: FontSystem,
    swash_cache: SwashCache,
}

static TEXT_ENGINE: OnceLock<Mutex<TextEngine>> = OnceLock::new();

fn with_text_engine<F, R>(f: F) -> R
where
    F: FnOnce(&mut TextEngine) -> R,
{
    let lock = TEXT_ENGINE.get_or_init(|| {
        Mutex::new(TextEngine {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
        })
    });
    let mut guard = lock.lock().expect("text engine mutex poisoned");
    f(&mut guard)
}

/// Render all annotations onto `target`.
/// - `source` is the unmodified full-screen pixmap (used for deterministic mosaic sampling).
/// - `offset` is `(origin_x, origin_y)` of `target` in full-screen coordinates (e.g. `(0, 0)` for
///   the live overlay, or `(sel.x, sel.y)` when rendering directly onto a cropped export pixmap).
pub fn render_annotations(
    target: &mut Pixmap,
    source: &Pixmap,
    annotations: &[Annotation],
    offset: (f32, f32),
) {
    for ann in annotations {
        render_single(target, source, ann, offset);
    }
}

pub fn render_single(
    target: &mut Pixmap,
    source: &Pixmap,
    ann: &Annotation,
    offset: (f32, f32),
) {
    let (ox, oy) = offset;
    match ann {
        Annotation::Rect {
            x1,
            y1,
            x2,
            y2,
            color,
            stroke_width,
        } => {
            let lx = x1.min(*x2) - ox;
            let ly = y1.min(*y2) - oy;
            let w = (x2 - x1).abs();
            let h = (y2 - y1).abs();
            if w < 1.0 || h < 1.0 {
                return;
            }
            if let Some(rect) = Rect::from_xywh(lx, ly, w, h) {
                let mut pb = PathBuilder::new();
                pb.push_rect(rect);
                if let Some(path) = pb.finish() {
                    let mut paint = Paint::default();
                    paint.set_color(color.to_skia());
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: *stroke_width,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
        Annotation::Ellipse {
            x1,
            y1,
            x2,
            y2,
            color,
            stroke_width,
        } => {
            let lx = x1.min(*x2) - ox;
            let ly = y1.min(*y2) - oy;
            let w = (x2 - x1).abs();
            let h = (y2 - y1).abs();
            if w < 1.0 || h < 1.0 {
                return;
            }
            if let Some(rect) = Rect::from_xywh(lx, ly, w, h) {
                if let Some(path) = PathBuilder::from_oval(rect) {
                    let mut paint = Paint::default();
                    paint.set_color(color.to_skia());
                    paint.anti_alias = true;
                    let stroke = Stroke {
                        width: *stroke_width,
                        ..Stroke::default()
                    };
                    target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
        Annotation::Arrow {
            x1,
            y1,
            x2,
            y2,
            color,
            stroke_width,
        } => {
            draw_wechat_arrow(
                target,
                x1 - ox,
                y1 - oy,
                x2 - ox,
                y2 - oy,
                *color,
                *stroke_width,
            );
        }
        Annotation::Brush {
            points,
            color,
            stroke_width,
        } => {
            if points.is_empty() {
                return;
            }
            let mut paint = Paint::default();
            paint.set_color(color.to_skia());
            paint.anti_alias = true;
            if points.len() == 1 {
                let (px, py) = points[0];
                if let Some(path) = PathBuilder::from_circle(px - ox, py - oy, stroke_width * 0.5) {
                    target.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                }
                return;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(points[0].0 - ox, points[0].1 - oy);
            for i in 1..points.len() - 1 {
                let (cx, cy) = (points[i].0 - ox, points[i].1 - oy);
                let (nx, ny) = (points[i + 1].0 - ox, points[i + 1].1 - oy);
                let mx = (cx + nx) * 0.5;
                let my = (cy + ny) * 0.5;
                pb.quad_to(cx, cy, mx, my);
            }
            let last = points[points.len() - 1];
            pb.line_to(last.0 - ox, last.1 - oy);
            if let Some(path) = pb.finish() {
                let stroke = Stroke {
                    width: *stroke_width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        Annotation::Mosaic {
            points,
            radius,
            block_size,
        } => {
            draw_mosaic(target, source, points, *radius, (*block_size).max(4), offset);
        }
        Annotation::Text {
            x,
            y,
            text,
            color,
            font_size,
        } => {
            if !text.is_empty() {
                draw_text(target, x - ox, y - oy, text, *color, *font_size);
            }
        }
    }
}

/// WeChat-style tapered arrow: thin tail widening toward a crisp filled triangular head.
fn draw_wechat_arrow(
    target: &mut Pixmap,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Rgba,
    stroke_width: f32,
) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 3.0 {
        return;
    }

    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;

    let head_len = (stroke_width * 4.2).min(len * 0.55).max(10.0);
    let head_half_w = head_len * 0.42;
    let neck_half_w = (stroke_width * 0.65).min(head_half_w * 0.55);
    let tail_half_w = (stroke_width * 0.22).max(1.0);

    let neck_x = x2 - ux * head_len * 0.82;
    let neck_y = y2 - uy * head_len * 0.82;
    let base_x = x2 - ux * head_len;
    let base_y = y2 - uy * head_len;

    let mut pb = PathBuilder::new();
    pb.move_to(x1 + px * tail_half_w, y1 + py * tail_half_w);
    pb.line_to(neck_x + px * neck_half_w, neck_y + py * neck_half_w);
    pb.line_to(base_x + px * head_half_w, base_y + py * head_half_w);
    pb.line_to(x2, y2);
    pb.line_to(base_x - px * head_half_w, base_y - py * head_half_w);
    pb.line_to(neck_x - px * neck_half_w, neck_y - py * neck_half_w);
    pb.line_to(x1 - px * tail_half_w, y1 - py * tail_half_w);
    pb.close();

    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(color.to_skia());
        paint.anti_alias = true;
        target.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

/// Deterministic mosaic: samples block averages from `source` along the stroke circles.
fn draw_mosaic(
    target: &mut Pixmap,
    source: &Pixmap,
    points: &[(f32, f32)],
    radius: f32,
    block_size: u32,
    offset: (f32, f32),
) {
    if points.is_empty() {
        return;
    }
    let (ox, oy) = offset;
    let tw = target.width() as i32;
    let th = target.height() as i32;
    let sw = source.width() as i32;
    let sh = source.height() as i32;
    let bs = block_size as i32;
    let r2 = radius * radius;

    let src_pixels = source.pixels();
    let dst_pixels = target.pixels_mut();

    // Interpolate points so fast mouse movement never leaves gaps.
    let step = (radius * 0.45).max(3.0);
    let mut stamps: Vec<(f32, f32)> = Vec::with_capacity(points.len() * 2);
    stamps.push(points[0]);
    for win in points.windows(2) {
        let (ax, ay) = win[0];
        let (bx, by) = win[1];
        let dist = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
        if dist > step {
            let n = (dist / step).ceil() as usize;
            for i in 1..=n {
                let t = i as f32 / n as f32;
                stamps.push((ax + (bx - ax) * t, ay + (by - ay) * t));
            }
        } else {
            stamps.push((bx, by));
        }
    }

    for (cx_full, cy_full) in stamps {
        let cx = cx_full - ox;
        let cy = cy_full - oy;
        let min_x = ((cx - radius).floor() as i32).max(0);
        let max_x = ((cx + radius).ceil() as i32).min(tw - 1);
        let min_y = ((cy - radius).floor() as i32).max(0);
        let max_y = ((cy + radius).ceil() as i32).min(th - 1);

        for ty in min_y..=max_y {
            let dy = ty as f32 - cy;
            for tx in min_x..=max_x {
                let dx = tx as f32 - cx;
                if dx * dx + dy * dy > r2 {
                    continue;
                }
                let fx = (tx as f32 + ox) as i32;
                let fy = (ty as f32 + oy) as i32;
                let bx = (fx / bs) * bs + bs / 2;
                let by = (fy / bs) * bs + bs / 2;
                let sx = bx.clamp(0, sw - 1);
                let sy = by.clamp(0, sh - 1);
                let sample = src_pixels[(sy * sw + sx) as usize];
                dst_pixels[(ty * tw + tx) as usize] = sample;
            }
        }
    }
}

/// Measure and render UTF-8 (including CJK) text onto `target` at `(x, y)`.
/// Returns `(width, height)` in pixels of the rendered text bounding box.
pub fn draw_text(
    target: &mut Pixmap,
    x: f32,
    y: f32,
    text: &str,
    color: Rgba,
    font_size: f32,
) -> (f32, f32) {
    with_text_engine(|engine| {
        let line_height = (font_size * 1.35).ceil();
        let metrics = Metrics::new(font_size, line_height);
        let mut buffer = Buffer::new(&mut engine.font_system, metrics);
        buffer.set_size(&mut engine.font_system, None, None);
        let attrs = Attrs::new().family(Family::SansSerif);
        buffer.set_text(&mut engine.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut engine.font_system, false);

        let tw = target.width() as i32;
        let th = target.height() as i32;
        let pixels = target.pixels_mut();
        let text_color = TextColor::rgba(color.r, color.g, color.b, color.a);

        let mut max_w: f32 = 0.0;
        let mut max_h: f32 = line_height;
        for run in buffer.layout_runs() {
            max_w = max_w.max(run.line_w);
            max_h = max_h.max(run.line_top + run.line_height);
        }

        let ox = x.round() as i32;
        let oy = y.round() as i32;

        buffer.draw(
            &mut engine.font_system,
            &mut engine.swash_cache,
            text_color,
            |gx, gy, _w, _h, c| {
                let a = c.a();
                if a == 0 {
                    return;
                }
                let px = ox + gx;
                let py = oy + gy;
                if px < 0 || py < 0 || px >= tw || py >= th {
                    return;
                }
                let idx = (py * tw + px) as usize;
                let dst = pixels[idx];
                pixels[idx] = alpha_blend(dst, c.r(), c.g(), c.b(), a);
            },
        );

        (max_w, max_h)
    })
}

/// Measure text bounding box without drawing (used for HUD badges and text editor cursor).
pub fn measure_text(text: &str, font_size: f32) -> (f32, f32) {
    if text.is_empty() {
        return (0.0, (font_size * 1.35).ceil());
    }
    with_text_engine(|engine| {
        let line_height = (font_size * 1.35).ceil();
        let metrics = Metrics::new(font_size, line_height);
        let mut buffer = Buffer::new(&mut engine.font_system, metrics);
        buffer.set_size(&mut engine.font_system, None, None);
        let attrs = Attrs::new().family(Family::SansSerif);
        buffer.set_text(&mut engine.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut engine.font_system, false);

        let mut max_w: f32 = 0.0;
        let mut max_h: f32 = line_height;
        for run in buffer.layout_runs() {
            max_w = max_w.max(run.line_w);
            max_h = max_h.max(run.line_top + run.line_height);
        }
        (max_w, max_h)
    })
}

#[inline]
fn alpha_blend(dst: PremultipliedColorU8, sr: u8, sg: u8, sb: u8, sa: u8) -> PremultipliedColorU8 {
    if sa == 255 {
        return PremultipliedColorU8::from_rgba(sr, sg, sb, 255)
            .unwrap_or(PremultipliedColorU8::TRANSPARENT);
    }
    let a = sa as u32;
    let inv_a = 255 - a;
    let r = ((sr as u32 * a + dst.red() as u32 * inv_a) / 255).min(255) as u8;
    let g = ((sg as u32 * a + dst.green() as u32 * inv_a) / 255).min(255) as u8;
    let b = ((sb as u32 * a + dst.blue() as u32 * inv_a) / 255).min(255) as u8;
    let out_a = (a + (dst.alpha() as u32 * inv_a) / 255).min(255) as u8;
    PremultipliedColorU8::from_rgba(r, g, b, out_a).unwrap_or(dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mosaic_pixelates_from_source() {
        let mut source = Pixmap::new(32, 32).unwrap();
        // Paint left half red, right half blue.
        for y in 0..32 {
            for x in 0..32 {
                let c = if x < 16 {
                    PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap()
                } else {
                    PremultipliedColorU8::from_rgba(0, 0, 255, 255).unwrap()
                };
                source.pixels_mut()[(y * 32 + x) as usize] = c;
            }
        }
        let mut target = Pixmap::new(32, 32).unwrap();
        let ann = Annotation::Mosaic {
            points: vec![(8.0, 8.0)],
            radius: 6.0,
            block_size: 8,
        };
        render_annotations(&mut target, &source, &[ann], (0.0, 0.0));
        let center = target.pixels()[(8 * 32 + 8) as usize];
        assert_eq!((center.red(), center.green(), center.blue()), (255, 0, 0));
    }
}
