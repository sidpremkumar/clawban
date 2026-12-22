//! The box itself.

use std::path::PathBuf;
use std::rc::Rc;

use rune::{
    ClipboardContent, El, Key, KeyEvent, LineFill, PillStyle, Span, Tx, col, el, row, text_input,
};

use super::draft::{Draft, identifier};
use super::files::{Attachment, attachments};
use super::markdown::{Look, code_blocks, looks};
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{BOLD, SEMIBOLD, TypeRole, radius};
use crate::ui::{Button, icons};

/// The box's text is this tall at least and at most.
const HEIGHT: (f32, f32) = (20.0, 140.0);
/// Room between a code block's box and its text. The box takes it from the message box's own padding.
const BLOCK_ROOM: f32 = 6.0;

/// Keys that a list over the box, such as the cards after "@", takes before the box does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerKey {
    Up,
    Down,
    Tab,
    Escape,
    Submit,
}

/// What the button in the corner does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendButton {
    #[default]
    Send,
    /// A turn runs and nothing is typed.
    Stop,
    /// It was pressed, and the turn is still ending.
    Stopping,
}

type Run<S> = Rc<dyn Fn(&mut S, &mut Tx)>;
type OnFile<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;
type OnKey<S> = Rc<dyn Fn(&mut S, ComposerKey, &mut Tx) -> bool>;
type OnDrop<S> = Rc<dyn Fn(&mut S, &[PathBuf], &mut Tx)>;
type OnPaste<S> = Rc<dyn Fn(&mut S, &ClipboardContent, &mut Tx) -> bool>;
type FindDraft<S> = Rc<dyn for<'s> Fn(&'s mut S) -> &'s mut Draft>;

pub(super) struct Actions<S> {
    draft: FindDraft<S>,
    send: Run<S>,
    steer: Option<Run<S>>,
    stop: Run<S>,
    attach: Option<Run<S>>,
    key: OnKey<S>,
    drop: OnDrop<S>,
    paste: OnPaste<S>,
    pub(super) open_file: OnFile<S>,
    pub(super) remove_file: OnFile<S>,
}

pub(super) type Shared<S> = Rc<Actions<S>>;

/// What the box's keys and buttons do.
pub struct ComposerActions<S>(Actions<S>);

impl<S: 'static> ComposerActions<S> {
    /// `draft` finds the draft in the app's state, and `send` sends it.
    pub fn new(
        draft: impl for<'s> Fn(&'s mut S) -> &'s mut Draft + 'static,
        send: impl Fn(&mut S, &mut Tx) + 'static,
    ) -> Self {
        Self(Actions {
            draft: Rc::new(draft),
            send: Rc::new(send),
            steer: None,
            stop: Rc::new(|_, _| {}),
            attach: None,
            key: Rc::new(|_, _, _| false),
            drop: Rc::new(|_, _, _| {}),
            paste: Rc::new(|_, _, _| false),
            open_file: Rc::new(|_, _, _| {}),
            remove_file: Rc::new(|_, _, _| {}),
        })
    }

    /// ⌘⇧Return: sends into the turn that runs, rather than after it.
    pub fn on_steer(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.0.steer = Some(Rc::new(f));
        self
    }

    pub fn on_stop(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.0.stop = Rc::new(f);
        self
    }

    /// The paperclip: picks files.
    pub fn on_attach(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.0.attach = Some(Rc::new(f));
        self
    }

    /// Files dropped on the box.
    pub fn on_drop_files(mut self, f: impl Fn(&mut S, &[PathBuf], &mut Tx) + 'static) -> Self {
        self.0.drop = Rc::new(f);
        self
    }

    /// A paste, before the box takes its text. True if the app took it, as it does with a picture.
    pub fn on_paste(
        mut self,
        f: impl Fn(&mut S, &ClipboardContent, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.0.paste = Rc::new(f);
        self
    }

    /// Keys for a list over the box. True if the list took it.
    pub fn on_key(mut self, f: impl Fn(&mut S, ComposerKey, &mut Tx) -> bool + 'static) -> Self {
        self.0.key = Rc::new(f);
        self
    }

    pub fn on_open_file(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.0.open_file = Rc::new(f);
        self
    }

    pub fn on_remove_file(mut self, f: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.0.remove_file = Rc::new(f);
        self
    }
}

/// `Composer::new(&s.draft, "Message the captain…").build(&theme, actions)`.
pub struct Composer<'a> {
    draft: &'a Draft,
    placeholder: String,
    files: &'a [Attachment],
    button: SendButton,
    can_send: bool,
    autofocus: bool,
    controls: Vec<El>,
    extras: Vec<El>,
}

impl<'a> Composer<'a> {
    pub fn new(draft: &'a Draft, placeholder: impl Into<String>) -> Self {
        Self {
            draft,
            placeholder: placeholder.into(),
            files: &[],
            button: SendButton::Send,
            can_send: true,
            autofocus: false,
            controls: Vec::new(),
            extras: Vec::new(),
        }
    }

    pub fn files(mut self, files: &'a [Attachment]) -> Self {
        self.files = files;
        self
    }

    pub fn button(mut self, button: SendButton) -> Self {
        self.button = button;
        self
    }

    /// False while there is nobody to send to. An empty box can't be sent either way.
    pub fn can_send(mut self, can_send: bool) -> Self {
        self.can_send = can_send;
        self
    }

    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    /// Something after the paperclip, such as the model.
    pub fn control(mut self, control: El) -> Self {
        self.controls.push(control);
        self
    }

    /// Something before the send button.
    pub fn extra(mut self, extra: El) -> Self {
        self.extras.push(extra);
        self
    }

    pub fn build<S: 'static>(self, theme: &Theme, actions: ComposerActions<S>) -> El {
        let p = &theme.p;
        let shared: Shared<S> = Rc::new(actions.0);
        let sendable = self.can_send && !(self.draft.is_empty() && self.files.is_empty());
        let input = self.input(theme, &shared, sendable);
        let files = (!self.files.is_empty()).then(|| attachments(theme, self.files, &shared));
        let attach = shared.attach.clone().map(|attach| {
            Button::icon(&icons::PAPERCLIP, "Attach files")
                .key("composer-attach")
                .help("Attach files (or paste ⌘V / drag them in)")
                .on_press(move |s: &mut S, tx| attach(s, tx))
                .build(theme)
        });
        let button = send_button(self.button, sendable, p.red, &shared);
        let tools = row()
            .w_full()
            .center_y()
            .gap(4.0)
            .children(attach)
            .children(self.controls)
            .child(el().grow(1.0))
            .children(self.extras)
            .child(button.build(theme));
        let (border, width) = if self.draft.dropping {
            (p.accent, 2.0)
        } else if self.draft.is_focused() {
            (p.focus_ring, 1.0)
        } else {
            (p.hairline_strong, 1.0)
        };
        let (dropped, hovered) = (Rc::clone(&shared), shared);
        col()
            .role("group")
            .label("Message")
            .w_full()
            .gap(8.0)
            .px(10.0)
            .pt(9.0)
            .pb(7.0)
            .radius(radius::MD)
            .fill(p.card.color())
            .border(width, border.color())
            .on_drop_files(move |s: &mut S, files, tx| {
                (dropped.draft)(s).dropping = false;
                (dropped.drop)(s, files, tx);
            })
            .on_drop_hover(move |s: &mut S, over, _| (hovered.draft)(s).dropping = over)
            .children(files)
            .child(input)
            .child(tools)
    }

    fn input<S: 'static>(&self, theme: &Theme, shared: &Shared<S>, sendable: bool) -> El {
        let p = &theme.p;
        let style = theme.t.font(TypeRole::Body);
        let edit = &self.draft.edit;
        let block = if p.dark { 0.42 } else { 0.06 };
        let fills = code_blocks(&edit.text).into_iter().map(|at| {
            LineFill::new(at.start, at.end)
                .bg(ThemeColor::BLACK.faded(block))
                .radius(radius::MD)
                .outset(BLOCK_ROOM, 1.0)
        });
        let pill = PillStyle::new()
            .bg(p.accent.faded(0.20))
            .fg(p.text.color())
            .ring(p.accent.faded(0.50), 1.0)
            .radius(radius::SM)
            .pad_x(7.0);
        let (draft, keys, paste) = (Rc::clone(shared), Rc::clone(shared), Rc::clone(shared));
        let input = text_input(edit, style)
            .key("composer")
            .label("Message")
            .w_full()
            .min_w(0.0)
            .min_h(theme.t.scaled(HEIGHT.0))
            .max_h(theme.t.scaled(HEIGHT.1))
            .no_focus_ring()
            .color(p.text.color())
            .placeholder(self.placeholder.clone(), p.text_faint.color())
            .caret(p.accent.color(), p.accent.faded(0.35))
            .spans(self.spans(theme))
            .line_fills(fills)
            .pill_style(move |_| pill)
            .pill_copy_text(|link| Some(link.to_owned()))
            .on_edit(move |s: &mut S| &mut (draft.draft)(s).edit)
            .on_input_paste(move |s: &mut S, content, tx| paste_into(&paste, s, content, tx))
            .on_key_preview(move |s: &mut S, event, tx| press_key(&keys, s, event, sendable, tx));
        if self.autofocus {
            input.autofocus()
        } else {
            input
        }
    }

    fn spans(&self, theme: &Theme) -> Vec<Span> {
        let p = &theme.p;
        let edit = &self.draft.edit;
        let pills: Vec<_> = edit.pills().map(|(at, _)| at).collect();
        let in_pill = |at: usize| pills.iter().any(|pill| pill.contains(&at));
        let looks = looks(&edit.text);
        let looks = looks.into_iter().filter(|(at, _)| !in_pill(at.start));
        let looks = looks.map(|(at, look)| {
            let span = Span::new(at.start, at.end);
            match look {
                Look::Marker => span.weight(BOLD).color(p.accent.color()),
                Look::Code => span.mono().bg(p.text.faded(0.10), 0.0),
                Look::Block => span.mono(),
                Look::Fence => span.mono().color(p.text.faded(0.35)),
            }
        });
        let identifiers = pills.iter().filter_map(|pill| {
            let id = identifier(&edit.text[pill.clone()])?;
            Some(
                Span::new(pill.start, pill.start + id.len())
                    .mono()
                    .weight(SEMIBOLD),
            )
        });
        let mut spans: Vec<Span> = looks.chain(identifiers).collect();
        spans.sort_by_key(|span| span.start);
        spans
    }
}

/// The app has a look first. What it leaves goes in as text, with its links to cards as pills.
fn paste_into<S>(shared: &Shared<S>, s: &mut S, content: &ClipboardContent, tx: &mut Tx) -> bool {
    if (shared.paste)(s, content, tx) {
        return true;
    }
    let text = content.text();
    if text.is_empty() {
        return false;
    }
    (shared.draft)(s).insert(text);
    true
}

/// Return sends, with or without ⌘; ⌘⇧Return steers; Shift or Option with it starts a line.
fn press_key<S>(
    shared: &Shared<S>,
    s: &mut S,
    event: &KeyEvent,
    sendable: bool,
    tx: &mut Tx,
) -> bool {
    let mods = event.mods;
    let plain = !(mods.cmd || mods.shift || mods.alt || mods.ctrl);
    let for_list = match event.key {
        Key::Up if plain => ComposerKey::Up,
        Key::Down if plain => ComposerKey::Down,
        Key::Tab if plain => ComposerKey::Tab,
        Key::Escape => ComposerKey::Escape,
        Key::Enter => {
            // A word that an input method is still putting together ends first.
            if (shared.draft)(s).edit.preedit().is_some() {
                return false;
            }
            if mods.cmd && mods.shift && !mods.alt {
                if let Some(steer) = shared.steer.as_ref().filter(|_| sendable) {
                    steer(s, tx);
                }
                return true;
            }
            if mods.shift || mods.alt {
                (shared.draft)(s).new_line();
                return true;
            }
            if !(shared.key)(s, ComposerKey::Submit, tx) && sendable {
                (shared.send)(s, tx);
            }
            return true;
        }
        _ => return false,
    };
    (shared.key)(s, for_list, tx)
}

fn send_button<S: 'static>(
    button: SendButton,
    sendable: bool,
    red: ThemeColor,
    shared: &Shared<S>,
) -> Button {
    if button == SendButton::Send {
        let send = Rc::clone(&shared.send);
        let help = if shared.steer.is_some() {
            "Send (⏎ / ⌘⏎). ⌘⇧⏎ steers the running turn. ⇧⏎ starts a new line."
        } else {
            "Send (⏎ / ⌘⏎). ⇧⏎ starts a new line."
        };
        return Button::primary("Send")
            .key("composer-send")
            .shortcut("⌘⏎")
            .help(help)
            .disabled(!sendable)
            .on_press(move |s: &mut S, tx| send(s, tx));
    }
    let stop = Rc::clone(&shared.stop);
    Button::primary("Stop")
        .key("composer-stop")
        .leading(&icons::STOP)
        .tint(red)
        .help("Stop the agent's current turn. Queued messages stay queued.")
        .disabled(button == SendButton::Stopping)
        .on_press(move |s: &mut S, tx| stop(s, tx))
}
