//! The strip over the board: what to do next, then how things stand.
//!
//! It drops what matters least as it gets narrower. [`NextBar::tier`] chooses from the measured widths of the parts, so
//! nothing has to be drawn to find out what fits.

use std::rc::Rc;

use rune::text::measure;
use rune::{El, TextStyle, Tx, col, el, row};

use super::model::Id;
use crate::effects::loading_bar;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use crate::ui::icons::{self, glyph};
use crate::ui::{Button, PopoverTrigger, counted, popover};

const PAD: f32 = 14.0;
const GAP: f32 = 10.0;
const NARROW_GAP: f32 = 8.0;
/// Between the parts of a pair: a button and its card's title, two counts.
const INNER_GAP: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextBarTier {
    /// Everything.
    Full,
    /// Without the repository, a sync that went well, the headline and the canvases.
    Compact,
    /// Without the title and the mission too.
    Narrow,
}

impl NextBarTier {
    pub const ALL: [Self; 3] = [Self::Full, Self::Compact, Self::Narrow];

    const fn gap(self) -> f32 {
        match self {
            Self::Narrow => NARROW_GAP,
            _ => GAP,
        }
    }

    /// How wide the first card's title may be.
    const fn title_cap(self) -> f32 {
        match self {
            Self::Full => 280.0,
            Self::Compact => 200.0,
            Self::Narrow => 0.0,
        }
    }
}

/// A card that waits for someone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingCard {
    pub card: Id,
    pub title: Rc<str>,
    /// "Needs a secret from you", "Agent finished, your turn".
    pub headline: Rc<str>,
    pub detail: Option<Rc<str>>,
    pub failed: bool,
    /// Its agent asked something, which can be answered.
    pub asks: bool,
}

/// The mission whose cards the board is showing alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionFilter {
    pub title: Rc<str>,
    pub cards: usize,
    pub done: usize,
}

/// What Linear says, in the app's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinearNote {
    /// "Linear synced 2 minutes ago", or the project's name before the first sync.
    Quiet {
        text: Rc<str>,
        help: Rc<str>,
    },
    Failed {
        error: Rc<str>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NextBar {
    /// Longest waiting first.
    pub waiting: Vec<WaitingCard>,
    pub inbox: usize,
    pub mission: Option<MissionFilter>,
    pub working: usize,
    pub open: usize,
    /// "clawban (main)", and what it means for the cards.
    pub repo: Option<(Rc<str>, Rc<str>)>,
    pub linear: Option<LinearNote>,
    pub canvases: Vec<Rc<str>>,
    pub syncing: bool,
    /// The list behind "3 more" is open.
    pub more_open: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextPress {
    Show(Id),
    /// Opens or closes the other waiting cards.
    More(bool),
    Inbox,
    /// The counts. Their buttons' keys are `next-working` and `next-open`, for a popover to stand under.
    Working,
    Open,
    /// `next-mission-cards` and `next-mission-done`.
    MissionCards,
    MissionDone,
    ClearMission,
    Canvas(usize),
}

/// Parts side by side, and how wide they are.
struct Strip {
    parts: Vec<El>,
    width: f32,
    gap: f32,
}

impl Strip {
    const fn new(gap: f32) -> Self {
        Self {
            parts: Vec::new(),
            width: 0.0,
            gap,
        }
    }

    fn push(&mut self, (part, width): (El, f32)) {
        if !self.parts.is_empty() {
            self.width += self.gap;
        }
        self.width += width;
        self.parts.push(part);
    }

    fn done(self) -> (El, f32) {
        let part = row()
            .shrink_by(0.0)
            .center_y()
            .gap(self.gap)
            .children(self.parts);
        (part, self.width)
    }
}

/// Parts come and go, so each has a name: what stays isn't taken for its neighbor.
fn named(key: &str, (part, width): (El, f32)) -> (El, f32) {
    (part.key(key), width)
}

fn width(text: &str, style: TextStyle) -> f32 {
    measure(text, &[], style, None).0.ceil()
}

fn words(theme: &Theme, text: &str, style: TextStyle, ink: ThemeColor) -> (El, f32) {
    let wide = width(text, style);
    (theme.styled(text, style, ink).shrink_by(0.0), wide)
}

type OnPress<S> = Rc<dyn Fn(&mut S, NextPress, &mut Tx)>;

/// Text that is pressed, `pad` points wider on both sides.
fn link<S: 'static>(
    theme: &Theme,
    key: &str,
    help: &str,
    (text, wide): (El, f32),
    pad: f32,
    (on_press, press): (&OnPress<S>, NextPress),
) -> (El, f32) {
    let on_press = on_press.clone();
    let link = row()
        .key(key)
        .role("button")
        .label(help)
        .help(help)
        .hover_group()
        .shrink_by(0.0)
        .px(pad)
        .py(2.0)
        .radius(radius::SM)
        .hover_fill(theme.p.ink().faded(0.06));
    let link = theme
        .ring(link)
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut S, tx: &mut Tx| on_press(s, press.clone(), tx))
        .child(text.group_color(theme.p.text.color()));
    (link, wide + 2.0 * pad)
}

impl NextBar {
    /// The first tier that fits in `width` points, or the narrowest.
    pub fn tier(&self, width: f32, theme: &Theme) -> NextBarTier {
        let quiet: OnPress<()> = Rc::new(|_, _, _| {});
        let fits = |tier: &NextBarTier| {
            let (_, lead) = self.lead(theme, *tier, &quiet, &mut Vec::new());
            let (_, facts) = self.facts(theme, *tier, &quiet);
            // Text is never quite as wide as it is measured, and the two ends need air between them.
            lead + facts + tier.gap() * 2.0 + 2.0 * PAD <= width
        };
        NextBarTier::ALL
            .into_iter()
            .find(fits)
            .unwrap_or(NextBarTier::Narrow)
    }

    /// The strip, `width` points wide. The list of waiting cards goes into `layer`.
    pub fn build<S: 'static>(
        &self,
        theme: &Theme,
        width: f32,
        on_press: impl Fn(&mut S, NextPress, &mut Tx) + 'static,
        layer: &mut Vec<El>,
    ) -> El {
        let p = &theme.p;
        let on_press: OnPress<S> = Rc::new(on_press);
        let tier = self.tier(width, theme);
        let (lead, _) = self.lead(theme, tier, &on_press, layer);
        let (facts, _) = self.facts(theme, tier, &on_press);
        let height = theme.t.telemetry_strip();
        let sync = self.syncing.then(|| {
            loading_bar(p.ink().with_alpha(0.35), width)
                .absolute(0.0, height - 2.0)
                .a11y_hidden()
        });
        el().key("next-bar")
            .role("toolbar")
            .label("What needs you")
            .size(width, height)
            .shrink_by(0.0)
            .fill(p.canvas.color())
            .child(
                row()
                    .size(width, height)
                    .px(PAD)
                    .center_y()
                    .clip_soft(0.0)
                    .child(lead)
                    .child(el().grow(1.0).min_w(tier.gap()))
                    .child(facts),
            )
            .child(
                el().absolute(0.0, height - 1.0)
                    .size(width, 1.0)
                    .fill(p.hairline.color()),
            )
            .children(sync)
    }

    /// What needs someone.
    fn lead<S: 'static>(
        &self,
        theme: &Theme,
        tier: NextBarTier,
        on_press: &OnPress<S>,
        layer: &mut Vec<El>,
    ) -> (El, f32) {
        let p = &theme.p;
        let meta = theme.t.font_weight(TypeRole::Meta, MEDIUM);
        let mut strip = Strip::new(tier.gap());
        if let Some((first, rest)) = self.waiting.split_first() {
            strip.push(named("next-first", blocker(theme, tier, first, on_press)));
            if !rest.is_empty() {
                strip.push(self.more(theme, rest, on_press, layer));
            }
        }
        if self.inbox > 0 {
            let text = match tier {
                NextBarTier::Narrow => format!("{} inbox", self.inbox),
                _ => format!("{} in the inbox", self.inbox),
            };
            let help = "Decisions and actions the minion brought you. Opens the captain panel's Inbox tab.";
            strip.push(link(
                theme,
                "next-inbox",
                help,
                words(theme, &text, meta, p.text),
                0.0,
                (on_press, NextPress::Inbox),
            ));
        } else if self.waiting.is_empty() {
            let style = theme.t.font(TypeRole::Meta);
            let nothing = words(theme, "Nothing needs you", style, p.text_dim);
            strip.push(named("next-nothing", nothing));
        }
        if let Some(mission) = self
            .mission
            .as_ref()
            .filter(|_| tier != NextBarTier::Narrow)
        {
            strip.push(named(
                "next-mission",
                mission_chip(theme, mission, on_press),
            ));
        }
        strip.done()
    }

    /// "3 more": the other cards that wait.
    fn more<S: 'static>(
        &self,
        theme: &Theme,
        rest: &[WaitingCard],
        on_press: &OnPress<S>,
        layer: &mut Vec<El>,
    ) -> (El, f32) {
        let p = &theme.p;
        let help = "The other cards that wait on you";
        let text = format!("{} more", rest.len());
        let style = theme.t.font(TypeRole::Mono);
        let open = self.more_open;
        let (button, wide) = link(
            theme,
            "next-more",
            help,
            words(theme, &text, style, p.text_dim),
            4.0,
            (on_press, NextPress::More(!open)),
        );
        let close = on_press.clone();
        let trigger = PopoverTrigger {
            key: "next-more-list",
            label: help,
            open,
            button,
        };
        let list = || {
            col()
                .padding(6.0)
                .w(theme.t.scaled(320.0))
                .children(rest.iter().map(|each| {
                    let (press, card) = (on_press.clone(), each.card.clone());
                    let row = col()
                        .key(format!("next-more-{}", each.card))
                        .role("button")
                        .label(format!("{}: {}", each.title, each.headline))
                        .w_full()
                        .gap(1.0)
                        .px(8.0)
                        .py(6.0)
                        .radius(radius::MD)
                        .hover_fill(p.ink().faded(0.06));
                    theme
                        .ring(row)
                        .focusable(true)
                        .press_on_return()
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            press(s, NextPress::More(false), tx);
                            press(s, NextPress::Show(card.clone()), tx);
                        })
                        .child(
                            theme
                                .strong(&*each.title, TypeRole::Body, p.text)
                                .w_full()
                                .truncate(),
                        )
                        .child(theme.text(&*each.headline, TypeRole::Meta, p.text_dim))
                }))
        };
        let button = popover(
            theme,
            trigger,
            list,
            move |s: &mut S, tx| close(s, NextPress::More(false), tx),
            layer,
        );
        (button, wide)
    }

    /// How things stand: quiet numbers at the other end.
    fn facts<S: 'static>(
        &self,
        theme: &Theme,
        tier: NextBarTier,
        on_press: &OnPress<S>,
    ) -> (El, f32) {
        let p = &theme.p;
        let mono = theme.t.font(TypeRole::Mono);
        let full = tier == NextBarTier::Full;
        let quiet = |text: &str| words(theme, text, mono, p.text_faint);
        let mut strip = Strip::new(tier.gap());

        let mut counts = Strip::new(2.0);
        if self.working > 0 {
            let help = match self.working {
                1 => "Show the working card".to_owned(),
                many => format!("Show the {many} working cards"),
            };
            let text = quiet(&format!("{} working", self.working));
            let press = (on_press, NextPress::Working);
            counts.push(link(theme, "next-working", &help, text, 4.0, press));
            counts.push(named("next-dot", quiet("·")));
        }
        let help = match self.open {
            0 => "Show cards on this board".to_owned(),
            1 => "Show the open card".to_owned(),
            many => format!("Show the {many} open cards"),
        };
        let text = quiet(&format!("{} open", self.open));
        let press = (on_press, NextPress::Open);
        counts.push(link(theme, "next-open", &help, text, 4.0, press));
        strip.push(named("next-counts", counts.done()));

        if let Some((repo, help)) = self.repo.as_ref().filter(|_| full) {
            let (text, wide) = quiet(repo);
            strip.push((text.key("next-repo").help(&**help), wide));
        }
        match &self.linear {
            // A failed sync is said however little room there is.
            Some(LinearNote::Failed { error }) => {
                let bold = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
                let (text, wide) = words(theme, "Linear sync failed", bold, p.red_text);
                strip.push((text.key("next-linear").help(&**error), wide));
            }
            Some(LinearNote::Quiet { text, help }) if full => {
                let (text, wide) = quiet(text);
                strip.push((text.key("next-linear").help(&**help), wide));
            }
            _ => {}
        }
        if full {
            for (index, title) in self.canvases.iter().enumerate() {
                let icon = theme.t.icon_size(TypeRole::Meta);
                let (text, wide) = words(theme, title, theme.t.font(TypeRole::Meta), p.text_dim);
                let part = row()
                    .center_y()
                    .gap(5.0)
                    .child(glyph(theme, &icons::STACK, TypeRole::Meta, p.text_faint))
                    .child(text);
                strip.push(link(
                    theme,
                    &format!("next-canvas-{index}"),
                    &format!("Open the canvas {title}"),
                    (part, icon + 5.0 + wide),
                    0.0,
                    (on_press, NextPress::Canvas(index)),
                ));
            }
        }
        strip.done()
    }
}

/// The one filled button: the card that has waited longest.
fn blocker<S: 'static>(
    theme: &Theme,
    tier: NextBarTier,
    first: &WaitingCard,
    on_press: &OnPress<S>,
) -> (El, f32) {
    let p = &theme.p;
    let label = if first.asks && !first.failed {
        "Answer"
    } else {
        "Show"
    };
    let tint = if first.failed { p.red } else { p.amber };
    let (press, card) = (on_press.clone(), first.card.clone());
    let button = Button::primary(label)
        .key("next-show")
        .tint(tint)
        .help(format!("Open {}", first.title))
        .on_press(move |s: &mut S, tx| press(s, NextPress::Show(card.clone()), tx))
        .build(theme);
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let mut strip = Strip::new(INNER_GAP);
    strip.push((button, width(label, style) + 22.0));
    if tier != NextBarTier::Narrow {
        let style = theme.t.font_weight(TypeRole::Body, SEMIBOLD);
        let wide = width(&first.title, style).min(theme.t.scaled(tier.title_cap()));
        let title = theme
            .styled(&*first.title, style, p.text)
            .w(wide)
            .shrink_by(0.0)
            .truncate();
        strip.push((title.key("next-title"), wide));
    }
    if tier == NextBarTier::Full {
        let style = theme.t.font(TypeRole::Meta);
        let headline = words(theme, &first.headline, style, p.text_dim);
        strip.push(named("next-headline", headline));
    }
    let (part, wide) = strip.done();
    let why = first.detail.as_ref().unwrap_or(&first.headline);
    (part.help(format!("{} — {why}", first.title)), wide)
}

fn mission_chip<S: 'static>(
    theme: &Theme,
    mission: &MissionFilter,
    on_press: &OnPress<S>,
) -> (El, f32) {
    let green = theme.p.green;
    let meta = theme.t.font(TypeRole::Meta);
    let strong = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let mono = theme.t.font(TypeRole::Mono);
    let mark = |icon, role| (glyph(theme, icon, role, green), theme.t.icon_size(role));
    let mut strip = Strip::new(4.0);
    strip.push(mark(&icons::FILTER, TypeRole::Meta));
    let name = format!("Mission: {}", mission.title);
    strip.push(words(theme, &name, strong, green));
    strip.push(words(theme, "·", meta, green));
    let cards = counted(mission.cards, "card");
    strip.push(link(
        theme,
        "next-mission-cards",
        "Show this mission's cards",
        words(theme, &cards, mono, green),
        4.0,
        (on_press, NextPress::MissionCards),
    ));
    if mission.done > 0 {
        let done = format!("{} done", mission.done);
        strip.push(link(
            theme,
            "next-mission-done",
            "Show this mission's done cards",
            words(theme, &done, mono, green),
            4.0,
            (on_press, NextPress::MissionDone),
        ));
    }
    strip.push(link(
        theme,
        "next-mission-clear",
        "Clear mission filter",
        mark(&icons::XMARK, TypeRole::Micro),
        2.0,
        (on_press, NextPress::ClearMission),
    ));
    let (part, wide) = strip.done();
    let chip = part
        .px(7.0)
        .radius(radius::SM)
        .fill(green.faded(0.12))
        .border(0.5, green.faded(0.28))
        .help("The board shows only this mission's cards");
    (chip, wide + 14.0)
}

/// `QuietCardTests.testNextBarResponsiveTiersPreserveLinearSyncError`.
#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Runtime};

    use super::*;
    use crate::theme::Palette;
    use crate::tokens::Tokens;

    struct TestApp {
        bar: NextBar,
        width: f32,
        pressed: Vec<NextPress>,
    }

    fn theme(tokens: Tokens) -> Theme {
        Theme::new(Palette::CLASSIC, tokens)
    }

    fn view(app: &TestApp, _: &mut Cx<TestApp>) -> El {
        let mut layer = Vec::new();
        let bar = app.bar.build(
            &theme(Tokens::MAC),
            app.width,
            |app: &mut TestApp, press, _| {
                if let NextPress::More(open) = press {
                    app.bar.more_open = open;
                }
                app.pressed.push(press);
            },
            &mut layer,
        );
        el().w_full().h_full().child(bar).children(layer)
    }

    fn waiting(id: &str, title: &str) -> WaitingCard {
        WaitingCard {
            card: id.into(),
            title: title.into(),
            headline: "Needs your answer".into(),
            detail: None,
            failed: false,
            asks: true,
        }
    }

    fn bar() -> NextBar {
        NextBar {
            waiting: vec![
                waiting(
                    "a",
                    "Refactor token rotation across every background sync worker",
                ),
                waiting("b", "Pick a retry policy"),
            ],
            inbox: 2,
            working: 3,
            open: 12,
            repo: Some((
                "shop-monorepo (main)".into(),
                "Cards stay where you put them".into(),
            )),
            linear: Some(LinearNote::Failed {
                error: "401 Unauthorized".into(),
            }),
            ..NextBar::default()
        }
    }

    #[test]
    fn it_drops_what_matters_least_as_it_narrows() {
        let theme = theme(Tokens::MAC);
        let tiers = [1440.0, 760.0, 420.0].map(|width| bar().tier(width, &theme));
        assert_eq!(tiers, NextBarTier::ALL);
        // Larger text needs more room.
        let zoomed = self::theme(Tokens::MAC.zoomed(crate::tokens::Zoom::new(1.8)));
        assert_ne!(bar().tier(1000.0, &zoomed), NextBarTier::Full);
    }

    #[test]
    fn a_failed_sync_is_said_at_every_width_and_nothing_runs_over_the_edge() {
        for width in (480..1500).step_by(60).map(|width| width as f32) {
            let app = TestApp {
                bar: bar(),
                width,
                pressed: Vec::new(),
            };
            let mut rt = Runtime::new(app, view, (width, 300.0), Env::new(true, 1.0));
            rt.frame(0.0);
            let (sync, _) = rt.find("next-linear").expect("the failed sync is shown");
            let half = self::width(
                "Linear sync failed",
                theme(Tokens::MAC).t.font(TypeRole::Mono),
            ) / 2.0;
            assert!(sync + half <= width - PAD + 1.0, "{width}: {sync}");
            let (more, _) = rt.find("next-more").expect("the others are one press away");
            let (open, _) = rt.find("next-open").expect("the count is shown");
            assert!(more < open, "{width}: the two ends run into each other");
        }
    }

    #[test]
    fn the_first_card_and_the_others_are_a_press_away() {
        let app = TestApp {
            bar: bar(),
            width: 1200.0,
            pressed: Vec::new(),
        };
        let mut rt = Runtime::new(app, view, (1200.0, 400.0), Env::new(true, 1.0));
        rt.frame(0.0);
        for key in ["next-show", "next-more", "next-more-b"] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} isn't built"));
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.5);
            rt.frame(0.5);
        }
        assert_eq!(
            rt.state.pressed,
            [
                NextPress::Show("a".into()),
                NextPress::More(true),
                NextPress::More(false),
                NextPress::Show("b".into()),
            ]
        );
    }

    #[test]
    fn what_comes_and_goes_moves_nothing_else() {
        let app = TestApp {
            bar: NextBar::default(),
            width: 1200.0,
            pressed: Vec::new(),
        };
        let mut rt = Runtime::new(app, view, (1200.0, 400.0), Env::new(true, 1.0));
        rt.enable_key_warnings();
        rt.frame(0.0);
        let full = bar();
        let steps: [fn(&mut NextBar, &NextBar); 6] = [
            |bar, full| bar.working = full.working,
            |bar, full| bar.waiting = full.waiting.clone(),
            |bar, full| bar.inbox = full.inbox,
            |bar, full| bar.repo = full.repo.clone(),
            |bar, full| bar.linear = full.linear.clone(),
            |bar, _| bar.waiting.clear(),
        ];
        for step in steps {
            rt.update(|app, _| step(&mut app.bar, &full));
            rt.frame(1.0 / 60.0);
        }
        assert_eq!(rt.key_warnings(), Some(&[][..]));
    }
}
