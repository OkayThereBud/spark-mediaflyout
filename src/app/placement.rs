//! Where the flyout goes. Plain arithmetic on physical pixels, so it can be
//! tested without any monitors.

use egui::{Vec2, vec2};

use crate::{
    config::{Position, Screen},
    ui::backdrop::PixelRect,
};

/// One monitor as far as placement is concerned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Monitor {
    pub whole: PixelRect,
    /// `whole` without taskbars and panels.
    pub work: PixelRect,
    pub scale: f32,
}

/// Picks the monitor to open on. `primary` is an index into `all`, which must
/// not be empty.
pub fn choose(all: &[Monitor], primary: usize, pointer: Option<[i32; 2]>, screen: Screen, number: u32) -> Monitor {
    let primary = *all.get(primary).unwrap_or(&all[0]);
    match screen {
        Screen::Cursor => pointer.map_or(primary, |p| nearest(all, p)),
        Screen::Primary => primary,
        Screen::Index => all.get(number.max(1) as usize - 1).copied().unwrap_or(primary),
    }
}

/// The monitor that contains `p`, or the closest one.
pub fn nearest(all: &[Monitor], p: [i32; 2]) -> Monitor {
    let distance = |m: &Monitor| {
        let w = m.whole;
        let dx = i64::from((w.x - p[0]).max(p[0] - (w.x + w.w - 1)).max(0));
        let dy = i64::from((w.y - p[1]).max(p[1] - (w.y + w.h - 1)).max(0));
        dx * dx + dy * dy
    };
    *all.iter().min_by_key(|m| distance(m)).unwrap_or(&all[0])
}

/// Top-left corner of a panel of `size` at `position`.
pub fn place(position: Position, work: PixelRect, size: [i32; 2], margin: [i32; 2], pointer: Option<[i32; 2]>) -> [i32; 2] {
    use Position::*;
    let [w, h] = size;
    let [mx, my] = margin;
    let left = work.x + mx;
    let right = work.x + work.w - w - mx;
    let middle = work.x + (work.w - w) / 2;
    let top = work.y + my;
    let bottom = work.y + work.h - h - my;
    let at = match position {
        BottomRight => [right, bottom],
        BottomCenter => [middle, bottom],
        BottomLeft => [left, bottom],
        TopRight => [right, top],
        TopCenter => [middle, top],
        TopLeft => [left, top],
        Center => [middle, work.y + (work.h - h) / 2],
        Cursor => {
            let p = pointer.unwrap_or([work.x + work.w / 2, work.y + work.h / 2]);
            // Above the pointer if there is room, otherwise below.
            let gap = my.max(1);
            let above = p[1] - h - gap;
            [p[0] - w / 2, if above >= work.y { above } else { p[1] + gap }]
        }
    };
    inside(work, at, size)
}

/// Moves a panel as little as possible to be fully visible. If it is too big,
/// its top-left corner wins.
pub fn inside(work: PixelRect, at: [i32; 2], size: [i32; 2]) -> [i32; 2] {
    let fit = |v: i32, start: i32, room: i32, len: i32| v.min(start + room - len).max(start);
    [fit(at[0], work.x, work.w, size[0]), fit(at[1], work.y, work.h, size[1])]
}

/// The direction the panel slides in from.
pub fn edge(position: Position) -> Vec2 {
    use Position::*;
    match position {
        BottomRight | BottomCenter | BottomLeft => vec2(0.0, 1.0),
        TopRight | TopCenter | TopLeft => vec2(0.0, -1.0),
        Center | Cursor => vec2(0.0, 0.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Monitor = Monitor {
        whole: PixelRect { x: -1920, y: 0, w: 1920, h: 1080 },
        work: PixelRect { x: -1920, y: 0, w: 1920, h: 1040 },
        scale: 1.0,
    };
    const MAIN: Monitor = Monitor {
        whole: PixelRect { x: 0, y: 0, w: 3840, h: 2160 },
        work: PixelRect { x: 0, y: 0, w: 3840, h: 2100 },
        scale: 2.0,
    };

    #[test]
    fn every_position_is_fully_on_screen() {
        for m in [LEFT, MAIN] {
            for p in Position::ALL {
                for size in [[400, 500], [1900, 90]] {
                    let at = place(*p, m.work, size, [12, 12], Some([m.whole.x + 3, 3]));
                    assert_eq!(at, inside(m.work, at, size), "{p:?}");
                    assert!(at[0] >= m.work.x && at[0] + size[0] <= m.work.x + m.work.w, "{p:?}");
                    assert!(at[1] >= m.work.y && at[1] + size[1] <= m.work.y + m.work.h, "{p:?}");
                }
            }
        }
    }

    #[test]
    fn corners_respect_the_margin_and_taskbar() {
        assert_eq!(place(Position::BottomRight, MAIN.work, [400, 500], [24, 24], None), [3416, 1576]);
        assert_eq!(place(Position::TopLeft, LEFT.work, [400, 500], [12, 8], None), [-1908, 8]);
    }

    #[test]
    fn the_monitor_follows_the_setting() {
        let all = [LEFT, MAIN];
        assert_eq!(choose(&all, 1, Some([-5, 500]), Screen::Cursor, 1), LEFT);
        assert_eq!(choose(&all, 1, Some([-5, 500]), Screen::Primary, 1), MAIN);
        assert_eq!(choose(&all, 1, None, Screen::Cursor, 1), MAIN);
        assert_eq!(choose(&all, 1, None, Screen::Index, 1), LEFT);
        // A disconnected screen falls back to the primary one.
        assert_eq!(choose(&all, 1, None, Screen::Index, 5), MAIN);
        assert_eq!(nearest(&all, [9000, 100]), MAIN);
    }

    #[test]
    fn a_remembered_spot_on_a_lost_monitor_is_brought_back() {
        assert_eq!(inside(MAIN.work, [-1500, 300], [400, 500]), [0, 300]);
        assert_eq!(inside(MAIN.work, [5000, 5000], [400, 500]), [3440, 1600]);
    }
}
