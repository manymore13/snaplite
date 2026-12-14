use super::WindowRect;
use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_graphics::display::{
    CGWindowListCopyWindowInfo, kCGNullWindowID, kCGWindowListExcludeDesktopElements,
    kCGWindowListOptionOnScreenOnly,
};
use core_graphics::event::CGEvent;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

pub fn detect_visible_windows(monitor_bounds: WindowRect) -> Vec<WindowRect> {
    let mut results = Vec::new();
    let self_pid = std::process::id() as i64;

    unsafe {
        let info_ptr = CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
            kCGNullWindowID,
        );
        if info_ptr.is_null() {
            return results;
        }
        let array: CFArray<CFDictionary<CFString, CFType>> =
            CFArray::wrap_under_create_rule(info_ptr);

        let key_layer = CFString::new("kCGWindowLayer");
        let key_pid = CFString::new("kCGWindowOwnerPID");
        let key_bounds = CFString::new("kCGWindowBounds");
        let key_x = CFString::new("X");
        let key_y = CFString::new("Y");
        let key_w = CFString::new("Width");
        let key_h = CFString::new("Height");

        for dict in array.iter() {
            let layer = dict
                .find(&key_layer)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i64())
                .unwrap_or(-1);
            if layer != 0 {
                continue;
            }

            let pid = dict
                .find(&key_pid)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i64())
                .unwrap_or(-1);
            if pid == self_pid {
                continue;
            }

            let Some(bounds_dict) = dict
                .find(&key_bounds)
                .and_then(|v| v.downcast::<CFDictionary<CFString, CFType>>())
            else {
                continue;
            };

            let x = bounds_dict
                .find(&key_x)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;
            let y = bounds_dict
                .find(&key_y)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;
            let w = bounds_dict
                .find(&key_w)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;
            let h = bounds_dict
                .find(&key_h)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;

            if w < 16 || h < 16 {
                continue;
            }
            let raw = WindowRect::new(x, y, w, h);
            if let Some(local) = raw.to_local_clamped(monitor_bounds) {
                results.push(local);
            }
        }
    }

    results
}

pub fn cursor_position() -> Option<(i32, i32)> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok()?;
    let event = CGEvent::new(source).ok()?;
    let pt = event.location();
    Some((pt.x as i32, pt.y as i32))
}
