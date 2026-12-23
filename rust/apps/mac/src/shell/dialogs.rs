//! The shell's own dialogs: naming a section, and what is asked before a board goes.

use clawban_domain::ids::{BoardId, SectionId};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::Field;
use rune::{El, TextEdit, Tx, col, el, row};

use super::state::AppState;

pub const SECTION_FIELD: &str = "section-name";
const WIDTH: f32 = 380.0;

pub enum Dialog {
    /// A new section, or another name for one. The name is typed into [`AppState::section_name`].
    Section(Option<SectionId>),
    DeleteBoard(BoardId),
    CompleteBoard {
        board: BoardId,
        reopen: bool,
    },
    /// The app was asked to be live and mustn't be, and why.
    NotLive(String),
    /// The Swift app's boards were taken over, and what came of it.
    TookOver(String),
}

impl AppState {
    /// Asks for a section's name, starting from `name`.
    pub fn ask_section_name(&mut self, section: Option<SectionId>, name: &str, tx: &mut Tx) {
        self.section_name = TextEdit::new(name);
        self.section_name.set_selection(0, name.len());
        self.dialog = Some(Dialog::Section(section));
        tx.focus(SECTION_FIELD, true);
    }
}

struct Words {
    title: String,
    body: String,
    confirm: &'static str,
    is_destructive: bool,
}

/// `None` when what it is about is gone.
fn words(app: &AppState, dialog: &Dialog) -> Option<Words> {
    let view = app.view()?;
    Some(match dialog {
        Dialog::Section(section) => {
            let (title, confirm) = match section {
                Some(_) => ("Rename Section", "Rename"),
                None => ("New Section", "Create"),
            };
            Words {
                title: title.to_owned(),
                body: "Sections group boards in the sidebar. Move a board in with its right-click menu."
                    .to_owned(),
                confirm,
                is_destructive: false,
            }
        }
        Dialog::DeleteBoard(id) => {
            let board = view.board(*id)?;
            let body = if board.linear.is_some() {
                "Removes the board from Clawban. Issues in Linear are not touched."
            } else {
                "Deletes the board and its cards. This can't be undone."
            };
            Words {
                title: format!("Delete “{}”?", board.name),
                body: body.to_owned(),
                confirm: "Delete Board",
                is_destructive: true,
            }
        }
        Dialog::CompleteBoard { board, reopen } => {
            let board = view.board(*board)?;
            let (verb, body, confirm) = if *reopen {
                (
                    "Reopen",
                    "The board shows its own icon again.",
                    "Reopen Board",
                )
            } else {
                (
                    "Complete",
                    "The board's captain and minion get no more updates until you reopen it. Cards stay editable.",
                    "Complete Board",
                )
            };
            Words {
                title: format!("{verb} “{}”?", board.name),
                body: body.to_owned(),
                confirm,
                is_destructive: false,
            }
        }
        Dialog::NotLive(why) => Words {
            title: "Clawban isn't live".to_owned(),
            body: format!(
                "{why}\n\nYou can look at the boards; no agent is started or written to."
            ),
            confirm: "OK",
            is_destructive: false,
        },
        Dialog::TookOver(what) => Words {
            title: "Your boards are here".to_owned(),
            body: what.clone(),
            confirm: "OK",
            is_destructive: false,
        },
    })
}

pub fn view(app: &AppState, theme: &Theme) -> Option<El> {
    let dialog = app.dialog.as_ref()?;
    let words = words(app, dialog)?;
    let p = &theme.p;
    let title = theme
        .text(&words.title, TypeRole::Title, p.text)
        .role("heading")
        .wrap();
    let field = matches!(dialog, Dialog::Section(_)).then(|| section_field(app, theme));
    let mut confirm = Button::primary(words.confirm)
        .key("dialog-confirm")
        .on_press(AppState::confirm);
    if words.is_destructive {
        confirm = confirm.tint(p.red);
    }
    let other = match dialog {
        Dialog::NotLive(_) => None,
        Dialog::TookOver(_) => Some(
            Button::secondary("Show Backup")
                .key("dialog-backup")
                .on_press(AppState::show_backup),
        ),
        _ => Some(
            Button::secondary("Cancel")
                .key("dialog-cancel")
                .on_press(|app: &mut AppState, _| app.dialog = None),
        ),
    };
    let panel = col()
        .key("dialog")
        .role("alertdialog")
        .label(words.title.clone())
        .w(WIDTH)
        .px(18.0)
        .py(16.0)
        .gap(10.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(12.0, 40.0, ThemeColor::rgba(0.0, 0.0, 0.0, 0.4).color())
        .modal(false, |app: &mut AppState| app.dialog = None)
        .child(title)
        .child(theme.text(&words.body, TypeRole::Body, p.text_dim).wrap())
        .children(field)
        .child(
            row()
                .w_full()
                .pt(6.0)
                .gap(8.0)
                .child(el().grow(1.0))
                .children(other.map(|button| button.build(theme)))
                .child(confirm.build(theme)),
        );
    Some(super::views::over(panel))
}

fn section_field(app: &AppState, theme: &Theme) -> El {
    Field::new("Name", &app.section_name)
        .placeholder("Name")
        .key(SECTION_FIELD)
        .on_edit(|app: &mut AppState| &mut app.section_name)
        .on_submit(AppState::confirm)
        .build(theme)
}
