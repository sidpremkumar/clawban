//! What this build is made of: the Rune rev, the toolchain and the workspace's crates.

use rune::{Cx, El, ScrollSpec, col, row, text};
use rune_kit::Kit;
use toml_edit::{DocumentMut, TomlError};

use crate::command::{Command, Outcome};
use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};

pub const PANE: Pane = Pane {
    id: "about",
    title: "About",
    init: |states| states.insert(About::load()),
    view,
    scenes: &[("about", |w| w.open("about"))],
    commands: &[Command {
        name: "about",
        about: "Print the Rune rev, toolchain and crates",
        run: print,
    }],
};

/// Read from the manifests themselves, so it can't drift from what Cargo built.
const MANIFEST: &str = include_str!("../../../../Cargo.toml");
const TOOLCHAIN: &str = include_str!("../../../../rust-toolchain.toml");

#[derive(Debug, PartialEq)]
struct About {
    rune_rev: String,
    toolchain: String,
    crates: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
enum AboutError {
    #[error(transparent)]
    Toml(#[from] TomlError),
    #[error("{0} is missing")]
    Missing(&'static str),
}

impl About {
    fn load() -> Result<Self, AboutError> {
        Self::parse(MANIFEST, TOOLCHAIN)
    }

    fn parse(manifest: &str, toolchain: &str) -> Result<Self, AboutError> {
        let manifest: DocumentMut = manifest.parse()?;
        let toolchain: DocumentMut = toolchain.parse()?;
        let workspace = manifest
            .get("workspace")
            .ok_or(AboutError::Missing("[workspace]"))?;
        let rev = workspace
            .get("dependencies")
            .and_then(|deps| deps.get("rune")?.get("rev")?.as_str())
            .ok_or(AboutError::Missing("the Rune rev"))?;
        let channel = toolchain
            .get("toolchain")
            .and_then(|table| table.get("channel")?.as_str())
            .ok_or(AboutError::Missing("the toolchain channel"))?;
        let members = workspace
            .get("members")
            .and_then(|members| members.as_array())
            .ok_or(AboutError::Missing("the member list"))?;
        Ok(Self {
            rune_rev: rev.chars().take(8).collect(),
            toolchain: channel.to_owned(),
            crates: members
                .iter()
                .filter_map(|member| Some(member.as_str()?.to_owned()))
                .collect(),
        })
    }
}

fn print(_: &[String]) -> Outcome {
    let about = About::load()?;
    println!("rune {}\nrust {}", about.rune_rev, about.toolchain);
    for path in about.crates {
        println!("{path}");
    }
    Ok(())
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let about = match w.states.get::<Result<About, AboutError>>() {
        Some(Ok(about)) => about,
        Some(Err(error)) => {
            return empty_state(
                k,
                "Can't read the workspace manifest",
                error.to_string(),
                None,
            );
        }
        None => return empty_state(k, "Nothing to show", "The About pane has no state.", None),
    };
    let crates = about
        .crates
        .iter()
        .map(|path| text(path.as_str()).font(k.ty.ui).color(k.c.text_base));
    col()
        .key("about")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .px(24.0)
        .pb(24.0)
        .gap(12.0)
        .child(fact(
            k,
            "Rune",
            text(about.rune_rev.as_str())
                .font(k.ty.ui)
                .color(k.c.text_base),
        ))
        .child(fact(
            k,
            "Rust",
            text(about.toolchain.as_str())
                .font(k.ty.ui)
                .color(k.c.text_base),
        ))
        .child(fact(k, "Crates", col().gap(4.0).children(crates)))
}

fn fact(k: &Kit, name: &'static str, value: El) -> El {
    row()
        .key(name)
        .gap(16.0)
        .child(text(name).font(k.ty.ui).color(k.c.text_muted).w(64.0))
        .child(value)
}

#[cfg(test)]
mod tests {
    use clawban_kit::testing::{Golden, Tolerance, assert_golden};

    use super::*;

    #[test]
    fn reads_the_manifests() {
        let about = About::load().unwrap();
        assert_eq!(about.rune_rev.len(), 8);
        assert!(about.crates.contains(&"apps/workbench".to_owned()));
    }

    #[test]
    fn says_what_a_manifest_lacks() {
        let error = About::parse("[workspace]", "").unwrap_err();
        assert_eq!(error.to_string(), "the Rune rev is missing");
    }

    #[test]
    fn golden() {
        let golden = Golden {
            area: "workbench",
            name: "about",
            scene: "about",
            size: (900, 600),
            tolerance: Tolerance::default(),
        };
        assert_golden(crate::window::app(), &golden);
    }
}
