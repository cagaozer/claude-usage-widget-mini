// SPDX-License-Identifier: GPL-3.0-or-later
//! Drawing the console box. Pure: renders a `ViewModel` into a ratatui frame.

use ratatui::{
    layout::Rect,
    style::{Color, Style},
    symbols::border,
    text::Line,
    widgets::{Block, Paragraph, Wrap},
    Frame,
};
use usage_core::layout::{Palette, Rgb, ACCENT, DARK};

use super::color::ColorMode;
use usage_core::view::{Row, Status, ViewModel, MSG_SIGNED_OUT};

/// Preferred box width in columns.
pub const BOX_W: u16 = 44;

const LABEL_W: u16 = 9;
const PCT_W: u16 = 4;
const REMAIN_W: u16 = 8;
const MIN_BAR: u16 = 4;
/// Columns taken by everything but the bar: left pad, label, gap, gap, percent, 2 gaps,
/// countdown, right pad. At the full width (inner 42) this leaves a 14-cell bar.
const FIXED_WITH_REMAIN: u16 = 1 + LABEL_W + 1 + 1 + PCT_W + 2 + REMAIN_W + 2;
const FIXED_NO_REMAIN: u16 = 1 + LABEL_W + 1 + 1 + PCT_W + 1;

/// Console text overrides the shared signed-out copy ("click" makes no sense here).
const MSG_SIGNED_OUT_TUI: &str = "Signed out — press s to sign in";

/// What the terminal can show: the box-drawing and block characters, and how many colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyphs {
    pub unicode: bool,
    pub colors: ColorMode,
    /// The colours in use (the theme); the loop swaps it when the setting changes.
    pub pal: &'static Palette,
}

impl Glyphs {
    /// UTF-8 locale (`LC_ALL`, then `LC_CTYPE`, then `LANG`; first one set wins).
    pub fn detect() -> Glyphs {
        let vars: Vec<Option<String>> =
            ["LC_ALL", "LC_CTYPE", "LANG"].iter().map(|k| std::env::var(k).ok()).collect();
        let refs: Vec<Option<&str>> = vars.iter().map(|v| v.as_deref()).collect();
        Glyphs { colors: ColorMode::detect(), ..Glyphs::from_vars(&refs) }
    }

    /// The decision, from the locale variables in precedence order.
    pub(crate) fn from_vars(vars: &[Option<&str>]) -> Glyphs {
        let unicode = vars
            .iter()
            .flatten()
            .find(|v| !v.is_empty())
            .map(|v| {
                let v = v.to_ascii_lowercase();
                v.contains("utf-8") || v.contains("utf8")
            })
            .unwrap_or(false);
        Glyphs { unicode, colors: ColorMode::True, pal: &DARK }
    }

    /// A palette colour as this terminal shows it.
    pub fn color(self, c: Rgb) -> Color {
        self.colors.map(c)
    }

    pub(crate) fn border(self) -> border::Set {
        if self.unicode {
            border::ROUNDED
        } else {
            border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            }
        }
    }

    fn filled(self) -> &'static str {
        if self.unicode { "█" } else { "#" }
    }

    fn track(self) -> &'static str {
        if self.unicode { "░" } else { "-" }
    }

    fn close(self) -> &'static str {
        if self.unicode { "✕" } else { "x" }
    }

    /// Shared copy uses "…" and "—"; plain ASCII terminals get "..." and "-"; anything else non-ASCII becomes "?".
    pub(crate) fn text(self, s: &str) -> String {
        if self.unicode {
            s.to_string()
        } else {
            s.replace('…', "...").replace('—', "-").chars().map(|c| if c.is_ascii() { c } else { '?' }).collect()
        }
    }
}

/// Box height for what is shown: rows + note + 2 borders; messages get 2 lines.
pub fn box_height(v: &ViewModel) -> u16 {
    let inner = match v {
        ViewModel::Message(_) => 2,
        ViewModel::Rows { rows, note, .. } => rows.len() as u16 + u16::from(note.is_some()),
    };
    inner.saturating_add(2)
}

/// Absolute position of the close mark in the top border, near the right corner.
pub fn close_cell(area: Rect) -> (u16, u16) {
    (area.right().saturating_sub(3).max(area.x), area.y)
}

/// Draw the box into `area` (clipped to the frame).
/// `attention` draws the border in the accent colour (signed out); the text is unchanged.
pub fn draw(f: &mut Frame, area: Rect, v: &ViewModel, g: Glyphs, attention: bool) {
    let area = area.intersection(f.area());
    if area.is_empty() {
        return;
    }
    let stale = matches!(v, ViewModel::Rows { status: Status::Stale, .. });
    let pal = g.pal;
    let frame_color = if stale { pal.dim } else { pal.text };
    let border_color = if attention { ACCENT } else { pal.dim };
    let block = Block::bordered()
        .border_set(g.border())
        .style(Style::new().bg(g.color(pal.bg)))
        .border_style(Style::new().fg(g.color(border_color)))
        .title(format!("{} Claude usage ", if g.unicode { "─" } else { "-" }))
        .title_style(Style::new().fg(g.color(frame_color)));
    let inner = block.inner(area);
    f.render_widget(block, area);

    // The close mark sits in the top border, one cell in from the corner.
    let (cx, cy) = close_cell(area);
    if area.width >= 20 {
        f.buffer_mut().set_stringn(cx - 1, cy, format!(" {} ", g.close()), 3, Style::new().fg(g.color(pal.dim)));
    }
    if inner.is_empty() {
        return;
    }

    match v {
        ViewModel::Message(m) => {
            let m = if m == MSG_SIGNED_OUT { MSG_SIGNED_OUT_TUI } else { m.as_str() };
            let p = Paragraph::new(Line::raw(g.text(m)))
                .style(Style::new().fg(g.color(pal.text)))
                .wrap(Wrap { trim: true });
            f.render_widget(p, Rect { x: inner.x + 1, width: inner.width.saturating_sub(1), ..inner });
        }
        ViewModel::Rows { rows, status, note } => {
            let stale = *status == Status::Stale;
            let remain_w = remain_width(rows, inner.width, g);
            for (i, r) in rows.iter().enumerate() {
                let y = inner.y + i as u16;
                if y >= inner.bottom() {
                    return;
                }
                draw_row(f, inner, y, r, stale, g, remain_w);
            }
            if let Some(n) = note {
                let y = inner.y + rows.len() as u16;
                if y < inner.bottom() {
                    let w = inner.width.saturating_sub(1) as usize;
                    f.buffer_mut().set_stringn(inner.x + 1, y, g.text(n), w, Style::new().fg(g.color(pal.dim)));
                }
            }
        }
    }
}

/// Width of the countdown column, or 0 when it is dropped. Wide enough for the longest
/// countdown (min 8); the bar gives up room first (down to MIN_BAR), then the column
/// shrinks, then it goes.
fn remain_width(rows: &[Row], inner_w: u16, g: Glyphs) -> u16 {
    let avail = inner_w.saturating_sub(FIXED_WITH_REMAIN - REMAIN_W + MIN_BAR);
    if avail < REMAIN_W {
        return 0;
    }
    let want = rows.iter().map(|r| g.text(&r.remaining).chars().count() as u16).max().unwrap_or(0);
    want.max(REMAIN_W).min(avail)
}

fn draw_row(f: &mut Frame, inner: Rect, y: u16, r: &Row, stale: bool, g: Glyphs, remain_w: u16) {
    let pal = g.pal;
    let text_style = Style::new().fg(g.color(if stale { pal.dim } else { pal.text }));
    let dim_style = Style::new().fg(g.color(pal.dim));
    let bar_style = Style::new().fg(g.color(pal.level(r.level, stale)));
    let track_style = dim_style;

    let with_remain = remain_w > 0;
    let fixed = if with_remain { FIXED_WITH_REMAIN - REMAIN_W + remain_w } else { FIXED_NO_REMAIN };
    let bar_w = inner.width.saturating_sub(fixed);

    let right = inner.right();
    let buf = f.buffer_mut();
    let mut put = |x: u16, s: &str, w: u16, st: Style| {
        if x < right {
            buf.set_stringn(x, y, s, w.min(right - x) as usize, st);
        }
    };

    let mut x = inner.x + 1;
    put(x, &g.text(&r.label), LABEL_W, text_style);
    x += LABEL_W + 1;
    let filled = ((r.fill.clamp(0.0, 1.0) * bar_w as f64).round() as u16).min(bar_w);
    for i in 0..bar_w {
        let (s, st) = if i < filled { (g.filled(), bar_style) } else { (g.track(), track_style) };
        put(x + i, s, 1, st);
    }
    x += bar_w + 1;
    let pct = format!("{:>w$}", g.text(&r.pct_text), w = PCT_W as usize);
    put(x, &pct, PCT_W, text_style);
    x += PCT_W + 2;
    if with_remain {
        put(x, &g.text(&r.remaining), remain_w, dim_style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, buffer::Buffer, style::Color, Terminal};
    use usage_core::format::Level;
    use usage_core::layout::{DARK, LIGHT};
    use usage_core::view::{Row, Status, ViewModel, MSG_OFFLINE, MSG_SIGNED_OUT};

    const U: Glyphs = Glyphs { unicode: true, colors: ColorMode::True, pal: &DARK };
    const A: Glyphs = Glyphs { unicode: false, colors: ColorMode::True, pal: &DARK };

    fn row(label: &str, pct: f64, remaining: &str, level: Level) -> Row {
        Row {
            label: label.into(),
            pct,
            fill: pct / 100.0,
            pct_text: format!("{}%", pct.round() as i64),
            remaining: remaining.into(),
            level,
        }
    }

    fn data(stale: bool, session: f64) -> ViewModel {
        ViewModel::Rows {
            rows: vec![
                row("Session", session, "1h 52m", if session > 85.0 { Level::Red } else { Level::Green }),
                row("Weekly", 48.0, "4d 6h", Level::Green),
            ],
            status: if stale { Status::Stale } else { Status::Fresh },
            note: stale.then(|| MSG_OFFLINE.to_string()),
        }
    }

    fn render(v: &ViewModel, g: Glyphs, w: u16, h: u16) -> Buffer {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, f.area(), v, g, false)).unwrap();
        t.backend().buffer().clone()
    }

    fn lines(b: &Buffer) -> Vec<String> {
        (0..b.area.height)
            .map(|y| (0..b.area.width).map(|x| b[(x, y)].symbol().to_string()).collect())
            .collect()
    }

    fn text(b: &Buffer) -> String {
        lines(b).join("\n")
    }

    #[test]
    fn rows_render() {
        let v = data(false, 39.0);
        let b = render(&v, U, BOX_W, box_height(&v));
        let t = text(&b);
        for s in ["Claude usage", "Session", "39%", "1h 52m", "Weekly", "48%", "4d 6h", "✕", "╭", "╯"] {
            assert!(t.contains(s), "missing {s:?} in\n{t}");
        }
        assert_eq!(box_height(&v), 4);
    }

    #[test]
    fn close_cell_holds_the_cross() {
        let v = data(false, 39.0);
        let area = Rect::new(0, 0, BOX_W, box_height(&v));
        let b = render(&v, U, BOX_W, box_height(&v));
        let (x, y) = close_cell(area);
        assert_eq!(b[(x, y)].symbol(), "✕");
        let g = render(&v, A, BOX_W, box_height(&v));
        assert_eq!(g[(x, y)].symbol(), "x");
    }

    #[test]
    fn bar_colors_follow_levels() {
        let green = Color::Rgb(0x5C, 0xB8, 0x5C);
        let v = data(false, 39.0);
        let b = render(&v, U, BOX_W, box_height(&v));
        let filled: Vec<_> = (0..BOX_W).filter(|&x| b[(x, 1)].symbol() == "█").collect();
        assert_eq!(filled.len(), 5); // round(0.39 * 14)
        assert!(filled.iter().all(|&x| b[(x, 1)].fg == green));

        let v = data(false, 92.0);
        let b = render(&v, U, BOX_W, box_height(&v));
        let c = (0..BOX_W).find(|&x| b[(x, 1)].symbol() == "█").unwrap();
        assert_eq!(b[(c, 1)].fg, Color::Rgb(DARK.red.0, DARK.red.1, DARK.red.2));

        let v = data(true, 39.0);
        let b = render(&v, U, BOX_W, box_height(&v));
        let c = (0..BOX_W).find(|&x| b[(x, 1)].symbol() == "█").unwrap();
        assert_eq!(b[(c, 1)].fg, Color::Rgb(DARK.dim.0, DARK.dim.1, DARK.dim.2));
        assert!(text(&b).contains("Offline — retrying"));
        assert_eq!(box_height(&v), 5);
    }

    #[test]
    fn signed_out_says_press_s() {
        let v = ViewModel::Message(MSG_SIGNED_OUT.into());
        let b = render(&v, U, BOX_W, box_height(&v));
        assert!(text(&b).contains("Signed out — press s to sign in"));
        let v = ViewModel::Message("Loading…".into());
        assert!(text(&render(&v, U, BOX_W, box_height(&v))).contains("Loading…"));
        assert_eq!(box_height(&v), 4);
    }

    #[test]
    fn ascii_fallback() {
        let v = data(false, 39.0);
        let b = render(&v, A, BOX_W, box_height(&v));
        let t = text(&b);
        assert!(t.is_ascii(), "non-ASCII in\n{t}");
        assert!(t.contains('#') && t.contains('-') && t.contains('+') && t.contains('|'));
        let m = ViewModel::Message("Loading…".into());
        assert!(text(&render(&m, A, BOX_W, 4)).is_ascii());
        let s = ViewModel::Message(MSG_SIGNED_OUT.into());
        assert!(text(&render(&s, A, BOX_W, 4)).is_ascii());
    }

    #[test]
    fn ascii_mode_cleans_row_text() {
        let v = ViewModel::Rows {
            rows: vec![
                row("Sessión", 39.0, "—", Level::Green),
                row("Weekly", 48.0, "resetting…", Level::Green),
            ],
            status: Status::Fresh,
            note: None,
        };
        let b = render(&v, A, BOX_W, box_height(&v));
        for y in 0..b.area.height {
            for x in 0..b.area.width {
                assert!(b[(x, y)].symbol().is_ascii(), "non-ASCII at {x},{y}:\n{}", text(&b));
            }
        }
        let l = lines(&b);
        assert!(l[1].contains("  -"), "{}", l[1]);
        assert!(l[2].contains("resetting"), "{}", l[2]);
    }

    #[test]
    fn long_countdown_shown_in_full() {
        let v = ViewModel::Rows {
            rows: vec![row("Session", 39.0, "resetting…", Level::Green), row("Weekly", 48.0, "4d 6h", Level::Green)],
            status: Status::Fresh,
            note: None,
        };
        assert!(text(&render(&v, U, BOX_W, 4)).contains("resetting…"));
        assert!(text(&render(&v, A, BOX_W, 4)).contains("resetting..."));
        // Too narrow for the long text: no panic, countdown clipped or dropped.
        for w in [20, 30, 34, 36, 40] {
            render(&v, A, w, 4);
        }
    }

    #[test]
    fn tiny_terminal_no_panic() {
        let v = data(true, 39.0);
        for (w, h) in [(20, 3), (10, 1), (0, 0), (1, 1), (2, 2), (44, 1)] {
            render(&v, U, w, h);
            render(&v, A, w, h);
            render(&ViewModel::Message("Loading…".into()), U, w, h);
        }
        // Area larger than the buffer must not panic either.
        let mut t = Terminal::new(TestBackend::new(10, 3)).unwrap();
        t.draw(|f| draw(f, Rect::new(5, 1, 44, 6), &v, U, true)).unwrap();
    }

    #[test]
    fn narrow_box_drops_countdown() {
        let v = data(false, 39.0);
        let wide = text(&render(&v, U, 44, 4));
        assert!(wide.contains("1h 52m"));
        let narrow = text(&render(&v, U, 30, 4));
        assert!(!narrow.contains("1h 52m"), "{narrow}");
        assert!(narrow.contains("39%"));
    }

    /// Prints the boxes for a visual check: `cargo test dump_boxes -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn dump_boxes() {
        for g in [U, A] {
            for v in [data(false, 39.0), data(true, 92.0), ViewModel::Message(MSG_SIGNED_OUT.into())] {
                println!("{}\n", text(&render(&v, g, BOX_W, box_height(&v))));
            }
        }
    }

    #[test]
    fn the_box_is_painted_on_the_dark_background() {
        let v = data(false, 39.0);
        for (mode, bg) in [
            (ColorMode::True, Color::Rgb(0x1F, 0x1F, 0x1E)),
            (ColorMode::Indexed, ColorMode::Indexed.map(DARK.bg)),
            (ColorMode::Basic, Color::Black),
        ] {
            let g = Glyphs { unicode: true, colors: mode, pal: &DARK };
            let b = render(&v, g, BOX_W, box_height(&v));
            for y in 0..b.area.height {
                for x in 0..b.area.width {
                    assert_eq!(b[(x, y)].bg, bg, "{mode:?} cell {x},{y} has no background");
                }
            }
            // Text and bars use the mapped colours too.
            assert_eq!(b[(2, 1)].fg, mode.map(DARK.text));
        }
    }

    #[test]
    fn signed_out_draws_the_border_in_the_accent_and_leaves_the_text() {
        let accent = Color::Rgb(ACCENT.0, ACCENT.1, ACCENT.2);
        let v = ViewModel::Message(MSG_SIGNED_OUT.into());
        let mut t = Terminal::new(TestBackend::new(BOX_W, 4)).unwrap();
        t.draw(|f| draw(f, f.area(), &v, U, true)).unwrap();
        let b = t.backend().buffer();
        for x in 0..BOX_W {
            if b[(x, 3)].symbol() != " " {
                assert_eq!(b[(x, 3)].fg, accent, "bottom border at {x}");
            }
        }
        assert_eq!(b[(0, 1)].fg, accent);
        assert_eq!(b[(BOX_W - 1, 2)].fg, accent);
        // The message keeps the text colour.
        let c = (0..BOX_W).find(|&x| b[(x, 1)].symbol() == "S").unwrap();
        assert_eq!(b[(c, 1)].fg, Color::Rgb(DARK.text.0, DARK.text.1, DARK.text.2));
        // Without attention the border is the dim colour.
        assert_eq!(render(&v, U, BOX_W, 4)[(0, 1)].fg, Color::Rgb(DARK.dim.0, DARK.dim.1, DARK.dim.2));
    }

    #[test]
    fn accent_border_maps_to_the_terminal_depth() {
        let v = ViewModel::Message(MSG_SIGNED_OUT.into());
        for mode in [ColorMode::True, ColorMode::Indexed, ColorMode::Basic] {
            let g = Glyphs { unicode: true, colors: mode, pal: &DARK };
            let mut t = Terminal::new(TestBackend::new(BOX_W, 4)).unwrap();
            t.draw(|f| draw(f, f.area(), &v, g, true)).unwrap();
            assert_eq!(t.backend().buffer()[(0, 1)].fg, mode.map(ACCENT), "{mode:?}");
        }
    }

    #[test]
    fn the_light_palette_paints_a_light_box_at_every_depth() {
        let v = data(false, 39.0);
        for (mode, bg, fg) in [
            (ColorMode::True, Color::Rgb(0xF7, 0xF7, 0xF5), Color::Rgb(0x1F, 0x1F, 0x1E)),
            (ColorMode::Indexed, ColorMode::Indexed.map(LIGHT.bg), ColorMode::Indexed.map(LIGHT.text)),
            (ColorMode::Basic, Color::White, Color::Black),
        ] {
            let g = Glyphs { unicode: true, colors: mode, pal: &LIGHT };
            let b = render(&v, g, BOX_W, box_height(&v));
            for y in 0..b.area.height {
                for x in 0..b.area.width {
                    assert_eq!(b[(x, y)].bg, bg, "{mode:?} cell {x},{y}");
                }
            }
            assert_eq!(b[(2, 1)].fg, fg, "{mode:?} text");
            // Bars use the light palette's green.
            let c = (0..BOX_W).find(|&x| b[(x, 1)].symbol() == "█").unwrap();
            assert_eq!(b[(c, 1)].fg, mode.map(LIGHT.green), "{mode:?} bar");
        }
    }

    #[test]
    fn glyph_detection() {
        assert!(Glyphs::from_vars(&[Some("en_US.UTF-8")]).unicode);
        assert!(Glyphs::from_vars(&[None, Some("C.utf8")]).unicode);
        assert!(!Glyphs::from_vars(&[Some("C"), None]).unicode);
        assert!(!Glyphs::from_vars(&[None, None, None]).unicode);
    }
}
