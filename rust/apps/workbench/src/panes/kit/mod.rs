//! The design kit's gallery: every component of `clawban-kit`, in any theme.

mod board;
mod chat;
mod primitives;
mod states;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use clawban_kit::board::LinearNote;
use clawban_kit::theme::{Appearance, Palette, Theme, ThemeDefinition};
use clawban_kit::tokens::{Platform, Tokens, TypeRole, Zoom};
use clawban_kit::ui::{Button, segmented};
use rune::{Cx, El, ScrollSpec, Tx, col, el, row};
use rune_kit::Kit;

use crate::pane::{Pane, Scene, Workbench};
use board::BoardDemo;
use chat::ChatDemo;
use primitives::Primitives;

pub const PANE: Pane = Pane {
    id: "kit",
    title: "Kit",
    init: |states| states.insert(Gallery::default()),
    view,
    scenes: SCENES,
    commands: &[],
};

const SCENES: &[Scene] = &[
    ("kit", |w| show(w, Page::Primitives, Look::CLASSIC)),
    ("kit/primitives", |w| {
        show(w, Page::Primitives, Look::CLASSIC)
    }),
    ("kit/primitives-iris", |w| {
        show(w, Page::Primitives, Look::IRIS)
    }),
    ("kit/primitives-light", |w| {
        show(w, Page::Primitives, Look::LIGHT)
    }),
    ("kit/primitives-iphone", |w| {
        show(w, Page::Primitives, Look::IPHONE)
    }),
    ("kit/popover", |w| {
        show(w, Page::Primitives, Look::CLASSIC);
        gallery(w).primitives.color_open = true;
    }),
    ("kit/popover-iphone", |w| {
        show(w, Page::Primitives, Look::IPHONE);
        gallery(w).primitives.color_open = true;
    }),
    ("kit/board", |w| show(w, Page::Board, Look::CLASSIC)),
    ("kit/board-iris", |w| show(w, Page::Board, Look::IRIS)),
    ("kit/board-light", |w| {
        show(w, Page::Board, Look::LIGHT);
        gallery(w).board.tinted = true;
    }),
    ("kit/board-narrow", |w| {
        show(w, Page::Board, Look::CLASSIC);
        let board = &mut gallery(w).board;
        board.state.set_collapsed("backlog", true);
        board.bar.linear = Some(LinearNote::Failed {
            error: "401 Unauthorized".into(),
        });
        board.owed.open = true;
    }),
    ("kit/board-drag", |w| {
        show(w, Page::Board, Look::CLASSIC);
        gallery(w).board.pose_drag();
    }),
    ("kit/board-flight", |w| {
        show(w, Page::Board, Look::CLASSIC);
        gallery(w).board.pose_flight();
    }),
    ("kit/chat", |w| show(w, Page::Chat, Look::CLASSIC)),
    ("kit/chat-iris", |w| show(w, Page::Chat, Look::IRIS)),
    ("kit/chat-light", |w| show(w, Page::Chat, Look::LIGHT)),
    ("kit/states", |w| show(w, Page::States, Look::CLASSIC)),
    ("kit/states-iris", |w| show(w, Page::States, Look::IRIS)),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Primitives,
    Board,
    Chat,
    States,
}

impl Page {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Primitives, "Primitives"),
        (Self::Board, "Board"),
        (Self::Chat, "Chat"),
        (Self::States, "States"),
    ];
}

/// What the gallery is drawn in. Theme 0 is the app's own; the rest are the built-in ones.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    theme: usize,
    appearance: Appearance,
    tokens: Tokens,
}

impl Look {
    const CLASSIC: Self = Self {
        theme: 0,
        appearance: Appearance::Dark,
        tokens: Tokens::MAC,
    };
    const IRIS: Self = Self {
        theme: 2,
        ..Self::CLASSIC
    };
    const LIGHT: Self = Self {
        theme: 1,
        appearance: Appearance::Light,
        ..Self::CLASSIC
    };
    const IPHONE: Self = Self {
        tokens: Tokens::IPHONE,
        ..Self::CLASSIC
    };

    fn build(self) -> Rc<Theme> {
        let palette = match self.theme.checked_sub(1) {
            None => Palette::CLASSIC,
            Some(index) => ThemeDefinition::built_in()[index].palette(self.appearance),
        };
        Rc::new(Theme::new(palette, self.tokens))
    }
}

struct Gallery {
    page: Page,
    look: Look,
    theme: Rc<Theme>,
    primitives: Primitives,
    board: BoardDemo,
    chat: ChatDemo,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            page: Page::Primitives,
            look: Look::CLASSIC,
            theme: Look::CLASSIC.build(),
            primitives: Primitives::default(),
            board: BoardDemo::default(),
            chat: ChatDemo::default(),
        }
    }
}

impl Gallery {
    fn set_look(&mut self, look: Look) {
        self.look = look;
        self.theme = look.build();
        self.board.resize(look.tokens);
    }
}

fn show(w: &mut Workbench, page: Page, look: Look) {
    let mut gallery = Gallery {
        page,
        ..Gallery::default()
    };
    gallery.set_look(look);
    w.states.insert(gallery);
    w.open("kit");
}

/// The gallery. `init` put it there, and nothing takes it away.
fn gallery(w: &mut Workbench) -> &mut Gallery {
    if w.states.get::<Gallery>().is_none() {
        w.states.insert(Gallery::default());
    }
    w.states
        .get_mut::<Gallery>()
        .expect("the gallery was just put there")
}

/// Moves on what is timed: the claw's cards, and "Copied".
pub fn poll(w: &mut Workbench, now: f64, tx: &mut Tx) -> bool {
    let gallery = gallery(w);
    let (board, chat) = (&mut gallery.board.state, &mut gallery.chat.state);
    let moved = board.poll(now);
    let faded = chat.poll(now);
    board.arm(tx);
    chat.arm(tx);
    moved || faded
}

fn view(w: &Workbench, cx: &mut Cx<Workbench>, _: &Kit) -> El {
    let Some(state) = w.states.get::<Gallery>() else {
        return el();
    };
    let theme = &*state.theme;
    let mut layer = Vec::new();
    let page = match state.page {
        Page::Primitives => primitives::view(theme, &state.primitives, &mut layer),
        Page::Board => board::view(&state.theme, &state.board, cx, &mut layer),
        Page::Chat => chat::view(theme, &state.chat),
        Page::States => states::view(theme),
    };
    let body = col()
        .key("kit-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page);
    el().w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(theme.p.canvas.color())
        .child(col().w_full().h_full().child(switches(state)).child(body))
        .children(layer)
}

fn switches(state: &Gallery) -> El {
    let (theme, look) = (&*state.theme, state.look);
    let built_in = ThemeDefinition::built_in()
        .into_iter()
        .map(|each| each.name);
    let names = std::iter::once("Clawban".into()).chain(built_in);
    let themes = names.enumerate().map(|(index, name)| {
        Button::secondary(name)
            .key(format!("theme-{index}"))
            .selected(look.theme == index)
            .on_press(move |w: &mut Workbench, _| {
                let gallery = gallery(w);
                gallery.set_look(Look {
                    theme: index,
                    ..gallery.look
                });
            })
            .build(theme)
    });
    let pages = Page::ALL.map(|(_, name)| name);
    let page = Page::ALL
        .iter()
        .position(|(page, _)| *page == state.page)
        .unwrap_or(0);
    let zoom = |label: &'static str, step: fn(Zoom) -> Zoom| {
        Button::secondary(label)
            .on_press(move |w: &mut Workbench, _| {
                let gallery = gallery(w);
                let tokens = gallery.look.tokens;
                gallery.set_look(Look {
                    tokens: tokens.zoomed(step(tokens.zoom)),
                    ..gallery.look
                });
            })
            .build(theme)
    };
    let line = || row().w_full().center_y().gap(6.0);
    let first = line()
        .child(segmented(
            theme,
            "Page",
            &pages,
            page,
            |w: &mut Workbench, i, _| {
                gallery(w).page = Page::ALL[i].0;
            },
        ))
        .child(el().grow(1.0))
        .child(segmented(
            theme,
            "Appearance",
            &["Light", "Dark"],
            usize::from(look.appearance == Appearance::Dark),
            |w: &mut Workbench, i, _| {
                let gallery = gallery(w);
                gallery.set_look(Look {
                    appearance: Appearance::ALL[i],
                    ..gallery.look
                });
            },
        ))
        .child(segmented(
            theme,
            "Type scale",
            &["Mac", "iPhone"],
            usize::from(look.tokens.platform == Platform::IPhone),
            |w: &mut Workbench, i, _| {
                let gallery = gallery(w);
                let platform = [Platform::Mac, Platform::IPhone][i];
                gallery.set_look(Look {
                    tokens: Tokens {
                        platform,
                        ..gallery.look.tokens
                    },
                    ..gallery.look
                });
            },
        ))
        .child(zoom("A−", Zoom::zoomed_out))
        .child(zoom("A+", Zoom::zoomed_in));
    col()
        .w_full()
        .gap(8.0)
        .px(20.0)
        .py(12.0)
        .fill(theme.p.toolbar.color())
        .child(first)
        .child(line().flex_wrap().children(themes))
}

/// A named group of examples.
fn group(theme: &Theme, name: &str, examples: impl IntoIterator<Item = El>) -> El {
    col()
        .w_full()
        .gap(8.0)
        .child(theme.text(name, TypeRole::Meta, theme.p.text_faint))
        .child(
            row()
                .w_full()
                .flex_wrap()
                .center_y()
                .gap(10.0)
                .children(examples),
        )
}
