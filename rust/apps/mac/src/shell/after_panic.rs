//! What the app hears of work in the background that panicked: the same as when it fails, so whoever waits stops waiting.

use clawban_engine::command::CommandError;
use clawban_engine::ports::PortError;
use clawban_engine::services::PANICKED;
use clawban_integrations::github::GhError;
use clawban_integrations::github::labels::LabelError;
use clawban_integrations::t3::db::DbError;

/// An answer of work that never got to give one.
pub trait AfterPanic {
    fn after_panic() -> Self;
}

impl<T, E: AfterPanic> AfterPanic for Result<T, E> {
    fn after_panic() -> Self {
        Err(E::after_panic())
    }
}

impl<T> AfterPanic for Option<T> {
    fn after_panic() -> Self {
        None
    }
}

impl<T> AfterPanic for Vec<T> {
    fn after_panic() -> Self {
        Self::new()
    }
}

impl AfterPanic for () {
    fn after_panic() -> Self {}
}

/// Why it failed, for the user.
impl AfterPanic for String {
    fn after_panic() -> Self {
        PANICKED.to_owned()
    }
}

impl<A: AfterPanic, B: AfterPanic> AfterPanic for (A, B) {
    fn after_panic() -> Self {
        (A::after_panic(), B::after_panic())
    }
}

impl AfterPanic for CommandError {
    fn after_panic() -> Self {
        Self::Broke
    }
}

impl AfterPanic for GhError {
    fn after_panic() -> Self {
        Self::Failed(PANICKED.to_owned())
    }
}

impl AfterPanic for LabelError {
    fn after_panic() -> Self {
        Self::Gh(GhError::after_panic())
    }
}

impl AfterPanic for DbError {
    fn after_panic() -> Self {
        Self::Unreadable(PANICKED.to_owned())
    }
}

impl AfterPanic for PortError {
    fn after_panic() -> Self {
        Self(PANICKED.to_owned())
    }
}
