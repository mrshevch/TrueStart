//! Menu window placement relative to the taskbar and Start button.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

/// By the side that faces the screen: a self-hiding taskbar slides past the monitor's edge.
pub fn taskbar_edge(taskbar: Rect, monitor: Rect) -> Edge {
    if taskbar.left == monitor.left && taskbar.right == monitor.right {
        if taskbar.top > monitor.top { Edge::Bottom } else { Edge::Top }
    } else if taskbar.left > monitor.left {
        Edge::Right
    } else {
        Edge::Left
    }
}

/// Clamp into `[lo, hi - size]`; an oversize menu pins to `lo`.
fn clamp(v: i32, size: i32, lo: i32, hi: i32) -> i32 {
    v.min(hi - size).max(lo)
}

/// Against the work area, not the taskbar: it ends at a fixed taskbar, but at the monitor's edge under a self-hiding one,
/// which slides away after the click.
/// `centered`: the taskbar icons are centred, so the menu is centred on the monitor like the system Start.
pub fn place_menu(
    centered: bool,
    w: i32,
    h: i32,
    start_btn: Rect,
    taskbar: Rect,
    monitor: Rect,
    work: Rect,
) -> (i32, i32) {
    let along = if centered { (monitor.left + monitor.right - w) / 2 } else { start_btn.left };
    let (x, y) = match taskbar_edge(taskbar, monitor) {
        Edge::Bottom => (along, work.bottom - h),
        Edge::Top => (along, work.top),
        Edge::Left => (work.left, start_btn.top),
        Edge::Right => (work.right - w, start_btn.top),
    };
    (
        clamp(x, w, work.left, work.right),
        clamp(y, h, work.top, work.bottom),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn r(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }
    const MON: Rect = r(0, 0, 1920, 1080);
    const WORK: Rect = r(0, 0, 1920, 1040);
    const BAR: Rect = r(0, 1040, 1920, 1080);

    #[test]
    fn bottom_taskbar_left_aligned() {
        let btn = r(0, 1040, 48, 1080);
        assert_eq!(place_menu(false, 640, 600, btn, BAR, MON, WORK), (0, 440));
    }

    #[test]
    fn clamped_to_work_area_right_edge() {
        let btn = r(1800, 1040, 1850, 1080);
        assert_eq!(place_menu(false, 640, 600, btn, BAR, MON, WORK), (1280, 440));
    }

    #[test]
    fn centered_taskbar_centers_on_monitor() {
        let btn = r(700, 1040, 748, 1080);
        assert_eq!(place_menu(true, 640, 600, btn, BAR, MON, WORK), (640, 440));
        // Second monitor to the left: its own centre, not the desktop's.
        let (mon, work, bar) = (r(-2560, 0, 0, 1440), r(-2560, 0, 0, 1400), r(-2560, 1400, 0, 1440));
        assert_eq!(place_menu(true, 640, 600, btn, bar, mon, work), (-1600, 800));
    }

    #[test]
    fn top_taskbar_mirrors() {
        let bar = r(0, 0, 1920, 40);
        let work = r(0, 40, 1920, 1080);
        assert_eq!(taskbar_edge(bar, MON), Edge::Top);
        assert_eq!(
            place_menu(false, 640, 600, r(10, 0, 58, 40), bar, MON, work),
            (10, 40)
        );
    }

    #[test]
    fn left_and_right_edges() {
        let bar = r(0, 0, 60, 1080);
        assert_eq!(taskbar_edge(bar, MON), Edge::Left);
        assert_eq!(
            place_menu(false, 640, 600, r(0, 20, 60, 70), bar, MON, r(60, 0, 1920, 1080)),
            (60, 20)
        );
        let bar = r(1860, 0, 1920, 1080);
        assert_eq!(taskbar_edge(bar, MON), Edge::Right);
        assert_eq!(
            place_menu(
                false,
                640,
                600,
                r(1860, 1000, 1920, 1050),
                bar,
                MON,
                r(0, 0, 1860, 1080)
            ),
            (1220, 480)
        );
    }

    #[test]
    fn self_hiding_taskbar_opens_at_the_screen_edge() {
        let btn = r(0, 0, 0, 0);
        // Each bar on the screen, then slid away: the work area is the whole monitor both times.
        for (shown, hidden, at) in [
            (BAR, r(0, 1078, 1920, 1118), (0, 480)),
            (r(0, 0, 1920, 40), r(0, -38, 1920, 2), (0, 0)),
            (r(0, 0, 60, 1080), r(-58, 0, 2, 1080), (0, 0)),
            (r(1860, 0, 1920, 1080), r(1918, 0, 1978, 1080), (1280, 0)),
        ] {
            assert_eq!(place_menu(false, 640, 600, btn, shown, MON, MON), at);
            assert_eq!(place_menu(false, 640, 600, btn, hidden, MON, MON), at);
        }
    }

    #[test]
    fn secondary_monitor_negative_coords() {
        let mon = r(-2560, 0, 0, 1440);
        let bar = r(-2560, 1400, 0, 1440);
        let work = r(-2560, 0, 0, 1400);
        let btn = r(-2560, 1400, -2512, 1440);
        assert_eq!(taskbar_edge(bar, mon), Edge::Bottom);
        assert_eq!(place_menu(false, 640, 600, btn, bar, mon, work), (-2560, 800));
    }

    #[test]
    fn oversize_menu_pins_to_work_origin() {
        assert_eq!(
            place_menu(false, 3000, 600, r(500, 1040, 548, 1080), BAR, MON, WORK).0,
            0
        );
    }
}
