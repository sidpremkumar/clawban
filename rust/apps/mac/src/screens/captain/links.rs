//! What the names in a chat lead to: the issues and pull requests of the board's cards, and Clawban's own links.

use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, ThreadId};
use clawban_domain::pr::ids::PrId;
use clawban_domain::search::mentions;
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_engine::ports::Openable;
use clawban_engine::query::View;
use clawban_integrations::linear::urls::identifier;
use clawban_kit::markdown::{LinkIndex, LinkedCard, LinkedPullRequest, Media, Source};
use clawban_kit::webview::picker;
use rune::Tx;

use super::chats::{FIELD, region};
use super::{pictures, source, subject};
use crate::shell::command::Command;
use crate::shell::state::AppState;

fn linked(card: &Card) -> LinkedCard {
    let issue = card.linear_issue();
    let pulls = card.agent.iter().flat_map(|agent| &agent.pull_requests);
    LinkedCard {
        link: DeepLink::Card(card.id).to_string(),
        issue: issue.map(|issue| (issue.identifier.clone(), issue.url.clone())),
        pull_requests: pulls
            .filter_map(|pr| {
                Some(LinkedPullRequest {
                    number: u32::try_from(pr.number).ok()?,
                    url: pr.url.clone(),
                    repository: pr.repository.clone(),
                })
            })
            .collect(),
    }
}

/// What a chat on `board` can link to.
pub fn index(view: &View, board: BoardId) -> LinkIndex {
    let cards: Vec<_> = view.cards_on(board).map(linked).collect();
    LinkIndex::new(&cards, view.linear_workspaces(&[])).on_board(board.to_string())
}

impl AppState {
    /// Opens a link in a message: Clawban's own here, a pull request where the user has them open, the rest in the app
    /// that takes it.
    ///
    /// With ⌘ held, what the link is about is named in the message instead.
    pub fn open_chat_link(&mut self, url: &str, tx: &mut Tx) {
        if tx.mods().cmd
            && let Some(reference) = self.reference_to(url)
        {
            self.mention_in_chat(&reference, tx);
            return;
        }
        if let Some(link) = DeepLink::parse(url) {
            self.run(Command::OpenLink(link), tx);
        } else {
            // Anything that isn't a pull request is opened as it is.
            self.open_pull_request_by_settings(url, tx);
        }
    }

    /// Opens a picture or a video in a message: a file in the app that takes it, one on the web in the browser.
    pub fn open_chat_media(&mut self, media: &Media, tx: &mut Tx) {
        match &media.source {
            Source::Local(path) => {
                let path = pictures::whole(path, Some(&source::home()));
                self.open_on_mac(&Openable::File(path), tx);
            }
            Source::Remote(url) => self.open_web_link(url, |_| url.clone(), tx),
        }
    }

    /// How a message names what `url` leads to: a card, a mission, or a pull request that no card has.
    pub fn reference_to(&self, url: &str) -> Option<String> {
        let view = self.view()?;
        let here = |card: &&Card| Some(card.board_id) == self.selected;
        let card = match DeepLink::parse(url) {
            Some(DeepLink::Card(id) | DeepLink::AgentChat(id)) => view.card(id),
            Some(DeepLink::Mission(id)) => {
                let (board, _) = view.mission(id)?;
                let facts = view.facts(board, self.seen());
                let mission = facts.iter().find(|mission| mission.id == id)?;
                return Some(mentions::mission_reference(mission));
            }
            Some(_) => return None,
            None => {
                if let Some(issue) = identifier(url) {
                    let is_it = |card: &&Card| {
                        let own = card.linear_issue();
                        own.is_some_and(|own| own.identifier.eq_ignore_ascii_case(&issue))
                    };
                    let mut cards = view.all_cards().iter().filter(is_it);
                    cards.clone().find(here).or_else(|| cards.next())
                } else {
                    let pr = PrId::parse(url)?;
                    let first = view.cards_with_pr(url).find(here);
                    let card = first.or_else(|| view.cards_with_pr(url).next());
                    if card.is_none() {
                        return Some(pr.url());
                    }
                    card
                }
            }
        };
        card.map(mentions::card_reference)
    }

    /// Names a card in the open chat's message.
    pub fn mention_card(&mut self, card: CardId, tx: &mut Tx) {
        let reference = self
            .view()
            .and_then(|view| view.card(card).map(mentions::card_reference));
        if let Some(reference) = reference {
            self.mention_in_chat(&reference, tx);
        }
    }

    /// Puts words in the message at its caret, spaced from those around them. A tab without a message box makes way for
    /// the chat.
    pub fn mention_in_chat(&mut self, reference: &str, tx: &mut Tx) {
        if let Some(thread) = self.chat_for_mention(tx) {
            self.write_in_chat(&thread, reference, tx);
        }
    }

    /// The same for a quote, which gets a line of its own.
    pub fn quote_in_chat(&mut self, quote: &str, tx: &mut Tx) {
        if let Some(thread) = self.chat_for_mention(tx) {
            self.write_quote(&thread, quote, tx);
        }
    }

    /// The chat whose message box is on show now.
    fn chat_for_mention(&mut self, tx: &mut Tx) -> Option<ThreadId> {
        let board = self.selected?;
        let edit = PanelEdit::ComposerForMention;
        self.apply(UiCommand::Panel { board, edit }, tx);
        Some(subject::on_show(self)?.thread().clone())
    }

    /// Puts words in the message to `thread`, as [`Self::mention_in_chat`] does, and the keyboard in its box once that is
    /// on show.
    pub fn write_in_chat(&mut self, thread: &ThreadId, words: &str, tx: &mut Tx) {
        let put = |text: &str, caret| mentions::insert(text, Some(caret), words);
        self.put_in_chat(thread, put, tx);
    }

    /// Puts a quote in the message to `thread`, with room for the question under it.
    pub fn write_quote(&mut self, thread: &ThreadId, quote: &str, tx: &mut Tx) {
        let put = |text: &str, caret| picker::insert(quote, text, Some(caret));
        self.put_in_chat(thread, put, tx);
    }

    /// `put` gives the message with the words in it at the caret, and where they end.
    fn put_in_chat(
        &mut self,
        thread: &ThreadId,
        put: impl FnOnce(&str, usize) -> (String, usize),
        tx: &mut Tx,
    ) {
        let chat = self.chats_mut().chat(thread);
        // A form may stand in the box's place: the message is what the user writes now.
        chat.aside = chat.form.as_ref().map(|(id, _)| id.clone());
        let caret = chat.draft.caret();
        let (text, end) = put(&chat.draft.markdown(), caret);
        chat.draft.insert(&text[caret..end]);
        chat.picker = super::chat::Picker::default();
        tx.focus_when_shown_in(region(thread), FIELD, false);
    }
}
