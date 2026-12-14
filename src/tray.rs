use crate::export::pixmap_to_straight_rgba;
use crate::ui::settings::HotkeyStatus;
use crate::ui::{fill_rounded_rect, wechat_green};
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct TrayHandle {
    tray: TrayIcon,
    capture_item: MenuItem,
    pub capture_id: MenuId,
    pub settings_id: MenuId,
    pub quit_id: MenuId,
}

impl TrayHandle {
    pub fn new(status: &HotkeyStatus) -> Result<Self, String> {
        let menu = Menu::new();
        let capture_item = MenuItem::new(format_capture_label(status), true, None);
        let settings_item = MenuItem::new("设置...", true, None);
        let quit_item = MenuItem::new("退出 SnapLite", true, None);

        let capture_id = capture_item.id().clone();
        let settings_id = settings_item.id().clone();
        let quit_id = quit_item.id().clone();

        menu.append(&capture_item)
            .map_err(|e| format!("Tray menu error: {e}"))?;
        menu.append(&settings_item)
            .map_err(|e| format!("Tray menu error: {e}"))?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| format!("Tray menu error: {e}"))?;
        menu.append(&quit_item)
            .map_err(|e| format!("Tray menu error: {e}"))?;

        let icon = build_tray_icon()?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(format_tooltip(status))
            .with_icon(icon)
            .build()
            .map_err(|e| format!("Failed to create tray icon: {e}"))?;

        Ok(Self {
            tray,
            capture_item,
            capture_id,
            settings_id,
            quit_id,
        })
    }

    pub fn update_hotkey_status(&self, status: &HotkeyStatus) {
        self.capture_item.set_text(format_capture_label(status));
        let _ = self.tray.set_tooltip(Some(format_tooltip(status)));
    }
}

fn format_capture_label(status: &HotkeyStatus) -> String {
    match (&status.active, status.conflict) {
        (Some(act), true) => format!("截图 ({act} · {}被占用)", status.configured),
        (Some(act), false) => format!("截图 ({act})"),
        (None, _) => "截图 (热键未注册)".to_string(),
    }
}

fn format_tooltip(status: &HotkeyStatus) -> String {
    match (&status.active, status.conflict) {
        (Some(act), true) => format!(
            "SnapLite 截图 ({act})\n注意: {} 已被其他程序占用",
            status.configured
        ),
        (Some(act), false) => format!("SnapLite 截图 ({act})"),
        (None, _) => "SnapLite 截图 (请在设置中配置热键)".to_string(),
    }
}

/// Procedurally render a crisp 32x32 green/white crop-frame tray icon (zero external assets).
fn build_tray_icon() -> Result<Icon, String> {
    let mut pm = Pixmap::new(32, 32).ok_or_else(|| "Failed to allocate tray icon".to_string())?;
    fill_rounded_rect(&mut pm, 2.0, 2.0, 28.0, 28.0, 7.0, wechat_green());

    let mut pb = PathBuilder::new();
    // Crop frame corners.
    pb.move_to(8.0, 12.0);
    pb.line_to(20.0, 12.0);
    pb.line_to(20.0, 24.0);
    pb.move_to(12.0, 8.0);
    pb.line_to(12.0, 20.0);
    pb.line_to(24.0, 20.0);

    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::WHITE);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 2.6,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    let rgba = pixmap_to_straight_rgba(&pm);
    Icon::from_rgba(rgba, 32, 32).map_err(|e| format!("Failed to build tray Icon: {e}"))
}
