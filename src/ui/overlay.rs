use crate::annotation::model::{Annotation, PALETTE, Rgba, StrokeSize, ToolKind, UndoStack};
use crate::annotation::render::{draw_text, measure_text, render_annotations, render_single};
use crate::capture::CapturedScreen;
use crate::config::AppConfig;
use crate::ui::magnifier::{draw_dimension_badge, draw_magnifier};
use crate::ui::toolbar::{StyleHit, ToolbarAction, ToolbarLayout, draw_toolbar};
use crate::ui::{SelRect, blit_pixmap_to_softbuffer, wechat_green};
use softbuffer::{Context, Surface};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, Modifiers, MouseButton, WindowEvent};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragMode {
    None,
    Creating { start_x: i32, start_y: i32 },
    MovingSelection { offset_x: i32, offset_y: i32 },
    Resizing { handle: ResizeHandle, orig: SelRect },
    DrawingAnnotation,
}

struct ActiveTextEditor {
    x: f32,
    y: f32,
    text: String,
    preedit: String,
    color: Rgba,
    font_size: f32,
}

pub enum OverlayOutcome {
    Continue,
    Cancel,
    CopyToClipboard(Pixmap),
    SaveToFile(Pixmap),
    PinToScreen { pixmap: Pixmap, screen_x: i32, screen_y: i32 },
    CopyHexColor(String),
}

pub struct OverlaySession {
    pub window: Arc<Window>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    screen: CapturedScreen,
    /// Pre-darkened backdrop pixmap to avoid re-darkening every frame.
    dark_backdrop: Pixmap,
    /// Scratch frame pixmap rendered & blitted to `softbuffer`.
    frame: Pixmap,
    config: AppConfig,

    selection: Option<SelRect>,
    hover_window_rect: Option<SelRect>,
    cursor: (f32, f32),
    drag_mode: DragMode,
    modifiers: Modifiers,

    active_tool: ToolKind,
    active_size: StrokeSize,
    active_color: Rgba,
    annotations: UndoStack,
    in_progress: Option<Annotation>,
    text_editor: Option<ActiveTextEditor>,

    last_click_time: Option<Instant>,
    last_click_pos: (f32, f32),
    dirty: bool,
}

impl OverlaySession {
    pub fn new(
        window: Arc<Window>,
        context: &Context<Arc<Window>>,
        mut screen: CapturedScreen,
        config: AppConfig,
    ) -> Result<Self, String> {
        let mut surface = Surface::new(context, window.clone())
            .map_err(|e| format!("Failed to create overlay surface: {e}"))?;

        if let (Some(w), Some(h)) = (NonZeroU32::new(screen.width), NonZeroU32::new(screen.height)) {
            let _ = surface.resize(w, h);
        }

        // Precompute dimmed backdrop (38% black overlay).
        let mut dark_backdrop = screen.pixmap.clone();
        if let Some(full) = Rect::from_xywh(0.0, 0.0, screen.width as f32, screen.height as f32) {
            let mut dim = Paint::default();
            dim.set_color(Color::from_rgba8(0, 0, 0, 96));
            dark_backdrop.fill_rect(full, &dim, Transform::identity(), None);
        }

        let frame = Pixmap::new(screen.width, screen.height)
            .ok_or_else(|| "Failed to allocate overlay frame pixmap".to_string())?;

        // Initialize hover cursor if available.
        let init_cursor = crate::platform::cursor_position()
            .map(|(gx, gy)| ((gx - screen.monitor_x) as f32, (gy - screen.monitor_y) as f32))
            .unwrap_or((screen.width as f32 * 0.5, screen.height as f32 * 0.5));

        // Use winit's accurate per-monitor scale factor when available.
        let win_scale = window.scale_factor() as f32;
        if win_scale >= 1.0 {
            screen.scale_factor = win_scale;
        }

        let mut session = Self {
            window,
            surface,
            screen,
            dark_backdrop,
            frame,
            config,
            selection: None,
            hover_window_rect: None,
            cursor: init_cursor,
            drag_mode: DragMode::None,
            modifiers: Modifiers::default(),
            active_tool: ToolKind::None,
            active_size: StrokeSize::Medium,
            active_color: PALETTE[0],
            annotations: UndoStack::default(),
            in_progress: None,
            text_editor: None,
            last_click_time: None,
            last_click_pos: (0.0, 0.0),
            dirty: true,
        };
        session.update_hover_window();
        session.window.set_cursor(CursorIcon::Crosshair);
        Ok(session)
    }

    pub fn handle_event(&mut self, event: &mut WindowEvent) -> OverlayOutcome {
        match event {
            WindowEvent::RedrawRequested => {
                self.render_if_dirty();
                OverlayOutcome::Continue
            }
            WindowEvent::ScaleFactorChanged {
                scale_factor,
                inner_size_writer,
            } => {
                let sf = (*scale_factor as f32).max(1.0);
                self.screen.scale_factor = sf;
                let _ = inner_size_writer
                    .request_inner_size(PhysicalSize::new(self.screen.width, self.screen.height));
                self.dirty = true;
                self.window.request_redraw();
                OverlayOutcome::Continue
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = *mods;
                OverlayOutcome::Continue
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.on_cursor_moved();
                OverlayOutcome::Continue
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.on_left_down(),
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.on_left_up();
                OverlayOutcome::Continue
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                // Right-click behaves like WeChat: if selection exists, clear selection; else cancel.
                if self.text_editor.is_some() {
                    self.commit_text_editor();
                    self.request_redraw();
                    OverlayOutcome::Continue
                } else if self.selection.is_some() {
                    self.selection = None;
                    self.active_tool = ToolKind::None;
                    self.annotations = UndoStack::default();
                    self.in_progress = None;
                    self.update_hover_window();
                    self.request_redraw();
                    OverlayOutcome::Continue
                } else {
                    OverlayOutcome::Cancel
                }
            }
            WindowEvent::Ime(ime) => {
                self.on_ime(ime);
                OverlayOutcome::Continue
            }
            WindowEvent::KeyboardInput { event, .. } => self.on_key(event),
            WindowEvent::CloseRequested => OverlayOutcome::Cancel,
            _ => OverlayOutcome::Continue,
        }
    }

    fn on_ime(&mut self, ime: &Ime) {
        let Some(editor) = self.text_editor.as_mut() else {
            return;
        };
        match ime {
            Ime::Preedit(text, _) => {
                editor.preedit = text.clone();
                self.request_redraw();
            }
            Ime::Commit(text) => {
                editor.preedit.clear();
                editor.text.push_str(text);
                self.request_redraw();
            }
            Ime::Enabled | Ime::Disabled => {}
        }
    }

    fn on_key(&mut self, event: &KeyEvent) -> OverlayOutcome {
        if event.state != ElementState::Pressed {
            return OverlayOutcome::Continue;
        }
        let ctrl = self.modifiers.state().control_key() || self.modifiers.state().super_key();
        let shift = self.modifiers.state().shift_key();

        // Active text editor consumes typing keys.
        if let Some(editor) = self.text_editor.as_mut() {
            match &event.logical_key {
                Key::Named(NamedKey::Escape) => {
                    self.commit_text_editor();
                    self.request_redraw();
                    return OverlayOutcome::Continue;
                }
                Key::Named(NamedKey::Backspace) => {
                    editor.text.pop();
                    self.request_redraw();
                    return OverlayOutcome::Continue;
                }
                Key::Named(NamedKey::Enter) => {
                    if ctrl {
                        self.commit_text_editor();
                    } else {
                        editor.text.push('\n');
                    }
                    self.request_redraw();
                    return OverlayOutcome::Continue;
                }
                _ => {
                    if !ctrl {
                        if let Some(txt) = &event.text {
                            if !txt.chars().all(|c| c.is_control()) {
                                editor.text.push_str(txt);
                                self.request_redraw();
                            }
                        }
                    }
                    return OverlayOutcome::Continue;
                }
            }
        }

        match &event.logical_key {
            Key::Named(NamedKey::Escape) => {
                if self.active_tool != ToolKind::None {
                    self.active_tool = ToolKind::None;
                    self.request_redraw();
                    OverlayOutcome::Continue
                } else {
                    OverlayOutcome::Cancel
                }
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(cropped) = self.render_cropped_selection() {
                    OverlayOutcome::CopyToClipboard(cropped)
                } else {
                    OverlayOutcome::Continue
                }
            }
            Key::Character(ch) => {
                let lower = ch.to_ascii_lowercase();
                if ctrl && lower == "z" {
                    let changed = if shift {
                        self.annotations.redo()
                    } else {
                        self.annotations.undo()
                    };
                    if changed {
                        self.request_redraw();
                    }
                    OverlayOutcome::Continue
                } else if ctrl && lower == "y" {
                    if self.annotations.redo() {
                        self.request_redraw();
                    }
                    OverlayOutcome::Continue
                } else if ctrl && lower == "s" {
                    if let Some(cropped) = self.render_cropped_selection() {
                        OverlayOutcome::SaveToFile(cropped)
                    } else {
                        OverlayOutcome::Continue
                    }
                } else if ctrl && lower == "c" {
                    if let Some(cropped) = self.render_cropped_selection() {
                        OverlayOutcome::CopyToClipboard(cropped)
                    } else {
                        OverlayOutcome::Continue
                    }
                } else if !ctrl && lower == "c" && self.selection.is_none() {
                    let (r, g, b) = self
                        .screen
                        .pixel_rgb(self.cursor.0.round() as i32, self.cursor.1.round() as i32);
                    OverlayOutcome::CopyHexColor(format!("#{r:02X}{g:02X}{b:02X}"))
                } else {
                    OverlayOutcome::Continue
                }
            }
            _ => OverlayOutcome::Continue,
        }
    }

    fn on_left_down(&mut self) -> OverlayOutcome {
        let (mx, my) = self.cursor;

        // 1. Check floating toolbar clicks first.
        if let Some(sel) = self.selection {
            let layout = self.toolbar_layout(sel);
            if let Some(action) = layout.hit_main(mx, my) {
                self.commit_text_editor();
                return self.handle_toolbar_action(action);
            }
            if let Some(style_hit) = layout.hit_style(mx, my) {
                match style_hit {
                    StyleHit::Size(sz) => {
                        self.active_size = sz;
                        if let Some(ed) = self.text_editor.as_mut() {
                            ed.font_size = sz.font_size(self.screen.scale_factor);
                        }
                    }
                    StyleHit::Color(col) => {
                        self.active_color = col;
                        if let Some(ed) = self.text_editor.as_mut() {
                            ed.color = col;
                        }
                    }
                }
                self.request_redraw();
                return OverlayOutcome::Continue;
            }
            if layout.contains_point(mx, my) {
                return OverlayOutcome::Continue;
            }
        }

        // 2. If no selection yet, start dragging a new selection (or click-select / double-click hovered window).
        let Some(sel) = self.selection else {
            self.last_click_time = Some(Instant::now());
            self.last_click_pos = (mx, my);
            self.drag_mode = DragMode::Creating {
                start_x: mx.round() as i32,
                start_y: my.round() as i32,
            };
            self.request_redraw();
            return OverlayOutcome::Continue;
        };

        // 3. If an annotation tool is active and click is inside selection, start drawing/typing.
        if self.active_tool != ToolKind::None && sel.contains(mx, my) {
            if self.active_tool == ToolKind::Text {
                self.commit_text_editor();
                let font_size = self.active_size.font_size(self.screen.scale_factor);
                self.text_editor = Some(ActiveTextEditor {
                    x: mx,
                    y: my - font_size * 0.5,
                    text: String::new(),
                    preedit: String::new(),
                    color: self.active_color,
                    font_size,
                });
                self.window.set_ime_allowed(true);
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(mx as i32, my as i32),
                    PhysicalSize::new(2, font_size as u32),
                );
                self.request_redraw();
                return OverlayOutcome::Continue;
            }

            self.commit_text_editor();
            let sw = self.active_size.stroke_width(self.screen.scale_factor);
            let ann = match self.active_tool {
                ToolKind::Rect => Annotation::Rect {
                    x1: mx,
                    y1: my,
                    x2: mx,
                    y2: my,
                    color: self.active_color,
                    stroke_width: sw,
                },
                ToolKind::Ellipse => Annotation::Ellipse {
                    x1: mx,
                    y1: my,
                    x2: mx,
                    y2: my,
                    color: self.active_color,
                    stroke_width: sw,
                },
                ToolKind::Arrow => Annotation::Arrow {
                    x1: mx,
                    y1: my,
                    x2: mx,
                    y2: my,
                    color: self.active_color,
                    stroke_width: sw,
                },
                ToolKind::Brush => Annotation::Brush {
                    points: vec![(mx, my)],
                    color: self.active_color,
                    stroke_width: sw,
                },
                ToolKind::Mosaic => Annotation::Mosaic {
                    points: vec![(mx, my)],
                    radius: self.active_size.mosaic_radius(self.screen.scale_factor),
                    block_size: self.config.mosaic_block_size,
                },
                ToolKind::None | ToolKind::Text => unreachable!(),
            };
            self.in_progress = Some(ann);
            self.drag_mode = DragMode::DrawingAnnotation;
            self.request_redraw();
            return OverlayOutcome::Continue;
        }

        // 4. Commit active text if clicking elsewhere.
        if self.text_editor.is_some() {
            self.commit_text_editor();
            self.request_redraw();
            return OverlayOutcome::Continue;
        }

        // 5. Check double-click inside selection -> quick copy to clipboard!
        if sel.contains(mx, my) && self.active_tool == ToolKind::None {
            let now = Instant::now();
            if let Some(prev) = self.last_click_time {
                let dist = ((mx - self.last_click_pos.0).powi(2)
                    + (my - self.last_click_pos.1).powi(2))
                .sqrt();
                if now.duration_since(prev).as_millis() <= 350 && dist < 8.0 {
                    if let Some(cropped) = self.render_cropped_selection() {
                        return OverlayOutcome::CopyToClipboard(cropped);
                    }
                }
            }
            self.last_click_time = Some(now);
            self.last_click_pos = (mx, my);
        }

        // 6. Check resize handles on selection border.
        if let Some(handle) = hit_test_handle(sel, mx, my, self.screen.scale_factor) {
            self.drag_mode = DragMode::Resizing { handle, orig: sel };
            return OverlayOutcome::Continue;
        }

        // 7. Drag inside selection to move it (only when no annotation tool is active).
        if sel.contains(mx, my) && self.active_tool == ToolKind::None {
            self.drag_mode = DragMode::MovingSelection {
                offset_x: mx.round() as i32 - sel.x,
                offset_y: my.round() as i32 - sel.y,
            };
        }

        OverlayOutcome::Continue
    }

    fn on_cursor_moved(&mut self) {
        let (mx, my) = self.cursor;
        let max_w = self.screen.width as i32;
        let max_h = self.screen.height as i32;

        match self.drag_mode {
            DragMode::None => {
                if self.selection.is_none() {
                    self.update_hover_window();
                    self.window.set_cursor(CursorIcon::Crosshair);
                    self.request_redraw();
                } else {
                    self.update_cursor_icon();
                    // Re-render to reflect toolbar hover states.
                    self.request_redraw();
                }
            }
            DragMode::Creating { start_x, start_y } => {
                let mut ex = mx.round() as i32;
                let mut ey = my.round() as i32;
                if self.modifiers.state().shift_key() {
                    let side = (ex - start_x).abs().max((ey - start_y).abs());
                    ex = start_x + side * if ex >= start_x { 1 } else { -1 };
                    ey = start_y + side * if ey >= start_y { 1 } else { -1 };
                }
                let rect = SelRect::from_points(start_x, start_y, ex, ey, max_w, max_h);
                if rect.is_valid() {
                    self.selection = Some(rect);
                }
                self.request_redraw();
            }
            DragMode::MovingSelection { offset_x, offset_y } => {
                if let Some(mut sel) = self.selection {
                    sel.x = (mx.round() as i32 - offset_x).clamp(0, max_w - sel.w);
                    sel.y = (my.round() as i32 - offset_y).clamp(0, max_h - sel.h);
                    self.selection = Some(sel);
                    self.request_redraw();
                }
            }
            DragMode::Resizing { handle, orig } => {
                let cx = mx.round() as i32;
                let cy = my.round() as i32;
                let (mut l, mut t, mut r, mut b) = (orig.x, orig.y, orig.right(), orig.bottom());
                match handle {
                    ResizeHandle::TopLeft => {
                        l = cx;
                        t = cy;
                    }
                    ResizeHandle::Top => t = cy,
                    ResizeHandle::TopRight => {
                        r = cx;
                        t = cy;
                    }
                    ResizeHandle::Right => r = cx,
                    ResizeHandle::BottomRight => {
                        r = cx;
                        b = cy;
                    }
                    ResizeHandle::Bottom => b = cy,
                    ResizeHandle::BottomLeft => {
                        l = cx;
                        b = cy;
                    }
                    ResizeHandle::Left => l = cx,
                }
                let rect = SelRect::from_points(l, t, r, b, max_w, max_h);
                if rect.is_valid() {
                    self.selection = Some(rect);
                }
                self.request_redraw();
            }
            DragMode::DrawingAnnotation => {
                if let Some(ann) = self.in_progress.as_mut() {
                    match ann {
                        Annotation::Rect { x2, y2, .. }
                        | Annotation::Ellipse { x2, y2, .. }
                        | Annotation::Arrow { x2, y2, .. } => {
                            *x2 = mx;
                            *y2 = my;
                        }
                        Annotation::Brush { points, .. } | Annotation::Mosaic { points, .. } => {
                            if let Some(&(lx, ly)) = points.last() {
                                if (mx - lx).powi(2) + (my - ly).powi(2) >= 4.0 {
                                    points.push((mx, my));
                                }
                            } else {
                                points.push((mx, my));
                            }
                        }
                        Annotation::Text { .. } => {}
                    }
                    self.request_redraw();
                }
            }
        }
    }

    fn on_left_up(&mut self) {
        match self.drag_mode {
            DragMode::Creating { start_x, start_y } => {
                let dist = ((self.cursor.0 - start_x as f32).powi(2)
                    + (self.cursor.1 - start_y as f32).powi(2))
                .sqrt();
                if dist < 5.0 {
                    // Click without drag -> snap to auto-detected window!
                    if let Some(win_rect) = self.hover_window_rect {
                        self.selection = Some(win_rect);
                    }
                }
            }
            DragMode::DrawingAnnotation => {
                if let Some(ann) = self.in_progress.take() {
                    self.annotations.push(ann);
                }
            }
            DragMode::None | DragMode::MovingSelection { .. } | DragMode::Resizing { .. } => {}
        }
        self.drag_mode = DragMode::None;
        self.update_cursor_icon();
        self.request_redraw();
    }

    fn handle_toolbar_action(&mut self, action: ToolbarAction) -> OverlayOutcome {
        match action {
            ToolbarAction::Tool(t) => {
                if self.active_tool == t {
                    self.active_tool = ToolKind::None;
                } else {
                    self.active_tool = t;
                }
                self.update_cursor_icon();
                self.request_redraw();
                OverlayOutcome::Continue
            }
            ToolbarAction::Undo => {
                if self.annotations.undo() {
                    self.request_redraw();
                }
                OverlayOutcome::Continue
            }
            ToolbarAction::Save => {
                if let Some(cropped) = self.render_cropped_selection() {
                    OverlayOutcome::SaveToFile(cropped)
                } else {
                    OverlayOutcome::Continue
                }
            }
            ToolbarAction::Pin => {
                if let (Some(sel), Some(cropped)) =
                    (self.selection, self.render_cropped_selection())
                {
                    OverlayOutcome::PinToScreen {
                        pixmap: cropped,
                        screen_x: self.screen.monitor_x + sel.x,
                        screen_y: self.screen.monitor_y + sel.y,
                    }
                } else {
                    OverlayOutcome::Continue
                }
            }
            ToolbarAction::Cancel => OverlayOutcome::Cancel,
            ToolbarAction::Confirm => {
                if let Some(cropped) = self.render_cropped_selection() {
                    OverlayOutcome::CopyToClipboard(cropped)
                } else {
                    OverlayOutcome::Continue
                }
            }
        }
    }

    fn commit_text_editor(&mut self) {
        if let Some(editor) = self.text_editor.take() {
            self.window.set_ime_allowed(false);
            let combined = format!("{}{}", editor.text, editor.preedit);
            if !combined.trim().is_empty() {
                self.annotations.push(Annotation::Text {
                    x: editor.x,
                    y: editor.y,
                    text: combined,
                    color: editor.color,
                    font_size: editor.font_size,
                });
            }
        }
    }

    fn update_hover_window(&mut self) {
        let cx = self.cursor.0.round() as i32;
        let cy = self.cursor.1.round() as i32;
        self.hover_window_rect = self
            .screen
            .windows
            .iter()
            .find(|w| w.contains(cx, cy))
            .map(|w| SelRect {
                x: w.x,
                y: w.y,
                w: w.width,
                h: w.height,
            })
            .or(Some(SelRect {
                x: 0,
                y: 0,
                w: self.screen.width as i32,
                h: self.screen.height as i32,
            }));
    }

    fn update_cursor_icon(&self) {
        let (mx, my) = self.cursor;
        let Some(sel) = self.selection else {
            self.window.set_cursor(CursorIcon::Crosshair);
            return;
        };
        let layout = self.toolbar_layout(sel);
        if layout.contains_point(mx, my) {
            self.window.set_cursor(CursorIcon::Pointer);
            return;
        }
        if let Some(h) = hit_test_handle(sel, mx, my, self.screen.scale_factor) {
            let icon = match h {
                ResizeHandle::TopLeft | ResizeHandle::BottomRight => CursorIcon::NwseResize,
                ResizeHandle::TopRight | ResizeHandle::BottomLeft => CursorIcon::NeswResize,
                ResizeHandle::Top | ResizeHandle::Bottom => CursorIcon::NsResize,
                ResizeHandle::Left | ResizeHandle::Right => CursorIcon::EwResize,
            };
            self.window.set_cursor(icon);
            return;
        }
        if sel.contains(mx, my) {
            let icon = match self.active_tool {
                ToolKind::None => CursorIcon::Move,
                ToolKind::Text => CursorIcon::Text,
                _ => CursorIcon::Crosshair,
            };
            self.window.set_cursor(icon);
        } else {
            self.window.set_cursor(CursorIcon::Default);
        }
    }

    fn toolbar_layout(&self, sel: SelRect) -> ToolbarLayout {
        ToolbarLayout::compute(
            sel,
            self.screen.width as f32,
            self.screen.height as f32,
            self.screen.scale_factor,
            self.active_tool,
        )
    }

    /// Crop the selected region from the original screenshot and composite all annotations.
    fn render_cropped_selection(&mut self) -> Option<Pixmap> {
        self.commit_text_editor();
        let mut sel = self.selection?;
        sel.clamp_to_bounds(self.screen.width as i32, self.screen.height as i32);
        if !sel.is_valid() {
            return None;
        }
        let w = sel.w as u32;
        let h = sel.h as u32;
        let mut out = Pixmap::new(w, h)?;

        // Copy cropped region from original screen pixmap.
        let sw = self.screen.width as usize;
        let src = self.screen.pixmap.pixels();
        let dst = out.pixels_mut();
        for row in 0..h as usize {
            let src_start = (sel.y as usize + row) * sw + sel.x as usize;
            let dst_start = row * w as usize;
            dst[dst_start..dst_start + w as usize]
                .copy_from_slice(&src[src_start..src_start + w as usize]);
        }

        // Composite all annotations using the exact same renderer!
        render_annotations(
            &mut out,
            &self.screen.pixmap,
            self.annotations.items(),
            (sel.x as f32, sel.y as f32),
        );

        Some(out)
    }

    fn request_redraw(&mut self) {
        self.dirty = true;
        self.window.request_redraw();
    }

    pub fn render_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;

        // 1. Dim background outside the active selection or hovered software window (matching WeChat).
        self.frame
            .data_mut()
            .copy_from_slice(self.dark_backdrop.data());

        let scale = self.screen.scale_factor;
        let active_rect = self.selection.or(self.hover_window_rect);

        // 2. Reveal bright original pixels inside the selection / hovered window and draw annotations.
        if let Some(sel) = active_rect {
            if sel.is_valid() {
                copy_subrect(&self.screen.pixmap, &mut self.frame, sel);

                if self.selection.is_some() {
                    render_annotations(
                        &mut self.frame,
                        &self.screen.pixmap,
                        self.annotations.items(),
                        (0.0, 0.0),
                    );
                    if let Some(ref cur) = self.in_progress {
                        render_single(&mut self.frame, &self.screen.pixmap, cur, (0.0, 0.0));
                    }
                    if let Some(ref ed) = self.text_editor {
                        draw_active_text_editor(&mut self.frame, ed, scale);
                    }
                }

                // 4. Draw WeChat green border + 8 resize handles (shown for both hovered window & selection).
                draw_selection_border(&mut self.frame, sel, true, scale);

                // 5. Top-left dimension badge (`W x H`).
                draw_dimension_badge(&mut self.frame, sel, scale);
            }
        }

        // 6. Floating WeChat toolbar (only after selection exists & not actively creating).
        if let Some(sel) = self.selection {
            if !matches!(self.drag_mode, DragMode::Creating { .. }) {
                let layout = self.toolbar_layout(sel);
                draw_toolbar(
                    &mut self.frame,
                    &layout,
                    self.active_tool,
                    self.active_size,
                    self.active_color,
                    self.annotations.can_undo(),
                    Some(self.cursor),
                    scale,
                );
            }
        }

        // 7. Pixel magnifier loupe during hover, creating, or resizing.
        let show_loupe = self.config.show_magnifier
            && (self.selection.is_none()
                || matches!(
                    self.drag_mode,
                    DragMode::Creating { .. } | DragMode::Resizing { .. }
                ));
        if show_loupe {
            draw_magnifier(
                &mut self.frame,
                &self.screen,
                self.cursor.0,
                self.cursor.1,
                scale,
            );
        }

        // 8. Blit frame to softbuffer surface and present.
        if let Ok(mut buffer) = self.surface.buffer_mut() {
            blit_pixmap_to_softbuffer(&self.frame, &mut buffer);
            let _ = buffer.present();
        }
    }

}

fn draw_active_text_editor(frame: &mut Pixmap, ed: &ActiveTextEditor, scale: f32) {
    let display = format!("{}{}", ed.text, ed.preedit);
    let (tw, th) = if display.is_empty() {
        (2.0, ed.font_size * 1.35)
    } else {
        measure_text(&display, ed.font_size)
    };
    let pad = 4.0 * scale;
    let box_w = tw.max(24.0 * scale) + pad * 2.0;
    let box_h = th + pad * 2.0;

    // Subtle highlight box around active text input.
    if let Some(rect) = Rect::from_xywh(ed.x - pad, ed.y - pad, box_w, box_h) {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(path) = pb.finish() {
            let mut p = Paint::default();
            p.set_color(wechat_green());
            let stroke = Stroke {
                width: 1.5,
                ..Stroke::default()
            };
            frame.stroke_path(&path, &p, &stroke, Transform::identity(), None);
        }
    }

    if !display.is_empty() {
        draw_text(frame, ed.x, ed.y, &display, ed.color, ed.font_size);
    }

    // Caret indicator at end of text.
    if let Some(caret) = Rect::from_xywh(ed.x + tw + 1.0, ed.y, 2.0, ed.font_size * 1.2) {
        let mut p = Paint::default();
        p.set_color(ed.color.to_skia());
        frame.fill_rect(caret, &p, Transform::identity(), None);
    }
}

fn copy_subrect(src: &Pixmap, dst: &mut Pixmap, rect: SelRect) {
    let sw = src.width() as i32;
    let sh = src.height() as i32;
    let x1 = rect.x.clamp(0, sw);
    let y1 = rect.y.clamp(0, sh);
    let x2 = rect.right().clamp(0, sw);
    let y2 = rect.bottom().clamp(0, sh);
    if x2 <= x1 || y2 <= y1 {
        return;
    }
    let row_len = (x2 - x1) as usize;
    let src_px = src.pixels();
    let dst_px = dst.pixels_mut();
    for y in y1..y2 {
        let start = (y * sw + x1) as usize;
        dst_px[start..start + row_len].copy_from_slice(&src_px[start..start + row_len]);
    }
}

fn draw_selection_border(target: &mut Pixmap, sel: SelRect, show_handles: bool, scale: f32) {
    let stroke_w = if show_handles {
        (2.0 * scale).max(2.0)
    } else {
        (3.5 * scale).max(3.5)
    };
    let inset = stroke_w * 0.5;
    if let Some(rect) = Rect::from_xywh(
        sel.x as f32 + inset,
        sel.y as f32 + inset,
        (sel.w as f32 - stroke_w).max(1.0),
        (sel.h as f32 - stroke_w).max(1.0),
    ) {
        let mut pb = PathBuilder::new();
        pb.push_rect(rect);
        if let Some(path) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(wechat_green());
            let stroke = Stroke {
                width: stroke_w,
                ..Stroke::default()
            };
            target.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }

    if !show_handles {
        return;
    }

    let r = (3.5 * scale).max(3.5);
    let mut paint = Paint::default();
    paint.set_color(wechat_green());
    paint.anti_alias = true;

    for (hx, hy) in handle_positions(sel) {
        if let Some(circle) = PathBuilder::from_circle(hx, hy, r) {
            target.fill_path(&circle, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

fn handle_positions(sel: SelRect) -> [(f32, f32); 8] {
    let l = sel.x as f32;
    let t = sel.y as f32;
    let r = sel.right() as f32;
    let b = sel.bottom() as f32;
    let mx = (l + r) * 0.5;
    let my = (t + b) * 0.5;
    [
        (l, t),
        (mx, t),
        (r, t),
        (r, my),
        (r, b),
        (mx, b),
        (l, b),
        (l, my),
    ]
}

pub fn hit_test_handle(sel: SelRect, px: f32, py: f32, scale: f32) -> Option<ResizeHandle> {
    let handles = [
        ResizeHandle::TopLeft,
        ResizeHandle::Top,
        ResizeHandle::TopRight,
        ResizeHandle::Right,
        ResizeHandle::BottomRight,
        ResizeHandle::Bottom,
        ResizeHandle::BottomLeft,
        ResizeHandle::Left,
    ];
    let hit_r = (8.0 * scale).max(8.0);
    for (handle, (hx, hy)) in handles.into_iter().zip(handle_positions(sel)) {
        if (px - hx).abs() <= hit_r && (py - hy).abs() <= hit_r {
            return Some(handle);
        }
    }
    None
}

// Keep unused imports clean on all platforms.
#[allow(dead_code)]
fn _keep_dpi_types(_: LogicalPosition<f64>, _: LogicalSize<f64>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sel_rect_normalizes_reverse_drag() {
        let r = SelRect::from_points(400, 300, 100, 50, 1920, 1080);
        assert_eq!(r, SelRect { x: 100, y: 50, w: 300, h: 250 });
    }

    #[test]
    fn handle_hit_testing_detects_corners_and_edges() {
        let sel = SelRect { x: 100, y: 200, w: 300, h: 200 };
        assert_eq!(hit_test_handle(sel, 101.0, 201.0, 1.0), Some(ResizeHandle::TopLeft));
        assert_eq!(hit_test_handle(sel, 250.0, 200.0, 1.0), Some(ResizeHandle::Top));
        assert_eq!(hit_test_handle(sel, 400.0, 400.0, 1.0), Some(ResizeHandle::BottomRight));
        assert_eq!(hit_test_handle(sel, 250.0, 300.0, 1.0), None);
    }
}
