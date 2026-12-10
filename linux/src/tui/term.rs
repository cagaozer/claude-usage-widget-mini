// SPDX-License-Identifier: GPL-3.0-or-later
//! Taking over the terminal and giving it back. The guard, the panic hook and the quit
//! path all go through `restore`, which is safe to call any number of times.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::{
    cursor::{Hide, Show},
    event::{DisableBracketedPaste, DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};

/// True while we hold the terminal (raw mode + alternate screen).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Raw mode, alternate screen, mouse capture, hidden cursor. `Drop` undoes all of it.
pub struct TerminalGuard(());

impl TerminalGuard {
    pub fn enter() -> io::Result<TerminalGuard> {
        ACTIVE.store(true, Ordering::SeqCst);
        let guard = TerminalGuard(()); // from here on, dropping undoes whatever got done
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture, Hide)?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore();
    }
}

/// Write the sequences that undo `enter` (bracketed paste off, mouse capture off, cursor back, main screen back).
/// The main screen comes last so the output ends on it.
pub fn restore_to(w: &mut impl Write) -> io::Result<()> {
    execute!(w, DisableBracketedPaste, DisableMouseCapture, Show, LeaveAlternateScreen)
}

/// Give the terminal back. Idempotent; does nothing if we never took it.
pub fn restore() {
    if ACTIVE.swap(false, Ordering::SeqCst) {
        let _ = disable_raw_mode();
        let _ = restore_to(&mut io::stdout());
        let _ = io::stdout().flush();
    }
}

/// Restore the terminal before the previous panic hook prints, so the message lands on
/// the normal screen in cooked mode instead of being swallowed or garbled.
/// Restore before the previous hook prints (see `should_restore` for which panics).
pub fn install_panic_hook() {
    let owner = std::thread::current().id();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if should_restore(owner, std::thread::current().id(), cfg!(panic = "abort")) {
            restore();
        }
        previous(info);
    }));
}

/// With `panic = "abort"` the process dies right after the hook, so any thread's panic
/// must restore; when unwinding, only the owner's (the loop keeps running otherwise).
fn should_restore(owner: std::thread::ThreadId, panicking: std::thread::ThreadId, aborts: bool) -> bool {
    aborts || owner == panicking
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owning_thread_restores() {
        let me = std::thread::current().id();
        assert!(should_restore(me, me, false));
        let other = std::thread::spawn(|| std::thread::current().id()).join().unwrap();
        assert!(!should_restore(me, other, false));
        // Panics abort the process in release builds: any thread must give the terminal back.
        assert!(should_restore(me, other, true));
        assert!(should_restore(me, me, true));
    }

    #[test]
    fn restore_is_idempotent() {
        let mut a = Vec::new();
        let mut b = Vec::new();
        restore_to(&mut a).unwrap();
        restore_to(&mut b).unwrap();
        assert_eq!(a, b);
        let s = String::from_utf8(a).unwrap();
        for seq in ["\x1b[?1049l", "\x1b[?1000l", "\x1b[?25h", "\x1b[?2004l"] {
            assert!(s.contains(seq), "missing {seq:?} in {s:?}");
        }
        assert!(s.ends_with("\x1b[?1049l"), "main screen must come last: {s:?}");
        // Calling the real thing when nothing was entered is a no-op, any number of times.
        restore();
        restore();
    }
}
