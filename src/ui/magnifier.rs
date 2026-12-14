use crate::annotation::model::Rgba;
use crate::annotation::render::{draw_text, measure_text};
use crate::capture::CapturedScreen;
use crate::ui::{SelRect, fill_rounded_rect, wechat_green};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

/// Draw the top-left dimension badge (e.g. `1669 x 561`) matching WeChat Screenshot.
pub fn draw_dimension_badge(target: &mut Pixmap, sel: SelRect, scale: f32) {
    let label = format!("{} x {}", sel.w, sel.h);
    let font_size = 13.0 * scale;
    let (tw, th) = measure_text(&label, font_size);
    let pad_x = 8.0 * scale;
    let pad_y = 3.0 * scale;
    let bw = tw + pad_x * 2.0;
    let bh = th + pad_y * 2.0;

    let margin = 6.0 * scale;
    let bx = (sel.x as f32).clamp(4.0, (target.width() as f32 - bw - 4.0).max(4.0));
    let by = if sel.y as f32 - bh - margin >= 4.0 {
        sel.y as f32 - bh - margin
    } else {
        sel.y as f32 + margin
    };

    fill_rounded_rect(
        target,
        bx,
        by,
        bw,
        bh,
        4.0 * scale,
        Color::from_rgba8(24, 24, 24, 210),
    );
    draw_text(
        target,
        bx + pad_x,
        by + pad_y,
        &label,
        Rgba::rgb(255, 255, 255),
        font_size,
    );
}

/// Draw the 11x11 pixel magnifier loupe + RGB/HEX readout near the cursor.
pub fn draw_magnifier(
    target: &mut Pixmap,
    screen: &CapturedScreen,
    cursor_x: f32,
    cursor_y: f32,
    scale: f32,
) {
    let grid = 11i32;
    let half = grid / 2;
    let cell = (10.0 * scale).round();
    let grid_size = cell * grid as f32;
    let info_h = (42.0 * scale).round();
    let total_w = grid_size;
    let total_h = grid_size + info_h;

    let offset = 18.0 * scale;
    let sw = target.width() as f32;
    let sh = target.height() as f32;

    let mut mx = cursor_x + offset;
    let mut my = cursor_y + offset;
    if mx + total_w + 6.0 > sw {
        mx = cursor_x - offset - total_w;
    }
    if my + total_h + 6.0 > sh {
        my = cursor_y - offset - total_h;
    }
    mx = mx.clamp(4.0, (sw - total_w - 4.0).max(4.0));
    my = my.clamp(4.0, (sh - total_h - 4.0).max(4.0));

    // Outer shadow & frame.
    fill_rounded_rect(
        target,
        mx - 2.0,
        my - 2.0,
        total_w + 4.0,
        total_h + 4.0,
        6.0 * scale,
        Color::from_rgba8(0, 0, 0, 140),
    );

    let cx = cursor_x.round() as i32;
    let cy = cursor_y.round() as i32;

    // Draw zoomed 11x11 pixel cells.
    let mut paint = Paint::default();
    for dy in -half..=half {
        for dx in -half..=half {
            let (r, g, b) = screen.pixel_rgb(cx + dx, cy + dy);
            paint.set_color(Color::from_rgba8(r, g, b, 255));
            let px = mx + (dx + half) as f32 * cell;
            let py = my + (dy + half) as f32 * cell;
            if let Some(rect) = Rect::from_xywh(px, py, cell, cell) {
                target.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }
    }

    // Center pixel green crosshair highlight.
    let center_x = mx + half as f32 * cell;
    let center_y = my + half as f32 * cell;
    let mut cross_paint = Paint::default();
    cross_paint.set_color(Color::from_rgba8(0x07, 0xC1, 0x60, 190));
    if let Some(h_bar) = Rect::from_xywh(mx, center_y + cell * 0.42, grid_size, (1.5 * scale).max(1.0)) {
        target.fill_rect(h_bar, &cross_paint, Transform::identity(), None);
    }
    if let Some(v_bar) = Rect::from_xywh(center_x + cell * 0.42, my, (1.5 * scale).max(1.0), grid_size) {
        target.fill_rect(v_bar, &cross_paint, Transform::identity(), None);
    }
    if let Some(rect) = Rect::from_xywh(center_x, center_y, cell, cell) {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(path) = pb.finish() {
            let mut p = Paint::default();
            p.set_color(wechat_green());
            let stroke = Stroke {
                width: (1.5 * scale).max(1.5),
                ..Stroke::default()
            };
            target.stroke_path(&path, &p, &stroke, Transform::identity(), None);
        }
    }

    // Bottom info panel (position + HEX color + copy hint).
    if let Some(info_rect) = Rect::from_xywh(mx, my + grid_size, total_w, info_h) {
        let mut bg = Paint::default();
        bg.set_color(Color::from_rgba8(24, 24, 24, 235));
        target.fill_rect(info_rect, &bg, Transform::identity(), None);
    }

    let (r, g, b) = screen.pixel_rgb(cx, cy);
    let line1 = format!("({cx}, {cy})");
    let line2 = format!("#{r:02X}{g:02X}{b:02X}  [C]");
    let fs = 11.0 * scale;

    // Tiny color swatch square next to HEX.
    let swatch = 9.0 * scale;
    if let Some(srect) = Rect::from_xywh(
        mx + 6.0 * scale,
        my + grid_size + 22.0 * scale,
        swatch,
        swatch,
    ) {
        let mut sp = Paint::default();
        sp.set_color(Color::from_rgba8(r, g, b, 255));
        target.fill_rect(srect, &sp, Transform::identity(), None);
    }

    draw_text(
        target,
        mx + 6.0 * scale,
        my + grid_size + 4.0 * scale,
        &line1,
        Rgba::rgb(210, 210, 210),
        fs,
    );
    draw_text(
        target,
        mx + 18.0 * scale,
        my + grid_size + 20.0 * scale,
        &line2,
        Rgba::rgb(255, 255, 255),
        fs,
    );

    // Subtle crisp border around the magnifier.
    if let Some(border) = Rect::from_xywh(mx, my, total_w, total_h) {
        let mut pb = PathBuilder::new();
        pb.push_rect(border);
        if let Some(path) = pb.finish() {
            let mut bp = Paint::default();
            bp.set_color(Color::from_rgba8(255, 255, 255, 160));
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            target.stroke_path(&path, &bp, &stroke, Transform::identity(), None);
        }
    }
    let _ = FillRule::Winding;
}
