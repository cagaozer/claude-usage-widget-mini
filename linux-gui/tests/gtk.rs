// SPDX-License-Identifier: GPL-3.0-or-later
//! Runs the desktop binary against a private X server (Xvfb), so no window ever reaches
//! the real desktop. One test file with no harness: GTK wants the main thread, and the
//! checks run one after another. Debug builds only (`--demo`, `--stall-source` and `--quit-after` don't
//! exist in release builds).
//!
//! Skips (exit 0) on other OSes, in release builds, and when Xvfb or xwininfo isn't
//! installed, unless the `CI` environment variable is set: there a missing tool is a failure.

#[cfg(all(target_os = "linux", debug_assertions))]
mod linux {
    use std::io::{BufRead, BufReader};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use usage_core::geometry::{default_position, Rect};
    use usage_core::layout::W;

    const SCREEN: (i32, i32) = (1280, 800);
    const BIN: &str = env!("CARGO_BIN_EXE_claude-usage-widget-gui");

    /// A throwaway X server; killed on drop.
    struct Xvfb {
        child: Child,
        display: String,
    }

    impl Xvfb {
        fn start() -> Option<Xvfb> {
            // `-displayfd 1` prints the chosen display number to stdout once it is ready.
            let mut child = Command::new("Xvfb")
                .args(["-displayfd", "1", "-screen", "0", "1280x800x24", "-nolisten", "tcp"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut line = String::new();
            BufReader::new(child.stdout.take()?).read_line(&mut line).ok()?;
            let n: u32 = line.trim().parse().ok()?;
            Some(Xvfb { child, display: format!(":{n}") })
        }
    }

    impl Drop for Xvfb {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// The widget, isolated from the user's keyring, config and desktop session.
    struct Env {
        xvfb: Xvfb,
        home: tempfile::TempDir,
    }

    impl Env {
        fn config_dir(&self) -> std::path::PathBuf {
            self.home.path().join("config/claude-usage-widget")
        }

        fn launch(&self, extra: &[&str]) -> Child {
            self.launch_with(extra, &self.home.path().join("config"), self.home.path())
        }

        /// Like `launch`, with the config home and the working directory chosen.
        fn launch_with(&self, extra: &[&str], config_home: &Path, cwd: &Path) -> Child {
            Command::new(BIN)
                .args(extra)
                .current_dir(cwd)
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .env("DISPLAY", &self.xvfb.display)
                .env("HOME", self.home.path())
                .env("XDG_CONFIG_HOME", config_home)
                .env("XDG_DATA_HOME", self.home.path().join("data"))
                .env("XDG_CACHE_HOME", self.home.path().join("cache"))
                .env("XDG_RUNTIME_DIR", self.home.path().join("run"))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
                .expect("start the desktop binary")
        }
    }

    fn wait_within(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
        let start = Instant::now();
        while start.elapsed() < limit {
            if let Some(s) = child.try_wait().unwrap() {
                return Some(s);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
        None
    }

    /// The widget's size and top-left on screen, read from the X server (`xwininfo`); `None`
    /// if the tool is missing or no widget window is mapped.
    fn widget_geometry(display: &str) -> Option<((i32, i32), (i32, i32))> {
        let out = Command::new("xwininfo").args(["-display", display, "-root", "-tree"]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        // e.g.  0x200004 "Claude Usage": ("claude-usage-widget-gui" ...)  252x56+100+120  +100+120
        let line = text.lines().find(|l| l.contains("\"Claude Usage\""))?;
        let geo = line.split_whitespace().rev().nth(1)?; // WxH+X+Y
        let (size, pos) = geo.split_once('+')?;
        let (w, h) = size.split_once('x')?;
        let (x, y) = pos.split_once('+')?;
        Some(((w.parse().ok()?, h.parse().ok()?), (x.parse().ok()?, y.parse().ok()?)))
    }

    /// The `0x...` id of the window with this exact title, from `xwininfo -root -tree`.
    fn window_id_titled(display: &str, title: &str) -> Option<String> {
        let out = Command::new("xwininfo").args(["-display", display, "-root", "-tree"]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let line = text.lines().find(|l| l.contains(&format!("\"{title}\"")))?;
        line.split_whitespace().find(|w| w.starts_with("0x")).map(str::to_string)
    }

    /// Wait up to 3 s for the widget window to appear.
    fn wait_for_widget(display: &str) -> Option<((i32, i32), (i32, i32))> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            if let Some(g) = widget_geometry(display) {
                return Some(g);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }

    /// Whether a window with this exact title shows up on the X server within `secs`.
    fn window_titled(display: &str, title: &str, secs: u64) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(secs) {
            let out = Command::new("xwininfo").args(["-display", display, "-root", "-tree"]).output().unwrap();
            if String::from_utf8_lossy(&out.stdout).contains(&format!("\"{title}\"")) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }

    fn no_session_file(dir: &Path) {
        assert!(!dir.join("session.json").exists(), "the desktop face wrote a session file");
    }

    pub fn main() {
        let ci = std::env::var_os("CI").is_some();
        let Some(xvfb) = Xvfb::start() else {
            assert!(!ci, "CI is set but Xvfb is not available");
            println!("skipped: Xvfb is not available");
            return;
        };
        let have_xwininfo = Command::new("xwininfo").arg("-version").output().is_ok();
        assert!(have_xwininfo || !ci, "CI is set but xwininfo is not available");
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("run")).unwrap();
        let env = Env { xvfb, home };

        // The demo shows up, then quits through the normal path, well within 5 s.
        let mut child = env.launch(&["--demo", "--quit-after", "2"]);
        let status = wait_within(&mut child, Duration::from_secs(5)).expect("demo did not exit within 5 s");
        assert!(status.success(), "demo exited with {status}");
        assert!(env.config_dir().join("settings.json").is_file(), "settings were not saved on quit");
        no_session_file(&env.config_dir());
        println!("ok: demo starts and quits");

        // The widget window carries the app's window class and an icon.
        {
            let have_xprop = Command::new("xprop").arg("-version").output().is_ok();
            assert!(have_xprop || !ci, "CI is set but xprop is not available");
            if have_xwininfo && have_xprop {
                let mut child = env.launch(&["--demo", "--quit-after", "4"]);
                wait_for_widget(&env.xvfb.display).expect("no widget window on the X server");
                let id = window_id_titled(&env.xvfb.display, "Claude Usage").expect("no widget window id");
                let out = Command::new("xprop").args(["-display", &env.xvfb.display, "-id", &id, "WM_CLASS", "_NET_WM_ICON"]).output().unwrap();
                let props = String::from_utf8_lossy(&out.stdout).into_owned();
                assert!(props.contains("WM_CLASS(STRING) = \"claude-usage-widget\", \"claude-usage-widget\""), "wrong window class: {}", props.lines().next().unwrap_or(""));
                assert!(props.contains("_NET_WM_ICON(CARDINAL)"), "no window icon: {props}");
                assert!(wait_within(&mut child, Duration::from_secs(6)).is_some_and(|s| s.success()));
                println!("ok: window class and icon");
            } else {
                println!("skipped window class check: xwininfo or xprop is not available");
            }
        }

        // A second launch while one is running exits quietly.
        let mut first = env.launch(&["--demo", "--quit-after", "4"]);
        std::thread::sleep(Duration::from_millis(1200));
        let mut second = env.launch(&["--demo", "--quit-after", "4"]);
        let status = wait_within(&mut second, Duration::from_secs(2)).expect("second launch did not exit");
        assert!(status.success(), "second launch exited with {status}");
        let status = wait_within(&mut first, Duration::from_secs(6)).expect("first instance did not exit");
        assert!(status.success());
        no_session_file(&env.config_dir());
        println!("ok: single instance");

        // With no usable config directory (a read-only config home) the widget still starts,
        // with defaults, and quits cleanly; nothing lands in its working directory.
        {
            use std::os::unix::fs::PermissionsExt;
            let ro = env.home.path().join("ro");
            std::fs::create_dir(&ro).unwrap();
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o500)).unwrap();
            let cwd = tempfile::tempdir().unwrap();
            let mut child = env.launch_with(&["--demo", "--quit-after", "3"], &ro, cwd.path());
            if have_xwininfo {
                wait_for_widget(&env.xvfb.display).expect("no widget window with a read-only config home");
            }
            let status = wait_within(&mut child, Duration::from_secs(6)).expect("read-only config home: no exit within 6 s");
            assert!(status.success(), "read-only config home: exited with {status}");
            assert_eq!(std::fs::read_dir(&ro).unwrap().count(), 0, "something was created in the read-only directory");
            assert_eq!(std::fs::read_dir(cwd.path()).unwrap().count(), 0, "something was written to the working directory");
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o700)).unwrap();
            println!("ok: runs with a read-only config home");
        }

        // The saved position is restored; one that is off every screen comes back onto
        // the screen (and stays saved, for when the monitor returns).
        let settings = env.config_dir().join("settings.json");
        for (saved, restored) in [("[100,120]", true), ("[50000,50000]", false)] {
            std::fs::write(&settings, format!("{{\"pos\":{saved}}}")).unwrap();
            let mut child = env.launch(&["--demo", "--quit-after", "4"]);
            if have_xwininfo {
                let (size, pos) = wait_for_widget(&env.xvfb.display).expect("no widget window on the X server");
                assert_eq!(size.0, W, "unexpected panel width");
                let screen = Rect { left: 0, top: 0, right: SCREEN.0, bottom: SCREEN.1 };
                // Restored as saved; off every screen means the default top-right spot.
                let expect = if restored { (100, 120) } else { default_position(size, screen) };
                assert_eq!(pos, expect, "wrong position for saved {saved}");
            } else {
                println!("skipped position check: xwininfo is not available");
            }
            assert!(wait_within(&mut child, Duration::from_secs(6)).is_some_and(|s| s.success()));
            if !restored {
                let kept = std::fs::read_to_string(&settings).unwrap();
                assert!(kept.contains("50000"), "the saved spot was overwritten: {kept}");
            }
        }
        println!("ok: position restored and clamped");

        // A request stuck for 10 s must not hold up quitting: through the normal path
        // (`--quit-after`) and on SIGTERM, the process ends well inside a second.
        let mut child = env.launch(&["--stall-source", "--quit-after", "1.5"]);
        let began = Instant::now();
        let status = wait_within(&mut child, Duration::from_secs(5)).expect("quit hung on a stalled request");
        assert!(status.success(), "stalled quit exited with {status}");
        assert!(began.elapsed() < Duration::from_millis(2500), "quit waited for the request: {:?}", began.elapsed());
        println!("ok: quit is fast with a stalled request");

        let mut child = env.launch(&["--stall-source"]);
        if have_xwininfo {
            wait_for_widget(&env.xvfb.display).expect("no widget window on the X server");
        } else {
            std::thread::sleep(Duration::from_millis(1500));
        }
        std::thread::sleep(Duration::from_millis(500)); // let the fetch start and stall
        let sent = Command::new("kill").args(["-TERM", &child.id().to_string()]).status().expect("run kill");
        assert!(sent.success());
        let began = Instant::now();
        let status = wait_within(&mut child, Duration::from_secs(5)).expect("SIGTERM did not end the widget");
        assert!(status.success(), "SIGTERM exit was {status}");
        assert!(began.elapsed() < Duration::from_secs(1), "SIGTERM took {:?}", began.elapsed());
        assert!(env.config_dir().join("settings.json").is_file());
        no_session_file(&env.config_dir());
        println!("ok: SIGTERM quits fast with a stalled request");

        // The sign-in window opens on a local page (never claude.ai), stores nothing, and
        // quits cleanly. Needs a titled window on the X server, so only with xwininfo.
        let mut child = Command::new(BIN)
            .args(["--signin-smoke", "--signin-url", "about:blank", "--quit-after", "3"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("DISPLAY", &env.xvfb.display)
            .env("HOME", env.home.path())
            .env("XDG_CONFIG_HOME", env.home.path().join("config"))
            .env("XDG_DATA_HOME", env.home.path().join("data"))
            .env("XDG_CACHE_HOME", env.home.path().join("cache"))
            .env("XDG_RUNTIME_DIR", env.home.path().join("run"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the desktop binary");
        let err = child.stderr.take().unwrap();
        let reader = std::thread::spawn(move || BufReader::new(err).lines().map_while(Result::ok).collect::<Vec<_>>());
        if have_xwininfo {
            let start = Instant::now();
            let mut seen = false;
            while start.elapsed() < Duration::from_secs(2) && !seen {
                let out = Command::new("xwininfo").args(["-display", &env.xvfb.display, "-root", "-tree"]).output().unwrap();
                seen = String::from_utf8_lossy(&out.stdout).contains("\"Sign in to Claude\"");
                std::thread::sleep(Duration::from_millis(100));
            }
            assert!(seen, "no sign-in window on the X server");
        }
        let status = wait_within(&mut child, Duration::from_secs(8)).expect("sign-in smoke did not exit");
        assert!(status.success(), "sign-in smoke exited with {status}");
        no_session_file(&env.config_dir());
        let lines = reader.join().unwrap();
        assert!(lines.iter().any(|l| l == "[signin] loaded about:blank"), "the URL override did not load: {lines:?}");
        assert!(!lines.iter().any(|l| l.contains("claude.ai")), "claude.ai was contacted: {lines:?}");
        // Nothing WebKit keeps on disk: no cookie, storage or cache files (the GL shader
        // cache, dconf and the like are not WebKit's).
        let mut stray = Vec::new();
        fn walk(dir: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                let name = p.to_string_lossy().to_lowercase();
                if p.is_dir() {
                    walk(&p, out);
                } else if ["webkit", "cookie", "localstorage", "indexeddb", "hsts", "cache"].iter().any(|k| name.contains(k))
                    && !["mesa", "shader", "dconf", "ibus", "fontconfig", "gstreamer"].iter().any(|k| name.contains(k))
                {
                    out.push(name);
                }
            }
        }
        for sub in ["data", "cache", "config"] {
            walk(&env.home.path().join(sub), &mut stray);
        }
        assert!(stray.is_empty(), "WebKit left files behind: {stray:?}");
        println!("ok: sign-in smoke opens a window and quits");

        // The About window opens (no update check, so no network) and quits cleanly.
        let mut child = env.launch(&["--about-smoke", "--quit-after", "6"]);
        if have_xwininfo {
            assert!(window_titled(&env.xvfb.display, "About Claude Usage Widget", 5), "no About window on the X server");
        }
        let status = wait_within(&mut child, Duration::from_secs(12)).expect("about smoke did not exit");
        assert!(status.success(), "about smoke exited with {status}");
        no_session_file(&env.config_dir());
        println!("ok: About window opens and quits");

        // A first launch (a reachable, empty keyring, simulated here) opens sign-in by
        // itself, on a local page.
        if have_xwininfo {
            let mut child = env.launch(&["--first-launch-smoke", "--signin-url", "about:blank", "--quit-after", "6"]);
            assert!(window_titled(&env.xvfb.display, "Sign in to Claude", 5), "a first launch did not open sign-in");
            assert!(widget_geometry(&env.xvfb.display).is_some(), "the signed-out panel is not visible behind it");
            let status = wait_within(&mut child, Duration::from_secs(12)).expect("first launch did not exit");
            assert!(status.success(), "first launch exited with {status}");
            no_session_file(&env.config_dir());
            println!("ok: a first launch opens sign-in");

            // With no keyring reachable (this sandbox has no Secret Service) nothing can be
            // said about a stored session, so sign-in is not opened; the panel stays signed out.
            let mut child = env.launch(&["--signin-url", "about:blank", "--quit-after", "6"]);
            assert!(wait_for_widget(&env.xvfb.display).is_some(), "no panel without a keyring");
            std::thread::sleep(Duration::from_millis(1500));
            let out = Command::new("xwininfo").args(["-display", &env.xvfb.display, "-root", "-tree"]).output().unwrap();
            assert!(!String::from_utf8_lossy(&out.stdout).contains("Sign in to Claude"), "sign-in opened without a reachable keyring");
            let status = wait_within(&mut child, Duration::from_secs(12)).expect("no-keyring launch did not exit");
            assert!(status.success());
            println!("ok: no keyring means no automatic sign-in");
        }
    }
}

fn main() {
    #[cfg(all(target_os = "linux", debug_assertions))]
    linux::main();
    #[cfg(not(all(target_os = "linux", debug_assertions)))]
    println!("skipped: needs a Linux debug build");
}
