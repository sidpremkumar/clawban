//! The stored `SecretSource`: `secrets.json`, readable only by the user, with the names the Swift app uses.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};

use crate::atomic::{self, WriteError};
use crate::paths::DataRoot;

/// The user's secrets, one JSON object of names and values. Reads the file every time, so a key saved by hand counts
/// at once. A file that isn't readable counts as empty and is replaced by the next save, since a secret can always be
/// entered again.
#[derive(Debug)]
pub struct SecretFile {
    folder: DataRoot,
    path: PathBuf,
    /// Held from reading the file to replacing it, so two saves can't undo each other.
    saving: Mutex<()>,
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
    pub fn set(&self, key: SecretKey, value: &Redacted<String>) -> Result<(), WriteError> {
        self.change(|all| {
            all.insert(account(key).to_owned(), value.expose().clone());
        })
    }

    /// Forgets `key`. Fine when it isn't there.
    pub fn remove(&self, key: SecretKey) -> Result<(), WriteError> {
        if self.all().contains_key(account(key)) {
            self.change(|all| {
                all.remove(account(key));
            })
        } else {
            Ok(())
        }
    }

    fn all(&self) -> BTreeMap<String, String> {
        let bytes = atomic::read(&self.path).ok().flatten().unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    fn change(&self, change: impl FnOnce(&mut BTreeMap<String, String>)) -> Result<(), WriteError> {
        let _saving = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
        self.folder.create()?;
        let mut all = self.all();
        change(&mut all);
        let bytes = serde_json::to_vec_pretty(&all).map_err(|e| WriteError {
            path: self.path.clone(),
            source: e.into(),
        })?;
        atomic::write(&self.path, &bytes)
    }
}

impl SecretSource for SecretFile {
    fn get(&self, key: SecretKey) -> Option<Redacted<String>> {
        let value = self.all().remove(account(key))?;
        (!value.is_empty()).then(|| Redacted::new(value))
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
    fn an_unreadable_file_reads_as_empty_and_is_replaced_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let file = file(&dir);
        file.folder.create().unwrap();
        std::fs::write(&file.path, "not json").unwrap();
        assert_eq!(file.get(SecretKey::LinearApiKey), None);
        file.set(SecretKey::LinearApiKey, &secret("lin_api_1"))
            .unwrap();
        assert_eq!(file.get(SecretKey::LinearApiKey), Some(secret("lin_api_1")));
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
