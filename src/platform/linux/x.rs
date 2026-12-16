//! What the flyout needs from an X server beyond winit: the pointer, work
//! areas, a picture of the screen and window manager hints.
//!
//! Uses its own connection, so it can be called from any thread.

use std::sync::OnceLock;

use image::{RgbaImage, imageops};
use winit::{
    monitor::MonitorHandle,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};
use x11rb::{
    connection::Connection,
    protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, ImageFormat, ImageOrder, InputFocus, KeyButMask, PropMode,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::{
    platform::{Pointer, whole},
    ui::backdrop::{PixelRect, Snapshot},
};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _GTK_WORKAREAS: b"_GTK_WORKAREAS_D0",
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CURRENT_DESKTOP,
        _NET_SUPPORTING_WM_CHECK,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STRUT_PARTIAL,
        _NET_WM_USER_TIME,
        _NET_WORKAREA,
    }
}

type Answer<T> = Result<T, Box<dyn std::error::Error>>;

struct X {
    conn: RustConnection,
    root: u32,
    atoms: Atoms,
}

/// The connection, or `None` without an X server.
fn x() -> Option<&'static X> {
    static X: OnceLock<Option<X>> = OnceLock::new();
    X.get_or_init(|| {
        let connect = || -> Answer<X> {
            let (conn, screen) = x11rb::connect(None)?;
            let root = conn.setup().roots[screen].root;
            let atoms = Atoms::new(&conn)?.reply()?;
            Ok(X { conn, root, atoms })
        };
        std::env::var_os("DISPLAY")?;
        connect().inspect_err(|e| log::info!("no X server: {e}")).ok()
    })
    .as_ref()
}

/// The X server only knows about X windows; a Wayland compositor is in charge.
fn nested() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

fn debug<T>(what: &str, r: Answer<T>) -> Option<T> {
    r.inspect_err(|e| log::debug!("{what}: {e}")).ok()
}

impl X {
    fn numbers(&self, window: u32, property: u32) -> Answer<Vec<u32>> {
        let r = self.conn.get_property(false, window, property, AtomEnum::ANY, 0, 4096)?.reply()?;
        Ok(r.value32().map(Iterator::collect).unwrap_or_default())
    }

    /// Asks the window manager for something.
    fn ask(&self, window: u32, kind: u32, data: [u32; 5]) -> Answer<()> {
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.conn.send_event(false, self.root, mask, ClientMessageEvent::new(32, window, kind, data))?;
        Ok(())
    }
}

/// Where the pointer is. Unknown under XWayland, where the position goes stale
/// as soon as the pointer leaves the X windows.
pub fn pointer() -> Option<Pointer> {
    let x = x().filter(|_| !nested())?;
    let read = || -> Answer<Pointer> {
        let p = x.conn.query_pointer(x.root)?.reply()?;
        let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
        let pressed = u16::from(p.mask) & u16::from(buttons) != 0;
        Ok(Pointer { x: p.root_x.into(), y: p.root_y.into(), pressed })
    };
    debug("cannot find the pointer", read())
}

/// The part of a monitor not covered by panels and docks.
pub fn work_area(m: &MonitorHandle) -> PixelRect {
    let all = whole(m);
    let Some(x) = x() else { return all };
    let read = || -> Answer<PixelRect> {
        let desktop = x.numbers(x.root, x.atoms._NET_CURRENT_DESKTOP)?.first().copied().unwrap_or(0);
        // GNOME publishes one area per monitor.
        if let Some(r) = per_monitor(all, &x.numbers(x.root, x.atoms._GTK_WORKAREAS)?) {
            return Ok(r);
        }
        let mut area = all;
        let shared = x.numbers(x.root, x.atoms._NET_WORKAREA)?;
        if let Some([a, b, c, d]) = shared.chunks_exact(4).nth(desktop as usize).or(shared.chunks_exact(4).next()) {
            area = overlap(area, rect([*a, *b, *c, *d])).unwrap_or(area);
        }
        // With several monitors that is too generous, so look at the panels.
        let size = x.conn.get_geometry(x.root)?.reply()?;
        for w in x.numbers(x.root, x.atoms._NET_CLIENT_LIST)? {
            // Windows come and go at any time.
            if let Ok(strut) = x.numbers(w, x.atoms._NET_WM_STRUT_PARTIAL)
                && let Ok(strut) = <[u32; 12]>::try_from(strut)
            {
                area = without(area, [size.width.into(), size.height.into()], strut);
            }
        }
        Ok(area)
    };
    debug("cannot read the work area", read()).unwrap_or(all)
}

fn rect(v: [u32; 4]) -> PixelRect {
    let [x, y, w, h] = v.map(|n| n as i32);
    PixelRect { x, y, w, h }
}

fn overlap(a: PixelRect, b: PixelRect) -> Option<PixelRect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = ((a.x + a.w).min(b.x + b.w) - x, (a.y + a.h).min(b.y + b.h) - y);
    (w > 0 && h > 0).then_some(PixelRect { x, y, w, h })
}

/// The entry of `areas` that belongs to `monitor`.
fn per_monitor(monitor: PixelRect, areas: &[u32]) -> Option<PixelRect> {
    let all = areas.chunks_exact(4).map(|c| rect([c[0], c[1], c[2], c[3]]));
    all.filter_map(|r| overlap(monitor, r)).max_by_key(|r| i64::from(r.w) * i64::from(r.h))
}

/// `area` minus what one panel reserves along the edges of the whole screen.
fn without(area: PixelRect, screen: [i32; 2], strut: [u32; 12]) -> PixelRect {
    let s = strut.map(|n| n as i32);
    let (mut l, mut t, mut r, mut b) = (area.x, area.y, area.x + area.w, area.y + area.h);
    // Edges are measured from the screen's, not the monitor's.
    let edges = [s[0], screen[0] - s[1], s[2], screen[1] - s[3]];
    let beside = |from: i32, to: i32, a: i32, z: i32| from < z && to >= a;
    let (old_t, old_b, old_l, old_r) = (t, b, l, r);
    if s[0] > 0 && beside(s[4], s[5], old_t, old_b) && edges[0] < r {
        l = l.max(edges[0]);
    }
    if s[1] > 0 && beside(s[6], s[7], old_t, old_b) && edges[1] > l {
        r = r.min(edges[1]);
    }
    if s[2] > 0 && beside(s[8], s[9], old_l, old_r) && edges[2] < b {
        t = t.max(edges[2]);
    }
    if s[3] > 0 && beside(s[10], s[11], old_l, old_r) && edges[3] > t {
        b = b.min(edges[3]);
    }
    PixelRect { x: l, y: t, w: r - l, h: b - t }
}

/// A reduced picture of part of the screen, at most `side` pixels wide.
pub fn capture(area: PixelRect, side: u32) -> Option<Snapshot> {
    // Under XWayland the root window is black.
    let x = x().filter(|_| !nested())?;
    let read = || -> Answer<Snapshot> {
        let size = x.conn.get_geometry(x.root)?.reply()?;
        let screen = PixelRect { x: 0, y: 0, w: size.width.into(), h: size.height.into() };
        let area = overlap(screen, area).ok_or("the area is off the screen")?;
        let (w, h) = (area.w as u32, area.h as u32);
        let i = x.conn.get_image(ImageFormat::Z_PIXMAP, x.root, area.x as i16, area.y as i16, w as u16, h as u16, !0)?.reply()?;
        let mut data = i.data;
        if !matches!(i.depth, 24 | 32) || data.len() != (w * h * 4) as usize {
            return Err(format!("unsupported colour depth {}", i.depth).into());
        }
        let little = x.conn.setup().image_byte_order == ImageOrder::LSB_FIRST;
        for p in data.chunks_exact_mut(4) {
            let [r, g, b] = if little { [p[2], p[1], p[0]] } else { [p[1], p[2], p[3]] };
            p.copy_from_slice(&[r, g, b, 255]);
        }
        let full = RgbaImage::from_raw(w, h, data).ok_or("short image")?;
        let wide = side.clamp(1, w);
        Ok(Snapshot { image: imageops::thumbnail(&full, wide, (h * wide / w).max(1)), area })
    };
    debug("the screen could not be captured", read())
}

/// Whether the active window has the whole screen.
pub fn fullscreen() -> bool {
    let Some(x) = x() else { return false };
    let read = || -> Answer<bool> {
        let Some(&w) = x.numbers(x.root, x.atoms._NET_ACTIVE_WINDOW)?.first().filter(|w| **w != 0) else {
            return Ok(false);
        };
        Ok(x.numbers(w, x.atoms._NET_WM_STATE)?.contains(&x.atoms._NET_WM_STATE_FULLSCREEN))
    };
    debug("cannot look for full-screen windows", read()).unwrap_or(false)
}

/// The X id of a window, if it is one.
pub fn id(w: &Window) -> Option<u32> {
    match w.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as u32),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    }
}

/// How the window manager should treat the flyout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    pub above: bool,
    pub taskbar: bool,
}

/// Announces the hints for the next time the window is shown. Window managers
/// forget them when a window is hidden.
pub fn announce(w: &Window, h: Hints, focused: bool) {
    let (Some(x), Some(id)) = (x(), id(w)) else { return };
    let a = &x.atoms;
    let mut state = Vec::new();
    if h.above {
        state.push(a._NET_WM_STATE_ABOVE);
    }
    if !h.taskbar {
        state.extend([a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER]);
    }
    let set = || -> Answer<()> {
        x.conn.change_property32(PropMode::REPLACE, id, a._NET_WM_STATE, AtomEnum::ATOM, &state)?;
        if focused {
            x.conn.delete_property(id, a._NET_WM_USER_TIME)?;
        } else {
            // Zero asks for the window not to get the focus when it appears.
            x.conn.change_property32(PropMode::REPLACE, id, a._NET_WM_USER_TIME, AtomEnum::CARDINAL, &[0])?;
        }
        // Wait, so this arrives before winit shows the window.
        x.conn.sync()?;
        Ok(())
    };
    debug("cannot describe the flyout to the window manager", set());
}

/// Changes the hints of a window that is already visible.
pub fn change(w: &Window, h: Hints) {
    let (Some(x), Some(id)) = (x(), id(w)) else { return };
    let a = &x.atoms;
    let set = || -> Answer<()> {
        x.ask(id, a._NET_WM_STATE, [h.above.into(), a._NET_WM_STATE_ABOVE, 0, 1, 0])?;
        let skip = [(!h.taskbar).into(), a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER, 1, 0];
        x.ask(id, a._NET_WM_STATE, skip)?;
        x.conn.flush()?;
        Ok(())
    };
    debug("cannot change the flyout's window state", set());
}

/// Gives the window the keyboard.
pub fn focus(w: &Window) {
    let (Some(x), Some(id)) = (x(), id(w)) else { return };
    let set = || -> Answer<()> {
        if x.numbers(x.root, x.atoms._NET_SUPPORTING_WM_CHECK)?.is_empty() {
            // No window manager to ask.
            x.conn.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME)?.check()?;
        } else {
            // 2 marks a direct user action, which focus stealing rules allow.
            x.ask(id, x.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0])?;
            x.conn.flush()?;
        }
        Ok(())
    };
    debug("cannot focus the flyout", set());
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: PixelRect = PixelRect { x: 0, y: 0, w: 1920, h: 1080 };
    const RIGHT: PixelRect = PixelRect { x: 1920, y: 0, w: 1280, h: 1024 };

    #[test]
    fn panels_only_affect_their_own_monitor() {
        // 40 px along the top of the left monitor.
        let top = [0, 0, 40, 0, 0, 0, 0, 0, 0, 1919, 0, 0];
        let screen = [3200, 1080];
        assert_eq!(without(LEFT, screen, top), PixelRect { x: 0, y: 40, w: 1920, h: 1040 });
        assert_eq!(without(RIGHT, screen, top), RIGHT);
        // 50 px along the bottom of the right one, measured from 1080.
        let bottom = [0, 0, 0, 106, 0, 0, 0, 0, 0, 0, 1920, 3199];
        assert_eq!(without(RIGHT, screen, bottom), PixelRect { h: 974, ..RIGHT });
        assert_eq!(without(LEFT, screen, bottom), LEFT);
        // A dock on the right edge of the whole screen.
        let side = [0, 60, 0, 0, 0, 0, 0, 1023, 0, 0, 0, 0];
        assert_eq!(without(RIGHT, screen, side), PixelRect { w: 1220, ..RIGHT });
        assert_eq!(without(LEFT, screen, side), LEFT);
    }

    #[test]
    fn gnome_areas_are_matched_to_monitors() {
        let areas = [0, 32, 1920, 1048, 1920, 0, 1280, 1024];
        assert_eq!(per_monitor(LEFT, &areas), Some(PixelRect { x: 0, y: 32, w: 1920, h: 1048 }));
        assert_eq!(per_monitor(RIGHT, &areas), Some(RIGHT));
        assert_eq!(per_monitor(LEFT, &[]), None);
    }
}
