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
    _dir: tempfile::TempDir,
    _stdin: std::process::ChildStdin,
}

impl Run {
    fn start(extra: &str) -> Run {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let bin = env!("CARGO_BIN_EXE_claude-usage-widget");
        // The pty has no size until told; the shell records its pid, then becomes the binary.
        let cmd = format!("stty cols 100 rows 30; echo $$ > '{}'; exec '{bin}' --tui --demo {extra}", pid_file.display());
        let mut child = Command::new("script")
            .args(["-qfec", &cmd, "/dev/null"])
            .env("XDG_CONFIG_HOME", dir.path().join("cfg"))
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
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 {
                    break;
                }
                sink.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Run { child, out, pid_file, _dir: dir, _stdin: stdin }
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
        std::thread::sleep(Duration::from_millis(100)); // let the reader drain
    }
}

impl Drop for Run {
    fn drop(&mut self) {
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
}
