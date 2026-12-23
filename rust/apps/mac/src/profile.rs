//! Whether this is the app users have installed or a build beside it. The bundle's id alone decides, once, when the app
//! starts; everything that differs takes it from here.

use std::path::PathBuf;

use clawban_mcp::McpProfile;
use clawban_mcp::profile::SHIPPED_BUNDLE;
use clawban_store::paths::DataRoot;

use crate::identity::{Identity, IdentityError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Its own folder and port, and it acts on agents only when asked to. A binary without a bundle is one too.
    Dev,
    /// Takes the Swift app's place: its folder, its port, its bridge.
    Release,
}

impl Profile {
    pub fn of(identity: &Result<Identity, IdentityError>) -> Self {
        match identity {
            Ok(identity) if identity.bundle_id == SHIPPED_BUNDLE => Self::Release,
            _ => Self::Dev,
        }
    }

    /// The bridge beside this program. Agents' settings name the installed one as the Swift app called it.
    pub fn bridge(self) -> std::io::Result<PathBuf> {
        let name = match self {
            Self::Dev => "clawban-mcp-bridge",
            Self::Release => "clawban-mcp",
        };
        Ok(std::env::current_exe()?.with_file_name(name))
    }

    /// How agents reach this build.
    pub fn mcp(self, root: &DataRoot) -> std::io::Result<McpProfile> {
        let bridge = self.bridge()?;
        Ok(match self {
            Self::Dev => McpProfile::dev(root, bridge),
            Self::Release => McpProfile::release(root.path(), bridge),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::tests::lab;

    #[test]
    fn only_the_real_bundle_id_makes_a_release() {
        assert_eq!(Profile::of(&Err(IdentityError::NotBundled)), Profile::Dev);
        for (id, profile) in [
            ("com.sidpremkumar.clawban", Profile::Release),
            ("com.sidpremkumar.clawban.runelab", Profile::Dev),
            ("com.example.lab", Profile::Dev),
        ] {
            let mut identity = lab();
            identity.bundle_id = id.to_owned();
            assert_eq!(Profile::of(&Ok(identity)), profile, "{id}");
        }
    }
}
