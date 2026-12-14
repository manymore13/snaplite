use crate::annotation::model::Rgba;
use crate::annotation::render::{draw_text, measure_text};
use crate::config::{AppConfig, format_hotkey_from_key};
use crate::ui::{blit_pixmap_to_softbuffer, fill_rounded_rect, rounded_rect_path, wechat_green};
use rfd::FileDialog;
use softbuffer::{Context, Surface};
use std::num::NonZeroU32;
use std::sync::Arc;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
use winit::event::{ElementState, KeyEvent, Modifiers, MouseButton, WindowEvent};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window};

#[derive(Debug, Clone)]
pub struct HotkeyStatus {
    pub configured: String,
    pub active: Option<String>,
    pub conflict: bool,
}

impl HotkeyStatus {
    pub fn display_banner(&self) -> (String, bool) {
        if self.conflict {
            if let Some(ref fb) = self.active {
                (
                    format!("⚠ {} 已被其他程序(如微信)占用，当前自动使用 {}", self.configured, fb),
                    true,
                )
            } else {
                (
                    format!("⚠ {} 已被占用且回退热键均不可用，请点击上方重设", self.configured),
                    true,
                )
            }
        } else if let Some(ref act) = self.active {
            (format!("✓ 当前已生效：{act}"), false)
        } else {
            ("⚠ 未注册全局热键".to_string(), true)
        }
    }
}

pub enum SettingsOutcome {
    Continue,
    Close,
    ApplyConfig(AppConfig),
}

#[derive(Debug, Clone, Copy)]
struct HitBox {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: WidgetId,
}

impl HitBox {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WidgetId {
    HotkeyBox,
    PickSaveDir,
    FormatPng,
    FormatJpg,
    ToggleMagnifier,
    MosaicSmall,
    MosaicMedium,
    MosaicLarge,
    ResetDefaults,
    SaveAndApply,
}

pub struct SettingsWindow {
    pub window: Arc<Window>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    draft: AppConfig,
    hotkey_status: HotkeyStatus,
    recording_hotkey: bool,
    modifiers: Modifiers,
    cursor: (f32, f32),
    hit_boxes: Vec<HitBox>,
    status_toast: Option<String>,
    dirty: bool,
}

impl SettingsWindow {
    pub fn new(
        window: Arc<Window>,
        context: &Context<Arc<Window>>,
        config: AppConfig,
        hotkey_status: HotkeyStatus,
    ) -> Result<Self, String> {
        let surface = Surface::new(context, window.clone())
            .map_err(|e| format!("Failed to create settings surface: {e}"))?;
        Ok(Self {
            window,
            surface,
            draft: config,
            hotkey_status,
            recording_hotkey: false,
            modifiers: Modifiers::default(),
            cursor: (0.0, 0.0),
            hit_boxes: Vec::new(),
            status_toast: None,
            dirty: true,
        })
    }

    pub fn update_hotkey_status(&mut self, status: HotkeyStatus, toast: Option<String>) {
        self.hotkey_status = status;
        self.status_toast = toast;
        self.dirty = true;
        self.window.request_redraw();
    }

    pub fn handle_event(&mut self, event: &WindowEvent) -> SettingsOutcome {
        match event {
            WindowEvent::RedrawRequested => {
                self.render_if_dirty();
                SettingsOutcome::Continue
            }
            WindowEvent::Resized(_) => {
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = *m;
                SettingsOutcome::Continue
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                let over_widget = self
                    .hit_boxes
                    .iter()
                    .any(|hb| hb.contains(self.cursor.0, self.cursor.1));
                self.window.set_cursor(if over_widget {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.on_click(),
            WindowEvent::KeyboardInput { event, .. } => self.on_key(event),
            WindowEvent::CloseRequested => SettingsOutcome::Close,
            _ => SettingsOutcome::Continue,
        }
    }

    fn on_click(&mut self) -> SettingsOutcome {
        let (mx, my) = self.cursor;
        let hit = self
            .hit_boxes
            .iter()
            .find(|hb| hb.contains(mx, my))
            .map(|hb| hb.id);

        if hit != Some(WidgetId::HotkeyBox) && self.recording_hotkey {
            self.recording_hotkey = false;
            self.dirty = true;
            self.window.request_redraw();
        }

        match hit {
            Some(WidgetId::HotkeyBox) => {
                self.recording_hotkey = !self.recording_hotkey;
                self.status_toast = None;
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::PickSaveDir) => {
                let start_dir = self.draft.resolved_save_dir();
                if let Some(folder) = FileDialog::new().set_directory(start_dir).pick_folder() {
                    self.draft.save_dir = Some(folder);
                    self.status_toast = None;
                    self.dirty = true;
                    self.window.request_redraw();
                }
                SettingsOutcome::Continue
            }
            Some(WidgetId::FormatPng) => {
                self.draft.default_format = "png".to_string();
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::FormatJpg) => {
                self.draft.default_format = "jpg".to_string();
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::ToggleMagnifier) => {
                self.draft.show_magnifier = !self.draft.show_magnifier;
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::MosaicSmall) => {
                self.draft.mosaic_block_size = 8;
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::MosaicMedium) => {
                self.draft.mosaic_block_size = 12;
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::MosaicLarge) => {
                self.draft.mosaic_block_size = 20;
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::Continue
            }
            Some(WidgetId::ResetDefaults) => {
                self.draft = AppConfig::default();
                self.recording_hotkey = false;
                self.dirty = true;
                self.window.request_redraw();
                SettingsOutcome::ApplyConfig(self.draft.clone())
            }
            Some(WidgetId::SaveAndApply) => {
                self.recording_hotkey = false;
                SettingsOutcome::ApplyConfig(self.draft.clone())
            }
            None => SettingsOutcome::Continue,
        }
    }

    fn on_key(&mut self, event: &KeyEvent) -> SettingsOutcome {
        if event.state != ElementState::Pressed {
            return SettingsOutcome::Continue;
        }
        if !self.recording_hotkey {
            if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
                return SettingsOutcome::Close;
            }
            return SettingsOutcome::Continue;
        }

        if matches!(event.logical_key, Key::Named(NamedKey::Escape)) {
            self.recording_hotkey = false;
            self.dirty = true;
            self.window.request_redraw();
            return SettingsOutcome::Continue;
        }

        let key_name = match &event.logical_key {
            Key::Character(c) => Some(c.as_str().to_string()),
            Key::Named(n) => named_key_str(*n).map(str::to_string),
            _ => None,
        };

        if let Some(name) = key_name {
            let st = self.modifiers.state();
            if let Some(formatted) = format_hotkey_from_key(
                st.control_key(),
                st.alt_key(),
                st.shift_key(),
                st.super_key(),
                &name,
            ) {
                self.draft.hotkey = formatted;
                self.recording_hotkey = false;
                self.dirty = true;
                self.window.request_redraw();
                // Apply immediately so user sees live conflict/success feedback!
                return SettingsOutcome::ApplyConfig(self.draft.clone());
            }
        }
        SettingsOutcome::Continue
    }

    pub fn render_if_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;

        let size = self.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        let _ = self.surface.resize(w, h);
        let Some(mut pm) = Pixmap::new(w.get(), h.get()) else {
            return;
        };

        let s = self.window.scale_factor() as f32;
        let wf = w.get() as f32;
        let hf = h.get() as f32;
        pm.fill(Color::from_rgba8(247, 248, 250, 255));

        self.hit_boxes.clear();

        let pad = 22.0 * s;
        let mut y = 18.0 * s;

        // Title bar
        draw_text(
            &mut pm,
            pad,
            y,
            "SnapLite 设置",
            Rgba::rgb(28, 30, 33),
            18.0 * s,
        );
        let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
        let (vw, _) = measure_text(&ver, 12.0 * s);
        draw_text(
            &mut pm,
            wf - pad - vw,
            y + 4.0 * s,
            &ver,
            Rgba::rgb(140, 145, 152),
            12.0 * s,
        );
        y += 36.0 * s;

        // Card 1: Hotkey
        let card_w = wf - pad * 2.0;
        let c1_h = 98.0 * s;
        fill_rounded_rect(&mut pm, pad, y, card_w, c1_h, 10.0 * s, Color::WHITE);
        stroke_rounded_rect(&mut pm, pad, y, card_w, c1_h, 10.0 * s, Color::from_rgba8(230, 232, 236, 255), 1.0);

        draw_text(
            &mut pm,
            pad + 14.0 * s,
            y + 14.0 * s,
            "全局截图快捷键",
            Rgba::rgb(40, 44, 52),
            13.5 * s,
        );

        let hk_w = 156.0 * s;
        let hk_h = 32.0 * s;
        let hk_x = pad + card_w - 14.0 * s - hk_w;
        let hk_y = y + 10.0 * s;
        self.hit_boxes.push(HitBox {
            x: hk_x,
            y: hk_y,
            w: hk_w,
            h: hk_h,
            id: WidgetId::HotkeyBox,
        });

        let hk_bg = if self.recording_hotkey {
            Color::from_rgba8(236, 250, 242, 255)
        } else {
            Color::from_rgba8(245, 246, 248, 255)
        };
        let hk_border = if self.recording_hotkey {
            wechat_green()
        } else {
            Color::from_rgba8(210, 214, 220, 255)
        };
        fill_rounded_rect(&mut pm, hk_x, hk_y, hk_w, hk_h, 6.0 * s, hk_bg);
        stroke_rounded_rect(&mut pm, hk_x, hk_y, hk_w, hk_h, 6.0 * s, hk_border, 1.5);

        let hk_label = if self.recording_hotkey {
            "请按下组合键...".to_string()
        } else {
            self.draft.hotkey.clone()
        };
        let (lw, lh) = measure_text(&hk_label, 13.0 * s);
        draw_text(
            &mut pm,
            hk_x + (hk_w - lw) * 0.5,
            hk_y + (hk_h - lh) * 0.5,
            &hk_label,
            if self.recording_hotkey {
                Rgba::rgb(0x07, 0xA8, 0x52)
            } else {
                Rgba::rgb(30, 34, 40)
            },
            13.0 * s,
        );

        // Live conflict/active banner
        let (banner, is_warn) = self.hotkey_status.display_banner();
        draw_text(
            &mut pm,
            pad + 14.0 * s,
            y + 52.0 * s,
            &banner,
            if is_warn {
                Rgba::rgb(0xE0, 0x3E, 0x3E)
            } else {
                Rgba::rgb(0x07, 0xA8, 0x52)
            },
            11.5 * s,
        );
        draw_text(
            &mut pm,
            pad + 14.0 * s,
            y + 72.0 * s,
            "提示：点击右侧输入框直接按下新快捷键（如 F1 / Ctrl+Alt+A），即时生效",
            Rgba::rgb(135, 140, 148),
            11.0 * s,
        );

        y += c1_h + 12.0 * s;

        // Card 2: Save directory & format
        let c2_h = 92.0 * s;
        fill_rounded_rect(&mut pm, pad, y, card_w, c2_h, 10.0 * s, Color::WHITE);
        stroke_rounded_rect(&mut pm, pad, y, card_w, c2_h, 10.0 * s, Color::from_rgba8(230, 232, 236, 255), 1.0);

        draw_text(&mut pm, pad + 14.0 * s, y + 14.0 * s, "默认保存目录", Rgba::rgb(40, 44, 52), 13.5 * s);
        let dir_str = shorten_path(&self.draft.resolved_save_dir().to_string_lossy(), 24);
        let btn_w = 64.0 * s;
        let btn_h = 26.0 * s;
        let btn_x = pad + card_w - 14.0 * s - btn_w;
        let btn_y = y + 11.0 * s;
        self.hit_boxes.push(HitBox {
            x: btn_x,
            y: btn_y,
            w: btn_w,
            h: btn_h,
            id: WidgetId::PickSaveDir,
        });
        draw_button(&mut pm, btn_x, btn_y, btn_w, btn_h, "选择...", false, s);
        let (dw, _) = measure_text(&dir_str, 12.0 * s);
        draw_text(
            &mut pm,
            (btn_x - 10.0 * s - dw).max(pad + 115.0 * s),
            y + 15.0 * s,
            &dir_str,
            Rgba::rgb(110, 115, 122),
            12.0 * s,
        );

        // Format row
        draw_text(&mut pm, pad + 14.0 * s, y + 54.0 * s, "默认图片格式", Rgba::rgb(40, 44, 52), 13.5 * s);
        let is_png = !self.draft.default_format.eq_ignore_ascii_case("jpg")
            && !self.draft.default_format.eq_ignore_ascii_case("jpeg");
        let seg_w = 64.0 * s;
        let seg_h = 26.0 * s;
        let jpg_x = pad + card_w - 14.0 * s - seg_w;
        let png_x = jpg_x - seg_w - 8.0 * s;
        let seg_y = y + 51.0 * s;
        self.hit_boxes.push(HitBox { x: png_x, y: seg_y, w: seg_w, h: seg_h, id: WidgetId::FormatPng });
        self.hit_boxes.push(HitBox { x: jpg_x, y: seg_y, w: seg_w, h: seg_h, id: WidgetId::FormatJpg });
        draw_button(&mut pm, png_x, seg_y, seg_w, seg_h, "PNG", is_png, s);
        draw_button(&mut pm, jpg_x, seg_y, seg_w, seg_h, "JPG", !is_png, s);

        y += c2_h + 12.0 * s;

        // Card 3: Magnifier & Mosaic
        let c3_h = 92.0 * s;
        fill_rounded_rect(&mut pm, pad, y, card_w, c3_h, 10.0 * s, Color::WHITE);
        stroke_rounded_rect(&mut pm, pad, y, card_w, c3_h, 10.0 * s, Color::from_rgba8(230, 232, 236, 255), 1.0);

        draw_text(&mut pm, pad + 14.0 * s, y + 14.0 * s, "显示放大镜与取色器", Rgba::rgb(40, 44, 52), 13.5 * s);
        let sw_w = 42.0 * s;
        let sw_h = 22.0 * s;
        let sw_x = pad + card_w - 14.0 * s - sw_w;
        let sw_y = y + 13.0 * s;
        self.hit_boxes.push(HitBox { x: sw_x, y: sw_y, w: sw_w, h: sw_h, id: WidgetId::ToggleMagnifier });
        draw_switch(&mut pm, sw_x, sw_y, sw_w, sw_h, self.draft.show_magnifier, s);

        draw_text(&mut pm, pad + 14.0 * s, y + 54.0 * s, "马赛克颗粒大小", Rgba::rgb(40, 44, 52), 13.5 * s);
        let m_w = 56.0 * s;
        let m_h = 26.0 * s;
        let m3_x = pad + card_w - 14.0 * s - m_w;
        let m2_x = m3_x - m_w - 6.0 * s;
        let m1_x = m2_x - m_w - 6.0 * s;
        let m_y = y + 51.0 * s;
        self.hit_boxes.push(HitBox { x: m1_x, y: m_y, w: m_w, h: m_h, id: WidgetId::MosaicSmall });
        self.hit_boxes.push(HitBox { x: m2_x, y: m_y, w: m_w, h: m_h, id: WidgetId::MosaicMedium });
        self.hit_boxes.push(HitBox { x: m3_x, y: m_y, w: m_w, h: m_h, id: WidgetId::MosaicLarge });
        draw_button(&mut pm, m1_x, m_y, m_w, m_h, "细", self.draft.mosaic_block_size <= 9, s);
        draw_button(&mut pm, m2_x, m_y, m_w, m_h, "中", (10..=15).contains(&self.draft.mosaic_block_size), s);
        draw_button(&mut pm, m3_x, m_y, m_w, m_h, "粗", self.draft.mosaic_block_size >= 16, s);

        // Footer buttons
        let foot_y = hf - 46.0 * s;
        let reset_w = 82.0 * s;
        let save_w = 104.0 * s;
        let foot_h = 32.0 * s;
        self.hit_boxes.push(HitBox { x: pad, y: foot_y, w: reset_w, h: foot_h, id: WidgetId::ResetDefaults });
        draw_button(&mut pm, pad, foot_y, reset_w, foot_h, "恢复默认", false, s);

        let save_x = wf - pad - save_w;
        self.hit_boxes.push(HitBox { x: save_x, y: foot_y, w: save_w, h: foot_h, id: WidgetId::SaveAndApply });
        draw_button(&mut pm, save_x, foot_y, save_w, foot_h, "保存并生效", true, s);

        if let Some(ref msg) = self.status_toast {
            draw_text(
                &mut pm,
                pad + reset_w + 14.0 * s,
                foot_y + 8.0 * s,
                msg,
                Rgba::rgb(0x07, 0xA8, 0x52),
                12.0 * s,
            );
        }

        if let Ok(mut buffer) = self.surface.buffer_mut() {
            blit_pixmap_to_softbuffer(&pm, &mut buffer);
            let _ = buffer.present();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_button(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, label: &str, primary: bool, s: f32) {
    let bg = if primary {
        wechat_green()
    } else {
        Color::from_rgba8(242, 244, 247, 255)
    };
    fill_rounded_rect(pm, x, y, w, h, 6.0 * s, bg);
    if !primary {
        stroke_rounded_rect(pm, x, y, w, h, 6.0 * s, Color::from_rgba8(216, 220, 226, 255), 1.0);
    }
    let fs = 12.5 * s;
    let (tw, th) = measure_text(label, fs);
    draw_text(
        pm,
        x + (w - tw) * 0.5,
        y + (h - th) * 0.5,
        label,
        if primary {
            Rgba::rgb(255, 255, 255)
        } else {
            Rgba::rgb(50, 54, 60)
        },
        fs,
    );
}

fn draw_switch(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, on: bool, s: f32) {
    let bg = if on {
        wechat_green()
    } else {
        Color::from_rgba8(206, 210, 218, 255)
    };
    fill_rounded_rect(pm, x, y, w, h, h * 0.5, bg);
    let r = (h * 0.5) - 2.5 * s;
    let knob_x = if on { x + w - r - 2.5 * s } else { x + r + 2.5 * s };
    let knob_y = y + h * 0.5;
    if let Some(circle) = PathBuilder::from_circle(knob_x, knob_y, r) {
        let mut p = Paint {
            anti_alias: true,
            ..Default::default()
        };
        p.set_color(Color::WHITE);
        pm.fill_path(&circle, &p, FillRule::Winding, Transform::identity(), None);
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color, width: f32) {
    if let Some(path) = rounded_rect_path(x, y, w, h, r) {
        let mut p = Paint {
            anti_alias: true,
            ..Default::default()
        };
        p.set_color(color);
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &p, &stroke, Transform::identity(), None);
    }
}

fn shorten_path(path: &str, max_chars: usize) -> String {
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= max_chars {
        path.to_string()
    } else {
        let tail: String = chars[chars.len() - (max_chars - 3)..].iter().collect();
        format!("...{tail}")
    }
}

fn named_key_str(key: NamedKey) -> Option<&'static str> {
    match key {
        NamedKey::F1 => Some("F1"),
        NamedKey::F2 => Some("F2"),
        NamedKey::F3 => Some("F3"),
        NamedKey::F4 => Some("F4"),
        NamedKey::F5 => Some("F5"),
        NamedKey::F6 => Some("F6"),
        NamedKey::F7 => Some("F7"),
        NamedKey::F8 => Some("F8"),
        NamedKey::F9 => Some("F9"),
        NamedKey::F10 => Some("F10"),
        NamedKey::F11 => Some("F11"),
        NamedKey::F12 => Some("F12"),
        NamedKey::PrintScreen => Some("PrintScreen"),
        _ => None,
    }
}
