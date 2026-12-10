// SPDX-License-Identifier: GPL-3.0-or-later
//! Session storage on Linux: the Secret Service keyring when one is reachable, otherwise
//! (servers, containers) a file readable only by the user. When both hold a copy, the
//! newer one wins, so a key refreshed in one place is never shadowed by an older one.

use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use usage_core::session::{Session, SessionStore};

const FILE_NAME: &str = "session.json";

/// What is persisted: the session plus when it was saved (for newer-wins).
#[derive(Clone, Serialize, Deserialize)]
pub struct Stored {
    pub session_key: String,
    pub last_active_org: Option<String>,
    pub saved_at: DateTime<Utc>,
}

/// Never print the session key.
impl std::fmt::Debug for Stored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stored")
            .field("session_key", &"<redacted>")
            .field("last_active_org", &self.last_active_org)
            .field("saved_at", &self.saved_at)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SecretError {
    /// No Secret Service on the bus.
    Unavailable,
    /// Locked, and the unlock was refused or dismissed.
    Denied,
    Other(String),
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Unavailable => write!(f, "no secret service available"),
            SecretError::Denied => write!(f, "secret service is locked and was not unlocked"),
            SecretError::Other(m) => write!(f, "secret service error: {m}"),
        }
    }
}

/// One keyring slot holding the JSON of a [`Stored`].
pub trait SecretBackend {
    fn get(&self) -> Result<Option<String>, SecretError>;
    fn set(&self, json: &str) -> Result<(), SecretError>;
    fn delete(&self) -> Result<(), SecretError>;
}

pub struct LinuxStore<B: SecretBackend> {
    backend: B,
    /// The private config directory; `None` means no file storage is possible.
    dir: Option<PathBuf>,
}

impl LinuxStore<crate::secret::DbusSecret> {
    /// The real store: the desktop keyring, with the config directory as the file fallback
    /// (`None` when there is no usable config directory).
    pub fn new_default() -> Self {
        Self::new(crate::secret::DbusSecret, crate::paths::config_dir())
    }

    /// The desktop face's store: the keyring only. With no config directory there is no
    /// file fallback, so the key can never be written to a plain file from the desktop.
    pub fn new_keyring_only() -> Self {
        Self::new(crate::secret::DbusSecret, None)
    }
}

impl<B: SecretBackend> LinuxStore<B> {
    pub fn new(backend: B, dir: Option<PathBuf>) -> Self {
        Self { backend, dir }
    }

    fn file_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE_NAME))
    }

    /// The keyring's copy, or why there is none. Only `Unavailable` (no keyring at all)
    /// lets the caller fall back to the file.
    fn keyring_copy(&self) -> Result<Option<Stored>, SecretError> {
        Ok(self.backend.get()?.and_then(|json| serde_json::from_str(&json).ok()))
    }

    fn file_copy(&self) -> Option<Stored> {
        let text = std::fs::read_to_string(self.file_path()?).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn write_file(&self, json: &str) -> io::Result<()> {
        let path = self.file_path().ok_or_else(|| io::Error::other("no config directory"))?;
        let tmp = path.with_extension("json.tmp");
        // A leftover tmp keeps its old (maybe wider) mode when reopened, so start from nothing.
        let _ = std::fs::remove_file(&tmp);
        let result = (|| {
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            f.write_all(json.as_bytes())?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp, &path)
        })();
        if result.is_err() {
            // Don't leave a copy of the key behind under the tmp name.
            let _ = std::fs::remove_file(&tmp);
        }
        result
    }
}

impl<B: SecretBackend> SessionStore for LinuxStore<B> {
    fn load(&self) -> Option<Session> {
        let keyring = match self.keyring_copy() {
            Ok(k) => k,
            // No keyring at all: the file is the only store.
            Err(SecretError::Unavailable) => None,
            // A keyring exists but is locked or failing: a plain file may predate it and
            // hold an old key, so don't let it stand in.
            Err(_) => return None,
        };
        let best = match (keyring, self.file_copy()) {
            (Some(k), Some(f)) => Some(if f.saved_at > k.saved_at { f } else { k }),
            (k, f) => k.or(f),
        }?;
        Some(Session { session_key: best.session_key, last_active_org: best.last_active_org })
    }

    fn save(&self, s: &Session) -> io::Result<()> {
        let stored = Stored {
            session_key: s.session_key.clone(),
            last_active_org: s.last_active_org.clone(),
            saved_at: Utc::now(),
        };
        let json = serde_json::to_string(&stored).map_err(io::Error::other)?;
        match self.backend.set(&json) {
            Ok(()) => {
                // The keyring now has the freshest copy; drop any older plain file. If the
                // removal fails the save still succeeded, and the leftover is harmless:
                // `load` compares timestamps, so the (newer) keyring copy wins.
                if let Some(p) = self.file_path() {
                    let _ = std::fs::remove_file(p);
                }
                Ok(())
            }
            // No keyring at all (a server): a private file is the fallback.
            Err(SecretError::Unavailable) => self.write_file(&json),
            // A keyring exists but refused: never fall back to a plain file.
            Err(e) => Err(io::Error::other(e.to_string())),
        }
    }

    fn clear(&self) {
        // Keyring errors are ignored on purpose: with no keyring (or a locked one) there is
        // nothing we can delete, and signing out must still remove the file copy below.
        // `SessionStore::clear` cannot report failure, so if the keyring is locked or
        // failing at sign-out, its copy survives and a later `load` will find it.
        let _ = self.backend.delete();
        if let Some(p) = self.file_path() {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;

    struct FakeSecret {
        slot: RefCell<Option<String>>,
        err: RefCell<Option<SecretError>>,
    }
    impl FakeSecret {
        fn ok() -> Self {
            Self { slot: RefCell::new(None), err: RefCell::new(None) }
        }
        fn failing(e: SecretError) -> Self {
            Self { slot: RefCell::new(None), err: RefCell::new(Some(e)) }
        }
    }
    impl SecretBackend for FakeSecret {
        fn get(&self) -> Result<Option<String>, SecretError> {
            if let Some(e) = self.err.borrow().clone() {
                return Err(e);
            }
            Ok(self.slot.borrow().clone())
        }
        fn set(&self, json: &str) -> Result<(), SecretError> {
            if let Some(e) = self.err.borrow().clone() {
                return Err(e);
            }
            *self.slot.borrow_mut() = Some(json.to_string());
            Ok(())
        }
        fn delete(&self) -> Result<(), SecretError> {
            if let Some(e) = self.err.borrow().clone() {
                return Err(e);
            }
            *self.slot.borrow_mut() = None;
            Ok(())
        }
    }

    fn session(key: &str) -> Session {
        Session { session_key: key.into(), last_active_org: Some("org".into()) }
    }

    fn stored_json(key: &str, secs: i64) -> String {
        let s = Stored {
            session_key: key.into(),
            last_active_org: None,
            saved_at: DateTime::from_timestamp(secs, 0).unwrap(),
        };
        serde_json::to_string(&s).unwrap()
    }

    fn store(b: FakeSecret) -> (tempfile::TempDir, LinuxStore<FakeSecret>) {
        let tmp = tempfile::tempdir().unwrap();
        let st = LinuxStore::new(b, Some(tmp.path().to_path_buf()));
        (tmp, st)
    }

    #[test]
    fn keyring_used_when_available() {
        let (tmp, st) = store(FakeSecret::ok());
        st.save(&session("k")).unwrap();
        assert!(st.backend.slot.borrow().as_ref().unwrap().contains("\"k\""));
        assert!(!tmp.path().join("session.json").exists());
        assert_eq!(st.load(), Some(session("k")));
    }

    #[test]
    fn file_used_when_no_keyring() {
        let (tmp, st) = store(FakeSecret::failing(SecretError::Unavailable));
        st.save(&session("k")).unwrap();
        let p = tmp.path().join("session.json");
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(st.load(), Some(session("k")));
    }

    #[test]
    fn locked_and_dismissed_saves_nowhere() {
        let (tmp, st) = store(FakeSecret::failing(SecretError::Denied));
        assert!(st.save(&session("k")).is_err());
        assert!(!tmp.path().join("session.json").exists());
    }

    #[test]
    fn newer_copy_wins() {
        let (tmp, st) = store(FakeSecret::ok());
        *st.backend.slot.borrow_mut() = Some(stored_json("A", 100));
        std::fs::write(tmp.path().join("session.json"), stored_json("B", 200)).unwrap();
        assert_eq!(st.load().unwrap().session_key, "B");
        *st.backend.slot.borrow_mut() = Some(stored_json("A", 300));
        assert_eq!(st.load().unwrap().session_key, "A");
    }

    #[test]
    fn keyring_save_removes_stale_file() {
        let (tmp, st) = store(FakeSecret::ok());
        std::fs::write(tmp.path().join("session.json"), stored_json("old", 1)).unwrap();
        st.save(&session("new")).unwrap();
        assert!(!tmp.path().join("session.json").exists());
        assert_eq!(st.load().unwrap().session_key, "new");
    }

    #[test]
    fn clear_clears_both() {
        let (tmp, st) = store(FakeSecret::ok());
        st.clear(); // both missing: fine
        *st.backend.slot.borrow_mut() = Some(stored_json("A", 1));
        std::fs::write(tmp.path().join("session.json"), stored_json("B", 2)).unwrap();
        st.clear();
        assert!(st.backend.slot.borrow().is_none());
        assert!(!tmp.path().join("session.json").exists());
        assert_eq!(st.load(), None);
    }

    #[test]
    fn garbage_file_is_ignored() {
        let (tmp, st) = store(FakeSecret::ok());
        std::fs::write(tmp.path().join("session.json"), "not json").unwrap();
        assert_eq!(st.load(), None);
        *st.backend.slot.borrow_mut() = Some(stored_json("A", 1));
        assert_eq!(st.load().unwrap().session_key, "A");
    }

    #[test]
    fn denied_keyring_ignores_stale_file() {
        // A keyring exists but is locked/refused: a leftover plain file must not stand in for it.
        let (tmp, st) = store(FakeSecret::failing(SecretError::Denied));
        std::fs::write(tmp.path().join("session.json"), stored_json("stale", 1)).unwrap();
        assert_eq!(st.load(), None);
        *st.backend.err.borrow_mut() = Some(SecretError::Other("boom".into()));
        assert_eq!(st.load(), None);
        *st.backend.err.borrow_mut() = Some(SecretError::Unavailable);
        assert_eq!(st.load().unwrap().session_key, "stale");
    }

    #[test]
    fn stale_wide_tmp_cannot_leak_key() {
        let (tmp, st) = store(FakeSecret::failing(SecretError::Unavailable));
        let tmp_file = tmp.path().join("session.json.tmp");
        std::fs::write(&tmp_file, "old").unwrap();
        std::fs::set_permissions(&tmp_file, std::fs::Permissions::from_mode(0o644)).unwrap();
        st.save(&session("k")).unwrap();
        let p = tmp.path().join("session.json");
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!tmp_file.exists());
    }

    #[test]
    fn failed_rename_removes_tmp() {
        let (tmp, st) = store(FakeSecret::failing(SecretError::Unavailable));
        // A directory at the target makes the rename fail.
        std::fs::create_dir(tmp.path().join("session.json")).unwrap();
        assert!(st.save(&session("k")).is_err());
        assert!(!tmp.path().join("session.json.tmp").exists());
    }

    #[test]
    fn clear_removes_file_even_if_keyring_denies() {
        let (tmp, st) = store(FakeSecret::failing(SecretError::Denied));
        std::fs::write(tmp.path().join("session.json"), stored_json("B", 2)).unwrap();
        st.clear();
        assert!(!tmp.path().join("session.json").exists());
    }

    #[test]
    fn no_dir_never_panics() {
        let st = LinuxStore::new(FakeSecret::failing(SecretError::Unavailable), None);
        assert!(st.save(&session("k")).is_err());
        assert_eq!(st.load(), None);
        st.clear();
    }

    #[test]
    fn debug_never_shows_key() {
        let s = Stored { session_key: "sekrit".into(), last_active_org: None, saved_at: Utc::now() };
        assert!(!format!("{s:?}").contains("sekrit"));
    }

    #[test]
    fn keyring_only_store_never_writes_a_file() {
        // No directory: with no keyring either, saving fails instead of falling back.
        let store = LinuxStore::new(FakeSecret::failing(SecretError::Unavailable), None);
        assert!(store.save(&session("k")).is_err());
        assert!(store.load().is_none());
        assert!(store.file_path().is_none());
    }
}
