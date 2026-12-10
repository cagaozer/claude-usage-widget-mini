// SPDX-License-Identifier: GPL-3.0-or-later
//! Where the console box sits inside the terminal. Pure arithmetic, no terminal I/O.

use ratatui::layout::Rect;

/// Top-left corner of the box, in terminal cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub x: u16,
    pub y: u16,
}

/// Slack (columns, rows) within which the box simply fills the terminal.
const FILL_SLACK: (u16, u16) = (4, 1);

fn clamp_spot(spot: Spot, term: (u16, u16), size: (u16, u16)) -> Spot {
    Spot {
        x: spot.x.min(term.0.saturating_sub(size.0)),
        y: spot.y.min(term.1.saturating_sub(size.1)),
    }
}

/// The rectangle for the box. A terminal (pane) about the box's size is filled
/// completely; a bigger one gets the box at `saved` (kept inside), default top-right.
pub fn place(term: (u16, u16), size: (u16, u16), saved: Option<Spot>) -> Rect {
    if term.0 <= size.0.saturating_add(FILL_SLACK.0) && term.1 <= size.1.saturating_add(FILL_SLACK.1) {
        return Rect::new(0, 0, term.0, term.1);
    }
    let default = Spot { x: term.0.saturating_sub(size.0), y: 0 };
    let s = clamp_spot(saved.unwrap_or(default), term, size);
    Rect::new(s.x, s.y, size.0.min(term.0), size.1.min(term.1))
}

/// Move the spot by (dx, dy) cells, keeping the box inside the terminal.
pub fn nudge(spot: Spot, dx: i16, dy: i16, term: (u16, u16), size: (u16, u16)) -> Spot {
    let x = (spot.x as i32 + dx as i32).max(0).min(u16::MAX as i32) as u16;
    let y = (spot.y as i32 + dy as i32).max(0).min(u16::MAX as i32) as u16;
    clamp_spot(Spot { x, y }, term, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_fills_a_box_sized_terminal() {
        assert_eq!(place((44, 4), (44, 4), None), Rect::new(0, 0, 44, 4));
        assert_eq!(place((46, 5), (44, 4), Some(Spot { x: 1, y: 1 })), Rect::new(0, 0, 46, 5));
    }

    #[test]
    fn place_defaults_to_top_right() {
        assert_eq!(place((120, 40), (44, 4), None), Rect::new(120 - 44, 0, 44, 4));
    }

    #[test]
    fn place_clamps_saved_spot() {
        let r = place((120, 40), (44, 4), Some(Spot { x: 200, y: 200 }));
        assert_eq!(r, Rect::new(76, 36, 44, 4));
        let r = place((120, 40), (44, 4), Some(Spot { x: 10, y: 5 }));
        assert_eq!(r, Rect::new(10, 5, 44, 4));
    }

    #[test]
    fn place_handles_degenerate_terminal() {
        assert_eq!(place((0, 0), (44, 4), None), Rect::new(0, 0, 0, 0));
    }

    #[test]
    fn nudge_cannot_leave_the_terminal() {
        let term = (120, 40);
        let size = (44, 4);
        let s = Spot { x: 0, y: 0 };
        assert_eq!(nudge(s, -5, -5, term, size), Spot { x: 0, y: 0 });
        assert_eq!(nudge(s, 3, 2, term, size), Spot { x: 3, y: 2 });
        let far = Spot { x: 76, y: 36 };
        assert_eq!(nudge(far, 9, 9, term, size), far);
        assert_eq!(nudge(far, i16::MAX, i16::MAX, term, size), far);
    }
}
