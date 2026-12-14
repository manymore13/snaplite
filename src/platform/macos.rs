use super::WindowRect;
use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType, ToVoid};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_graphics::display::{
    CGWindowListCopyWindowInfo, kCGNullWindowID, kCGWindowListExcludeDesktopElements,
    kCGWindowListOptionOnScreenOnly,
};
use core_graphics::event::CGEvent;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use std::ffi::c_void;

unsafe fn dict_get_cftype(dict: &CFDictionary, key: &CFString) -> Option<CFType> {
    let val_ptr = dict.find(key.to_void())?;
    let raw = *val_ptr;
    if raw.is_null() {
        None
    } else {
        Some(unsafe { CFType::wrap_under_get_rule(raw) })
    }
}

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
        let array: CFArray<*const c_void> = CFArray::wrap_under_create_rule(info_ptr);

        let key_layer = CFString::new("kCGWindowLayer");
        let key_pid = CFString::new("kCGWindowOwnerPID");
        let key_bounds = CFString::new("kCGWindowBounds");
        let key_x = CFString::new("X");
        let key_y = CFString::new("Y");
        let key_w = CFString::new("Width");
        let key_h = CFString::new("Height");

        for item_ptr in array.iter() {
            let raw = *item_ptr;
            if raw.is_null() {
                continue;
            }
            let item = CFType::wrap_under_get_rule(raw);
            let Some(dict) = item.downcast::<CFDictionary>() else {
                continue;
            };

            let layer = dict_get_cftype(&dict, &key_layer)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i64())
                .unwrap_or(-1);
            if layer != 0 {
                continue;
            }

            let pid = dict_get_cftype(&dict, &key_pid)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i64())
                .unwrap_or(-1);
            if pid == self_pid {
                continue;
            }

            let Some(bounds_dict) =
                dict_get_cftype(&dict, &key_bounds).and_then(|v| v.downcast::<CFDictionary>())
            else {
                continue;
            };

            let x = dict_get_cftype(&bounds_dict, &key_x)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;
            let y = dict_get_cftype(&bounds_dict, &key_y)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;
            let w = dict_get_cftype(&bounds_dict, &key_w)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;
            let h = dict_get_cftype(&bounds_dict, &key_h)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_f64())
                .unwrap_or(0.0) as i32;

            if w < 16 || h < 16 {
                continue;
            }
            let raw_rect = WindowRect::new(x, y, w, h);
            if let Some(local) = raw_rect.to_local_clamped(monitor_bounds) {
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
