//! Shared by this crate's tests.

use clawban_domain::time::Timestamp;

/// When every test happens.
pub const NOW: Timestamp = Timestamp::from_unix(1_767_225_600);

/// A file in `tests/fixtures`.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
