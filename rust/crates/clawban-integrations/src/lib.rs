//! Everything Clawban talks to outside its own data: child processes, Git, GitHub, T3 Code, Linear, Grafana,
//! Rex, Clove and Hex.
//!
//! May import `clawban-domain` and `clawban-rex-protocol`. Must not import `clawban-store`: secrets reach it
//! through the `SecretSource` trait in `clawban_domain::secrets`. Must not import the engine or Rune.

pub mod clove;
pub mod git;
pub mod github;
pub mod grafana;
pub mod hex;
pub mod http;
pub mod linear;
pub mod poller;
pub mod process;
pub mod rex;
pub mod t3;
pub mod theme_sync;
pub mod worktree;

#[cfg(test)]
mod tests {
    /// rustls panics here when Cargo features link two crypto providers, or none.
    #[test]
    #[expect(deprecated, reason = "dependencies still pick the provider this way")]
    fn one_tls_crypto_provider_is_linked() {
        let _ = rustls::ClientConfig::builder();
    }
}
