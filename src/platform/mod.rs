#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl WindowRect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    /// Clamp this rectangle to `bounds` and convert to monitor-local coordinates.
    pub fn to_local_clamped(self, bounds: WindowRect) -> Option<WindowRect> {
        let x1 = self.x.max(bounds.x);
        let y1 = self.y.max(bounds.y);
        let x2 = self.right().min(bounds.right());
        let y2 = self.bottom().min(bounds.bottom());
        if x2 - x1 < 8 || y2 - y1 < 8 {
            return None;
        }
        Some(WindowRect {
            x: x1 - bounds.x,
            y: y1 - bounds.y,
            width: x2 - x1,
            height: y2 - y1,
        })
    }
}

/// Returns visible top-level window rectangles in monitor-local physical pixels,
/// ordered front-to-back (topmost first).
pub fn detect_visible_windows(monitor_bounds: WindowRect) -> Vec<WindowRect> {
    #[cfg(target_os = "windows")]
    {
        windows::detect_visible_windows(monitor_bounds)
    }
    #[cfg(target_os = "macos")]
    {
        macos::detect_visible_windows(monitor_bounds)
    }
    #[cfg(target_os = "linux")]
    {
        linux::detect_visible_windows(monitor_bounds)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = monitor_bounds;
        Vec::new()
    }
}

/// Returns current global cursor position in physical screen coordinates if available.
pub fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        windows::cursor_position()
    }
    #[cfg(target_os = "macos")]
    {
        macos::cursor_position()
    }
    #[cfg(target_os = "linux")]
    {
        linux::cursor_position()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Hint the OS to reclaim unused working-set memory after closing the screenshot overlay.
pub fn trim_process_memory() {
    #[cfg(target_os = "windows")]
    {
        windows::trim_process_memory();
    }
}

/// Disable OS window open/close animations (e.g. Windows DWM fade/zoom) for instant zero-flash overlays.
pub fn disable_window_transitions(window: &winit::window::Window) {
    #[cfg(target_os = "windows")]
    {
        windows::disable_window_transitions(window);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

/// Enforce exact physical outer position and size for borderless overlay/pin windows
/// (works around mixed-DPI multi-monitor rescaling during `winit::create_window`).
pub fn set_window_physical_bounds(
    window: &winit::window::Window,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) {
    #[cfg(target_os = "windows")]
    {
        windows::set_window_physical_bounds(window, x, y, width, height);
    }
    #[cfg(not(target_os = "windows"))]
    {
        window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(width, height));
    }
}
