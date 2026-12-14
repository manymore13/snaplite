use crate::ui::{blit_pixmap_to_softbuffer, wechat_green};
use softbuffer::{Context, Surface};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;
use tiny_skia::{FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, KeyEvent, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key, NamedKey};
use winit::window::Window;

pub enum PinOutcome {
    Continue,
    Close,
    Copy(Pixmap),
    Save(Pixmap),
}

pub struct PinWindow {
    pub window: Arc<Window>,
    surface: Surface<Arc<Window>, Arc<Window>>,
    pixmap: Pixmap,
    zoom: f32,
    modifiers: Modifiers,
    last_click: Option<Instant>,
    dirty: bool,
}

impl PinWindow {
    pub fn new(
        window: Arc<Window>,
        context: &Context<Arc<Window>>,
        pixmap: Pixmap,
    ) -> Result<Self, String> {
        let mut surface = Surface::new(context, window.clone())
            .map_err(|e| format!("Failed to create pin surface: {e}"))?;
        if let (Some(w), Some(h)) = (NonZeroU32::new(pixmap.width()), NonZeroU32::new(pixmap.height()))
        {
            let _ = surface.resize(w, h);
        }
        Ok(Self {
            window,
            surface,
            pixmap,
            zoom: 1.0,
            modifiers: Modifiers::default(),
            last_click: None,
            dirty: true,
        })
    }

    pub fn handle_event(&mut self, event: &WindowEvent) -> PinOutcome {
        match event {
            WindowEvent::RedrawRequested => {
                self.render_if_dirty();
                PinOutcome::Continue
            }
            WindowEvent::Resized(_) => {
                self.dirty = true;
                self.window.request_redraw();
                PinOutcome::Continue
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = *m;
                PinOutcome::Continue
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let now = Instant::now();
                if let Some(prev) = self.last_click {
                    if now.duration_since(prev).as_millis() <= 350 {
                        return PinOutcome::Close;
                    }
                }
                self.last_click = Some(now);
                let _ = self.window.drag_window();
                PinOutcome::Continue
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => (p.y as f32) / 30.0,
                };
                if dy.abs() > 0.01 {
                    let factor = if dy > 0.0 { 1.1 } else { 1.0 / 1.1 };
                    self.zoom = (self.zoom * factor).clamp(0.25, 4.0);
                    let nw = ((self.pixmap.width() as f32 * self.zoom).round() as u32).max(24);
                    let nh = ((self.pixmap.height() as f32 * self.zoom).round() as u32).max(24);
                    let _ = self.window.request_inner_size(PhysicalSize::new(nw, nh));
                    self.dirty = true;
                    self.window.request_redraw();
                }
                PinOutcome::Continue
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        state: ElementState::Pressed,
                        logical_key,
                        ..
                    },
                ..
            } => {
                let ctrl =
                    self.modifiers.state().control_key() || self.modifiers.state().super_key();
                match logical_key {
                    Key::Named(NamedKey::Escape) => PinOutcome::Close,
                    Key::Character(ch) if ctrl && ch.eq_ignore_ascii_case("c") => {
                        PinOutcome::Copy(self.pixmap.clone())
                    }
                    Key::Character(ch) if ctrl && ch.eq_ignore_ascii_case("s") => {
                        PinOutcome::Save(self.pixmap.clone())
                    }
                    _ => PinOutcome::Continue,
                }
            }
            WindowEvent::CloseRequested => PinOutcome::Close,
            _ => PinOutcome::Continue,
        }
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

        let Some(mut frame) = Pixmap::new(w.get(), h.get()) else {
            return;
        };

        let sx = w.get() as f32 / self.pixmap.width().max(1) as f32;
        let sy = h.get() as f32 / self.pixmap.height().max(1) as f32;
        let paint = PixmapPaint {
            opacity: 1.0,
            blend_mode: tiny_skia::BlendMode::SourceOver,
            quality: FilterQuality::Bilinear,
        };
        frame.draw_pixmap(
            0,
            0,
            self.pixmap.as_ref(),
            &paint,
            Transform::from_scale(sx, sy),
            None,
        );

        // Crisp 2px WeChat green border to distinguish pinned image from underlying content.
        if let Some(rect) = Rect::from_xywh(1.0, 1.0, w.get() as f32 - 2.0, h.get() as f32 - 2.0) {
            let mut pb = PathBuilder::new();
            pb.push_rect(rect);
            if let Some(path) = pb.finish() {
                let mut bp = Paint::default();
                bp.set_color(wechat_green());
                let stroke = Stroke {
                    width: 2.0,
                    ..Stroke::default()
                };
                frame.stroke_path(&path, &bp, &stroke, Transform::identity(), None);
            }
        }

        if let Ok(mut buffer) = self.surface.buffer_mut() {
            blit_pixmap_to_softbuffer(&frame, &mut buffer);
            let _ = buffer.present();
        }
    }
}
