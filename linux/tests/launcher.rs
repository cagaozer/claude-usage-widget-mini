// SPDX-License-Identifier: GPL-3.0-or-later
//! Spawns the debug console binary to check how the launcher picks and starts a face.
//! The desktop binary is always a tiny fake script next to a copy of the launcher; the
//! real GUI is never started. Debug builds only (the fake receives debug-only flags).
#![cfg(all(target_os = "linux", debug_assertions))]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_claude-usage-widget");

/// Held around every copy-then-spawn: while one test has a freshly copied binary open for
/// writing, another test's fork would inherit that descriptor and the spawn would fail
/// with "Text file busy".
static COPY_SPAWN: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    COPY_SPAWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// `Command::output`, retrying briefly when a concurrently forked child still holds the
/// executable open for writing (ETXTBSY).
fn output(c: &mut Command) -> std::process::Output {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        match c.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20));
            }
            r => return r.unwrap(),
        }
    }
}

/// The launcher with an isolated environment: temp HOME/XDG, no session bus, no display.
fn launcher(bin: &Path, home: &Path) -> Command {
    let mut c = Command::new(bin);
    c.env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

/// A folder holding a copy of the launcher and a fake `claude-usage-widget-gui` that
/// records its arguments, session id and pid to `out`, then exits with status 7.
fn with_fake_gui(tmp: &Path) -> (PathBuf, PathBuf) {
    let bin = tmp.join("claude-usage-widget");
    std::fs::copy(BIN, &bin).unwrap();
    let gui = tmp.join("claude-usage-widget-gui");
    let out = tmp.join("out");
    std::fs::write(
        &gui,
        format!(
            "#!/bin/sh\necho \"$@\" > '{o}.tmp'\nps -o sid= -p $$ >> '{o}.tmp'\necho $$ >> '{o}.tmp'\nmv '{o}.tmp' '{o}'\nexit 7\n",
            o = out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&gui, std::fs::Permissions::from_mode(0o755)).unwrap();
    (bin, out)
}

#[test]
fn gui_flag_without_display_explains() {
    let t = tempfile::tempdir().unwrap();
    let o = launcher(Path::new(BIN), t.path()).arg("--gui").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("display"), "{:?}", o.stderr);
}

#[test]
fn no_tty_no_display_explains() {
    let t = tempfile::tempdir().unwrap();
    let o = launcher(Path::new(BIN), t.path()).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("display"), "{:?}", o.stderr);
}

#[test]
fn desktop_without_gui_binary_explains() {
    let _g = serial();
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("claude-usage-widget");
    std::fs::copy(BIN, &bin).unwrap();
    let o = output(launcher(&bin, t.path()).env("DISPLAY", ":99").arg("--gui"));
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("claude-usage-widget-gui"), "{:?}", o.stderr);
}

#[test]
fn menu_launch_execs_the_gui_with_debug_flags() {
    let _g = serial();
    let t = tempfile::tempdir().unwrap();
    let (bin, out) = with_fake_gui(t.path());
    let o = output(launcher(&bin, t.path()).env("DISPLAY", ":99").args(["--demo", "--quit-after", "2"]));
    // exec: the launcher's exit status is the fake GUI's.
    assert_eq!(o.status.code(), Some(7));
    let got = std::fs::read_to_string(out).unwrap();
    assert_eq!(got.lines().next(), Some("--demo --quit-after 2"));
}

#[test]
fn gui_flag_from_a_terminal_detaches_into_its_own_session() {
    let _g = serial();
    let t = tempfile::tempdir().unwrap();
    let (bin, out) = with_fake_gui(t.path());
    // `script` gives the launcher a pseudo-terminal for stdin and stdout.
    let cmd = format!("'{}' --gui --demo", bin.display());
    let o = output(Command::new("script")
        .args(["-qec", &cmd, "/dev/null"])
        .env_clear()
        .envs([("HOME", t.path().to_str().unwrap()), ("PATH", "/usr/bin:/bin"), ("DISPLAY", ":99"), ("TERM", "xterm")])
        .env("XDG_CONFIG_HOME", t.path().join("config"))
        .env("XDG_RUNTIME_DIR", t.path().join("run"))
        .stdin(Stdio::piped()));
    // The launcher exits 0 straight away, not with the fake GUI's 7.
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let end = Instant::now() + Duration::from_secs(5);
    while !out.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    let got = std::fs::read_to_string(&out).expect("fake GUI never ran");
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines[0], "--demo");
    // setsid made it a session leader: its session id is its own pid.
    assert_eq!(lines[1].trim(), lines[2].trim());
}

/// Install/uninstall tests: a HOME with a space, data and config folders inside it.
fn menu_env(tmp: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let home = tmp.join("my home");
    std::fs::create_dir_all(&home).unwrap();
    (home.clone(), home.join("data"), home.join("config"))
}

#[test]
fn install_menu_writes_entry_pointing_at_this_binary() {
    let _g = serial();
    let t = tempfile::tempdir().unwrap();
    let (home, data, _) = menu_env(t.path());
    let bin = home.join("claude-usage-widget");
    std::fs::copy(BIN, &bin).unwrap();
    let o = output(launcher(&bin, &home).env("XDG_DATA_HOME", &data).arg("--install-menu"));
    assert_eq!(o.status.code(), Some(0), "{:?}", o.stderr);
    let entry = data.join("applications/claude-usage-widget.desktop");
    let text = std::fs::read_to_string(&entry).unwrap();
    let exe = bin.canonicalize().unwrap();
    assert!(text.lines().any(|l| l.starts_with("Exec=") && l.contains(exe.to_str().unwrap())), "{text}");
    assert!(text.contains("Exec=\""), "{text}");
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("application menu") && out.contains(entry.to_str().unwrap()), "{out}");
}

#[test]
fn install_menu_autostart_then_uninstall() {
    let t = tempfile::tempdir().unwrap();
    let (home, data, config) = menu_env(t.path());
    let run = |arg: &[&str]| launcher(Path::new(BIN), &home).env("XDG_DATA_HOME", &data).args(arg).output().unwrap();
    let o = run(&["--install-menu", "--autostart"]);
    assert_eq!(o.status.code(), Some(0), "{:?}", o.stderr);
    let auto = config.join("autostart/claude-usage-widget.desktop");
    assert!(auto.exists());
    assert!(String::from_utf8_lossy(&o.stdout).contains("It will start when you log in."));
    let o = run(&["--uninstall-menu"]);
    assert_eq!(o.status.code(), Some(0), "{:?}", o.stderr);
    assert!(String::from_utf8_lossy(&o.stdout).contains("Removed"));
    assert!(!auto.exists());
    assert!(!data.join("applications/claude-usage-widget.desktop").exists());
}

#[test]
fn install_menu_rejects_a_bad_combination() {
    let t = tempfile::tempdir().unwrap();
    let (home, data, _) = menu_env(t.path());
    let o = launcher(Path::new(BIN), &home).env("XDG_DATA_HOME", &data).args(["--install-menu", "--tui"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--install-menu"), "{:?}", o.stderr);
}
