//! The stored `SecretSource`: `secrets.json`, readable only by the user, with the names the Swift app uses.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};

use crate::atomic::{self, ReadError, WriteError};
use crate::paths::DataRoot;

/// The user's secrets, one JSON object of names and values. Reads the file every time, so a key saved by hand counts
/// at once. A missing file is empty. One that can't be read or isn't such an object is never replaced: saving fails and
/// leaves it as it is, so a slip in a hand edit doesn't cost the user their other secrets.
#[derive(Debug)]
pub struct SecretFile {
    folder: DataRoot,
    path: PathBuf,
    /// Held from reading the file to replacing it, so two saves can't undo each other.
    saving: Mutex<()>,
}

/// Secrets couldn't be read or saved. What was in the file is still there.
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error(transparent)]
    Unreadable(#[from] ReadError),
    /// Not a JSON object of names and texts. Says only where, since the parser's own message can quote a secret.
    #[error("{} isn't valid at line {line}, column {column}. Correct it or delete it, then try again.", path.display())]
    Malformed {
        path: PathBuf,
        line: usize,
        column: usize,
    },
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// The name `key` is saved under.
const fn account(key: SecretKey) -> &'static str {
    match key {
        SecretKey::LinearApiKey => "linear-api-key",
        SecretKey::LinearOAuthTokens => "linear-oauth",
        SecretKey::GrafanaToken => "grafana-api-key",
    }
}

impl SecretFile {
    pub fn new(root: &DataRoot) -> Self {
        Self {
            folder: root.clone(),
            path: root.secrets(),
            saving: Mutex::new(()),
        }
    }

    /// Saves `value` under `key`.
    pub fn set(&self, key: SecretKey, value: &Redacted<String>) -> Result<(), SecretError> {
        self.change(|all| {
            all.insert(account(key).to_owned(), value.expose().clone());
        })
    }

    /// Forgets `key`. Fine when it isn't there.
    pub fn remove(&self, key: SecretKey) -> Result<(), SecretError> {
        if self.all()?.contains_key(account(key)) {
            self.change(|all| {
                all.remove(account(key));
            })
        } else {
            Ok(())
        }
    }

    /// The secret kept under `key`, or `None` when the user hasn't set it. `SecretSource::get` can't say that the file is
    /// broken and reports no secret then; this says why.
    pub fn read(&self, key: SecretKey) -> Result<Option<Redacted<String>>, SecretError> {
        let value = self.all()?.remove(account(key));
        Ok(value.filter(|v| !v.is_empty()).map(Redacted::new))
    }

    fn all(&self) -> Result<BTreeMap<String, String>, SecretError> {
        let Some(bytes) = atomic::read(&self.path)? else {
            return Ok(BTreeMap::new());
        };
        serde_json::from_slice(&bytes).map_err(|error| SecretError::Malformed {
            path: self.path.clone(),
            line: error.line(),
            column: error.column(),
        })
    }

    fn change(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, String>),
    ) -> Result<(), SecretError> {
        let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        self.folder.create()?;
        let mut all = self.all()?;
        change(&mut all);
        let bytes = serde_json::to_vec_pretty(&all).map_err(|e| WriteError {
            path: self.path.clone(),
            source: e.into(),
        })?;
        Ok(atomic::write(&self.path, &bytes)?)
    }
}

impl SecretSource for SecretFile {
    fn get(&self, key: SecretKey) -> Option<Redacted<String>> {
        self.read(key).ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn file(dir: &tempfile::TempDir) -> SecretFile {
        SecretFile::new(&DataRoot::new(dir.path().join("data")).unwrap())
    }

    fn secret(text: &str) -> Redacted<String> {
        Redacted::new(text.to_owned())
    }

    // SecretFileTests
    #[test]
    fn set_get_remove() {
        let dir = tempfile::tempdir().unwrap();
        let file = file(&dir);
        let linear = SecretKey::LinearApiKey;
        assert_eq!(file.get(linear), None);
        file.set(linear, &secret("lin_api_1")).unwrap();
        file.set(SecretKey::GrafanaToken, &secret("glsa_2"))
            .unwrap();
        assert_eq!(file.get(linear), Some(secret("lin_api_1")));
        file.set(linear, &secret("lin_api_3")).unwrap();
        assert_eq!(file.get(linear), Some(secret("lin_api_3")));
        file.remove(linear).unwrap();
        assert_eq!(file.get(linear), None);
        assert_eq!(file.get(SecretKey::GrafanaToken), Some(secret("glsa_2")));
        file.remove(SecretKey::LinearOAuthTokens).unwrap();
    }

    #[test]
    fn only_the_user_can_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = file(&dir);
        file.set(SecretKey::LinearApiKey, &secret("lin_api_1"))
            .unwrap();
        let mode =
            |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file.path), 0o600);
        assert_eq!(mode(file.folder.path()), 0o700);
        let left = std::fs::read_dir(file.folder.path()).unwrap();
        let left: Vec<_> = left.map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["secrets.json"]);
    }

    #[test]
    fn a_malformed_file_is_an_error_and_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = file(&dir);
        file.folder.create().unwrap();
        let linear = SecretKey::LinearApiKey;
        for broken in [
            &b"{\n  \"linear-api-key\": \"lin_api_1\",\n  \"linear-oauth\": \"b\",\n}\n"[..],
            b"not json",
            b"",
            b"\"lin_api_1\"",
            b"{\"linear-api-key\": \"lin_api_1\", \"later\": 1}",
            b"{\"linear-api-key\": \"lin_api_1\xff\"}",
        ] {
            std::fs::write(&file.path, broken).unwrap();
            assert_eq!(file.get(linear), None);
            for refused in [
                file.read(linear).map(|_| ()),
                file.set(linear, &secret("lin_api_2")),
                file.remove(linear),
            ] {
                let error = refused.unwrap_err();
                assert!(
                    matches!(&error, SecretError::Malformed { path, .. } if *path == file.path)
                );
                let said = format!("{error} {error:?}");
                assert!(said.contains("secrets.json"), "{said}");
                assert!(!said.contains("lin_api"), "{said}");
            }
            assert_eq!(std::fs::read(&file.path).unwrap(), broken);
        }

        std::fs::remove_file(&file.path).unwrap();
        assert_eq!(file.read(linear).unwrap(), None);
        file.set(linear, &secret("lin_api_2")).unwrap();
        assert_eq!(file.read(linear).unwrap(), Some(secret("lin_api_2")));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error_and_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = file(&dir);
        file.folder.create().unwrap();
        let elsewhere = dir.path().join("elsewhere.json");
        std::fs::write(&elsewhere, r#"{"linear-oauth":"b"}"#).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &file.path).unwrap();

        let linear = SecretKey::LinearApiKey;
        assert_eq!(file.get(linear), None);
        let error = file.set(linear, &secret("lin_api_1")).unwrap_err();
        assert!(matches!(&error, SecretError::Unreadable(e) if e.path == file.path));
        assert!(file.path.is_symlink());
        assert_eq!(
            std::fs::read_to_string(&elsewhere).unwrap(),
            r#"{"linear-oauth":"b"}"#
        );
    }

    #[test]
    fn the_names_are_the_swift_apps() {
        let dir = tempfile::tempdir().unwrap();
        let file = file(&dir);
        file.folder.create().unwrap();
        let saved =
            r#"{"linear-api-key":"a","linear-oauth":"b","grafana-api-key":"","later":"kept"}"#;
        std::fs::write(&file.path, saved).unwrap();
        assert_eq!(file.get(SecretKey::LinearApiKey), Some(secret("a")));
        assert_eq!(file.get(SecretKey::LinearOAuthTokens), Some(secret("b")));
        assert_eq!(file.get(SecretKey::GrafanaToken), None, "empty is not set");

        file.remove(SecretKey::LinearApiKey).unwrap();
        let left = std::fs::read_to_string(&file.path).unwrap();
        assert!(left.contains("kept") && !left.contains("linear-api-key"));
    }
}
