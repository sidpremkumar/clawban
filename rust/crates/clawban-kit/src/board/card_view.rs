//! A card, drawn from its [`CardFace`].
//!
//! Its rows take their heights from `height::rows`, so [`card_height`] and the picture agree.

use std::rc::Rc;

use rune::{Anim, Color, El, Icon, Live, Tx, col, el, icon, row};

use super::claw::{Grip, agent_claw, carrying_claw, dent_shade};
use super::dent;
use super::face::{
    AgentActions, Assignee, CardAction, CardFace, CardPress, CardStatus, Due, ParentLink,
    StuckLoop, Subtasks, Sync,
};
use super::height::{
    ACTION_DROP, BADGE_GAP, BAND_PAD, DETAIL_LINES, GAP, HEADLINE_GAP, META_GAP, PAD_BAND,
    PAD_BOTTOM, PAD_TOP, PAD_X, TITLE_LINES, card_height, rows,
};
use super::model::Id;
use super::pr::{CardPr, pr_icon, pr_label};
use crate::effects::{COMET, drawn_by_rune, running_border};
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{MEDIUM, REGULAR, SEMIBOLD, TypeRole, radius};
use crate::ui::icons::{self, glyph};
use crate::ui::{Button, Chip, Tier};

/// What a press on a card is told to.
pub(crate) type OnCard<S> = Rc<dyn Fn(&mut S, &Id, CardPress, &mut Tx)>;

/// The claw has the card.
#[derive(Clone, Copy)]
pub(crate) struct Carried<'a> {
    pub grip: &'a Grip,
    /// It holds on; otherwise it is coming, or letting go.
    pub held: bool,
    /// The app works it, not a hand: how far over the card it hangs, and how that changes.
    pub hoist: Option<(&'a Live<[f32; 2]>, Anim)>,
    /// The card itself isn't drawn, only the claw.
    pub empty: bool,
}

/// `CardView::new(&id, &face).selected(true).on_press(..).build(&theme, width)`.
pub struct CardView<'a, S: 'static> {
    id: &'a Id,
    face: &'a CardFace,
    selected: bool,
    ringed: bool,
    lively: bool,
    tint: Option<ThemeColor>,
    status: Option<Color>,
    editor: Option<El>,
    height: Option<f32>,
    carried: Option<Carried<'a>>,
    enlarged: bool,
    press: Option<OnCard<S>>,
}

impl<'a, S: 'static> CardView<'a, S> {
    pub fn new(id: &'a Id, face: &'a CardFace) -> Self {
        Self {
            id,
            face,
            selected: false,
            ringed: false,
            lively: false,
            tint: None,
            status: None,
            editor: None,
            height: None,
            carried: None,
            enlarged: false,
            press: None,
        }
    }

    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    /// The keyboard is on it.
    pub(crate) fn ringed(mut self, on: bool) -> Self {
        self.ringed = on;
        self
    }

    /// A light circles the card while its agent works ("Animated border while an agent is working").
    pub fn lively(mut self, on: bool) -> Self {
        self.lively = on;
        self
    }

    /// Washes the card in its column's colour ("Color by status").
    pub fn tint(mut self, tint: Option<ThemeColor>) -> Self {
        self.tint = tint;
        self
    }

    /// The colour of its column, for the status button.
    pub fn status(mut self, color: Color) -> Self {
        self.status = Some(color);
        self
    }

    /// Shown over the title while it is edited.
    pub(crate) fn editor(mut self, editor: Option<El>) -> Self {
        self.editor = editor;
        self
    }

    /// The card's height where someone has worked it out already.
    pub(crate) fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub(crate) fn carried(mut self, by: Carried<'a>) -> Self {
        self.carried = Some(by);
        self
    }

    /// The column it is in is drawn larger than it is.
    pub(crate) fn enlarged(mut self, on: bool) -> Self {
        self.enlarged = on;
        self
    }

    pub fn on_press(self, f: impl Fn(&mut S, &Id, CardPress, &mut Tx) + 'static) -> Self {
        self.wired(Some(Rc::new(f)))
    }

    pub(crate) fn wired(mut self, press: Option<OnCard<S>>) -> Self {
        self.press = press;
        self
    }

    fn send(&self, press: CardPress) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (id, wire) = (self.id.clone(), self.press.clone());
        move |s, tx| {
            if let Some(wire) = &wire {
                wire(s, &id, press, tx);
            }
        }
    }

    fn key(&self, part: &str) -> String {
        format!("{}-{part}", self.id)
    }

    pub fn build(self, theme: &Theme, width: f32) -> El {
        // A native view can't be turned or scaled along with what it is in.
        if self.carried.is_some() || self.enlarged {
            drawn_by_rune(|| self.whole(theme, width))
        } else {
            self.whole(theme, width)
        }
    }

    fn whole(mut self, theme: &Theme, width: f32) -> El {
        let editor = self.editor.take();
        let face = self.face;
        let height = self
            .height
            .unwrap_or_else(|| card_height(face, width, theme.t));
        let band = face.banded();
        let line = match &face.action {
            CardAction::Start { app } => {
                Some(self.start_line(theme, *app).h(rows::button(theme.t)))
            }
            CardAction::Agent(agent) if band.is_none() => Some(self.agent_line(theme, agent)),
            _ => None,
        };
        let chips = (face.parent.is_some() || face.subtasks.is_some()).then(|| {
            row()
                .w_full()
                .h(rows::chip(theme.t))
                .gap(5.0)
                .center_y()
                .clip_soft(0.0)
                .children(face.parent.as_ref().map(|link| self.parent(theme, link)))
                .children(face.subtasks.map(|tasks| subtask_chip(theme, tasks)))
        });
        let body = col()
            .w_full()
            .gap(GAP)
            .px(PAD_X)
            .pt(PAD_TOP)
            .pb(if band.is_some() { PAD_BAND } else { PAD_BOTTOM })
            .child(self.heading(theme, editor))
            .children(chips)
            .children(face.stuck.as_ref().map(|stuck| stuck_loop(theme, stuck)))
            .children(face.shown_status().map(|shown| status(theme, shown)))
            .children(line.map(|line| el().w_full().pt(ACTION_DROP).child(line)));
        let band = band.map(|agent| {
            col()
                .w_full()
                .child(el().w_full().h(1.0).fill(theme.p.hairline.color()))
                .child(
                    el().w_full()
                        .px(PAD_X)
                        .py(BAND_PAD)
                        .child(self.agent_line(theme, agent)),
                )
        });
        // Its own height, not the card's, so a test can tell the two apart.
        let content = col()
            .key(self.key("content"))
            .self_start()
            .w_full()
            .child(body)
            .children(band);
        self.chrome(theme, [width, height], content)
    }

    /// The card's surface, border and hover.
    fn chrome(self, theme: &Theme, size: [f32; 2], content: El) -> El {
        let p = &theme.p;
        let face = self.face;
        let working = face.is_working();
        let alert = face.alert(theme);
        let wash = |base: ThemeColor| {
            if working {
                base.blended(p.working(), 0.06)
            } else {
                base
            }
        };
        let faint = |color: ThemeColor, alpha: f64| color.thinned(alpha);
        let (border, hover_border) = if let Some(alert) = alert {
            (faint(alert, 0.8), faint(alert, 0.8))
        } else if self.selected || self.ringed {
            (p.focus_ring, p.focus_ring)
        } else if working {
            (faint(p.working(), 0.35), faint(p.working(), 0.55))
        } else if let Some(tint) = self.tint {
            (faint(tint, 0.4), faint(tint, 0.65))
        } else {
            (p.card_border, p.hairline_strong)
        };
        let line = if alert.is_some() || self.selected || self.ringed {
            1.5
        } else {
            1.0
        };
        let [width, height] = size;
        if let Some(Carried {
            grip,
            held,
            hoist,
            empty,
        }) = self.carried
        {
            let claw = carrying_claw(theme, width, grip, hoist.is_some());
            let claw = match hoist {
                Some((reach, anim)) => claw.live_offset(reach.smooth_with(anim)),
                None => claw,
            };
            let card = (!empty).then(|| {
                el().size(width, height)
                    .child(dent::surface(size, held, wash(p.card), (line, border)))
                    .children(held.then(|| dent_shade(theme, width)))
                    .child(content)
            });
            return el().size(width, height).children(card).child(claw);
        }
        let mut card = el()
            .hover_group()
            .w(width)
            .h(height)
            .radius(radius::LG)
            .fill(wash(p.card).color())
            .hover_fill(wash(p.card_hover).color())
            .child(content);
        if let Some(tint) = self.tint.filter(|_| !working) {
            let stops = [
                (0.0, p.card.blended(tint, 0.17).color()),
                (1.0, p.card.blended(tint, 0.04).color()),
            ];
            card = card.linear_gradient(std::f32::consts::PI, stops);
        }
        if self.press.is_some() {
            card = card.child(self.hover_controls(theme, width));
        }
        let plain = alert.is_none() && !self.selected && !self.ringed;
        if working && self.lively && plain {
            let inside = card
                .size(width - 2.0 * COMET, height - 2.0 * COMET)
                .clip_soft(0.0);
            return running_border(p.working(), radius::LG, size, inside);
        }
        card.border(line, border.color())
            .hover_border(hover_border.color())
            .shadow(1.0, 5.0, p.shadow(0.16))
    }

    /// The title, and the small line over it.
    fn heading(&self, theme: &Theme, editor: Option<El>) -> El {
        let face = self.face;
        let ink = if face.done {
            theme.p.text_dim
        } else {
            theme.p.text
        };
        let title = theme
            .styled(&*face.title, rows::title(theme.t), ink)
            .w_full()
            .max_lines(TITLE_LINES)
            .opacity(if editor.is_some() { 0.0 } else { 1.0 });
        let title = el().w_full().child(title).children(editor.map(|editor| {
            // The text stays where the title was, so the card doesn't move. A longer one covers what is under it.
            el().absolute(-5.0, -3.0)
                .w_frac(1.0)
                .fill(theme.p.card_hover.color())
                .radius(radius::MD)
                .raise()
                .child(editor)
        }));
        col()
            .w_full()
            .gap(META_GAP)
            .children(face.has_meta().then(|| self.meta(theme)))
            .child(title)
    }

    fn meta(&self, theme: &Theme) -> El {
        let p = &theme.p;
        let meta = &self.face.meta;
        let issue = meta.issue.as_ref().map(|issue| {
            let id = theme
                .text(&*issue.id, TypeRole::Mono, p.text_faint)
                .group_color(p.text.color());
            let label = format!("Open {} in Linear", issue.id);
            self.link(theme, "issue", &label, CardPress::Issue)
                .child(id)
        });
        let priority = meta.priority.icon().map(|each| {
            glyph(theme, each, TypeRole::Micro, meta.priority.ink(theme))
                .shrink_by(0.0)
                .help(format!("Priority: {}", meta.priority.label()))
        });
        let secondary = Some(meta.secondary_text())
            .filter(|text| !text.is_empty())
            .map(|text| {
                let style = theme.t.font_weight(TypeRole::Micro, MEDIUM);
                theme
                    .styled(text, style, p.text_faint)
                    .shrink()
                    .min_w(0.0)
                    .truncate()
            });
        let mark = |each: &'static Icon, ink: ThemeColor, help: &str| {
            icon(each, theme.t.scaled(11.0))
                .color(ink.color())
                .shrink_by(0.0)
                .label(help)
                .help(help)
        };
        let hands_off = meta.hands_off.then(|| {
            let help = "Hands-off: you handle this card; the captain leaves it alone";
            mark(&icons::HAND_RAISED, p.text_dim, help)
        });
        let stays = meta
            .stays_put
            .as_ref()
            .map(|why| mark(&icons::PIN_FILL, p.text_faint, why));
        let pinned = meta.linear_column.as_ref().map(|name| {
            Chip::new(&**name)
                .icon(&icons::PIN)
                .tint(p.text_faint)
                .build(theme)
                .help(format!(
                    "Auto-move is off, so Clawban kept this card here. Linear has it in {name}. Move the card to set \
                     Linear, or turn auto-move back on to follow Linear."
                ))
        });
        let sync = match meta.sync {
            Sync::InStep => None,
            Sync::Waiting => Some(mark(&icons::CLOUD_UP, p.text_faint, "Not yet in Linear")),
            Sync::LocalOnly => Some(mark(
                &icons::CLOUD_SLASH,
                p.text_faint,
                "Not synced to Linear",
            )),
        };
        let who = meta.issue.as_ref().map(|issue| match &issue.assignee {
            Some(who) => avatar(theme, who),
            None => mark(&icons::PERSON_DASHED, p.text_faint, "Unassigned in Linear")
                .size(theme.t.scaled(14.0), theme.t.scaled(14.0)),
        });
        let marks = [hands_off, stays, pinned, sync, who].into_iter().flatten();
        row()
            .w_full()
            .h(rows::meta(theme.t, meta.linear_column.is_some()))
            .center_y()
            .gap(5.0)
            .children(issue)
            .children(priority)
            .children(self.face.due_in_meta().map(|each| due(theme, each)))
            .children(secondary)
            .child(el().grow(1.0).min_w(0.0))
            .children(marks)
    }

    /// Something pressed that isn't drawn as a button.
    fn link(&self, theme: &Theme, part: &str, label: &str, press: CardPress) -> El {
        let link = row()
            .key(self.key(part))
            .role("button")
            .label(label)
            .help(label)
            .shrink_by(0.0)
            .center_y()
            .hover_group();
        if self.press.is_none() {
            return link;
        }
        theme
            .ring(link)
            .radius(radius::SM)
            .focusable(true)
            .press_on_return()
            .on_press(self.send(press))
    }

    /// "↳ PLA-1591": this card is a subtask of that one.
    fn parent(&self, theme: &Theme, link: &ParentLink) -> El {
        let name = link.id.clone().unwrap_or_else(|| {
            let title = link.title.as_deref().unwrap_or("parent");
            title.chars().take(22).collect::<String>().into()
        });
        let mut chip = Chip::new(format!("↳ {name}"));
        chip.mono = link.id.is_some() || !link.on_board;
        let title = link.title.as_deref().unwrap_or(&name);
        if link.on_board {
            let label = format!("Subtask of {title}. Click to select it.");
            self.link(theme, "parent", &label, CardPress::Parent)
                .child(chip.build(theme))
        } else {
            chip.build(theme)
                .help(format!("Subtask of {title}, which isn't on this board"))
        }
    }

    fn start_line(&self, theme: &Theme, app: super::face::AgentApp) -> El {
        let help = match app {
            super::face::AgentApp::T3 => "Start an agent on this card in T3 Code",
            super::face::AgentApp::Rex => "Start an agent on this card in Rex",
        };
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .children(self.face.meta.due.as_ref().map(|each| due(theme, each)))
            .child(el().grow(1.0).min_w(4.0))
            .child(
                Button::secondary("Start")
                    .key(self.key("start"))
                    .help(help)
                    .on_press(self.send(CardPress::Start))
                    .build(theme),
            )
    }

    fn agent_line(&self, theme: &Theme, agent: &AgentActions) -> El {
        let answer = agent.answer.as_ref().map(|help| {
            Button::secondary("Answer")
                .key(self.key("answer"))
                .tint(theme.p.amber_text)
                .help(&**help)
                .on_press(self.send(CardPress::Answer))
                .build(theme)
        });
        let compact = answer.is_some();
        let prs = (!agent.prs.is_empty()).then(|| self.pull_requests(theme, &agent.prs, compact));
        let chat = agent.chat.then(|| {
            Button::icon(&icons::BUBBLE, "Open the agent's chat here")
                .key(self.key("chat"))
                .on_press(self.send(CardPress::Chat))
                .build(theme)
        });
        row()
            .w_full()
            .h(rows::agent(theme.t))
            .center_y()
            .gap(6.0)
            .children(answer)
            .children(prs)
            .child(el().grow(1.0).min_w(0.0))
            .child(
                row().shrink_by(0.0).gap(2.0).children(chat).child(
                    Button::icon(agent.app.icon(), agent.app.open_label())
                        .key(self.key("app"))
                        .on_press(self.send(CardPress::AgentApp))
                        .build(theme),
                ),
            )
    }

    /// One control for all of a card's pull requests: a pill when there is something to review, else a quiet link.
    fn pull_requests(&self, theme: &Theme, prs: &[CardPr], compact: bool) -> El {
        let p = &theme.p;
        let pill = !compact && prs.iter().any(|pr| pr.state.is_reviewable());
        let text = pr_label(prs, compact);
        let (state, ink) = pr_icon(theme, prs);
        let more = if prs.len() == 1 {
            &icons::ARROW_UP_RIGHT
        } else {
            &icons::CHEVRON_DOWN
        };
        let (weight, words) = if pill {
            (SEMIBOLD, p.text)
        } else {
            (MEDIUM, p.text_dim)
        };
        let label = theme
            .styled(&*text, theme.t.font_weight(TypeRole::Meta, weight), words)
            .group_color(p.text.color())
            .shrink()
            .min_w(0.0)
            .truncate();
        let hint = if prs.len() == 1 {
            "Opens pull request".to_owned()
        } else {
            format!("Shows all {} pull requests", prs.len())
        };
        let link = self
            .link(theme, "prs", &text, CardPress::PullRequests)
            .description(hint)
            .shrink_by(1.0)
            .min_w(0.0)
            .gap(4.0)
            .child(
                icon(state, theme.t.scaled(12.0))
                    .color(ink.color())
                    .shrink_by(0.0)
                    .a11y_hidden(),
            )
            .child(label)
            .child(
                glyph(theme, more, TypeRole::Micro, p.text_faint)
                    .group_color(p.text.color())
                    .shrink_by(0.0),
            );
        if !pill {
            return link.py(2.0);
        }
        link.px(8.0)
            .py(4.0)
            .radius(radius::MD)
            .fill(p.ink().faded(0.03))
            .hover_fill(p.ink().faded(0.08))
            .border(1.0, p.hairline_strong.color())
            .hover_border(p.selection_border.color())
    }

    /// The status menu and the pencil, at the card's corner while the pointer is on it or the keyboard is in it.
    fn hover_controls(&self, theme: &Theme, width: f32) -> El {
        let p = &theme.p;
        let dot = self.status.unwrap_or(p.text_faint.color());
        let status_width = 23.0 + theme.t.icon_size(TypeRole::Micro);
        let status = self
            .link(theme, "status", "Change status", CardPress::Status)
            .size(status_width, theme.t.icon_button())
            .center()
            .gap(4.0)
            .hover_fill(p.ink().faded(0.09))
            .child(el().size(7.0, 7.0).radius(3.5).fill(dot))
            .child(glyph(
                theme,
                &icons::CHEVRON_UP_DOWN,
                TypeRole::Micro,
                p.text_dim,
            ));
        let room = status_width + theme.t.icon_button();
        row()
            .absolute(width - room - PAD_X + 3.0, PAD_TOP - 4.0)
            .size(room, theme.t.icon_button())
            .center_y()
            .radius(radius::MD)
            .fill(p.card_hover.color())
            .border(1.0, p.hairline_strong.color())
            .group_opacity(0.0, 1.0)
            .child(status)
            .child(
                Button::icon(&icons::PENCIL, "Edit title")
                    .tier(Tier::Icon)
                    .key(self.key("edit"))
                    .on_press(self.send(CardPress::EditTitle))
                    .build(theme),
            )
    }
}

fn due(theme: &Theme, due: &Due) -> El {
    let (weight, ink) = if due.late {
        (SEMIBOLD, theme.p.red_text)
    } else {
        (MEDIUM, theme.p.text_faint)
    };
    let style = theme.t.font_weight(TypeRole::Mono, weight);
    theme
        .styled(format!("Due {}", due.text), style, ink)
        .shrink_by(0.0)
}

/// Someone's initials. Their picture is the app's to load and lay over this.
fn avatar(theme: &Theme, who: &Assignee) -> El {
    let size = rows::avatar(theme.t);
    let indigo = theme.p.indigo;
    let help = if who.is_you {
        "Assigned to you in Linear".to_owned()
    } else {
        format!("Assigned to {} in Linear", who.name)
    };
    row()
        .size(size, size)
        .shrink_by(0.0)
        .center()
        .radius(size / 2.0)
        .fill(indigo.faded(0.22))
        .role("img")
        .label(help.clone())
        .help(help)
        .child(
            theme
                .styled(who.initials(), theme.t.sized(16.0 * 0.42, SEMIBOLD), indigo)
                .a11y_hidden(),
        )
}

/// "3 subtasks · 1 done", with a small bar: done solid, in progress half lit.
fn subtask_chip(theme: &Theme, tasks: Subtasks) -> El {
    const BAR: f32 = 26.0;
    let ink = theme.p.text_dim;
    let part = |count: usize| BAR * count.min(tasks.total) as f32 / tasks.total.max(1) as f32;
    let bar = |width: f32, fill: Color| {
        el().absolute(0.0, 0.0)
            .size(width, 3.0)
            .radius(1.5)
            .fill(fill)
    };
    row()
        .h(rows::chip(theme.t))
        .shrink_by(0.0)
        .center_y()
        .gap(5.0)
        .px(6.0)
        .radius(radius::SM)
        .fill(ink.faded(0.10))
        .border(0.5, ink.faded(0.26))
        .help(tasks.help())
        .child(glyph(theme, &icons::CHECKLIST, TypeRole::Micro, ink))
        .child(theme.text(tasks.summary(), TypeRole::Mono, ink))
        .child(
            el().size(BAR, 3.0)
                .shrink_by(0.0)
                .a11y_hidden()
                .child(bar(BAR, ink.faded(0.18)))
                .child(bar(part(tasks.done + tasks.started), ink.faded(0.45)))
                .child(bar(part(tasks.done), ink.color())),
        )
}

fn stuck_loop(theme: &Theme, stuck: &StuckLoop) -> El {
    let ink = if stuck.paused {
        theme.p.red_text
    } else {
        theme.p.amber_text
    };
    let badge = row()
        .h(rows::badge(theme.t))
        .self_start()
        .center_y()
        .gap(4.0)
        .px(6.0)
        .radius(radius::SM)
        .fill(ink.faded(0.13))
        .border(0.75, ink.faded(0.32))
        .help(&*stuck.help)
        .child(glyph(theme, &icons::ARROW_CYCLE, TypeRole::Micro, ink))
        .child(theme.text(&*stuck.label, TypeRole::Micro, ink));
    col()
        .w_full()
        .gap(BADGE_GAP)
        .child(badge)
        .children(stuck.summary.as_ref().map(|text| detail(theme, text)))
}

fn detail(theme: &Theme, text: &str) -> El {
    theme
        .text(text, TypeRole::Meta, theme.p.text_dim)
        .w_full()
        .max_lines(DETAIL_LINES)
}

fn status(theme: &Theme, status: &CardStatus) -> El {
    let p = &theme.p;
    let claw = |ink, working| agent_claw(ink, rows::claw(theme.t), working);
    let line = || row().w_full().center_y().gap(6.0);
    match status {
        CardStatus::Starting(text) => line().child(claw(p.working(), true)).child(theme.styled(
            &**text,
            theme.t.sized(12.0, REGULAR),
            p.working(),
        )),
        CardStatus::Working {
            text,
            elapsed,
            help,
        } => line()
            .h(rows::working(theme.t))
            .help(&**help)
            .child(claw(p.working(), true))
            .child(
                row()
                    .center_y()
                    .gap(4.0)
                    .child(theme.text(&**text, TypeRole::Meta, p.working()))
                    .child(theme.text("·", TypeRole::Meta, p.text_faint))
                    .child(theme.text(&**elapsed, TypeRole::Mono, p.working())),
            ),
        CardStatus::Holding { text, help } => line()
            .h(rows::working(theme.t))
            .help(&**help)
            .child(claw(p.text_dim, false))
            .child(
                theme
                    .text(&**text, TypeRole::Meta, p.text_dim)
                    .shrink()
                    .min_w(0.0)
                    .truncate(),
            ),
        CardStatus::NeedsYou {
            headline,
            detail: why,
            failed,
            help,
        } => col()
            .w_full()
            .gap(HEADLINE_GAP)
            .help(&**help)
            .child(
                theme
                    .strong(
                        &**headline,
                        TypeRole::Meta,
                        if *failed { p.red_text } else { p.text },
                    )
                    .w_full()
                    .max_lines(DETAIL_LINES),
            )
            .children(why.as_ref().map(|why| detail(theme, why))),
        CardStatus::Quiet(text) => detail(theme, text),
    }
}

/// Where a carried card will land, or where its row waits for it.
pub(crate) fn landing_outline(theme: &Theme, width: f32, height: f32) -> El {
    let accent = theme.p.accent;
    el().w(width)
        .h(height)
        .radius(9.0)
        .fill(accent.faded(0.08))
        .border(1.2, accent.faded(0.55))
        .border_dash(5.0, 4.0)
        .a11y_hidden()
}
