// SPDX-License-Identifier: GPL-3.0-or-later
//! The About overlay: the shared About text, and an update check that runs only when `u`
//! is pressed. The check is blocking HTTP, so it runs on a worker thread and the loop
//! polls a channel; closing the overlay drops the receiver and with it any late result.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use ratatui::{
    layout::Rect,
    style::Style,
    widgets::{Block, Clear},
    Frame,
};
use usage_core::about::about_text;
use usage_core::update::UpdateStatus;

use super::render::Glyphs;

/// Preferred overlay width in columns.
const WIDTH: u16 = 80;

enum Check {
    Idle,
    Running(Receiver<UpdateStatus>),
    Done(UpdateStatus),
}

pub struct AboutBox {
    check: Check,
}

impl Default for AboutBox {
    fn default() -> Self {
        Self::new()
    }
}

impl AboutBox {
    pub fn new() -> AboutBox {
        AboutBox { check: Check::Idle }
    }

    pub fn is_checking(&self) -> bool {
        matches!(self.check, Check::Running(_))
    }

    /// Run `check` on a worker thread, unless one is already running.
    pub fn start_check(&mut self, check: impl FnOnce() -> UpdateStatus + Send + 'static) {
        if self.is_checking() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check()); // the overlay may be gone by now
        });
        self.check = Check::Running(rx);
    }

    /// Take a finished check's result; true if what is shown changed.
    pub fn poll(&mut self) -> bool {
        let Check::Running(rx) = &self.check else { return false };
        match rx.try_recv() {
            Ok(status) => self.check = Check::Done(status),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.check = Check::Done(UpdateStatus::Failed("the check stopped unexpectedly".into()))
            }
        }
        true
    }

    /// The overlay's text lines for a content width and a height limit, each with whether
    /// it is a hint (drawn dim). When they do not fit, the disclaimer and licence go
    /// first, then the blank separator, then the top lines; the check status, the release
    /// URL and the close hint always stay.
    fn lines(&self, width: usize, max: usize) -> Vec<(String, bool)> {
        let wrapped = |s: &str, dim: bool| -> Vec<(String, bool)> {
            wrap(s, width).into_iter().map(|l| (l, dim)).collect()
        };
        let text = about_text();
        let mut src = text.lines();
        let mut top: Vec<(String, bool)> = src.by_ref().take(2).flat_map(|l| wrapped(l, false)).collect();
        let middle: Vec<(String, bool)> = src.flat_map(|l| wrapped(l, false)).collect();
        let mut bottom = wrapped("", false);
        bottom.extend(wrapped("u  check for updates", true));
        match &self.check {
            Check::Idle => {}
            Check::Running(_) => bottom.extend(wrapped("Checking…", false)),
            Check::Done(status) => {
                bottom.extend(wrapped(&status.message(), false));
                if matches!(status, UpdateStatus::Available { .. }) {
                    bottom.extend(wrapped(status.url(), false));
                }
            }
        }
        bottom.extend(wrapped("Esc  close", true));

        let mut out = top.clone();
        out.extend(middle.iter().cloned());
        out.extend(bottom.iter().cloned());
        if out.len() > max {
            // Without the middle, then without the separator.
            bottom.remove(0);
            let mut squeezed = vec![(String::new(), false)];
            squeezed.extend(bottom.iter().cloned());
            out = top.clone();
            out.extend(squeezed);
            if out.len() > max {
                out = top.clone();
                out.extend(bottom.iter().cloned());
            }
            if out.len() > max {
                let drop = (out.len() - max).min(top.len());
                top.drain(top.len() - drop..);
                out = top;
                out.extend(bottom);
            }
        }
        out
    }

    /// Draw centred in the frame; clipped (never panics) when the terminal is tiny.
    pub fn draw(&self, f: &mut Frame, g: Glyphs) {
        let term = f.area();
        let w = WIDTH.min(term.width);
        if w < 5 || term.height < 3 {
            return;
        }
        let lines = self.lines(w as usize - 4, term.height as usize - 2);
        let h = (lines.len() as u16 + 2).min(term.height);
        let rect = Rect::new(term.x + (term.width - w) / 2, term.y + (term.height - h) / 2, w, h);
        f.render_widget(Clear, rect);
        let pal = g.pal;
        let block = Block::bordered()
            .border_set(g.border())
            .style(Style::new().bg(g.color(pal.bg)))
            .border_style(Style::new().fg(g.color(pal.dim)))
            .title(" About ")
            .title_style(Style::new().fg(g.color(pal.text)));
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let buf = f.buffer_mut();
        for (i, (line, dim)) in lines.iter().take(inner.height as usize).enumerate() {
            let style = Style::new().fg(g.color(if *dim { pal.dim } else { pal.text }));
            buf.set_stringn(inner.x + 1, inner.y + i as u16, g.text(line), inner.width.saturating_sub(2) as usize, style);
        }
    }
}

/// Word-wrap `s` to `width` columns (by characters); a word longer than the width, such
/// as a URL, is split. An empty line stays one empty line.
fn wrap(s: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }
    if s.is_empty() {
        return vec![String::new()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    // Single spaces separate words, so the double space in "u  check" survives.
    for word in s.split(' ') {
        let mut word: Vec<char> = word.chars().collect();
        let n = cur.chars().count();
        if n > 0 && n + 1 + word.len() <= width {
            cur.push(' ');
            cur.extend(word);
            continue;
        }
        if n > 0 {
            out.push(std::mem::take(&mut cur));
        }
        while word.len() > width {
            out.push(word.drain(..width).collect());
        }
        cur = word.into_iter().collect();
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::color::ColorMode;
    use ratatui::{backend::TestBackend, Terminal};
    use std::time::{Duration, Instant};
    use usage_core::about::{REPO_URL, VERSION};
    use usage_core::layout::DARK;

    const G: Glyphs = Glyphs { unicode: true, colors: ColorMode::True, pal: &DARK };

    fn screen(a: &AboutBox, w: u16, h: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| a.draw(f, G)).unwrap();
        let b = t.backend().buffer();
        (0..h).map(|y| (0..w).map(|x| b[(x, y)].symbol().to_string()).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    fn wait(a: &mut AboutBox) {
        let end = Instant::now() + Duration::from_secs(5);
        while !a.poll() {
            assert!(Instant::now() < end, "no result");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn wrap_cases() {
        assert_eq!(wrap("", 10), vec![""]);
        assert_eq!(wrap("aa bb cc", 5), vec!["aa bb", "cc"]);
        assert_eq!(wrap("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert_eq!(wrap("x abcdefgh", 3), vec!["x", "abc", "def", "gh"]);
        assert!(wrap("anything", 0).is_empty());
    }

    #[test]
    fn shows_the_text_and_the_keys() {
        let s = screen(&AboutBox::new(), 80, 24);
        for want in ["About", "Claude Usage Widget", VERSION, REPO_URL, "u  check for updates", "Esc  close", "GNU General Public License"] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
        assert!(!s.contains("Checking"));
    }

    #[test]
    fn check_runs_off_thread_then_shows_the_message() {
        let (go, wait_for_go) = mpsc::channel::<()>();
        let mut a = AboutBox::new();
        a.start_check(move || {
            wait_for_go.recv().unwrap();
            UpdateStatus::UpToDate("0.1.1".into())
        });
        assert!(a.is_checking());
        assert!(!a.poll(), "the worker is blocked, so nothing is ready");
        assert!(screen(&a, 80, 24).contains("Checking…"));
        go.send(()).unwrap();
        wait(&mut a);
        let s = screen(&a, 80, 24);
        assert!(s.contains("You're up to date (v0.1.1)."), "{s}");
        assert!(!s.contains("Checking"));
        assert!(!a.is_checking());
    }

    #[test]
    fn an_available_update_shows_its_release_url_as_text() {
        let mut a = AboutBox::new();
        let url = format!("{REPO_URL}/releases/tag/v9.9.9");
        let u = url.clone();
        a.start_check(move || UpdateStatus::Available { version: "9.9.9".into(), url: u });
        wait(&mut a);
        let s = screen(&a, 120, 24);
        assert!(s.contains("Version 9.9.9 is available."), "{s}");
        assert!(s.contains(&url), "{s}");
        // A failure shows its reason and no URL line.
        a.start_check(|| UpdateStatus::Failed("offline".into()));
        wait(&mut a);
        let s = screen(&a, 120, 24);
        assert!(s.contains("Couldn't check for updates: offline") && !s.contains("releases/tag"), "{s}");
    }

    #[test]
    fn a_second_start_while_running_is_ignored() {
        let (go, wait_for_go) = mpsc::channel::<()>();
        let mut a = AboutBox::new();
        a.start_check(move || {
            wait_for_go.recv().unwrap();
            UpdateStatus::UpToDate("1".into())
        });
        a.start_check(|| UpdateStatus::Failed("second".into()));
        go.send(()).unwrap();
        wait(&mut a);
        assert!(screen(&a, 80, 24).contains("up to date"));
    }

    #[test]
    fn closing_while_the_check_runs_drops_the_result() {
        let (go, wait_for_go) = mpsc::channel::<()>();
        let (done, finished) = mpsc::channel::<()>();
        let mut a = AboutBox::new();
        a.start_check(move || {
            wait_for_go.recv().unwrap();
            let _ = done.send(());
            UpdateStatus::UpToDate("1".into())
        });
        drop(a); // Esc
        go.send(()).unwrap();
        // The worker still ends cleanly (its send just fails); nothing panics.
        finished.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn a_dead_worker_is_reported_not_waited_on_forever() {
        let mut a = AboutBox::new();
        a.start_check(|| panic!("worker bug"));
        wait(&mut a);
        assert!(screen(&a, 80, 24).contains("Couldn't check for updates"));
    }

    #[test]
    fn a_short_terminal_drops_the_licence_not_the_result() {
        let mut a = AboutBox::new();
        let url = format!("{REPO_URL}/releases/tag/v9.9.9");
        let u = url.clone();
        a.start_check(move || UpdateStatus::Available { version: "9.9.9".into(), url: u });
        wait(&mut a);
        let tall = screen(&a, 120, 30);
        assert!(tall.contains("GNU General Public License"));
        for h in [8, 10] {
            let s = screen(&a, 120, h);
            for want in ["Version 9.9.9 is available.", url.as_str(), "Esc  close", "check for updates"] {
                assert!(s.contains(want), "{h} rows: missing {want:?} in\n{s}");
            }
            assert!(!s.contains("GNU General Public License"), "{h} rows:\n{s}");
        }
        // Narrow and short: the hint and the result still show.
        let s = screen(&a, 30, 12);
        assert!(s.contains("Esc  close") && s.contains("available"), "{s}");
        // Idle, short: name and hints.
        let s = screen(&AboutBox::new(), 120, 8);
        assert!(s.contains("Claude Usage Widget") && s.contains("Esc  close"), "{s}");
    }

    #[test]
    fn narrow_and_tiny_terminals_do_not_panic_and_wrap() {
        let mut a = AboutBox::new();
        a.start_check(|| UpdateStatus::Available { version: "9.9.9".into(), url: format!("{REPO_URL}/releases/tag/v9.9.9") });
        wait(&mut a);
        for (w, h) in [(0, 0), (1, 1), (4, 4), (5, 3), (10, 2), (20, 6), (30, 30), (44, 5), (100, 100)] {
            screen(&a, w, h);
            screen(&AboutBox::new(), w, h);
        }
        let s = screen(&a, 30, 30);
        assert!(s.contains("Esc  close"), "{s}");
        assert!(s.lines().all(|l| l.chars().count() <= 30));
        // ASCII terminals get ASCII.
        let g = Glyphs { unicode: false, ..G };
        let mut t = Terminal::new(TestBackend::new(60, 20)).unwrap();
        t.draw(|f| AboutBox::new().draw(f, g)).unwrap();
        let b = t.backend().buffer();
        assert!((0..20).all(|y| (0..60).all(|x| b[(x, y)].symbol().is_ascii())));
    }
}
