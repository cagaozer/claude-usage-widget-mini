// SPDX-License-Identifier: GPL-3.0-or-later
//! The About alert and the update check. The check runs only when its button is pressed,
//! on a worker thread; its result comes back to the main queue and is shown in a second
//! alert. Only one About flow is active at a time.

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAlert, NSButton, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication, NSWorkspace};
use objc2_foundation::{NSString, NSURL};
use crate::app::schedule_timer;
use std::cell::Cell;
use usage_core::about::{about_text, NAME, REPO_URL};
use usage_core::update::{self, UpdateStatus};

thread_local! {
    /// True from the moment About opens until its last alert is dismissed.
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Bring this accessory app (no Dock icon) to the front so the alert isn't hidden.
fn activate(mtm: MainThreadMarker) {
    #[allow(deprecated)] // `activate` needs macOS 14; this works everywhere.
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
}

/// Make `title` the Esc (cancel) button.
fn esc_closes(button: &NSButton) {
    button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
}

/// Show `alert` in front of everything (the app is an accessory, and on macOS 14+
/// activation alone may not raise the window) and run it.
fn run_in_front(alert: &NSAlert) -> isize {
    alert.window().orderFrontRegardless();
    alert.runModal()
}

/// Open `url` in the default browser, but only pages of this project.
fn open_url(url: &str) {
    if url != REPO_URL && !url.starts_with(&format!("{REPO_URL}/")) {
        return;
    }
    if let Some(u) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&u);
    }
}

/// Show About. If it (or its update result) is already showing, do nothing.
pub fn show(mtm: MainThreadMarker) {
    if ACTIVE.replace(true) {
        return;
    }
    activate(mtm);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(NAME));
    alert.setInformativeText(&NSString::from_str(&about_text()));
    alert.addButtonWithTitle(&NSString::from_str("Check for Updates"));
    alert.addButtonWithTitle(&NSString::from_str("Open GitHub"));
    esc_closes(&alert.addButtonWithTitle(&NSString::from_str("Close")));
    let response = run_in_front(&alert);
    if response == NSAlertFirstButtonReturn {
        // Still active: the flow ends when the result alert is dismissed.
        std::thread::spawn(|| {
            let status = std::panic::catch_unwind(update::check)
                .unwrap_or_else(|_| UpdateStatus::Failed("the check stopped unexpectedly".into()));
            // The main-queue block only schedules a timer: a modal alert run from inside
            // a main-queue block would stop the queue from draining until it closes.
            DispatchQueue::main().exec_async(move || {
                let status = Cell::new(Some(status));
                let _ = schedule_timer(0.0, false, move || {
                    if let Some(s) = status.take() {
                        show_result(s);
                    }
                });
            });
        });
        return;
    }
    if response == NSAlertSecondButtonReturn {
        open_url(REPO_URL);
    }
    ACTIVE.set(false);
}

fn show_result(status: UpdateStatus) {
    if crate::app::is_quitting() {
        ACTIVE.set(false);
        return;
    }
    let mtm = MainThreadMarker::new().expect("AppKit code must run on the main thread");
    activate(mtm);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(NAME));
    alert.setInformativeText(&NSString::from_str(&status.message()));
    let available = matches!(status, UpdateStatus::Available { .. });
    if available {
        alert.addButtonWithTitle(&NSString::from_str("Open Download Page"));
    }
    esc_closes(&alert.addButtonWithTitle(&NSString::from_str("Close")));
    let response = run_in_front(&alert);
    if available && response == NSAlertFirstButtonReturn {
        open_url(status.url());
    }
    ACTIVE.set(false);
}
