use super::WindowRect;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, MapState};

pub fn detect_visible_windows(monitor_bounds: WindowRect) -> Vec<WindowRect> {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return Vec::new();
    };
    let root = conn.setup().roots[screen_num].root;

    let Ok(atom_cookie) = conn.intern_atom(false, b"_NET_CLIENT_LIST_STACKING") else {
        return Vec::new();
    };
    let Ok(atom_reply) = atom_cookie.reply() else {
        return Vec::new();
    };

    let Ok(prop_cookie) = conn.get_property(false, root, atom_reply.atom, AtomEnum::WINDOW, 0, 1024)
    else {
        return Vec::new();
    };
    let Ok(prop) = prop_cookie.reply() else {
        return Vec::new();
    };

    let Some(windows) = prop.value32() else {
        return Vec::new();
    };
    // _NET_CLIENT_LIST_STACKING is bottom-to-top; reverse for topmost-first.
    let win_ids: Vec<u32> = windows.collect();
    let mut results = Vec::new();

    for &win in win_ids.iter().rev() {
        let Ok(attr_cookie) = conn.get_window_attributes(win) else {
            continue;
        };
        let Ok(attr) = attr_cookie.reply() else {
            continue;
        };
        if attr.map_state != MapState::VIEWABLE {
            continue;
        }
        let Ok(geom_cookie) = conn.get_geometry(win) else {
            continue;
        };
        let Ok(geom) = geom_cookie.reply() else {
            continue;
        };
        let Ok(trans_cookie) = conn.translate_coordinates(win, root, 0, 0) else {
            continue;
        };
        let Ok(trans) = trans_cookie.reply() else {
            continue;
        };

        let raw = WindowRect::new(
            trans.dst_x as i32,
            trans.dst_y as i32,
            geom.width as i32,
            geom.height as i32,
        );
        if let Some(local) = raw.to_local_clamped(monitor_bounds) {
            results.push(local);
        }
    }

    results
}

pub fn cursor_position() -> Option<(i32, i32)> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen_num].root;
    let reply = conn.query_pointer(root).ok()?.reply().ok()?;
    Some((reply.root_x as i32, reply.root_y as i32))
}
