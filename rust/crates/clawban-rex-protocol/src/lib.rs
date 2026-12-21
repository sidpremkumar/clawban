//! The JSON that `clawban-rex-hook` writes and the app reads: hook payloads and Rex state files.
//!
//! Must not import any other workspace crate, and depends only on `serde` and `serde_json`: the hook binary
//! links this and has to start in a few milliseconds.
