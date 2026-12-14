use crate::capture::CapturedScreen;
use crate::config::{AppConfig, FALLBACK_HOTKEYS, parse_hotkey};
use crate::export;
use crate::platform;
use crate::tray::TrayHandle;
use crate::ui::overlay::{OverlayOutcome, OverlaySession};
use crate::ui::pin::{PinOutcome, PinWindow};
use crate::ui::settings::{HotkeyStatus, SettingsOutcome, SettingsWindow};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use softbuffer::Context;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use tiny_skia::Pixmap;
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton as TrayMouseButton, MouseButtonState, TrayIconEvent};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId, WindowLevel};

#[cfg(target_os = "windows")]
use winit::platform::windows::WindowAttributesExtWindows;

#[derive(Debug, Clone)]
pub enum UserEvent {
    TriggerCapture,
    TrayMenu(tray_icon::menu::MenuId),
}

pub fn run(start_with_capture: bool) -> Result<(), String> {
    let config = AppConfig::load_or_default();
    let event_loop = EventLoop::<UserEvent>::with_user_event()
        .build()
        .map_err(|e| format!("Failed to create event loop: {e}"))?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let proxy = event_loop.create_proxy();

    // Register global hotkey with automatic fallback if occupied (e.g. WeChat occupies Alt+A).
    let hotkey_manager = GlobalHotKeyManager::new()
        .map_err(|e| format!("Failed to init global hotkey manager: {e}"))?;
    let active_hotkey_id = Arc::new(AtomicU32::new(0));
    let (registered_hotkey, hotkey_status) =
        register_hotkey_with_fallback(&hotkey_manager, &config.hotkey);
    if let Some(hk) = registered_hotkey {
        active_hotkey_id.store(hk.id(), Ordering::Relaxed);
    }

    let proxy_hk = proxy.clone();
    let hk_id_ref = active_hotkey_id.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
        let current_id = hk_id_ref.load(Ordering::Relaxed);
        if current_id != 0 && ev.id == current_id && ev.state == HotKeyState::Pressed {
            let _ = proxy_hk.send_event(UserEvent::TriggerCapture);
        }
    }));

    // Create system tray icon & forward menu/click events with zero polling.
    let tray = TrayHandle::new(&hotkey_status)?;
    let proxy_menu = proxy.clone();
    MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
        let _ = proxy_menu.send_event(UserEvent::TrayMenu(ev.id));
    }));

    let proxy_tray = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: TrayMouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = ev
        {
            let _ = proxy_tray.send_event(UserEvent::TriggerCapture);
        }
    }));

    if start_with_capture {
        let _ = proxy.send_event(UserEvent::TriggerCapture);
    }

    let mut app = SnapLiteApp {
        config,
        hotkey_manager,
        registered_hotkey,
        active_hotkey_id,
        hotkey_status,
        tray,
        overlay: None,
        settings: None,
        pins: HashMap::new(),
    };

    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("Event loop exited with error: {e}"))
}

fn register_hotkey_with_fallback(
    manager: &GlobalHotKeyManager,
    configured: &str,
) -> (Option<HotKey>, HotkeyStatus) {
    if let Ok(hk) = parse_hotkey(configured) {
        if manager.register(hk).is_ok() {
            return (
                Some(hk),
                HotkeyStatus {
                    configured: configured.to_string(),
                    active: Some(configured.to_string()),
                    conflict: false,
                },
            );
        }
    }

    // Configured hotkey failed (likely occupied by WeChat or another app) -> try fallbacks.
    for fb in FALLBACK_HOTKEYS {
        if fb.eq_ignore_ascii_case(configured) {
            continue;
        }
        if let Ok(hk) = parse_hotkey(fb) {
            if manager.register(hk).is_ok() {
                return (
                    Some(hk),
                    HotkeyStatus {
                        configured: configured.to_string(),
                        active: Some(fb.to_string()),
                        conflict: true,
                    },
                );
            }
        }
    }

    (
        None,
        HotkeyStatus {
            configured: configured.to_string(),
            active: None,
            conflict: true,
        },
    )
}

struct ActiveOverlay {
    _context: Context<Arc<Window>>,
    session: OverlaySession,
}

struct ActivePin {
    _context: Context<Arc<Window>>,
    pin: PinWindow,
}

struct ActiveSettings {
    _context: Context<Arc<Window>>,
    window_ui: SettingsWindow,
}

struct SnapLiteApp {
    config: AppConfig,
    hotkey_manager: GlobalHotKeyManager,
    registered_hotkey: Option<HotKey>,
    active_hotkey_id: Arc<AtomicU32>,
    hotkey_status: HotkeyStatus,
    tray: TrayHandle,
    overlay: Option<ActiveOverlay>,
    settings: Option<ActiveSettings>,
    pins: HashMap<WindowId, ActivePin>,
}

impl SnapLiteApp {
    fn start_capture(&mut self, event_loop: &ActiveEventLoop) {
        if self.overlay.is_some() {
            return;
        }
        let Ok(screen) = CapturedScreen::capture_active_monitor() else {
            return;
        };

        // Create hidden first so we pre-present the frozen screenshot before showing (zero flash!).
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes()
            .with_title("SnapLite")
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(screen.monitor_x, screen.monitor_y))
            .with_inner_size(PhysicalSize::new(screen.width, screen.height));

        #[cfg(target_os = "windows")]
        {
            attrs = attrs.with_skip_taskbar(true);
        }

        let Ok(raw_win) = event_loop.create_window(attrs) else {
            return;
        };
        let window = Arc::new(raw_win);
        platform::disable_window_transitions(&window);
        platform::set_window_physical_bounds(
            &window,
            screen.monitor_x,
            screen.monitor_y,
            screen.width,
            screen.height,
        );

        let Ok(context) = Context::new(window.clone()) else {
            return;
        };
        let Ok(mut session) =
            OverlaySession::new(window.clone(), &context, screen, self.config.clone())
        else {
            return;
        };

        // Pre-render and present the first frame BEFORE making the window visible.
        session.render_if_dirty();
        window.set_visible(true);
        window.focus_window();

        self.overlay = Some(ActiveOverlay {
            _context: context,
            session,
        });
    }

    fn close_overlay(&mut self) {
        self.overlay = None;
        // Reclaim full-screen pixmap & surface memory immediately.
        platform::trim_process_memory();
    }

    fn open_settings(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(ref existing) = self.settings {
            existing.window_ui.window.focus_window();
            return;
        }

        let attrs = Window::default_attributes()
            .with_title("SnapLite 设置")
            .with_resizable(false)
            .with_inner_size(LogicalSize::new(460.0, 420.0));

        let Ok(raw_win) = event_loop.create_window(attrs) else {
            return;
        };
        let window = Arc::new(raw_win);
        let Ok(context) = Context::new(window.clone()) else {
            return;
        };
        let Ok(window_ui) = SettingsWindow::new(
            window.clone(),
            &context,
            self.config.clone(),
            self.hotkey_status.clone(),
        ) else {
            return;
        };
        window.request_redraw();
        self.settings = Some(ActiveSettings {
            _context: context,
            window_ui,
        });
    }

    fn close_settings(&mut self) {
        self.settings = None;
        platform::trim_process_memory();
    }

    fn apply_config(&mut self, new_config: AppConfig) {
        let hotkey_changed = !new_config.hotkey.eq_ignore_ascii_case(&self.config.hotkey)
            || self.hotkey_status.conflict;
        self.config = new_config;
        let _ = self.config.save();

        if hotkey_changed {
            if let Some(old_hk) = self.registered_hotkey.take() {
                let _ = self.hotkey_manager.unregister(old_hk);
            }
            let (new_hk, new_status) =
                register_hotkey_with_fallback(&self.hotkey_manager, &self.config.hotkey);
            self.active_hotkey_id
                .store(new_hk.map(|h| h.id()).unwrap_or(0), Ordering::Relaxed);
            self.registered_hotkey = new_hk;
            self.hotkey_status = new_status;
            self.tray.update_hotkey_status(&self.hotkey_status);
        }

        if let Some(ref mut settings) = self.settings {
            settings
                .window_ui
                .update_hotkey_status(self.hotkey_status.clone(), Some("已保存并生效".to_string()));
        }
    }

    fn spawn_pin_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        pixmap: Pixmap,
        screen_x: i32,
        screen_y: i32,
    ) {
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes()
            .with_title("SnapLite Pin")
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(screen_x, screen_y))
            .with_inner_size(PhysicalSize::new(pixmap.width(), pixmap.height()));

        #[cfg(target_os = "windows")]
        {
            attrs = attrs.with_skip_taskbar(true);
        }

        let Ok(raw_win) = event_loop.create_window(attrs) else {
            return;
        };
        let window = Arc::new(raw_win);
        platform::disable_window_transitions(&window);
        platform::set_window_physical_bounds(
            &window,
            screen_x,
            screen_y,
            pixmap.width(),
            pixmap.height(),
        );

        let id = window.id();
        let Ok(context) = Context::new(window.clone()) else {
            return;
        };
        let Ok(mut pin) = PinWindow::new(window.clone(), &context, pixmap) else {
            return;
        };
        pin.render_if_dirty();
        window.set_visible(true);
        self.pins.insert(
            id,
            ActivePin {
                _context: context,
                pin,
            },
        );
    }
}

impl ApplicationHandler<UserEvent> for SnapLiteApp {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        // Intentionally zero-window on startup for ultra-low idle memory.
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::TriggerCapture => {
                self.start_capture(event_loop);
            }
            UserEvent::TrayMenu(id) => {
                if id == self.tray.capture_id {
                    self.start_capture(event_loop);
                } else if id == self.tray.settings_id {
                    self.open_settings(event_loop);
                } else if id == self.tray.quit_id {
                    self.close_overlay();
                    self.close_settings();
                    self.pins.clear();
                    event_loop.exit();
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        // 1. Check overlay window first.
        let is_overlay = self
            .overlay
            .as_ref()
            .is_some_and(|ov| ov.session.window.id() == window_id);
        if is_overlay {
            let mut event = event;
            let outcome = self
                .overlay
                .as_mut()
                .map(|ov| ov.session.handle_event(&mut event))
                .unwrap_or(OverlayOutcome::Continue);

            match outcome {
                OverlayOutcome::Continue => {}
                OverlayOutcome::Cancel => {
                    self.close_overlay();
                }
                OverlayOutcome::CopyToClipboard(pixmap) => {
                    let _ = export::copy_pixmap_to_clipboard(&pixmap);
                    self.close_overlay();
                }
                OverlayOutcome::SaveToFile(pixmap) => {
                    self.close_overlay();
                    let _ = export::save_pixmap_with_dialog(&pixmap, &self.config);
                    platform::trim_process_memory();
                }
                OverlayOutcome::PinToScreen {
                    pixmap,
                    screen_x,
                    screen_y,
                } => {
                    self.close_overlay();
                    self.spawn_pin_window(event_loop, pixmap, screen_x, screen_y);
                }
                OverlayOutcome::CopyHexColor(hex) => {
                    let _ = export::copy_text_to_clipboard(&hex);
                    self.close_overlay();
                }
            }
            return;
        }

        // 2. Check settings window.
        let is_settings = self
            .settings
            .as_ref()
            .is_some_and(|st| st.window_ui.window.id() == window_id);
        if is_settings {
            let outcome = self
                .settings
                .as_mut()
                .map(|st| st.window_ui.handle_event(&event))
                .unwrap_or(SettingsOutcome::Continue);
            match outcome {
                SettingsOutcome::Continue => {}
                SettingsOutcome::Close => self.close_settings(),
                SettingsOutcome::ApplyConfig(cfg) => self.apply_config(cfg),
            }
            return;
        }

        // 3. Check Pin windows.
        if let Some(active_pin) = self.pins.get_mut(&window_id) {
            match active_pin.pin.handle_event(&event) {
                PinOutcome::Continue => {}
                PinOutcome::Close => {
                    self.pins.remove(&window_id);
                    platform::trim_process_memory();
                }
                PinOutcome::Copy(pixmap) => {
                    let _ = export::copy_pixmap_to_clipboard(&pixmap);
                }
                PinOutcome::Save(pixmap) => {
                    let _ = export::save_pixmap_with_dialog(&pixmap, &self.config);
                }
            }
        }
    }
}
