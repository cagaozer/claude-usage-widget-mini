// SPDX-License-Identifier: GPL-3.0-or-later
//! The Secret Service (GNOME Keyring, KWallet, KeePassXC, ...) as a [`SecretBackend`].
//! One item holds the JSON of a [`crate::store::Stored`]; the secret is never logged.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use dbus_secret_service::{EncryptionType, Error, SecretService};

use crate::store::{SecretBackend, SecretError};

const SERVICE: &str = "ClaudeUsageWidget";
const ACCOUNT: &str = "claude.ai";
const LABEL: &str = "Claude Usage Widget";
const CONTENT_TYPE: &str = "application/json";
/// How long to wait for the session bus to answer before calling the keyring unavailable.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The desktop keyring over D-Bus. Each call opens its own short-lived connection, so a
/// keyring that appears or goes away between calls is handled naturally.
pub struct DbusSecret;

fn attrs() -> HashMap<&'static str, &'static str> {
    HashMap::from([("service", SERVICE), ("account", ACCOUNT)])
}

/// D-Bus error names meaning there is no session bus or nothing owns the secrets name.
const NO_SERVICE: [&str; 5] = [
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.NameHasNoOwner",
    "org.freedesktop.DBus.Error.FileNotFound",
    "org.freedesktop.DBus.Error.NoServer",
    "org.freedesktop.DBus.Error.Disconnected",
];

fn is_no_service(e: &Error) -> bool {
    matches!(e, Error::Dbus(d) if d.name().is_some_and(|n| NO_SERVICE.contains(&n)))
}

/// Whether there is any session bus to talk to: an explicit address, or the per-user socket
/// libdbus would try. Without either, libdbus would fall back to autolaunch (spawning a
/// dbus-daemon, with no timeout), which is never what a headless server wants.
fn bus_address_present(env_addr: Option<&OsStr>, runtime_dir: Option<&Path>) -> bool {
    env_addr.is_some_and(|a| !a.is_empty()) || runtime_dir.is_some_and(|d| d.join("bus").exists())
}

/// Connect (bus, then `OpenSession`). With no bus address at all this is `Unavailable`
/// without calling the crate (see [`bus_address_present`]). Only "no bus / no secrets service" is `Unavailable`
/// (a server: the caller may use the private file). A keyring that is present but fails
/// (timeout, crypto, activation trouble) is `Other`, so the key is never written to a file
/// while a keyring exists. The crate reports bus and `OpenSession` failures through the same
/// call, so they are told apart by D-Bus error name.
fn connect() -> Result<SecretService, SecretError> {
    let addr = std::env::var_os("DBUS_SESSION_BUS_ADDRESS");
    let runtime = std::env::var_os("XDG_RUNTIME_DIR");
    if !bus_address_present(addr.as_deref(), runtime.as_deref().map(Path::new)) {
        return Err(SecretError::Unavailable);
    }
    SecretService::connect_with_connection_timeout(EncryptionType::Dh, CONNECT_TIMEOUT).map_err(classify)
}

/// A refused or dismissed unlock is `Denied`; no bus/service is `Unavailable`; the rest
/// is reported as-is (the secret itself never appears in these messages).
fn classify(e: Error) -> SecretError {
    match e {
        Error::Locked | Error::Prompt => SecretError::Denied,
        // A fresh keyring with no `default` alias; never a reason to use a plain file.
        Error::NoResult => SecretError::Other("the keyring has no default collection".into()),
        e if is_no_service(&e) => SecretError::Unavailable,
        other => SecretError::Other(other.to_string()),
    }
}

/// The default collection, unlocked (this shows the desktop's unlock prompt if needed).
fn open(ss: &SecretService) -> Result<dbus_secret_service::Collection<'_>, SecretError> {
    let col = ss.get_default_collection().map_err(classify)?; // NoResult: no default collection
    if col.is_locked().map_err(classify)? {
        col.unlock().map_err(classify)?;
        // Prompt dismissed without an error: still locked means refused.
        if col.is_locked().map_err(classify)? {
            return Err(SecretError::Denied);
        }
    }
    Ok(col)
}

impl SecretBackend for DbusSecret {
    fn get(&self) -> Result<Option<String>, SecretError> {
        let ss = connect()?;
        let col = open(&ss)?;
        let items = col.search_items(attrs()).map_err(classify)?;
        let Some(item) = items.first() else { return Ok(None) };
        let bytes = item.get_secret().map_err(classify)?;
        String::from_utf8(bytes).map(Some).map_err(|_| SecretError::Other("stored secret is not UTF-8".into()))
    }

    fn set(&self, json: &str) -> Result<(), SecretError> {
        let ss = connect()?;
        let col = open(&ss)?;
        col.create_item(LABEL, attrs(), json.as_bytes(), true, CONTENT_TYPE).map_err(classify)?;
        Ok(())
    }

    fn delete(&self) -> Result<(), SecretError> {
        let ss = connect()?;
        let col = open(&ss)?;
        for item in col.search_items(attrs()).map_err(classify)? {
            item.delete().map_err(classify)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a session bus with an unlocked default keyring. Run ONLY on a private bus with
    /// a throwaway keyring (see the Task 3 brief), never on a desktop session.
    #[test]
    #[ignore]
    fn round_trip_on_session_bus() {
        // Guard: `cargo test -- --ignored` on a desktop must not write to the real keyring.
        if std::env::var_os("CUW_KEYRING_TEST").is_none() {
            return;
        }
        let b = DbusSecret;
        b.delete().unwrap();
        assert_eq!(b.get().unwrap(), None);
        b.set("{\"probe\":1}").unwrap();
        assert_eq!(b.get().unwrap().as_deref(), Some("{\"probe\":1}"));
        b.set("{\"probe\":2}").unwrap(); // replaces, no duplicate
        assert_eq!(b.get().unwrap().as_deref(), Some("{\"probe\":2}"));
        b.delete().unwrap();
        assert_eq!(b.get().unwrap(), None);
    }

    /// Child-process body for `no_bus_is_unavailable`; inert unless that test launched it.
    #[test]
    #[ignore]
    fn no_bus_probe() {
        if std::env::var_os("CUW_NO_BUS_PROBE").is_none() {
            return;
        }
        assert_eq!(DbusSecret.get(), Err(SecretError::Unavailable));
        assert_eq!(DbusSecret.set("x"), Err(SecretError::Unavailable));
        assert_eq!(DbusSecret.delete(), Err(SecretError::Unavailable));
    }

    /// Re-runs this test binary with the bus address pointing nowhere, so the real session
    /// bus is never contacted.
    #[test]
    fn no_bus_is_unavailable() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "secret::tests::no_bus_probe"])
            .env("CUW_NO_BUS_PROBE", "1")
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/claude-usage-widget-test-bus")
            .env_remove("XDG_RUNTIME_DIR")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
    }

    /// Child-process body for `no_address_is_unavailable`; inert unless launched by it.
    #[test]
    #[ignore]
    fn no_address_probe() {
        if std::env::var_os("CUW_NO_ADDR_PROBE").is_none() {
            return;
        }
        assert_eq!(DbusSecret.get(), Err(SecretError::Unavailable));
        assert_eq!(DbusSecret.set("x"), Err(SecretError::Unavailable));
        assert_eq!(DbusSecret.delete(), Err(SecretError::Unavailable));
    }

    /// No address and no `$XDG_RUNTIME_DIR/bus` (a headless server): `Unavailable`, quickly,
    /// with no autolaunch. The child sees an empty runtime dir, never the real bus.
    #[test]
    fn no_address_is_unavailable() {
        let rt = tempfile::tempdir().unwrap();
        let started = std::time::Instant::now();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "secret::tests::no_address_probe"])
            .env("CUW_NO_ADDR_PROBE", "1")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("DISPLAY")
            .env("XDG_RUNTIME_DIR", rt.path())
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn bus_address_detection() {
        let rt = tempfile::tempdir().unwrap();
        let none = Some(rt.path());
        assert!(!bus_address_present(None, None));
        assert!(!bus_address_present(Some(OsStr::new("")), none));
        assert!(!bus_address_present(None, none));
        assert!(bus_address_present(Some(OsStr::new("unix:path=/x")), None));
        std::fs::write(rt.path().join("bus"), b"").unwrap();
        assert!(bus_address_present(None, none));
        assert!(bus_address_present(Some(OsStr::new("")), none));
    }

    #[test]
    fn errors_classify() {
        assert_eq!(classify(Error::Prompt), SecretError::Denied);
        assert_eq!(classify(Error::Locked), SecretError::Denied);
        assert_eq!(
            classify(Error::NoResult),
            SecretError::Other("the keyring has no default collection".into())
        );
        let dbus = |name: &str| Error::Dbus(dbus::Error::new_custom(name, "x"));
        for n in NO_SERVICE {
            assert_eq!(classify(dbus(n)), SecretError::Unavailable, "{n}");
        }
        // A keyring that is there but failing must not look absent.
        for n in [
            "org.freedesktop.DBus.Error.NoReply",
            "org.freedesktop.DBus.Error.Timeout",
            "org.freedesktop.DBus.Error.AccessDenied",
        ] {
            assert!(matches!(classify(dbus(n)), SecretError::Other(_)), "{n}");
        }
        let crypto = Error::Crypto("bad".into());
        assert!(matches!(classify(crypto), SecretError::Other(_)));
    }
}
