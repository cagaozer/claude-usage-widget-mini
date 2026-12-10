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

/// What a look at the stored session found. `load()` folds everything but `Session` into
/// `None`; a face that must tell "nothing stored" from "couldn't look" uses `load_state`.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadState {
    Session(Session),
    /// The keyring answered and holds nothing usable (and no file does): a first launch.
    Empty,
    /// A keyring exists but is locked, dismissed or failing: a session may be in there.
    Locked,
    /// No keyring on the bus and no file: nowhere a session could be kept.
    Unavailable,
}

pub struct LinuxStore<B: SecretBackend> {
    backend: B,
    /// The private config directory; `None` means no file storage is possible.
    dir: Option<PathBuf>,
    /// The desktop face reads the console's file and removes it, but never writes one.
    file_read_only: bool,
}

impl LinuxStore<crate::secret::DbusSecret> {
    /// The real store: the desktop keyring, with the config directory as the file fallback
    /// (`None` when there is no usable config directory).
    pub fn new_default() -> Self {
        Self::new(crate::secret::DbusSecret, crate::paths::config_dir())
    }

    /// The desktop face's store: the keyring for saving, so the key can never be written
    /// to a plain file from the desktop. It still reads the file the console may have
    /// written (a key saved there should not be ignored) and removes it on save or
    /// sign-out, so a stale copy cannot come back.
    pub fn new_desktop() -> Self {
        Self::new(crate::secret::DbusSecret, crate::paths::config_dir()).file_read_only()
    }
}

impl<B: SecretBackend> LinuxStore<B> {
    pub fn new(backend: B, dir: Option<PathBuf>) -> Self {
        Self { backend, dir, file_read_only: false }
    }

    /// Never write the session file (reading and removing it stay possible).
    pub fn file_read_only(mut self) -> Self {
        self.file_read_only = true;
        self
    }

    /// Forget the session everywhere, saying whether that worked. The file copy goes first;
    /// then the keyring copy. A missing keyring service means nothing was stored there,
    /// which counts as success; a locked or failing one does not, because its copy is
    /// still there and the next start would sign in with it again.
    pub fn try_clear(&self) -> Result<(), SecretError> {
        let file = match self.file_path().map(std::fs::remove_file) {
            Some(Err(e)) if e.kind() != io::ErrorKind::NotFound => Err(SecretError::Other(e.to_string())),
            _ => Ok(()),
        };
        match self.backend.delete() {
            Ok(()) | Err(SecretError::Unavailable) => file,
            Err(e) => Err(e),
        }
    }

    /// Like `load`, but says why there is no session.
    pub fn load_state(&self) -> LoadState {
        let (keyring, reachable) = match self.keyring_copy() {
            Ok(k) => (k, true),
            // No keyring at all: the file is the only store.
            Err(SecretError::Unavailable) => (None, false),
            // A keyring exists but is locked or failing: a plain file may predate it and
            // hold an old key, so don't let it stand in.
            Err(_) => return LoadState::Locked,
        };
        let best = match (keyring, self.file_copy()) {
            (Some(k), Some(f)) => Some(if f.saved_at > k.saved_at { f } else { k }),
            (k, f) => k.or(f),
        };
        match best {
            Some(b) => LoadState::Session(Session { session_key: b.session_key, last_active_org: b.last_active_org }),
            None if reachable => LoadState::Empty,
            None => LoadState::Unavailable,
        }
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
        match self.load_state() {
            LoadState::Session(s) => Some(s),
            _ => None,
        }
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
            // No keyring at all (a server): a private file is the fallback, for the console.
            Err(SecretError::Unavailable) if self.file_read_only => Err(io::Error::other(SecretError::Unavailable.to_string())),
            Err(SecretError::Unavailable) => self.write_file(&json),
            // A keyring exists but refused: never fall back to a plain file.
            Err(e) => Err(io::Error::other(e.to_string())),
        }
    }

    fn clear(&self) {
        // `SessionStore::clear` cannot report failure; callers that must know use `try_clear`.
        let _ = self.try_clear();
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
    fn load_state_tells_the_cases_apart() {
        let (tmp, st) = store(FakeSecret::ok());
        assert_eq!(st.load_state(), LoadState::Empty);
        *st.backend.slot.borrow_mut() = Some("garbage".into());
        assert_eq!(st.load_state(), LoadState::Empty);
        *st.backend.slot.borrow_mut() = Some(stored_json("A", 1));
        assert_eq!(st.load_state(), LoadState::Session(Session { session_key: "A".into(), last_active_org: None }));
        for e in [SecretError::Denied, SecretError::Other("boom".into())] {
            *st.backend.err.borrow_mut() = Some(e);
            assert_eq!(st.load_state(), LoadState::Locked);
        }
        // No keyring: Unavailable without a file, the session with one.
        *st.backend.err.borrow_mut() = Some(SecretError::Unavailable);
        assert_eq!(st.load_state(), LoadState::Unavailable);
        std::fs::write(tmp.path().join("session.json"), stored_json("F", 1)).unwrap();
        assert_eq!(st.load_state(), LoadState::Session(Session { session_key: "F".into(), last_active_org: None }));
        // A locked keyring stays Locked whatever a stale file says.
        *st.backend.err.borrow_mut() = Some(SecretError::Denied);
        assert_eq!(st.load_state(), LoadState::Locked);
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
    fn no_directory_store_never_writes_a_file() {
        // No directory: with no keyring either, saving fails instead of falling back.
        let store = LinuxStore::new(FakeSecret::failing(SecretError::Unavailable), None);
        assert!(store.save(&session("k")).is_err());
        assert!(store.load().is_none());
        assert!(store.file_path().is_none());
    }

    fn desktop(b: FakeSecret) -> (tempfile::TempDir, LinuxStore<FakeSecret>) {
        let (tmp, st) = store(b);
        (tmp, st.file_read_only())
    }

    #[test]
    fn desktop_save_never_creates_the_file() {
        let (tmp, st) = desktop(FakeSecret::failing(SecretError::Unavailable));
        assert!(st.save(&session("k")).is_err());
        assert!(!tmp.path().join("session.json").exists());
        assert!(!tmp.path().join("session.json.tmp").exists());
        let (tmp, st) = desktop(FakeSecret::ok());
        st.save(&session("k")).unwrap();
        assert!(!tmp.path().join("session.json").exists());
        assert_eq!(st.load(), Some(session("k")));
    }

    #[test]
    fn desktop_save_and_clear_remove_the_consoles_file() {
        let (tmp, st) = desktop(FakeSecret::ok());
        let file = tmp.path().join("session.json");
        std::fs::write(&file, stored_json("old", 1)).unwrap();
        st.save(&session("new")).unwrap();
        assert!(!file.exists());
        std::fs::write(&file, stored_json("console", 1)).unwrap();
        st.clear();
        assert!(!file.exists());
        // With no keyring at all the file is still removed.
        let (tmp, st) = desktop(FakeSecret::failing(SecretError::Unavailable));
        let file = tmp.path().join("session.json");
        std::fs::write(&file, stored_json("console", 1)).unwrap();
        st.clear();
        assert!(!file.exists());
    }

    #[test]
    fn desktop_load_takes_the_newer_of_keyring_and_file() {
        let (tmp, st) = desktop(FakeSecret::ok());
        *st.backend.slot.borrow_mut() = Some(stored_json("keyring", 100));
        std::fs::write(tmp.path().join("session.json"), stored_json("console", 200)).unwrap();
        assert_eq!(st.load().unwrap().session_key, "console");
        *st.backend.slot.borrow_mut() = Some(stored_json("keyring", 300));
        assert_eq!(st.load().unwrap().session_key, "keyring");
        // No keyring at all: the console's file is the session.
        let (tmp, st) = desktop(FakeSecret::failing(SecretError::Unavailable));
        std::fs::write(tmp.path().join("session.json"), stored_json("console", 1)).unwrap();
        assert_eq!(st.load().unwrap().session_key, "console");
    }

    #[test]
    fn try_clear_reports_what_it_could_not_remove() {
        let (tmp, st) = store(FakeSecret::ok());
        *st.backend.slot.borrow_mut() = Some(stored_json("A", 1));
        std::fs::write(tmp.path().join("session.json"), stored_json("B", 2)).unwrap();
        assert_eq!(st.try_clear(), Ok(()));
        assert_eq!(st.load(), None);
        // Nothing stored anywhere is success too.
        assert_eq!(st.try_clear(), Ok(()));
        // No keyring service: nothing there to remove.
        let (tmp, st) = store(FakeSecret::failing(SecretError::Unavailable));
        std::fs::write(tmp.path().join("session.json"), stored_json("B", 2)).unwrap();
        assert_eq!(st.try_clear(), Ok(()));
        assert!(!tmp.path().join("session.json").exists());
        // A locked keyring cannot be emptied; the file copy is still removed.
        let (tmp, st) = store(FakeSecret::failing(SecretError::Denied));
        std::fs::write(tmp.path().join("session.json"), stored_json("B", 2)).unwrap();
        assert_eq!(st.try_clear(), Err(SecretError::Denied));
        assert!(!tmp.path().join("session.json").exists());
    }
}
