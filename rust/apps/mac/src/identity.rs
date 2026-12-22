//! Which build this is, read from the bundle's own Info.plist. `rune.toml` and `scripts/bundle-mac.sh` write it.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The part of Info.plist the app uses. The code signature covers the file, as it does for Sparkle's `SU…` keys.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Identity {
    #[serde(rename = "CFBundleIdentifier")]
    pub bundle_id: String,
    #[serde(rename = "CFBundleDisplayName")]
    pub name: String,
    #[serde(rename = "CFBundleShortVersionString")]
    pub version: String,
    #[serde(rename = "CFBundleVersion")]
    pub build: String,
    #[serde(rename = "ClawbanUpdateStableFeed")]
    pub stable_feed: Option<String>,
    #[serde(rename = "ClawbanUpdateBetaFeed")]
    pub beta_feed: Option<String>,
    /// Base64 of the 32-byte Ed25519 key that signs the manifests.
    #[serde(rename = "ClawbanUpdatePublicKey")]
    pub public_key: Option<String>,
    /// The Apple team an update must be signed by.
    #[serde(rename = "ClawbanUpdateTeam")]
    pub team: Option<String>,
    /// Lab only: a `codesign` requirement to use instead of "an Apple Development certificate of that team", or
    /// `any`, for machines that have no Apple certificate. Debug builds only.
    #[serde(rename = "ClawbanUpdateRequirement")]
    pub requirement: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("not running from an app bundle")]
    NotBundled,
    #[error("can't read this app's Info.plist: {0}")]
    Plist(#[from] plist::Error),
}

impl Identity {
    /// `exe` is `<name>.app/Contents/MacOS/<binary>`.
    pub fn of(exe: &Path) -> Result<Self, IdentityError> {
        let plist = info_plist(exe).ok_or(IdentityError::NotBundled)?;
        Ok(plist::from_file(plist)?)
    }
}

fn info_plist(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent().filter(|dir| dir.ends_with("Contents/MacOS"))?;
    Some(macos.parent()?.join("Info.plist"))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn lab() -> Identity {
        Identity {
            bundle_id: "com.example.lab".into(),
            name: "Clawban Lab".into(),
            version: "0.1.1001".into(),
            build: "202601010001".into(),
            stable_feed: Some("https://example.com/stable.json".into()),
            beta_feed: Some("https://example.com/beta.json".into()),
            public_key: Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".into()),
            team: Some("TEAM123456".into()),
            requirement: None,
        }
    }

    #[test]
    fn reads_the_plist_beside_the_binary() {
        let folder = tempfile::tempdir().unwrap();
        let macos = folder.path().join("Clawban.app/Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        let plist = r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict>
            <key>CFBundleIdentifier</key><string>com.example.lab</string>
            <key>CFBundleDisplayName</key><string>Clawban Lab</string>
            <key>CFBundleShortVersionString</key><string>0.1.7</string>
            <key>CFBundleVersion</key><string>202601010000</string>
            <key>NSHighResolutionCapable</key><true/>
        </dict></plist>"#;
        std::fs::write(macos.join("../Info.plist"), plist).unwrap();
        let identity = Identity::of(&macos.join("clawban")).unwrap();
        assert_eq!(identity.bundle_id, "com.example.lab");
        assert_eq!(identity.version, "0.1.7");
        assert_eq!(identity.public_key, None);
    }

    #[test]
    fn a_bare_binary_has_no_identity() {
        let identity = Identity::of(Path::new("/tmp/target/debug/clawban"));
        assert!(matches!(identity, Err(IdentityError::NotBundled)));
    }
}
