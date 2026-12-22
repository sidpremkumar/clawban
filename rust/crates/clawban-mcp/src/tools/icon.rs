//! A board's icon: an emoji or a picture.

use std::path::{Path, PathBuf};

use clawban_domain::board::BoardIcon;
use clawban_domain::board::icon::{IconError, ImageKind, MAX_BYTES};
use clawban_domain::board::link::DeepLink;
use clawban_engine::command::{BoardCommand, BoardField, Command};
use serde::Deserialize;

use super::lookup::given;
use super::refusal::Refusal;
use super::show::BoardInfo;
use super::{Answer, Ask, Tool, ToolError};

/// The emoji `text` starts with, whole: with its skin tone and what is joined to it.
pub(super) fn emoji(text: &str) -> Result<BoardIcon, Refusal> {
    const JOINER: char = '\u{200D}';
    let refused = || Refusal::NotAnEmoji(text.to_owned());
    let is_flag_half = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    let goes_with = |c: char| matches!(c, '\u{FE0F}' | '\u{20E3}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}');
    let mut rest = text.trim().chars().peekable();
    let first = rest.next().filter(|c| is_emoji(*c)).ok_or_else(refused)?;
    let mut icon = String::from(first);
    if is_flag_half(first)
        && let Some(half) = rest.next_if(|c| is_flag_half(*c))
    {
        icon.push(half);
    }
    while let Some(next) = rest.next_if(|c| *c == JOINER || goes_with(*c)) {
        icon.push(next);
        if next == JOINER {
            icon.extend(rest.next());
        }
    }
    Ok(BoardIcon::Emoji(icon))
}

/// The blocks emoji are in. A few other signs in them pass too.
const fn is_emoji(c: char) -> bool {
    matches!(c,
        '©' | '®' | '‼' | '⁉' | '™' | 'ℹ' | '⌨' | '⏏' | 'Ⓜ' | '⤴' | '⤵' | '⭐' | '⭕' | '〰' | '〽' | '㊗' | '㊙'
        | '\u{2194}'..='\u{2199}' | '↩' | '↪' | '⌚' | '⌛' | '\u{23E9}'..='\u{23FA}' | '▪' | '▫' | '▶' | '◀'
        | '\u{25FB}'..='\u{25FE}' | '\u{2600}'..='\u{27BF}' | '\u{2B05}'..='\u{2B07}' | '⬛' | '⬜'
        | '\u{1F000}'..='\u{1FAFF}')
}

fn picture(path: &str, ask: &Ask<'_>) -> Result<Vec<u8>, Refusal> {
    let path = ask.in_home(path);
    if !path.is_absolute() {
        return Err(Refusal::RelativePath);
    }
    let shown = || path.display().to_string();
    let found = std::fs::metadata(&path)
        .ok()
        .filter(std::fs::Metadata::is_file);
    let found = found.ok_or_else(|| Refusal::NoImage(shown()))?;
    if usize::try_from(found.len()).map_or(true, |size| size > MAX_BYTES) {
        return Err(IconError::TooLarge.into());
    }
    std::fs::read(&path).map_err(|why| Refusal::UnreadableImage(shown(), why))
}

impl Ask<'_> {
    /// `path` with the user's home folder for a `~/` at its start.
    pub(super) fn in_home(&self, path: &str) -> PathBuf {
        match (path.strip_prefix("~/"), &self.wiring.home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => Path::new(path).to_owned(),
        }
    }
}

pub(super) struct SetBoardIcon;

#[derive(Deserialize)]
pub(super) struct IconArgs {
    board: Option<String>,
    board_id: Option<String>,
    emoji: Option<String>,
    image_url: Option<String>,
    image_path: Option<String>,
    clear: Option<bool>,
}

impl Tool for SetBoardIcon {
    type Args = IconArgs;
    type Output = BoardInfo;

    fn run(args: IconArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref().or(args.board_id.as_deref()))?;
        let path = given(args.image_path.as_deref());
        let sources = (
            given(args.emoji.as_deref()),
            given(args.image_url.as_deref()),
            path,
            args.clear == Some(true),
        );
        let given = [
            sources.0.is_some(),
            sources.1.is_some(),
            path.is_some(),
            sources.3,
        ];
        if given.into_iter().filter(|is| *is).count() != 1 {
            return Err(Refusal::OneIcon.into());
        }
        if path.is_some() {
            ask.guard.image_path()?;
        }
        let set = |icon| Command::from(BoardCommand::Edit(board.id, BoardField::Icon(icon)));
        let name = &board.name;
        let set_image = |image: Vec<u8>| -> Result<(Command, String), Refusal> {
            let kind = ImageKind::of(&image)?.extension().to_uppercase();
            let said = format!("Set the icon of \"{name}\" to a {kind} image.");
            let board = board.id;
            Ok((BoardCommand::SetIconImage { board, image }.into(), said))
        };
        let (command, said) = match sources {
            (Some(text), ..) => {
                let icon = emoji(text)?;
                let shown = match &icon {
                    BoardIcon::Emoji(shown) => shown.as_str(),
                    BoardIcon::Image { .. } => text,
                };
                let said = format!("Set the icon of \"{name}\" to {shown}.");
                (set(Some(icon)), said)
            }
            (_, Some(address), ..) => {
                let image = ask.engine.ports().lookups.picture(address);
                let image = image.map_err(Refusal::from)?.bytes;
                set_image(image)?
            }
            (_, _, Some(path), _) => {
                let image = picture(path, ask)?;
                set_image(image)?
            }
            _ => (set(None), format!("Cleared the icon of \"{name}\".")),
        };
        ask.engine.apply(command)?;
        let said = format!("{said} {}", DeepLink::Board(board.id).markdown());
        ask.board_now(board.id, said)
    }
}
