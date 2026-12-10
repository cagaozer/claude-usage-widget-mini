// SPDX-License-Identifier: GPL-3.0-or-later
//! Paints the widget with Cairo and Pango, using the same layout and colors as Windows
//! and macOS (`usage_core::layout`). Coordinates are logical pixels with y growing
//! downwards, so the numbers match the other platforms one-to-one; GTK scales them.

use gtk::{cairo, pango};
use usage_core::layout::{Palette, Rgb, CLOSE, COL_BAR, COL_LABEL, COL_PCT, COL_REMAIN, NOTE_H, PAD, ROW_H, W};
use usage_core::view::{Status, ViewModel};

/// The widget's font: the desktop's UI font (Ubuntu or Cantarell), else the default
/// sans. 9 pt is 12 px at Pango's 96 DPI, the size the other platforms use.
pub const FONT: &str = "Ubuntu, Cantarell, Sans 9";

/// Corner radius of the panel (the window itself is transparent around it).
pub const RADIUS: f64 = 8.0;

/// A pixel-space rectangle `(left, top, width, height)`.
pub type Box4 = (f64, f64, f64, f64);

/// The close (✕) box, in widget coordinates. Matches the other platforms' hit area.
pub fn close_rect() -> Box4 {
    ((W - CLOSE - 4) as f64, 4.0, CLOSE as f64, CLOSE as f64)
}

/// Whether the point is inside the ✕ box.
pub fn on_close(x: f64, y: f64) -> bool {
    let (l, t, w, h) = close_rect();
    x >= l && x < l + w && y >= t && y < t + h
}

/// Smallest size, in points, a cell's text is shrunk to before it is cut with an ellipsis.
const MIN_PT: f64 = 7.0;

fn font(bold: bool) -> pango::FontDescription {
    font_in(FONT, bold)
}

fn font_in(desc: &str, bold: bool) -> pango::FontDescription {
    let mut f = pango::FontDescription::from_string(desc);
    if bold {
        f.set_weight(pango::Weight::Bold);
    }
    f
}

/// A layout of `s` in font `f`, shrunk in half-point steps (down to `MIN_PT`) until it
/// fits `max_w` pixels. The columns are sized for Ubuntu and Cantarell; wider fallback
/// fonts (DejaVu Sans on many distros) would otherwise cut labels like "Sonnet wk".
fn fitted(cr: &cairo::Context, s: &str, mut f: pango::FontDescription, max_w: f64) -> pango::Layout {
    let layout = pangocairo::functions::create_layout(cr);
    layout.set_text(s);
    let mut pt = f.size() as f64 / pango::SCALE as f64;
    loop {
        layout.set_font_description(Some(&f));
        if layout.pixel_size().0 as f64 <= max_w || pt <= MIN_PT {
            return layout;
        }
        pt = (pt - 0.5).max(MIN_PT);
        f.set_size((pt * pango::SCALE as f64) as i32);
    }
}

/// Width in pixels of `s` as a cell `max_w` wide would draw it.
#[cfg(test)]
fn fitted_width(cr: &cairo::Context, s: &str, f: pango::FontDescription, max_w: i32) -> i32 {
    fitted(cr, s, f, max_w as f64).pixel_size().0
}

fn set_color(cr: &cairo::Context, c: Rgb) {
    cr.set_source_rgb(c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0);
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Right,
    Center,
}

/// One line of text in the horizontal span `left..right`, vertically centered in
/// `top..top + height`; too-long text is cut with an ellipsis.
#[allow(clippy::too_many_arguments)] // one call per text cell, mirroring the other platforms
fn line(cr: &cairo::Context, s: &str, bold: bool, c: Rgb, (left, right): (f64, f64), top: f64, height: f64, align: Align) {
    let layout = fitted(cr, s, font(bold), right - left);
    layout.set_ellipsize(pango::EllipsizeMode::End);
    layout.set_width(((right - left) * pango::SCALE as f64) as i32);
    let (tw, th) = layout.pixel_size();
    let x = match align {
        Align::Left => left,
        Align::Right => right - tw as f64,
        Align::Center => left + (right - left - tw as f64) / 2.0,
    };
    set_color(cr, c);
    cr.move_to(x, top + (height - th as f64) / 2.0);
    pangocairo::functions::show_layout(cr, &layout);
}

fn span(c: (i32, i32)) -> (f64, f64) {
    (c.0 as f64, c.1 as f64)
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

fn fill_rect(cr: &cairo::Context, c: Rgb, x: f64, y: f64, w: f64, h: f64) {
    set_color(cr, c);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();
}

/// Width in pixels of the call-to-action border.
const BORDER: f64 = 2.0;

/// How the panel is drawn besides what it shows.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub palette: &'a Palette,
    /// Draw the accent border (signed out).
    pub attention: bool,
    /// False when there is no compositor to make the corners transparent: the panel is
    /// then a plain rectangle.
    pub rounded: bool,
}

/// Paint the whole widget for `v`, `height` logical pixels tall.
pub fn paint(cr: &cairo::Context, v: &ViewModel, height: f64, look: Look) {
    let Look { palette: pal, attention, rounded } = look;
    let radius = if rounded { RADIUS } else { 0.0 };
    let w = W as f64;

    // Start from a clear surface, then a rounded dark background: the window is
    // transparent (RGBA visual), so the corners are too.
    cr.save().ok();
    cr.set_operator(cairo::Operator::Source);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
    let _ = cr.paint();
    cr.restore().ok();
    set_color(cr, pal.bg);
    rounded_rect(cr, 0.0, 0.0, w, height, radius);
    let _ = cr.fill();
    if attention {
        // A border inside the panel's edge: the stroke is centred on a path inset by half its width.
        set_color(cr, pal.accent);
        cr.set_line_width(BORDER);
        let half = BORDER / 2.0;
        rounded_rect(cr, half, half, w - BORDER, height - BORDER, (radius - half).max(0.0));
        let _ = cr.stroke();
    }

    let (cl, ct, cw, ch) = close_rect();
    line(cr, "✕", false, pal.dim, (cl, cl + cw), ct, ch, Align::Center);

    match v {
        ViewModel::Message(m) => {
            let (left, right) = (PAD as f64, (W - CLOSE - 8) as f64);
            let layout = pangocairo::functions::create_layout(cr);
            layout.set_font_description(Some(&font(false)));
            layout.set_text(m);
            layout.set_width(((right - left) * pango::SCALE as f64) as i32);
            layout.set_wrap(pango::WrapMode::WordChar);
            layout.set_ellipsize(pango::EllipsizeMode::End);
            // Room for two lines (content_height gives messages two rows); beyond that, cut.
            layout.set_height(-2);
            let th = layout.pixel_size().1 as f64;
            set_color(cr, pal.text);
            cr.move_to(left, (height - th) / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        ViewModel::Rows { rows, status, note } => {
            let stale = *status == Status::Stale;
            let text = if stale { pal.dim } else { pal.text };
            for (i, row) in rows.iter().enumerate() {
                let top = (PAD + ROW_H * i as i32) as f64;
                let h = ROW_H as f64;
                line(cr, &row.label, true, text, span(COL_LABEL), top, h, Align::Left);

                // Bar: a 6 px track, filled up to the usage fraction.
                let (bl, br) = span(COL_BAR);
                let mid = top + h / 2.0;
                fill_rect(cr, pal.track, bl, mid - 3.0, br - bl, 6.0);
                let filled = ((br - bl) * row.fill).round();
                if filled > 0.0 {
                    fill_rect(cr, pal.level(row.level, stale), bl, mid - 3.0, filled, 6.0);
                }

                line(cr, &row.pct_text, false, text, span(COL_PCT), top, h, Align::Right);
                line(cr, &row.remaining, false, pal.dim, span(COL_REMAIN), top, h, Align::Left);
            }
            if let Some(n) = note {
                let top = (PAD + ROW_H * rows.len() as i32) as f64;
                line(cr, n, false, pal.dim, (PAD as f64, w - PAD as f64), top, NOTE_H as f64, Align::Left);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use usage_core::layout::{content_height, ACCENT, DARK, LIGHT};
    use usage_core::usage::{Limits, Window};
    use usage_core::view::{build_view, AppState};

    /// Cairo and Pango need no display; this is the same context a window would give.
    fn surface(h: i32) -> (cairo::ImageSurface, cairo::Context) {
        let s = cairo::ImageSurface::create(cairo::Format::ARgb32, W, h).unwrap();
        let cr = cairo::Context::new(&s).unwrap();
        (s, cr)
    }

    /// The longest strings fit their columns in the widget's font and in the wide
    /// fallback fonts other distros (and the CI runner) resolve "Sans" to.
    #[test]
    fn columns_fit_longest_strings() {
        let (_s, cr) = surface(40);
        let width = |c: (i32, i32)| c.1 - c.0;
        for desc in [FONT, "DejaVu Sans 9", "Noto Sans 9", "Liberation Sans 9"] {
            for s in ["Session", "Weekly", "Opus wk", "Sonnet wk"] {
                let w = fitted_width(&cr, s, font_in(desc, true), width(COL_LABEL));
                assert!(w <= width(COL_LABEL), "label {s:?} clipped in {desc}");
            }
            for s in ["resetting…", "23h 59m", "6d 23h", "59m"] {
                let w = fitted_width(&cr, s, font_in(desc, false), width(COL_REMAIN));
                assert!(w <= width(COL_REMAIN), "countdown {s:?} clipped in {desc}");
            }
            for s in ["100%", "130%"] {
                let w = fitted_width(&cr, s, font_in(desc, false), width(COL_PCT));
                assert!(w <= width(COL_PCT), "percent {s:?} clipped in {desc}");
            }
        }
        // Columns don't overlap each other or the close button, and fit the window.
        assert!(COL_LABEL.1 <= COL_BAR.0 && COL_BAR.1 <= COL_PCT.0 && COL_PCT.1 <= COL_REMAIN.0);
        assert!(COL_REMAIN.1 <= W - CLOSE - 4);
    }

    /// The (r, g, b) of the pixel at (x, y).
    fn pixel(s: &mut cairo::ImageSurface, x: i32, y: i32) -> (u8, u8, u8, u8) {
        s.flush();
        let stride = s.stride() as usize;
        let data = s.data().unwrap();
        let i = y as usize * stride + x as usize * 4;
        (data[i + 2], data[i + 1], data[i], data[i + 3]) // ARGB32 little endian: B G R A
    }

    fn close(a: u8, b: u8) -> bool {
        (a as i32 - b as i32).abs() <= 2
    }

    fn look(p: &Palette) -> Look<'_> {
        Look { palette: p, attention: false, rounded: true }
    }

    fn rows_view() -> ViewModel {
        let win = |u| Window { utilization: u, resets_at: None };
        let limits = Limits { session: win(60.0), weekly: win(10.0), extra: vec![] };
        build_view(&AppState::Data { limits, stale: false }, Utc::now())
    }

    #[test]
    fn paint_smoke() {
        let view = rows_view();
        let h = content_height(&view);
        let (mut s, cr) = surface(h);
        paint(&cr, &view, h as f64, look(&DARK));
        drop(cr);

        // The middle of the filled part of the session bar (60% of 48 px) is the green level color.
        let (r, g, b, _) = pixel(&mut s, COL_BAR.0 + 10, PAD + ROW_H / 2);
        let green = DARK.green;
        assert!(close(r, green.0) && close(g, green.1) && close(b, green.2), "bar pixel {r},{g},{b}");

        // Plain background between the rows and the window edge.
        let (r, g, b, a) = pixel(&mut s, W / 2, h - 3);
        assert_eq!((r, g, b, a), (DARK.bg.0, DARK.bg.1, DARK.bg.2, 255));

        // Rounded corners stay transparent.
        assert_eq!(pixel(&mut s, 0, 0).3, 0);
    }

    #[test]
    fn the_palette_decides_the_colors() {
        let view = rows_view();
        let h = content_height(&view);
        for p in [&DARK, &LIGHT] {
            let (mut s, cr) = surface(h);
            paint(&cr, &view, h as f64, look(p));
            drop(cr);
            assert_eq!(pixel(&mut s, W / 2, h - 3), (p.bg.0, p.bg.1, p.bg.2, 255));
            // The unfilled part of the first bar is the track color.
            let (r, g, b, _) = pixel(&mut s, COL_BAR.1 - 4, PAD + ROW_H / 2);
            assert!(close(r, p.track.0) && close(g, p.track.1) && close(b, p.track.2), "track {r},{g},{b}");
        }
    }

    #[test]
    fn without_a_compositor_the_corners_are_square() {
        let view = ViewModel::Message("x".into());
        let h = content_height(&view);
        let (mut s, cr) = surface(h);
        paint(&cr, &view, h as f64, Look { rounded: false, ..look(&DARK) });
        drop(cr);
        assert_eq!(pixel(&mut s, 0, 0), (DARK.bg.0, DARK.bg.1, DARK.bg.2, 255));
        assert_eq!(pixel(&mut s, W - 1, h - 1).3, 255);
    }

    fn is_accent(p: (u8, u8, u8, u8)) -> bool {
        close(p.0, ACCENT.0) && close(p.1, ACCENT.1) && close(p.2, ACCENT.2) && p.3 == 255
    }

    #[test]
    fn attention_draws_a_two_pixel_accent_border() {
        let view = ViewModel::Message("Signed out".into());
        let h = content_height(&view);
        for (p, rounded) in [(&DARK, true), (&LIGHT, true), (&DARK, false), (&LIGHT, false)] {
            let (mut s, cr) = surface(h);
            paint(&cr, &view, h as f64, Look { palette: p, attention: true, rounded });
            drop(cr);
            // Both border pixels on every side, away from the corners; then the plain background.
            for d in [0, 1] {
                assert!(is_accent(pixel(&mut s, W / 2, d)), "top {d}");
                assert!(is_accent(pixel(&mut s, W / 2, h - 1 - d)), "bottom {d}");
                assert!(is_accent(pixel(&mut s, d, h / 2)), "left {d}");
                assert!(is_accent(pixel(&mut s, W - 1 - d, h / 2)), "right {d}");
            }
            assert_eq!(pixel(&mut s, W / 2, 2), (p.bg.0, p.bg.1, p.bg.2, 255), "inside the border");
            if !rounded {
                assert!(is_accent(pixel(&mut s, 0, 0)), "square corner");
            } else {
                assert_eq!(pixel(&mut s, 0, 0).3, 0, "rounded corner stays clear");
            }
        }
    }

    #[test]
    fn no_border_without_attention() {
        let view = ViewModel::Message("x".into());
        let h = content_height(&view);
        let (mut s, cr) = surface(h);
        paint(&cr, &view, h as f64, look(&DARK));
        drop(cr);
        assert_eq!(pixel(&mut s, W / 2, 0), (DARK.bg.0, DARK.bg.1, DARK.bg.2, 255));
    }

    /// Whether any pixel in the message area is (close to) `c`.
    fn has_color(s: &mut cairo::ImageSurface, h: i32, c: Rgb, tol: i32) -> bool {
        let near = |a: u8, b: u8| (a as i32 - b as i32).abs() <= tol;
        (3..h - 3).any(|y| (3..W - 3).any(|x| {
            let p = pixel(s, x, y);
            near(p.0, c.0) && near(p.1, c.1) && near(p.2, c.2)
        }))
    }

    #[test]
    fn the_message_stays_in_the_text_color_in_both_themes() {
        // The accent is too faint on the light background to carry text: only the border uses it.
        let view = ViewModel::Message("Signed out - click to sign in".into());
        let h = content_height(&view);
        for p in [&DARK, &LIGHT] {
            let (mut s, cr) = surface(h);
            paint(&cr, &view, h as f64, Look { attention: true, ..look(p) });
            drop(cr);
            assert!(has_color(&mut s, h, p.text, 70), "text colour missing");
            assert!(!has_color(&mut s, h, ACCENT, 2), "accent used inside the panel");
        }
    }
}
