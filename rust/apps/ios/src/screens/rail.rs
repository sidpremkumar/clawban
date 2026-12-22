//! Getting around from the right edge, on phones that keep a column there for the clock and the battery: under those it
//! would be empty. The places at home, and Back with a card's own actions when one is open.

use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons;
use rune::{El, Icon, ScrollSpec, Tx, col, el, icon, row};

use super::Ui;
use crate::app::App;
use crate::state::model::{Column, WorkItem, runtime_label};
use crate::state::nav::{Place, Thread};

/// How far down the clock and the battery go.
const STATUS: f32 = 170.0;

struct Item {
    icon: &'static Icon,
    label: String,
    selected: bool,
    tint: Option<ThemeColor>,
    badge: usize,
}

impl Item {
    fn new(icon: &'static Icon, label: impl Into<String>) -> Self {
        Self {
            icon,
            label: label.into(),
            selected: false,
            tint: None,
            badge: 0,
        }
    }

    fn face(&self, ui: &Ui<'_>) -> El {
        let p = &ui.theme.p;
        let ink = if self.selected {
            p.text
        } else {
            self.tint.unwrap_or(p.text_dim)
        };
        let badge = (self.badge > 0).then(|| {
            let count = self.badge.to_string();
            let dark = p.amber.contrasting_foreground();
            row()
                .absolute(14.0, -7.0)
                .center()
                .px(5.0)
                .radius(8.0)
                .fill(p.amber.color())
                .child(ui.theme.strong(count, TypeRole::Micro, dark))
        });
        let mark = el()
            .child(icon(self.icon, ui.theme.t.scaled(20.0)).color(ink.color()))
            .children(badge);
        let fill = if self.selected {
            p.card_hover.color()
        } else {
            p.toolbar.color()
        };
        col()
            .w_full()
            .min_h(52.0)
            .shrink_by(0.0)
            .center()
            .gap(5.0)
            .radius(radius::LG)
            .fill(fill)
            .child(mark)
            .child(
                ui.theme
                    .text(&*self.label, TypeRole::Micro, ink)
                    .max_w(ui.width)
                    .truncate(),
            )
    }

    fn button(self, ui: &Ui<'_>, f: impl Fn(&mut App, &mut Tx) + 'static) -> El {
        let spoken = match self.badge {
            0 => self.label.clone(),
            waiting => format!("{}, {waiting}", self.label),
        };
        let key = format!("rail-{}", self.label);
        ui.tap(self.face(ui), key, spoken, f).checked(self.selected)
    }

    /// Something to know, with nothing to press.
    fn fact(self, ui: &Ui<'_>) -> El {
        self.face(ui)
    }
}

pub fn rail(ui: &Ui<'_>, width: f32) -> El {
    let p = &ui.theme.p;
    let store = &ui.app.store;
    let open = ui.app.nav.card.as_deref().and_then(|id| store.card(id));
    let items = match open {
        Some(item) => card(ui, item),
        None => home(ui),
    };
    row()
        .key("rail")
        .role("navigation")
        .label("Clawban")
        .w(width)
        .h_full()
        .shrink_by(0.0)
        .fill(p.toolbar.color())
        .child(el().w(1.0).h_full().fill(p.hairline.color()))
        .child(
            col().grow(1.0).min_w(0.0).h_full().pt(STATUS).child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .child(
                        col()
                            .w_full()
                            .min_h(0.0)
                            .gap(6.0)
                            .px(8.0)
                            .py(6.0)
                            .children(items),
                    ),
            ),
        )
}

fn home(ui: &Ui<'_>) -> Vec<El> {
    let at = |place, icon, label: &str, badge| {
        let item = Item {
            selected: ui.app.nav.place == place,
            badge,
            ..Item::new(icon, label)
        };
        item.button(ui, move |app, _| app.go(place))
    };
    vec![
        at(Place::Captain, &icons::SPARKLES, "Captain", 0),
        at(
            Place::Inbox,
            &icons::TRAY,
            "Inbox",
            ui.app.store.inbox().len(),
        ),
        at(Place::Board, &icons::BOARD, "Board", 0),
        Item::new(&icons::DOCUMENT, "Canvas").button(ui, |app, _| app.nav.canvas = true),
        Item::new(&icons::STACK, "Boards").button(ui, |app, _| app.open_switcher()),
        Item::new(&icons::GEAR, "Settings").button(ui, |app, _| app.open_settings()),
    ]
}

fn card(ui: &Ui<'_>, item: &WorkItem) -> Vec<El> {
    let p = &ui.theme.p;
    let mut items = vec![
        Item::new(&icons::CHEVRON_LEFT, "Back").button(ui, |app, _| app.nav.back()),
        ui.rule(),
    ];
    if let Some(mission) = ui.app.store.mission_of(&item.id) {
        let thread = Thread::Mission(mission.id.clone());
        items.push(
            Item::new(&icons::MISSION, "Mission")
                .button(ui, move |app, _| app.open_thread(thread.clone())),
        );
    }
    if let Some(pr) = &item.pr {
        items.push(
            Item {
                tint: (!pr.checks_pass).then_some(p.red),
                ..Item::new(&icons::PULL_REQUEST, format!("PR #{}", pr.number))
            }
            .fact(ui),
        );
    }
    items.push(Item::new(&icons::TERMINAL, runtime_label(item.runtime)).fact(ui));
    if item.column == Column::Review {
        let id = item.id.clone();
        items.push(
            Item {
                tint: Some(p.green),
                ..Item::new(&icons::CHECK_CIRCLE, "Approve")
            }
            .button(ui, move |app, tx| app.approve(&id, tx)),
        );
    }
    items
}
