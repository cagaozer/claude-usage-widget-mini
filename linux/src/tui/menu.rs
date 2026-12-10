// SPDX-License-Identifier: GPL-3.0-or-later
//! The console menu: the core menu flattened into one list a keyboard can walk. Submenus
//! become a header line followed by indented items; Opacity is dropped (a terminal cannot
//! be made translucent from inside).

use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Clear, Paragraph},
    Frame,
};
use usage_core::menu::{menu_action, Action, MenuEntry, MenuSnapshot, ID_OPACITY};
use usage_core::settings::OPACITY_CHOICES;

use super::render::Glyphs;

/// One line of the console menu. Headers have no id and cannot be chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleItem {
    pub id: Option<usize>,
    pub label: String,
    pub checked: bool,
    pub enabled: bool,
    pub indent: bool,
}

impl ConsoleItem {
    fn selectable(&self) -> bool {
        self.id.is_some() && self.enabled
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleMenu {
    pub entries: Vec<ConsoleItem>,
    pub selected: usize,
    pub snap: MenuSnapshot,
}

impl ConsoleMenu {
    pub fn from_core(entries: Vec<MenuEntry>, snap: MenuSnapshot) -> ConsoleMenu {
        let is_opacity = |id: usize| (ID_OPACITY..ID_OPACITY + OPACITY_CHOICES.len()).contains(&id);
        let mut out = Vec::new();
        for e in entries {
            match e {
                MenuEntry::Separator => {}
                MenuEntry::Item(i) => out.push(ConsoleItem {
                    id: Some(i.id),
                    label: i.label,
                    checked: i.checked,
                    enabled: i.enabled,
                    indent: false,
                }),
                MenuEntry::Submenu(_, items) if items.iter().any(|i| is_opacity(i.id)) => {}
                MenuEntry::Submenu(title, items) => {
                    out.push(ConsoleItem { id: None, label: title, checked: false, enabled: false, indent: false });
                    out.extend(items.into_iter().map(|i| ConsoleItem {
                        id: Some(i.id),
                        label: i.label,
                        checked: i.checked,
                        enabled: i.enabled,
                        indent: true,
                    }));
                }
            }
        }
        let selected = out.iter().position(ConsoleItem::selectable).unwrap_or(0);
        ConsoleMenu { entries: out, selected, snap }
    }

    /// Move to the next selectable line (wrapping), skipping headers and disabled items.
    pub fn down(&mut self) {
        self.step(1);
    }

    pub fn up(&mut self) {
        self.step(-1);
    }

    fn step(&mut self, dir: isize) {
        let n = self.entries.len() as isize;
        for k in 1..=n {
            let i = (self.selected as isize + dir * k).rem_euclid(n) as usize;
            if self.entries[i].selectable() {
                self.selected = i;
                return;
            }
        }
    }

    /// Select line `i` if it can be chosen.
    pub fn select(&mut self, i: usize) -> bool {
        let ok = self.entries.get(i).is_some_and(ConsoleItem::selectable);
        if ok {
            self.selected = i;
        }
        ok
    }

    /// What choosing the highlighted line does.
    pub fn chosen(&self) -> Action {
        match self.entries.get(self.selected) {
            Some(i) if i.selectable() => menu_action(i.id.unwrap_or(0), &self.snap),
            _ => Action::None,
        }
    }

    /// The menu's rectangle inside `term`, next to `anchor` (the usage box): under it when
    /// there is room, else above, else clamped to the terminal.
    pub fn rect(&self, term: Rect, anchor: Rect, g: Glyphs) -> Rect {
        let w = self.entries.iter().map(|e| line_text(e, g).chars().count()).max().unwrap_or(0) as u16 + 4;
        let w = w.min(term.width);
        let h = (self.entries.len() as u16 + 2).min(term.height);
        let x = anchor.x.min(term.width.saturating_sub(w));
        let below = anchor.bottom();
        let y = if below + h <= term.height {
            below
        } else if anchor.y >= h {
            anchor.y - h
        } else {
            term.height.saturating_sub(h)
        };
        Rect::new(x, y, w, h)
    }

    /// First visible line when only `visible` fit.
    fn top(&self, visible: usize) -> usize {
        (self.selected + 1).saturating_sub(visible)
    }

    /// The line under terminal cell (x, y) of a menu drawn in `rect`.
    pub fn line_at(&self, rect: Rect, x: u16, y: u16) -> Option<usize> {
        let inner = Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), rect.height.saturating_sub(2));
        if x < inner.x || x >= inner.right() || y < inner.y || y >= inner.bottom() {
            return None;
        }
        let i = self.top(inner.height as usize) + (y - inner.y) as usize;
        (i < self.entries.len()).then_some(i)
    }

    pub fn draw(&self, f: &mut Frame, rect: Rect, g: Glyphs) {
        let rect = rect.intersection(f.area());
        if rect.is_empty() {
            return;
        }
        f.render_widget(Clear, rect);
        let rgb = |c| g.color(c);
        let (bg, dim, text) = (g.pal.bg, g.pal.dim, g.pal.text);
        let block = Block::bordered()
            .border_set(if g.unicode { ratatui::symbols::border::ROUNDED } else { ratatui::symbols::border::PLAIN })
            .style(Style::new().bg(rgb(bg)))
            .border_style(Style::new().fg(rgb(dim)));
        let inner = block.inner(rect);
        f.render_widget(block, rect);
        let top = self.top(inner.height as usize);
        let lines: Vec<Line> = self
            .entries
            .iter()
            .enumerate()
            .skip(top)
            .take(inner.height as usize)
            .map(|(i, e)| {
                let style = if i == self.selected {
                    Style::new().fg(rgb(text)).add_modifier(Modifier::REVERSED)
                } else if e.selectable() {
                    Style::new().fg(rgb(text))
                } else {
                    Style::new().fg(rgb(dim))
                };
                Line::styled(line_text(e, g), style)
            })
            .collect();
        f.render_widget(Paragraph::new(lines), inner);
    }
}

fn line_text(e: &ConsoleItem, g: Glyphs) -> String {
    let mark = if e.checked {
        if g.unicode { "✓" } else { "*" }
    } else {
        " "
    };
    if e.indent {
        format!("  {mark} {}", e.label)
    } else {
        format!(" {}", e.label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use usage_core::controller::Controller;
    use usage_core::menu::{build_menu, ID_INTERVAL};
    use usage_core::session::{Session, SessionStore};
    use usage_core::settings::Settings;

    struct NoStore;
    impl SessionStore for NoStore {
        fn load(&self) -> Option<Session> {
            None
        }
        fn save(&self, _: &Session) -> std::io::Result<()> {
            Ok(())
        }
        fn clear(&self) {}
    }

    fn menu() -> (tempfile::TempDir, ConsoleMenu) {
        let dir = tempfile::tempdir().unwrap();
        let ctl = Controller::new(dir.path().to_path_buf(), Settings::default(), Box::new(NoStore), Arc::new(|_, _| {}));
        let (e, s) = build_menu(&ctl);
        (dir, ConsoleMenu::from_core(e, s))
    }

    #[test]
    fn menu_drops_opacity() {
        let (_d, m) = menu();
        assert!(m.entries.iter().all(|i| i.label != "Opacity"));
        assert!(m
            .entries
            .iter()
            .all(|i| !i.id.is_some_and(|id| (ID_OPACITY..ID_OPACITY + OPACITY_CHOICES.len()).contains(&id))));
        assert!(m.entries.iter().any(|i| i.label == "Refresh every" && i.id.is_none()));
    }

    #[test]
    fn menu_navigation_skips_headers() {
        let (_d, mut m) = menu();
        // Signed out: "Refresh now" is disabled, so the first selectable line is "30 s".
        assert_eq!(m.entries[m.selected].label, "30 s");
        for _ in 0..m.entries.len() * 2 {
            m.down();
            assert!(m.entries[m.selected].selectable());
            m.up();
            m.up();
            assert!(m.entries[m.selected].selectable());
        }
        // From the last line, down wraps to the first selectable one.
        m.selected = m.entries.len() - 1;
        m.down();
        assert_eq!(m.entries[m.selected].label, "30 s");
        m.up();
        assert_eq!(m.entries[m.selected].label, "Quit");

        let two_min = m.entries.iter().position(|i| i.id == Some(ID_INTERVAL + 2)).unwrap();
        assert_eq!(m.entries[two_min].label, "2 min");
        assert!(m.select(two_min));
        assert_eq!(m.chosen(), Action::Interval(120));
        assert!(!m.select(0 /* "Refresh now" is disabled */));
    }

    #[test]
    fn menu_is_painted_on_the_dark_background() {
        use crate::tui::color::ColorMode;
        let (_d, m) = menu();
        let g = Glyphs { unicode: true, colors: ColorMode::Basic, pal: &usage_core::layout::DARK };
        let mut t = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 30)).unwrap();
        let rect = Rect::new(5, 2, 24, 12);
        t.draw(|f| m.draw(f, rect, g)).unwrap();
        let b = t.backend().buffer();
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                assert_eq!(b[(x, y)].bg, ratatui::style::Color::Black, "cell {x},{y}");
            }
        }
    }
}
