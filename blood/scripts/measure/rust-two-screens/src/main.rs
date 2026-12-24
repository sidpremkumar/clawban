//! The Rust side of the measurement: a board of 2,000 cards, or a chat of 2,000 messages, made of `clawban-kit`'s parts.
//! `$MEASURE_SCENE` is `board`, `chat` or `spinner` (the chat with a turn running), `$MEASURE_DATA` the folder data.py wrote.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use clawban_kit::board::{
    Board, BoardCard, BoardColumn, BoardState, CardFace, CardMeta, Issue, Priority, card_height,
    card_width,
};
use clawban_kit::chat::{
    ChatActions, ChatBlock, ChatCx, ChatItem, ChatState, ItemKind, MessageText, NoLookup, Speaker,
    ToolCall, ToolKind, chat_block,
};
use clawban_kit::composer::{Composer, ComposerActions, Draft};
use clawban_kit::markdown::LinkIndex;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::TypeRole;
use rune::{App, AppSpec, Cx, El, GrowthSpec, ScrollSpec, col, el, memo, row};
use serde_json::Value;

const SIZE: (f32, f32) = (1400.0, 900.0);
/// The chat's sides, the line over the message box, and the spinner in it, as large as the trial's.
const EDGE: f32 = 16.0;
const LINE: f32 = 26.0;
const SPINNER: f32 = 10.5;
/// The message box and the room under it. Fixed, so that the spinner's place is known without asking for the layout.
const BELOW: f32 = 110.0;

unsafe extern "C" {
    /// `blood/spikes/screen/native/spinner.m`
    fn screen_spinner_place(host: u64, x: f32, y: f32, side: f32, dark: u64);
    /// `window.m`
    fn measure_spinner_to_front();
}

struct Screens {
    scene: String,
    theme: Rc<Theme>,
    board: BoardState,
    faces: Rc<HashMap<Rc<str>, Rc<CardFace>>>,
    chat: Vec<ChatBlock>,
    chat_state: ChatState,
    draft: Draft,
}

fn words(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn color(hex: &str) -> ThemeColor {
    let part = |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or_default()) / 255.0;
    ThemeColor::rgb(part(1), part(3), part(5))
}

fn face(card: &Value) -> CardFace {
    let mut face = CardFace::new(words(card, "title"));
    face.meta = CardMeta {
        issue: Some(Issue { id: words(card, "issue").into(), assignee: None }),
        priority: match card["priority"].as_u64() {
            Some(1) => Priority::Urgent,
            Some(2) => Priority::High,
            Some(3) => Priority::Medium,
            Some(4) => Priority::Low,
            _ => Priority::None,
        },
        labels: card["label"].as_str().map(Into::into).into_iter().collect(),
        ..CardMeta::default()
    };
    face
}

fn block(message: &Value) -> ChatBlock {
    let text = words(message, "text");
    let said = |speaker| ItemKind::Message {
        speaker,
        text: Rc::new(MessageText::new(speaker, &text, &LinkIndex::default())),
        images: Vec::new(),
    };
    let kind = match message["who"].as_str() {
        Some("you") => said(Speaker::User),
        Some("tool") => ItemKind::Tool(ToolCall {
            kind: ToolKind::Command,
            summary: format!("Ran `{text}`"),
            input: Some(text),
            output: Some(words(message, "output")),
        }),
        _ => said(Speaker::Agent),
    };
    ChatBlock::Item(ChatItem::new(words(message, "id"), kind))
}

impl Screens {
    /// Only what the scene shows is read, as either screen would be on its own.
    fn read(scene: String, data: &std::path::Path) -> Result<Self, Box<dyn std::error::Error>> {
        let theme = Rc::<Theme>::default();
        let file = if scene == "board" { "board.json" } else { "chat.json" };
        let json: Value = serde_json::from_slice(&std::fs::read(data.join(file))?)?;
        let mut faces = HashMap::new();
        let columns = list(&json, "columns").iter().map(|column| {
            let cards = list(column, "cards").iter().map(|card| {
                let (id, face) = (Rc::<str>::from(words(card, "id")), Rc::new(face(card)));
                faces.insert(id.clone(), face.clone());
                let height = card_height(&face, card_width(theme.t), theme.t);
                BoardCard { id, title: face.title.clone(), height }
            });
            BoardColumn {
                cards: cards.collect(),
                id: words(column, "id").into(),
                title: words(column, "title").into(),
                color: color(&words(column, "color")).color(),
            }
        });
        let board = BoardState::new(columns.collect());
        let chat = list(&json, "messages").iter().map(block).collect();
        let (faces, chat_state, draft) = (Rc::new(faces), ChatState::default(), Draft::default());
        Ok(Self { scene, theme, board, faces, chat, chat_state, draft })
    }
}

fn board(s: &Screens, cx: &Cx<Screens>) -> El {
    let faces = s.faces.clone();
    Board::new(|s: &mut Screens| Some(&mut s.board))
        .theme(s.theme.clone())
        .faces(move |id| faces.get(id).cloned())
        .on_event(|_: &mut Screens, _, _| {})
        .build(&s.board, cx)
}

fn message(s: &Screens, at: usize) -> El {
    let block = &s.chat[at];
    memo(block.id(), s.chat_state.version_of(block), || {
        let actions = ChatActions::new(|s: &mut Screens| &mut s.chat_state, |_, _, _| {});
        let width = SIZE.0 - 2.0 * EDGE;
        chat_block(&ChatCx { theme: &s.theme, state: &s.chat_state, actions: &actions, lookup: &NoLookup, width }, block)
    })
}

fn chat(s: &Screens) -> El {
    let (theme, p) = (&s.theme, &s.theme.p);
    let rows = col()
        .key("messages")
        .w_full()
        .gap(12.0)
        .growth(GrowthSpec::default())
        .virtual_rows(s.chat.len(), 40.0, |s: &Screens, i| s.chat[i].id().into(), message)
        .virtual_rows_version(s.chat.len());
    let scroller = col().key("chat").w_full().grow(1.0).min_h(0.0).px(EDGE).py(12.0);
    let note = if s.scene == "spinner" { "The captain is working…" } else { "2,000 messages" };
    // The spinner is a view of AppKit's over the room left for it here.
    let line = row().w_full().h(LINE).shrink_by(0.0).center_y().gap(6.0).px(EDGE)
        .child(el().size(SPINNER, SPINNER))
        .child(theme.text(note, TypeRole::Micro, p.text_faint));
    let actions = ComposerActions::new(|s: &mut Screens| &mut s.draft, |_, _| {});
    let composer = Composer::new(&s.draft, "Message the captain").build(theme, actions);
    col().w_full().h_full()
        .child(scroller.scroll(ScrollSpec::stick_bottom()).child(rows))
        .child(line)
        .child(col().w_full().h(BELOW).shrink_by(0.0).px(EDGE).child(composer))
}

fn view(s: &Screens, cx: &mut Cx<Screens>) -> El {
    let shown = if s.scene == "board" { board(s, cx) } else { chat(s) };
    col().w_full().h_full().fill(s.theme.p.canvas.color()).child(shown)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let scene = std::env::var("MEASURE_SCENE").unwrap_or_else(|_| "board".to_owned());
    let data = PathBuf::from(std::env::var_os("MEASURE_DATA").ok_or("MEASURE_DATA isn't set")?);
    let screens = Screens::read(scene, &data)?;
    let spins = screens.scene == "spinner";
    App::new(AppSpec::without_init("Rust two screens", SIZE, view))
        .init(move || screens)
        .on_ready(move |_| {
            if spins {
                let y = SIZE.1 - BELOW - (LINE + SPINNER) / 2.0;
                // SAFETY: Rune calls this on the main thread, once its window is up.
                unsafe {
                    screen_spinner_place(0, EDGE, y, SPINNER, 1);
                    measure_spinner_to_front();
                }
            }
        })
        .run();
    Ok(())
}
