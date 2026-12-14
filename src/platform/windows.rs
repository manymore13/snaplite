use super::WindowRect;
use std::ffi::c_void;
use std::mem::size_of;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_TRANSITIONS_FORCEDISABLED,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetLayeredWindowAttributes,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, LWA_ALPHA,
    WS_EX_LAYERED, WS_EX_TRANSPARENT,
};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

struct EnumCtx {
    self_pid: u32,
    monitor: WindowRect,
    results: Vec<WindowRect>,
}

const IGNORED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Windows.UI.Core.CoreWindow",
    "DummyDWMListenerWindow",
    "EdgeUiInputTopWndClass",
    "Shell_InputSwitchTopLevelWindow",
    "ForegroundStaging",
    "ApplicationManager_DesktopShellWindow",
    "SysShadow",
];

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam as *mut EnumCtx) };

    if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
        return 1;
    }

    // Skip our own windows (overlay / settings / pin windows).
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == ctx.self_pid {
        return 1;
    }

    // Skip click-through transparent overlays (e.g. GameBar / FPS counters / IME overlays).
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_TRANSPARENT) != 0 {
        return 1;
    }

    // Skip fully invisible layered windows (alpha == 0).
    if (ex_style & WS_EX_LAYERED) != 0 {
        let mut alpha: u8 = 255;
        let mut flags: u32 = 0;
        if unsafe { GetLayeredWindowAttributes(hwnd, std::ptr::null_mut(), &mut alpha, &mut flags) }
            != 0
            && (flags & LWA_ALPHA) != 0
            && alpha == 0
        {
            return 1;
        }
    }

    // Skip DWM-cloaked UWP / virtual desktop windows.
    let mut cloaked: u32 = 0;
    let cloaked_hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    if cloaked_hr == 0 && cloaked != 0 {
        return 1;
    }

    // Skip desktop wallpaper & ghost Windows shell windows.
    let mut class_buf = [0u16; 128];
    let class_len = unsafe { GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32) };
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        if IGNORED_CLASSES.iter().any(|&c| c == class_name) {
            return 1;
        }
    }

    // Prefer DWM extended frame bounds (excludes invisible drop-shadow borders).
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let dwm_hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut rect as *mut RECT).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    };
    if dwm_hr != 0 && unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return 1;
    }

    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if w < 16 || h < 16 {
        return 1;
    }

    let raw = WindowRect::new(rect.left, rect.top, w, h);
    if let Some(local) = raw.to_local_clamped(ctx.monitor) {
        ctx.results.push(local);
    }

    1
}

pub fn detect_visible_windows(monitor_bounds: WindowRect) -> Vec<WindowRect> {
    let mut ctx = EnumCtx {
        self_pid: unsafe { GetCurrentProcessId() },
        monitor: monitor_bounds,
        results: Vec::with_capacity(48),
    };
    unsafe {
        EnumWindows(Some(enum_windows_proc), (&mut ctx as *mut EnumCtx) as LPARAM);
    }
    ctx.results
}

pub fn cursor_position() -> Option<(i32, i32)> {
    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

pub fn trim_process_memory() {
    unsafe {
        let proc = GetCurrentProcess();
        let _ = SetProcessWorkingSetSizeEx(proc, usize::MAX, usize::MAX, 0);
    }
}

pub fn disable_window_transitions(window: &winit::window::Window) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    if let RawWindowHandle::Win32(win32) = handle.as_raw() {
        let hwnd = win32.hwnd.get() as HWND;
        let disable: u32 = 1;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED as u32,
                (&disable as *const u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
        }
    }
}
