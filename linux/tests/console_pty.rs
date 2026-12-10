// SPDX-License-Identifier: GPL-3.0-or-later
//! Runs the console binary in a pseudo-terminal (via `script`) and checks the terminal is
//! handed back on the exit paths that are not a plain `q`. Debug builds only: `--demo` and
//! `--panic-after` do not exist in release builds.
#![cfg(all(target_os = "linux", debug_assertions))]

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ENTER_ALT: &str = "\x1b[?1049h";
const LEAVE_ALT: &str = "\x1b[?1049l";
const SHOW_CURSOR: &str = "\x1b[?25h";
const MOUSE_OFF: &str = "\x1b[?1000l";

struct Run {
    child: std::process::Child,
    out: Arc<Mutex<Vec<u8>>>,
    pid_file: std::path::PathBuf,
    dir: tempfile::TempDir,
    reader: Option<std::thread::JoinHandle<()>>,
    _stdin: std::process::ChildStdin,
}

/// Where the console is told to keep its settings.
#[derive(Clone, Copy, PartialEq)]
enum Cfg {
    /// A private, writable `XDG_CONFIG_HOME`.
    Normal,
    /// Nothing set at all: no `HOME`, no `XDG_*` (`env -i` with only what a terminal needs).
    NoHome,
    /// `XDG_CONFIG_HOME` is a directory nothing can be created in.
    ReadOnly,
}

impl Run {
    fn start(extra: &str) -> Run {
        Run::start_with(extra, Cfg::Normal)
    }

    fn start_with(extra: &str, cfg: Cfg) -> Run {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // The working directory the console runs in: it must stay empty.
        std::fs::create_dir(dir.path().join("cwd")).unwrap();
        let pid_file = dir.path().join("pid");
        let bin = env!("CARGO_BIN_EXE_claude-usage-widget");
        // The pty has no size until told. The shell notes the terminal settings, runs the
        // binary (recording its pid so tests can signal it), and notes the settings again:
        // a terminal left in raw mode shows up as a difference.
        let d = dir.path().display();
        let cmd = format!(
            "stty cols 100 rows 30; stty -g > '{d}/before'; '{bin}' --tui --demo {extra} <&0 & \
             echo $! > '{pid}'; wait $!; echo $? > '{d}/code'; stty -g > '{d}/after'",
            pid = pid_file.display()
        );
        let mut script = Command::new("script");
        script.args(["-qfec", &cmd, "/dev/null"]).current_dir(dir.path().join("cwd"));
        match cfg {
            Cfg::Normal => {
                script.env("XDG_CONFIG_HOME", dir.path().join("cfg"));
            }
            Cfg::NoHome => {
                script.env_clear().env("PATH", std::env::var_os("PATH").unwrap_or_default());
            }
            Cfg::ReadOnly => {
                let ro = dir.path().join("ro");
                std::fs::create_dir(&ro).unwrap();
                std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o500)).unwrap();
                script.env("XDG_CONFIG_HOME", &ro).env("HOME", &ro);
            }
        }
        let mut child = script
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("run script(1)");
        let stdin = child.stdin.take().unwrap();
        let out = Arc::new(Mutex::new(Vec::new()));
        let (mut pipe, sink) = (child.stdout.take().unwrap(), out.clone());
        let reader = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 {
                    break;
                }
                sink.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Run { child, out, pid_file, dir, reader: Some(reader), _stdin: stdin }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }

    fn wait_for(&self, what: &str, f: impl Fn(&str) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !f(&self.text()) {
            assert!(Instant::now() < end, "timed out waiting for {what}; output: {:?}", self.text());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_exit(&mut self, secs: u64) {
        let end = Instant::now() + Duration::from_secs(secs);
        while self.child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "still running after {secs}s; output: {:?}", self.text());
            std::thread::sleep(Duration::from_millis(20));
        }
        // script closing its output ends the reader, so everything written has been read.
        if let Some(r) = self.reader.take() {
            r.join().unwrap();
        }
    }

    /// The console's own exit status, as the shell saw it.
    fn exit_code(&self) -> i32 {
        std::fs::read_to_string(self.dir.path().join("code")).unwrap_or_default().trim().parse().unwrap_or(-1)
    }

    /// Nothing was written to the directory the console ran in.
    fn assert_cwd_untouched(&self) {
        let left: Vec<_> = std::fs::read_dir(self.dir.path().join("cwd")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(left.is_empty(), "the console wrote into its working directory: {left:?}");
    }

    /// The terminal settings before and after the binary ran must be identical.
    fn assert_terminal_settings_unchanged(&self) {
        let read = |n: &str| std::fs::read_to_string(self.dir.path().join(n)).unwrap_or_default();
        let (before, after) = (read("before"), read("after"));
        assert!(!before.trim().is_empty(), "no stty snapshot taken");
        assert_eq!(before, after, "terminal left in a different mode (raw mode not undone?)");
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // The read-only directory must be removable again.
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(self.dir.path().join("ro"), std::fs::Permissions::from_mode(0o700));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn signal(run: &Run, sig: &str) {
    let pid = std::fs::read_to_string(&run.pid_file).unwrap();
    assert!(Command::new("kill").args([sig, pid.trim()]).status().unwrap().success());
}

fn assert_restored_at_end(out: &str) {
    let tail = &out[out.len().saturating_sub(300)..];
    assert!(out.trim_end().ends_with(LEAVE_ALT), "output does not end with leave-alt-screen: {tail:?}");
    assert!(tail.contains(SHOW_CURSOR) && tail.contains(MOUSE_OFF), "cursor/mouse not restored: {tail:?}");
}

fn each_signal_restores(sig: &str) {
    let mut run = Run::start("");
    run.wait_for("the box", |t| t.contains(ENTER_ALT) && t.contains("Claude usage"));
    signal(&run, sig);
    run.wait_exit(2);
    assert_restored_at_end(&run.text());
    run.assert_terminal_settings_unchanged();
}

#[test]
fn sighup_restores_terminal() {
    each_signal_restores("-HUP");
}

#[test]
fn sigterm_restores_terminal() {
    each_signal_restores("-TERM");
}

#[test]
fn quit_key_restores_terminal() {
    let mut run = Run::start("");
    run.wait_for("the box", |t| t.contains("Claude usage"));
    use std::io::Write;
    run._stdin.write_all(b"q").unwrap();
    run.wait_exit(3);
    assert_restored_at_end(&run.text());
    run.assert_terminal_settings_unchanged();
}

/// Review Focus 5: with nowhere to keep settings the console still runs, with defaults.
fn runs_without_a_config_directory(cfg: Cfg) {
    let mut run = Run::start_with("", cfg);
    run.wait_for("the box", |t| t.contains("Claude usage"));
    use std::io::Write;
    run._stdin.write_all(b"q").unwrap();
    run.wait_exit(3);
    assert_eq!(run.exit_code(), 0, "output: {:?}", run.text());
    assert_restored_at_end(&run.text());
    run.assert_terminal_settings_unchanged();
    run.assert_cwd_untouched();
}

#[test]
fn runs_with_no_home_at_all() {
    runs_without_a_config_directory(Cfg::NoHome);
}

#[test]
fn runs_with_a_read_only_config_home() {
    runs_without_a_config_directory(Cfg::ReadOnly);
}

#[test]
fn quit_key_exits_zero() {
    let mut run = Run::start("");
    run.wait_for("the box", |t| t.contains("Claude usage"));
    use std::io::Write;
    run._stdin.write_all(b"q").unwrap();
    run.wait_exit(3);
    assert_eq!(run.exit_code(), 0);
}

#[test]
fn panic_restores_terminal() {
    let mut run = Run::start("--panic-after 0.5");
    run.wait_exit(5);
    let out = run.text();
    let restore = out.rfind(LEAVE_ALT).expect("terminal was left");
    let panic = out.find("panicked").expect("panic message printed");
    assert!(restore < panic, "terminal restored only after the panic message: {out:?}");
    assert!(out[..restore].contains(SHOW_CURSOR));
    run.assert_terminal_settings_unchanged();
}

#[test]
fn refuses_to_run_without_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_claude-usage-widget"))
        .args(["--tui", "--demo"])
        .env("XDG_CONFIG_HOME", dir.path())
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty(), "wrote to stdout: {:?}", out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("needs a terminal"), "stderr: {err}");
}

const PASTE_OFF: &str = "\x1b[?2004l";
const PASTE_ON: &str = "\x1b[?2004h";

/// Open the sign-in screen from the box and type a marker that must only ever show as bullets.
fn open_sign_in(run: &mut Run) {
    use std::io::Write;
    run.wait_for("the box", |t| t.contains("Claude usage"));
    run._stdin.write_all(b"s").unwrap();
    run.wait_for("the sign-in screen", |t| t.contains("Esc to cancel") && t.contains(PASTE_ON));
    run._stdin.write_all(b"MARKERXYZ").unwrap();
    // The terminal output is a diff of cursor moves, so count the bullets drawn.
    run.wait_for("nine bullets", |t| t.matches('\u{2022}').count() >= 9);
    assert!(!run.text().contains("MARKER"), "typed text was echoed");
}

fn sign_in_screen_signal_restores(sig: &str) {
    let mut run = Run::start("");
    open_sign_in(&mut run);
    signal(&run, sig);
    run.wait_exit(2);
    let out = run.text();
    assert_restored_at_end(&out);
    assert!(out.rfind(PASTE_OFF).is_some_and(|i| i > out.rfind(PASTE_ON).unwrap()), "bracketed paste left on");
    assert!(!out.contains("MARKER"));
    run.assert_terminal_settings_unchanged();
}

#[test]
fn sighup_on_the_sign_in_screen_restores_terminal() {
    sign_in_screen_signal_restores("-HUP");
}

#[test]
fn sigterm_on_the_sign_in_screen_restores_terminal() {
    sign_in_screen_signal_restores("-TERM");
}

#[test]
fn esc_leaves_the_sign_in_screen_for_the_box_and_q_quits_cleanly() {
    use std::io::Write;
    let mut run = Run::start("");
    open_sign_in(&mut run);
    let before = run.out.lock().unwrap().len(); // bytes, not chars: the text is lossy-decoded
    run._stdin.write_all(b"\x1b").unwrap();
    let since = |run: &Run| String::from_utf8_lossy(&run.out.lock().unwrap()[before..]).into_owned();
    let end = Instant::now() + Duration::from_secs(10);
    while !since(&run).contains("Claude usage") {
        assert!(Instant::now() < end, "box did not come back: {:?}", since(&run));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(since(&run).contains(PASTE_OFF), "bracketed paste left on after Esc");
    run._stdin.write_all(b"q").unwrap();
    run.wait_exit(3);
    assert_restored_at_end(&run.text());
    assert!(!run.text().contains("MARKER"));
    run.assert_terminal_settings_unchanged();
}

/// A live process, not a zombie awaiting its parent.
fn alive(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .map(|s| s.rsplit(") ").next().is_some_and(|rest| !rest.starts_with('Z')))
        .unwrap_or(false)
}

/// The terminal vanishing with no signal reaching the app (tmux kill-session, a closed
/// pty master): killing `script` outright means nobody forwards a hangup.
#[test]
fn exits_when_its_terminal_disappears() {
    let mut run = Run::start("");
    run.wait_for("the box", |t| t.contains("Claude usage"));
    let pid = std::fs::read_to_string(&run.pid_file).unwrap().trim().to_string();
    run.child.kill().unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while alive(&pid) {
        if Instant::now() >= end {
            let _ = Command::new("kill").args(["-KILL", &pid]).status();
            panic!("console still running 3 s after its terminal went away");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_opens_about_and_esc_returns_to_the_box() {
    use std::io::Write;
    let mut run = Run::start("");
    run.wait_for("the box", |t| t.contains("Claude usage"));
    run._stdin.write_all(b"a").unwrap();
    run.wait_for("the About overlay", |t| t.contains("About") && t.contains("Esc") && t.contains("check for updates"));
    // Esc closes the overlay only; the program keeps running and q then quits it.
    run._stdin.write_all(b"\x1b").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(run.child.try_wait().unwrap().is_none(), "Esc quit the program instead of closing About");
    run._stdin.write_all(b"q").unwrap();
    run.wait_exit(3);
    assert_restored_at_end(&run.text());
    run.assert_terminal_settings_unchanged();
}
