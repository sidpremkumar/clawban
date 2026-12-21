//! Secret names, and the `SecretSource` trait that integrations receive secrets through.
//!
//! The store implements [`SecretSource`] over the Keychain; integrations take `&dyn SecretSource` as a parameter
//! and never learn where a secret is kept.

use std::fmt;

/// A secret Clawban keeps for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SecretKey {
    /// A personal Linear API key.
    LinearApiKey,
    /// The tokens from signing in with Linear, as the JSON the sign-in saved.
    LinearOAuthTokens,
    /// A Grafana service account token.
    GrafanaToken,
}

/// Where integrations get secrets from.
pub trait SecretSource {
    /// The secret kept under `key`, or `None` when the user hasn't set it.
    fn get(&self, key: SecretKey) -> Option<Redacted<String>>;
}

/// A value that must not reach a log: `Debug` and `Display` print a placeholder, and it can't be serialized.
#[derive(Clone, PartialEq, Eq)]
pub struct Redacted<T>(T);

impl<T> Redacted<T> {
    /// Hides `value`.
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// The value itself, for the one call that needs it.
    pub const fn expose(&self) -> &T {
        &self.0
    }

    /// Unwraps the value.
    pub fn into_exposed(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct OneKey;

    impl SecretSource for OneKey {
        fn get(&self, key: SecretKey) -> Option<Redacted<String>> {
            (key == SecretKey::GrafanaToken).then(|| Redacted::new("glsa_example".to_owned()))
        }
    }

    #[test]
    fn a_secret_never_prints_its_content() {
        let source: &dyn SecretSource = &OneKey;
        let token = source.get(SecretKey::GrafanaToken).unwrap();
        let printed = format!("{token} {token:?} {token:#?} {:?}", Some(&token));
        assert!(
            !printed.contains("glsa") && !printed.contains("12"),
            "{printed}"
        );
        assert_eq!(token.expose(), "glsa_example");
        assert!(source.get(SecretKey::LinearApiKey).is_none());
    }
}
