// SPDX-License-Identifier: GPL-3.0-or-later
//! The Secret Service (GNOME Keyring, KWallet, KeePassXC, ...) as a [`SecretBackend`].
//! One item holds the JSON of a [`crate::store::Stored`]; the secret is never logged.

use std::collections::HashMap;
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

/// Errors from the connection step: no bus, no service, no session — all mean "no keyring".
fn connect() -> Result<SecretService, SecretError> {
    SecretService::connect_with_connection_timeout(EncryptionType::Dh, CONNECT_TIMEOUT)
        .map_err(|_| SecretError::Unavailable)
}

/// Errors after connecting: a refused or dismissed unlock is `Denied`; a missing service
/// is still `Unavailable`; anything else is reported as-is.
fn classify(e: Error) -> SecretError {
    match e {
        Error::Locked | Error::Prompt => SecretError::Denied,
        Error::Unavailable => SecretError::Unavailable,
        other => SecretError::Other(other.to_string()),
    }
}

/// The default collection, unlocked (this shows the desktop's unlock prompt if needed).
fn open(ss: &SecretService) -> Result<dbus_secret_service::Collection<'_>, SecretError> {
    let col = ss.get_default_collection().map_err(classify)?;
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

    #[test]
    fn errors_classify() {
        assert_eq!(classify(Error::Prompt), SecretError::Denied);
        assert_eq!(classify(Error::Locked), SecretError::Denied);
        assert_eq!(classify(Error::Unavailable), SecretError::Unavailable);
        assert!(matches!(classify(Error::NoResult), SecretError::Other(_)));
    }
}
