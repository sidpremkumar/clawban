//! A thread's transcript as the chat keeps it, and the rows it draws from that. Both change only where the thread did, so
//! a long chat costs nothing while it is quiet.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use clawban_domain::card::agent::RequestKind as Asked;
use clawban_domain::chat::activity::{ActivitySummary, Block, group};
use clawban_domain::chat::provenance::{Note, NoteKind as From, Provenance};
use clawban_domain::chat::transcript::{Image, Item, ItemKind, ItemStatus, Page, ToolKind};
use clawban_domain::ids::{CanvasId, TranscriptItemId};
use clawban_kit::chat::{
    self, ChatBlock, ChatImage, ChatItem, MessageText, NoteKind, Speaker, ToolCall,
};
use clawban_kit::markdown::{LinkIndex, Media, MediaKind, Source};

use crate::screens::bridge::requests;

/// What a request in the transcript asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub kind: Asked,
    /// How many things its form asks. `None` when only T3 can take the answer.
    pub form: Option<usize>,
}

/// One item of a thread, as its runtime has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Its place in the thread.
    pub ordinal: i64,
    pub item: Item,
    pub ask: Option<Ask>,
}

/// A thread's items, oldest first.
#[derive(Default)]
pub struct Thread {
    items: Vec<Item>,
    ordinals: Vec<i64>,
    asks: HashMap<TranscriptItemId, Ask>,
    known: HashSet<TranscriptItemId>,
}

impl Thread {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Puts new and changed items where they belong. Whether anything changed.
    pub fn merge(&mut self, lines: Vec<Line>) -> bool {
        let mut any = false;
        for Line { ordinal, item, ask } in lines {
            if let Some(ask) = ask {
                self.asks.insert(item.id.clone(), ask);
            }
            if self.known.insert(item.id.clone()) {
                let place = self.ordinals.partition_point(|at| *at <= ordinal);
                self.ordinals.insert(place, ordinal);
                self.items.insert(place, item);
                any = true;
                continue;
            }
            // What changes is nearly always at the end.
            if let Some(old) = self.items.iter_mut().rfind(|old| old.id == item.id)
                && *old != item
            {
                *old = item;
                any = true;
            }
        }
        any
    }

    /// How many messages the user has in it.
    pub fn sent(&self) -> usize {
        self.items
            .iter()
            .filter(|item| said(item).is_some())
            .count()
    }
}

/// What the user wrote, when they wrote it.
pub fn said(item: &Item) -> Option<&str> {
    match &item.kind {
        ItemKind::Message {
            is_user: true,
            text,
            from_agent,
            ..
        } if From::of(text, *from_agent).is_none() => Some(text),
        _ => None,
    }
}

/// What a tool call drew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drew {
    pub item: TranscriptItemId,
    pub canvas: Option<CanvasId>,
    /// A page of the chat's own.
    pub page: Option<Page>,
}

impl Drew {
    fn of(item: &Item, canvas: Option<&CanvasId>) -> Option<Self> {
        let page = match &item.kind {
            ItemKind::Tool(tool) => tool.page.clone(),
            _ => None,
        };
        (page.is_some() || canvas.is_some()).then(|| Self {
            item: item.id.clone(),
            canvas: canvas.cloned(),
            page,
        })
    }
}

/// One row of the chat.
#[derive(Debug)]
pub struct Row {
    pub block: ChatBlock,
    /// Another one means it looks different.
    pub version: u64,
    /// What its tool call drew, which goes under it.
    pub drew: Option<Drew>,
}

/// The rows on show, and what they were made from.
#[derive(Default)]
pub struct Rows {
    rows: Vec<Row>,
    made: HashMap<TranscriptItemId, (Item, ChatItem)>,
    /// The version given out last.
    last: u64,
}

impl Rows {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Forgets what was read from the items, as when the links in them lead elsewhere.
    pub fn forget(&mut self) {
        self.made.clear();
    }

    /// The rows for `thread` from its item at `start` on. Those that stayed the same keep their version.
    pub fn show(
        &mut self,
        thread: &Thread,
        start: usize,
        canvases: &HashMap<TranscriptItemId, CanvasId>,
        index: &LinkIndex,
    ) {
        let items = &thread.items[start.min(thread.items.len())..];
        let standalone = canvases.keys().cloned().collect();
        let before = std::mem::take(&mut self.rows).into_iter();
        let mut old: HashMap<String, Row> =
            before.map(|row| (row.block.id().to_owned(), row)).collect();
        let mut made = HashMap::with_capacity(items.len());
        let mut read = |item: &Item| {
            let kept = self.made.remove(&item.id).filter(|(from, _)| from == item);
            let (from, chat) = kept.unwrap_or_else(|| {
                let ask = thread.asks.get(&item.id).copied();
                (item.clone(), chat_item(item, ask, index))
            });
            made.insert(item.id.clone(), (from, chat.clone()));
            chat
        };
        for block in group(items, &standalone) {
            let (block, drew) = match block {
                Block::Item(item) => {
                    let drew = Drew::of(item, canvases.get(&item.id));
                    (ChatBlock::Item(read(item)), drew)
                }
                Block::Activity(work) => {
                    let summary = summary(&ActivitySummary::of(&work));
                    let items = work.into_iter().map(&mut read).collect();
                    (ChatBlock::Activity { summary, items }, None)
                }
            };
            let row = match old.remove(block.id()) {
                Some(row) if row.block == block && row.drew == drew => row,
                _ => {
                    self.last += 1;
                    Row {
                        block,
                        version: self.last,
                        drew,
                    }
                }
            };
            self.rows.push(row);
        }
        self.made = made;
    }
}

fn summary(of: &ActivitySummary) -> chat::ActivitySummary {
    chat::ActivitySummary {
        text: of.text.clone(),
        detail: of.detail.clone(),
        failed: of.failed,
        live: of.live,
        from_clawban: of.from_clawban,
    }
}

const fn tool_kind(kind: ToolKind) -> chat::ToolKind {
    match kind {
        ToolKind::Command => chat::ToolKind::Command,
        ToolKind::Edit => chat::ToolKind::Edit,
        ToolKind::Mcp => chat::ToolKind::Mcp,
        ToolKind::Search => chat::ToolKind::Search,
        ToolKind::Web => chat::ToolKind::Web,
        ToolKind::Subagent => chat::ToolKind::Subagent,
        ToolKind::Other => chat::ToolKind::Other,
    }
}

const fn status(status: ItemStatus) -> chat::ItemStatus {
    match status {
        ItemStatus::Pending | ItemStatus::Running => chat::ItemStatus::Running,
        ItemStatus::Waiting => chat::ItemStatus::Waiting,
        ItemStatus::Completed | ItemStatus::Unknown => chat::ItemStatus::Done,
        ItemStatus::Failed => chat::ItemStatus::Failed,
        ItemStatus::Interrupted | ItemStatus::Cancelled => chat::ItemStatus::Stopped,
    }
}

const fn note_kind(kind: From) -> NoteKind {
    match kind {
        // The kit has no mark of its own for a mission mate.
        From::From(Provenance::Captain | Provenance::MissionMate) => NoteKind::Captain,
        From::From(Provenance::Minion) => NoteKind::Minion,
        From::From(Provenance::Clawban) => NoteKind::Clawban,
        From::From(Provenance::Inbox) => NoteKind::Inbox,
        From::Instructions => NoteKind::Instructions,
    }
}

pub fn picture(name: &str, path: &str) -> Media {
    Media {
        kind: MediaKind::Image,
        alt: name.to_owned(),
        source: Source::Local(path.to_owned()),
    }
}

fn image(image: &Image) -> ChatImage {
    ChatImage {
        media: picture(&image.name, &image.path),
        sent_as_path: image.sent_as_path,
    }
}

fn chat_item(item: &Item, ask: Option<Ask>, index: &LinkIndex) -> ChatItem {
    let text = |speaker, text: &str| Rc::new(MessageText::new(speaker, text, index));
    let kind = match &item.kind {
        ItemKind::Message {
            is_user,
            text: words,
            images,
            from_agent,
        } => {
            let note = Note::parse(words, *from_agent).filter(|_| *is_user);
            if let Some(note) = note {
                chat::ItemKind::Note {
                    kind: note_kind(note.kind),
                    summary: note.summary,
                    body: text(Speaker::Agent, &note.body),
                }
            } else {
                let speaker = if *is_user {
                    Speaker::User
                } else {
                    Speaker::Agent
                };
                chat::ItemKind::Message {
                    speaker,
                    text: text(speaker, words),
                    images: images.iter().map(image).collect(),
                }
            }
        }
        ItemKind::Reasoning(text) => chat::ItemKind::Reasoning(text.clone()),
        ItemKind::Tool(tool) => chat::ItemKind::Tool(ToolCall {
            kind: tool_kind(tool.kind),
            summary: tool.summary.clone(),
            input: tool.input.clone(),
            output: tool.output.clone(),
        }),
        ItemKind::Request(text) => chat::ItemKind::Request {
            kind: requests::kind(ask.map_or(Asked::Question, |ask| ask.kind)),
            text: text.clone(),
            form: ask.and_then(|ask| ask.form),
        },
        ItemKind::Notice { text, is_error } => chat::ItemKind::Notice {
            text: text.clone(),
            error: *is_error,
        },
    };
    let made = ChatItem::new(item.id.to_string(), kind).status(status(item.status));
    if item.streaming {
        made.streaming()
    } else {
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(ordinal: i64, kind: ItemKind) -> Line {
        Line {
            ordinal,
            item: Item {
                id: TranscriptItemId::new(format!("i{ordinal}")),
                status: ItemStatus::Completed,
                streaming: false,
                kind,
            },
            ask: None,
        }
    }

    fn says(ordinal: i64, text: &str) -> Line {
        let kind = ItemKind::Message {
            is_user: ordinal % 2 == 0,
            text: text.to_owned(),
            images: Vec::new(),
            from_agent: false,
        };
        line(ordinal, kind)
    }

    fn body(row: &Row) -> &Rc<MessageText> {
        match &row.block {
            ChatBlock::Item(ChatItem {
                kind: chat::ItemKind::Message { text, .. },
                ..
            }) => text,
            other => panic!("not a message: {other:?}"),
        }
    }

    #[test]
    fn items_go_where_they_belong_and_the_same_one_changes_nothing() {
        let mut thread = Thread::default();
        assert!(thread.merge(vec![says(1, "a"), says(5, "c")]));
        assert!(thread.merge(vec![says(3, "b")]));
        assert_eq!(thread.ordinals, [1, 3, 5]);
        assert!(!thread.merge(vec![says(3, "b")]));
        assert!(thread.merge(vec![says(3, "B")]));
        assert_eq!(thread.items.len(), 3);
    }

    #[test]
    fn what_is_added_leaves_the_rows_before_it_alone() {
        let (mut thread, mut rows) = (Thread::default(), Rows::default());
        let (none, index) = (HashMap::new(), LinkIndex::default());
        thread.merge((0..20).map(|i| says(i, "**Hello**")).collect());
        rows.show(&thread, 0, &none, &index);
        let before: Vec<_> = rows
            .rows()
            .iter()
            .map(|r| (r.version, body(r).clone()))
            .collect();

        thread.merge(vec![says(20, "New")]);
        rows.show(&thread, 0, &none, &index);
        assert_eq!(rows.rows().len(), 21);
        for (row, (version, text)) in rows.rows().iter().zip(&before) {
            assert_eq!(row.version, *version);
            assert!(Rc::ptr_eq(body(row), text), "its markdown was read again");
        }

        thread.merge(vec![says(20, "Newer")]);
        rows.show(&thread, 0, &none, &index);
        assert_ne!(rows.rows()[20].version, 21);
        assert_eq!(rows.rows()[19].version, before[19].0);
    }

    #[test]
    fn work_between_messages_is_one_row_and_a_canvas_stands_alone() {
        let (mut thread, mut rows) = (Thread::default(), Rows::default());
        let think = || ItemKind::Reasoning("Hm".to_owned());
        thread.merge(vec![
            says(1, "a"),
            line(2, think()),
            line(3, think()),
            line(4, think()),
        ]);
        rows.show(&thread, 0, &HashMap::new(), &LinkIndex::default());
        assert_eq!(rows.rows().len(), 2);
        let canvas = HashMap::from([(TranscriptItemId::new("i3"), CanvasId::new("cv-1"))]);
        rows.show(&thread, 0, &canvas, &LinkIndex::default());
        assert_eq!(rows.rows().len(), 4);
        let drew = rows.rows()[2].drew.as_ref().unwrap();
        assert_eq!(drew.canvas, Some(CanvasId::new("cv-1")));
    }

    #[test]
    fn only_the_users_own_words_count_as_sent() {
        let mut thread = Thread::default();
        let mut note = says(4, "[Clawban] Inbox triage: 1 new item");
        if let ItemKind::Message { from_agent, .. } = &mut note.item.kind {
            *from_agent = true;
        }
        thread.merge(vec![says(1, "agent"), says(2, "mine"), note]);
        assert_eq!(thread.sent(), 1);
    }
}
