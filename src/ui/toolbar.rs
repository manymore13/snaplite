use crate::annotation::model::{PALETTE, Rgba, StrokeSize, ToolKind};
use crate::ui::{SelRect, fill_rounded_rect, rounded_rect_path, wechat_green};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    Tool(ToolKind),
    Undo,
    Save,
    Pin,
    Cancel,
    Confirm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleHit {
    Size(StrokeSize),
    Color(Rgba),
}

#[derive(Debug, Clone, Copy)]
pub struct ButtonRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: ToolbarAction,
}

impl ButtonRect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StyleButtonRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub hit: StyleHit,
}

impl StyleButtonRect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub struct ToolbarLayout {
    pub bar_x: f32,
    pub bar_y: f32,
    pub bar_w: f32,
    pub bar_h: f32,
    pub buttons: Vec<ButtonRect>,
    pub divider_x: f32,
    pub style_bar: Option<(f32, f32, f32, f32)>,
    pub style_buttons: Vec<StyleButtonRect>,
}

impl ToolbarLayout {
    pub fn compute(
        sel: SelRect,
        screen_w: f32,
        screen_h: f32,
        scale: f32,
        active_tool: ToolKind,
    ) -> Self {
        let actions = [
            ToolbarAction::Tool(ToolKind::Rect),
            ToolbarAction::Tool(ToolKind::Ellipse),
            ToolbarAction::Tool(ToolKind::Arrow),
            ToolbarAction::Tool(ToolKind::Brush),
            ToolbarAction::Tool(ToolKind::Mosaic),
            ToolbarAction::Tool(ToolKind::Text),
            // Divider after index 5
            ToolbarAction::Undo,
            ToolbarAction::Save,
            ToolbarAction::Pin,
            ToolbarAction::Cancel,
            ToolbarAction::Confirm,
        ];

        let btn_w = 36.0 * scale;
        let btn_h = 34.0 * scale;
        let pad_x = 8.0 * scale;
        let pad_y = 4.0 * scale;
        let divider_gap = 10.0 * scale;

        let bar_w = pad_x * 2.0 + btn_w * actions.len() as f32 + divider_gap;
        let bar_h = btn_h + pad_y * 2.0;
        let gap = 8.0 * scale;

        let has_style = active_tool != ToolKind::None;
        let style_h = 38.0 * scale;
        let needed_below = bar_h + gap + if has_style { style_h + gap } else { 0.0 };

        // Right-aligned with selection right edge (like WeChat), clamped inside screen.
        let bar_x = (sel.right() as f32 - bar_w).clamp(8.0, (screen_w - bar_w - 8.0).max(8.0));

        // Prefer below selection -> above selection -> inside bottom of selection.
        let (bar_y, style_above) = if sel.bottom() as f32 + needed_below + 6.0 <= screen_h {
            (sel.bottom() as f32 + gap, false)
        } else if sel.y as f32 - needed_below - 6.0 >= 0.0 {
            (sel.y as f32 - bar_h - gap, true)
        } else {
            (
                (sel.bottom() as f32 - bar_h - gap).clamp(8.0, (screen_h - bar_h - 8.0).max(8.0)),
                true,
            )
        };

        let mut buttons = Vec::with_capacity(actions.len());
        let mut cx = bar_x + pad_x;
        let mut divider_x = 0.0;
        for (idx, action) in actions.iter().copied().enumerate() {
            if idx == 6 {
                divider_x = cx + divider_gap * 0.5;
                cx += divider_gap;
            }
            buttons.push(ButtonRect {
                x: cx,
                y: bar_y + pad_y,
                w: btn_w,
                h: btn_h,
                action,
            });
            cx += btn_w;
        }

        let mut style_bar = None;
        let mut style_buttons = Vec::new();
        if has_style {
            let show_colors = active_tool != ToolKind::Mosaic;
            let sb_item = 26.0 * scale;
            let sb_pad = 10.0 * scale;
            let sb_w = if show_colors {
                sb_pad * 2.0 + sb_item * 3.0 + 12.0 * scale + sb_item * PALETTE.len() as f32
            } else {
                sb_pad * 2.0 + sb_item * 3.0
            };
            let sb_x = bar_x.clamp(8.0, (screen_w - sb_w - 8.0).max(8.0));
            let sb_y = if style_above {
                (bar_y - style_h - 6.0 * scale).max(6.0)
            } else {
                (bar_y + bar_h + 6.0 * scale).min(screen_h - style_h - 6.0)
            };
            style_bar = Some((sb_x, sb_y, sb_w, style_h));

            let mut sx = sb_x + sb_pad;
            let sy = sb_y + (style_h - sb_item) * 0.5;
            for sz in [StrokeSize::Small, StrokeSize::Medium, StrokeSize::Large] {
                style_buttons.push(StyleButtonRect {
                    x: sx,
                    y: sy,
                    w: sb_item,
                    h: sb_item,
                    hit: StyleHit::Size(sz),
                });
                sx += sb_item;
            }
            if show_colors {
                sx += 12.0 * scale;
                for &col in &PALETTE {
                    style_buttons.push(StyleButtonRect {
                        x: sx,
                        y: sy,
                        w: sb_item,
                        h: sb_item,
                        hit: StyleHit::Color(col),
                    });
                    sx += sb_item;
                }
            }
        }

        Self {
            bar_x,
            bar_y,
            bar_w,
            bar_h,
            buttons,
            divider_x,
            style_bar,
            style_buttons,
        }
    }

    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        let in_main = px >= self.bar_x
            && px <= self.bar_x + self.bar_w
            && py >= self.bar_y
            && py <= self.bar_y + self.bar_h;
        if in_main {
            return true;
        }
        if let Some((sx, sy, sw, sh)) = self.style_bar {
            return px >= sx && px <= sx + sw && py >= sy && py <= sy + sh;
        }
        false
    }

    pub fn hit_main(&self, px: f32, py: f32) -> Option<ToolbarAction> {
        self.buttons
            .iter()
            .find(|b| b.contains(px, py))
            .map(|b| b.action)
    }

    pub fn hit_style(&self, px: f32, py: f32) -> Option<StyleHit> {
        self.style_buttons
            .iter()
            .find(|b| b.contains(px, py))
            .map(|b| b.hit)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_toolbar(
    target: &mut Pixmap,
    layout: &ToolbarLayout,
    active_tool: ToolKind,
    active_size: StrokeSize,
    active_color: Rgba,
    can_undo: bool,
    hover_pos: Option<(f32, f32)>,
    scale: f32,
) {
    let radius = 8.0 * scale;

    // Soft drop shadow.
    fill_rounded_rect(
        target,
        layout.bar_x,
        layout.bar_y + 2.0 * scale,
        layout.bar_w,
        layout.bar_h,
        radius,
        Color::from_rgba8(0, 0, 0, 55),
    );
    // Main white pill background.
    fill_rounded_rect(
        target,
        layout.bar_x,
        layout.bar_y,
        layout.bar_w,
        layout.bar_h,
        radius,
        Color::from_rgba8(255, 255, 255, 250),
    );

    // Subtle vertical divider between annotation tools and actions.
    if let Some(div) = Rect::from_xywh(
        layout.divider_x,
        layout.bar_y + 9.0 * scale,
        (1.0 * scale).max(1.0),
        layout.bar_h - 18.0 * scale,
    ) {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(225, 225, 225, 255));
        target.fill_rect(div, &p, Transform::identity(), None);
    }

    // Draw main buttons.
    for btn in &layout.buttons {
        let is_active = matches!(btn.action, ToolbarAction::Tool(t) if t == active_tool);
        let is_hover = hover_pos.is_some_and(|(hx, hy)| btn.contains(hx, hy));

        if is_active {
            fill_rounded_rect(
                target,
                btn.x + 2.0 * scale,
                btn.y + 2.0 * scale,
                btn.w - 4.0 * scale,
                btn.h - 4.0 * scale,
                5.0 * scale,
                Color::from_rgba8(0xE8, 0xF8, 0xEF, 255),
            );
        } else if is_hover {
            fill_rounded_rect(
                target,
                btn.x + 2.0 * scale,
                btn.y + 2.0 * scale,
                btn.w - 4.0 * scale,
                btn.h - 4.0 * scale,
                5.0 * scale,
                Color::from_rgba8(240, 240, 240, 255),
            );
        }

        let icon_color = match btn.action {
            ToolbarAction::Cancel => Color::from_rgba8(0xFA, 0x51, 0x51, 255),
            ToolbarAction::Confirm => wechat_green(),
            ToolbarAction::Undo if !can_undo => Color::from_rgba8(195, 195, 195, 255),
            _ if is_active => wechat_green(),
            _ => Color::from_rgba8(68, 68, 68, 255),
        };

        draw_icon(
            target,
            btn.action,
            btn.x + btn.w * 0.5,
            btn.y + btn.h * 0.5,
            scale,
            icon_color,
        );
    }

    // Draw secondary style bar (stroke size + color swatches).
    if let Some((sx, sy, sw, sh)) = layout.style_bar {
        fill_rounded_rect(
            target,
            sx,
            sy + 2.0 * scale,
            sw,
            sh,
            6.0 * scale,
            Color::from_rgba8(0, 0, 0, 50),
        );
        fill_rounded_rect(
            target,
            sx,
            sy,
            sw,
            sh,
            6.0 * scale,
            Color::from_rgba8(255, 255, 255, 250),
        );

        for sb in &layout.style_buttons {
            let cx = sb.x + sb.w * 0.5;
            let cy = sb.y + sb.h * 0.5;
            match sb.hit {
                StyleHit::Size(sz) => {
                    let selected = sz == active_size;
                    if selected {
                        fill_rounded_rect(
                            target,
                            sb.x + 2.0 * scale,
                            sb.y + 2.0 * scale,
                            sb.w - 4.0 * scale,
                            sb.h - 4.0 * scale,
                            5.0 * scale,
                            Color::from_rgba8(0xE8, 0xF8, 0xEF, 255),
                        );
                    }
                    let dot_r = match sz {
                        StrokeSize::Small => 2.5 * scale,
                        StrokeSize::Medium => 4.6 * scale,
                        StrokeSize::Large => 7.0 * scale,
                    };
                    if let Some(circle) = PathBuilder::from_circle(cx, cy, dot_r) {
                        let mut p = Paint {
                            anti_alias: true,
                            ..Default::default()
                        };
                        p.set_color(if selected {
                            wechat_green()
                        } else {
                            Color::from_rgba8(120, 120, 120, 255)
                        });
                        target.fill_path(&circle, &p, FillRule::Winding, Transform::identity(), None);
                    }
                }
                StyleHit::Color(col) => {
                    let selected = col == active_color;
                    let r = 7.0 * scale;
                    if selected {
                        if let Some(ring) = PathBuilder::from_circle(cx, cy, r + 2.5 * scale) {
                            let mut rp = Paint {
                                anti_alias: true,
                                ..Default::default()
                            };
                            rp.set_color(wechat_green());
                            let stroke = Stroke {
                                width: 1.8 * scale,
                                ..Stroke::default()
                            };
                            target.stroke_path(&ring, &rp, &stroke, Transform::identity(), None);
                        }
                    }
                    if let Some(dot) = PathBuilder::from_circle(cx, cy, r) {
                        let mut p = Paint {
                            anti_alias: true,
                            ..Default::default()
                        };
                        p.set_color(col.to_skia());
                        target.fill_path(&dot, &p, FillRule::Winding, Transform::identity(), None);
                        // Add subtle border for white swatch so it stands out on white bar.
                        if col.r > 230 && col.g > 230 && col.b > 230 {
                            let mut bp = Paint {
                                anti_alias: true,
                                ..Default::default()
                            };
                            bp.set_color(Color::from_rgba8(190, 190, 190, 255));
                            let stroke = Stroke {
                                width: 1.0 * scale,
                                ..Stroke::default()
                            };
                            target.stroke_path(&dot, &bp, &stroke, Transform::identity(), None);
                        }
                    }
                }
            }
        }
    }
}

/// Crisp vector icons drawn with `tiny-skia` paths (DPI-independent, zero asset files).
fn draw_icon(
    target: &mut Pixmap,
    action: ToolbarAction,
    cx: f32,
    cy: f32,
    s: f32,
    color: Color,
) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: (1.7 * s).max(1.4),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    match action {
        ToolbarAction::Tool(ToolKind::Rect) => {
            if let Some(path) = rounded_rect_path(cx - 7.5 * s, cy - 6.0 * s, 15.0 * s, 12.0 * s, 1.5 * s) {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Tool(ToolKind::Ellipse) => {
            if let Some(rect) = Rect::from_xywh(cx - 7.5 * s, cy - 6.5 * s, 15.0 * s, 13.0 * s) {
                if let Some(path) = PathBuilder::from_oval(rect) {
                    target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
        ToolbarAction::Tool(ToolKind::Arrow) => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 6.5 * s, cy + 6.5 * s);
            pb.line_to(cx + 6.5 * s, cy - 6.5 * s);
            pb.move_to(cx + 0.5 * s, cy - 6.5 * s);
            pb.line_to(cx + 6.5 * s, cy - 6.5 * s);
            pb.line_to(cx + 6.5 * s, cy - 0.5 * s);
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Tool(ToolKind::Brush) => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 6.5 * s, cy + 6.5 * s);
            pb.line_to(cx - 3.5 * s, cy + 5.5 * s);
            pb.line_to(cx + 6.5 * s, cy - 4.5 * s);
            pb.line_to(cx + 4.5 * s, cy - 6.5 * s);
            pb.line_to(cx - 5.5 * s, cy + 3.5 * s);
            pb.close();
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Tool(ToolKind::Mosaic) => {
            let cell = 4.2 * s;
            let start_x = cx - cell * 1.5;
            let start_y = cy - cell * 1.5;
            for r in 0..3 {
                for c in 0..3 {
                    if (r + c) % 2 == 0 {
                        if let Some(rect) = Rect::from_xywh(
                            start_x + c as f32 * cell,
                            start_y + r as f32 * cell,
                            cell,
                            cell,
                        ) {
                            target.fill_rect(rect, &paint, Transform::identity(), None);
                        }
                    }
                }
            }
            if let Some(border) = Rect::from_xywh(start_x, start_y, cell * 3.0, cell * 3.0) {
                let mut pb = PathBuilder::new();
                pb.push_rect(border);
                if let Some(path) = pb.finish() {
                    let thin = Stroke {
                        width: (1.2 * s).max(1.0),
                        ..Stroke::default()
                    };
                    target.stroke_path(&path, &paint, &thin, Transform::identity(), None);
                }
            }
        }
        ToolbarAction::Tool(ToolKind::Text) => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 6.5 * s, cy - 6.0 * s);
            pb.line_to(cx + 6.5 * s, cy - 6.0 * s);
            pb.move_to(cx, cy - 6.0 * s);
            pb.line_to(cx, cy + 7.0 * s);
            pb.move_to(cx - 3.0 * s, cy + 7.0 * s);
            pb.line_to(cx + 3.0 * s, cy + 7.0 * s);
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Undo => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 6.0 * s, cy - 1.5 * s);
            pb.line_to(cx - 2.0 * s, cy - 5.5 * s);
            pb.move_to(cx - 6.0 * s, cy - 1.5 * s);
            pb.line_to(cx - 2.0 * s, cy + 2.5 * s);
            pb.move_to(cx - 6.0 * s, cy - 1.5 * s);
            pb.line_to(cx + 2.5 * s, cy - 1.5 * s);
            pb.quad_to(cx + 7.0 * s, cy - 1.5 * s, cx + 7.0 * s, cy + 2.5 * s);
            pb.quad_to(cx + 7.0 * s, cy + 6.0 * s, cx + 2.0 * s, cy + 6.0 * s);
            pb.line_to(cx - 2.0 * s, cy + 6.0 * s);
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Save => {
            let mut pb = PathBuilder::new();
            // Downward arrow into tray.
            pb.move_to(cx, cy - 6.5 * s);
            pb.line_to(cx, cy + 2.5 * s);
            pb.move_to(cx - 3.5 * s, cy - 1.0 * s);
            pb.line_to(cx, cy + 2.5 * s);
            pb.line_to(cx + 3.5 * s, cy - 1.0 * s);
            // Tray bracket.
            pb.move_to(cx - 6.5 * s, cy + 1.5 * s);
            pb.line_to(cx - 6.5 * s, cy + 6.5 * s);
            pb.line_to(cx + 6.5 * s, cy + 6.5 * s);
            pb.line_to(cx + 6.5 * s, cy + 1.5 * s);
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Pin => {
            let mut pb = PathBuilder::new();
            // Pushpin head + body + needle.
            pb.move_to(cx - 4.0 * s, cy - 6.5 * s);
            pb.line_to(cx + 4.0 * s, cy - 6.5 * s);
            pb.move_to(cx - 3.0 * s, cy - 6.5 * s);
            pb.line_to(cx - 3.0 * s, cy - 1.5 * s);
            pb.line_to(cx - 5.5 * s, cy + 1.5 * s);
            pb.line_to(cx + 5.5 * s, cy + 1.5 * s);
            pb.line_to(cx + 3.0 * s, cy - 1.5 * s);
            pb.line_to(cx + 3.0 * s, cy - 6.5 * s);
            pb.move_to(cx, cy + 1.5 * s);
            pb.line_to(cx, cy + 7.5 * s);
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Cancel => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 5.5 * s, cy - 5.5 * s);
            pb.line_to(cx + 5.5 * s, cy + 5.5 * s);
            pb.move_to(cx + 5.5 * s, cy - 5.5 * s);
            pb.line_to(cx - 5.5 * s, cy + 5.5 * s);
            if let Some(path) = pb.finish() {
                target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        ToolbarAction::Confirm => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 6.5 * s, cy + 0.5 * s);
            pb.line_to(cx - 1.5 * s, cy + 5.5 * s);
            pb.line_to(cx + 7.0 * s, cy - 5.0 * s);
            if let Some(path) = pb.finish() {
                let bold = Stroke {
                    width: (2.2 * s).max(1.8),
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                target.stroke_path(&path, &paint, &bold, Transform::identity(), None);
            }
        }
        ToolbarAction::Tool(ToolKind::None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_flips_above_when_near_bottom() {
        let sel = SelRect {
            x: 100,
            y: 900,
            w: 500,
            h: 160,
        };
        let layout = ToolbarLayout::compute(sel, 1920.0, 1080.0, 1.0, ToolKind::None);
        // Selection bottom is 1060, screen height is 1080 -> toolbar must flip above y=900.
        assert!(layout.bar_y < sel.y as f32);
    }

    #[test]
    fn toolbar_stays_below_when_space_available() {
        let sel = SelRect {
            x: 100,
            y: 100,
            w: 500,
            h: 300,
        };
        let layout = ToolbarLayout::compute(sel, 1920.0, 1080.0, 1.0, ToolKind::Rect);
        assert!(layout.bar_y >= sel.bottom() as f32);
        assert!(layout.style_bar.is_some());
    }
}
