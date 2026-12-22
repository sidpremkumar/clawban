//! The controls driven as someone does with a keyboard or a screen reader, in an app without a window.

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, TextEdit, col, el, row};

use super::*;
use crate::theme::{Palette, Theme, ThemeColor};
use crate::tokens::{Tokens, Zoom};

#[derive(Default)]
struct TestApp {
    pressed: Vec<&'static str>,
    choice: usize,
    note: TextEdit,
    submitted: Vec<String>,
    name: InlineName,
    names: Vec<String>,
    picker: ColorPickerState,
    picked: Vec<Option<ThemeColor>>,
    open: bool,
    toasts: ToastCenter,
    actions: Vec<&'static str>,
}

struct Rig(Runtime<TestApp>);

impl Rig {
    fn new(app: TestApp, view: fn(&TestApp, &mut Cx<TestApp>) -> El) -> Self {
        let mut rig = Self(Runtime::new(app, view, (600.0, 900.0), Env::new(true, 1.0)));
        rig.frames(3);
        rig
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.0.frame(1.0 / 60.0);
        }
    }

    fn key(&mut self, key: Key) {
        self.0.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        self.frames(2);
    }

    fn click(&mut self, key: &str) {
        let (x, y) = self
            .0
            .find(key)
            .unwrap_or_else(|| panic!("{key} isn't built"));
        self.tap(x, y);
    }

    fn tap(&mut self, x: f32, y: f32) {
        self.0.pointer_move(x, y);
        self.0.pointer_down(x, y);
        self.0.pointer_up(x, y);
        self.frames(2);
    }

    fn state(&self) -> &TestApp {
        &self.0.state
    }

    fn tree(&self) -> String {
        self.0.accessibility_json().to_string()
    }
}

fn space() -> Key {
    Key::Text(" ".into())
}

fn buttons(_: &TestApp, _: &mut Cx<TestApp>) -> El {
    let theme = Theme::default();
    col().children([
        Button::primary("Merge")
            .on_press(|app: &mut TestApp, _| app.pressed.push("merge"))
            .build(&theme),
        Button::secondary("Blocked")
            .key("blocked")
            .disabled(true)
            .on_press(|app: &mut TestApp, _| app.pressed.push("blocked"))
            .build(&theme),
        Button::icon(&icons::TRASH, "Delete the card")
            .key("delete")
            .on_press(|app: &mut TestApp, _| app.pressed.push("delete"))
            .build(&theme),
    ])
}

#[test]
fn buttons_are_reached_with_tab_and_pressed_with_space_or_return() {
    let mut rig = Rig::new(TestApp::default(), buttons);
    rig.key(Key::Tab);
    rig.key(space());
    rig.key(Key::Enter);
    // The disabled one is passed over.
    rig.key(Key::Tab);
    rig.key(space());
    assert_eq!(rig.state().pressed, ["merge", "merge", "delete"]);
}

#[test]
fn a_disabled_button_does_nothing_when_clicked() {
    let mut rig = Rig::new(TestApp::default(), buttons);
    rig.click("blocked");
    assert!(rig.state().pressed.is_empty());
    rig.click("delete");
    assert_eq!(rig.state().pressed, ["delete"]);
}

#[test]
fn a_screen_reader_hears_every_buttons_name() {
    let tree = Rig::new(TestApp::default(), buttons).tree();
    for name in ["Merge", "Blocked", "Delete the card"] {
        assert!(tree.contains(name), "{name} is missing from {tree}");
    }
    assert!(tree.to_lowercase().contains("button"));
}

#[test]
fn zoom_makes_text_larger_and_leaves_the_window_its_size() {
    let mut rig = Rig::new(TestApp::default(), |_, _| {
        let theme = Theme::new(Palette::CLASSIC, Tokens::MAC.zoomed(Zoom::new(1.5)));
        col()
            .w_full()
            .h_full()
            .key("root")
            .child(rule(&theme).key("rule"))
    });
    rig.frames(1);
    let (x, _) = rig.0.find("rule").unwrap();
    assert_eq!(x, 300.0, "the middle of a line across a 600-point window");
}

#[test]
fn arrows_move_a_segmented_control() {
    let mut rig = Rig::new(TestApp::default(), |app, _| {
        let theme = Theme::default();
        col().child(segmented(
            &theme,
            "View",
            &["Board", "List"],
            app.choice,
            |app: &mut TestApp, i, _| app.choice = i,
        ))
    });
    rig.key(Key::Tab);
    rig.key(Key::Right);
    assert_eq!(rig.state().choice, 1);
    assert!(rig.tree().contains("View"));
}

#[test]
fn a_field_is_typed_into_and_submitted() {
    let mut rig = Rig::new(TestApp::default(), |app, _| {
        let theme = Theme::default();
        col().child(
            Field::new("Note", &app.note)
                .on_edit(|app: &mut TestApp| &mut app.note)
                .on_submit(|app: &mut TestApp, _| {
                    let text = app.note.text.to_string();
                    app.submitted.push(text);
                })
                .build(&theme),
        )
    });
    rig.key(Key::Tab);
    rig.key(Key::Text("hi".into()));
    rig.key(Key::Enter);
    assert_eq!(rig.state().submitted, ["hi"]);
    assert!(rig.tree().contains("Note"));
}

fn renaming(app: &TestApp, _: &mut Cx<TestApp>) -> El {
    let theme = Theme::default();
    let shown = || {
        Button::secondary("Rename")
            .key("rename")
            .on_press(|app: &mut TestApp, tx| app.name.begin("Checkout", tx))
            .build(&theme)
    };
    let field = inline_name(
        &theme,
        &app.name,
        "Board name",
        1,
        shown,
        |app: &mut TestApp| &mut app.name,
        |app, name, _| app.names.push(name),
    );
    col().w(300.0).child(field).child(
        Button::secondary("Elsewhere")
            .key("elsewhere")
            .on_press(|_: &mut TestApp, _| {})
            .build(&theme),
    )
}

#[test]
fn an_inline_name_saves_on_return_and_when_focus_leaves() {
    let mut rig = Rig::new(TestApp::default(), renaming);
    rig.click("rename");
    rig.key(Key::Text("Payments".into()));
    rig.key(Key::Enter);
    assert_eq!(rig.state().names, ["Payments"]);
    assert!(!rig.state().name.is_editing());

    rig.click("rename");
    rig.key(Key::Text("Refunds".into()));
    rig.click("elsewhere");
    assert_eq!(rig.state().names, ["Payments", "Refunds"]);
}

#[test]
fn escape_or_no_change_leaves_a_name_alone() {
    let mut rig = Rig::new(TestApp::default(), renaming);
    rig.click("rename");
    rig.key(Key::Text("Payments".into()));
    rig.key(Key::Escape);
    assert!(!rig.state().name.is_editing());
    rig.click("rename");
    rig.key(Key::Enter);
    assert!(!rig.state().name.is_editing());
    assert!(rig.state().names.is_empty());
}

fn picker(app: &TestApp, _: &mut Cx<TestApp>) -> El {
    let theme = Theme::default();
    let choice = ColorChoice {
        title: "Doing",
        subtitle: None,
        color: ThemeColor::WHITE,
        custom: Some(ThemeColor::WHITE),
        fallback: ThemeColor::BLACK,
        reset_label: "Reset to default",
    };
    let trigger = Button::secondary("Color")
        .key("trigger")
        .on_press(|app: &mut TestApp, _| app.open = true)
        .build(&theme);
    let mut layer = Vec::new();
    let anchor = popover(
        &theme,
        PopoverTrigger {
            key: "color",
            label: "Status color",
            open: app.open,
            button: trigger,
        },
        || {
            status_color_picker(
                &theme,
                &app.picker,
                &choice,
                |app: &mut TestApp| &mut app.picker,
                |app, color, _| app.picked.push(color),
            )
        },
        |app: &mut TestApp, _| app.open = false,
        &mut layer,
    );
    col().w_full().h_full().child(anchor).children(layer)
}

#[test]
fn the_color_popover_opens_and_escape_closes_it() {
    let mut rig = Rig::new(TestApp::default(), picker);
    rig.key(Key::Tab);
    rig.key(space());
    assert!(rig.state().open);
    let tree = rig.tree();
    for name in [
        "Status color",
        "Slate",
        "Indigo",
        "Hex color",
        "Reset to default",
    ] {
        assert!(tree.contains(name), "{name} is missing");
    }
    rig.key(Key::Escape);
    assert!(!rig.state().open);
}

#[test]
fn only_a_whole_hex_value_is_a_color() {
    let typed = |text: &str| {
        ColorPickerState {
            hex: TextEdit::new(text),
        }
        .typed()
        .map(ThemeColor::hex)
    };
    assert_eq!(typed("#3b82f6").as_deref(), Some("#3B82F6"));
    assert_eq!(typed(" 3b82f6 ").as_deref(), Some("#3B82F6"));
    assert_eq!(typed("#fff").as_deref(), Some("#FFFFFF"));
    for text in ["", "#3b82f", "#gggggg", "rgb(1,2,3)"] {
        assert_eq!(typed(text), None, "{text}");
    }
}

#[test]
fn a_toasts_buttons_work_and_a_second_press_is_ignored() {
    let mut app = TestApp::default();
    let toast = Toast::new(ToastTone::Error, "Couldn't merge")
        .detail("Checks failed.")
        .action(ToastAction::new("retry", "Try again"))
        .stays();
    app.toasts.show(toast, 0.0);
    let mut rig = Rig::new(app, |app, _| {
        toasts(
            &Theme::default(),
            &app.toasts,
            |app: &mut TestApp| &mut app.toasts,
            |app, _, action, _| app.actions.push(action),
        )
    });
    assert!(rig.tree().contains("Couldn't merge. Checks failed."));
    rig.click("retry");
    rig.click("retry");
    assert_eq!(rig.state().actions, ["retry"]);
    let id = rig.state().toasts.ids()[0];
    rig.0.state.toasts.finish_action(id, false, 0.0);
    rig.0.invalidate();
    rig.frames(2);
    rig.click("dismiss");
    assert!(rig.state().toasts.is_empty());
}

#[test]
fn a_dry_run_says_what_would_have_happened_in_both_forms() {
    let notice = DryRunNotice::new("Merge pull request #12.");
    let toast = notice.toast();
    let detail = toast.detail.unwrap();
    assert!(
        detail.contains("Would have: Merge pull request #12. "),
        "{detail}"
    );
    assert!(detail.contains("--live"));
    let tree = Rig::new(TestApp::default(), |_, _| {
        DryRunNotice::new("Merge pull request #12").badge(&Theme::default())
    })
    .tree();
    assert!(tree.contains("Dry run: nothing was sent. Would have: Merge pull request #12."));
}

/// The kit's tapped controls, each at its smallest: labels of a letter or two.
fn tapped(app: &TestApp, theme: &Theme) -> El {
    let noop = |_: &mut TestApp, _: &mut rune::Tx| {};
    let choice = ColorChoice {
        title: "Doing",
        subtitle: None,
        color: ThemeColor::rgb(0.2, 0.4, 0.8),
        custom: Some(ThemeColor::WHITE),
        fallback: ThemeColor::BLACK,
        reset_label: "Reset",
    };
    let buttons = row().gap(8.0).children([
        Button::primary("Go")
            .key("primary")
            .on_press(noop)
            .build(theme),
        Button::secondary("A")
            .key("secondary")
            .on_press(noop)
            .build(theme),
        Button::icon(&icons::SHARE, "Share")
            .key("icon")
            .on_press(noop)
            .build(theme),
    ]);
    let segments = row().child(segmented(
        theme,
        "View",
        &["A", "B", "C"],
        app.choice,
        |app: &mut TestApp, i, _| app.choice = i,
    ));
    let field = |label: &str| {
        Field::new(label, &app.note)
            .key("field")
            .on_edit(|app: &mut TestApp| &mut app.note)
    };
    let picker = status_color_picker(
        theme,
        &app.picker,
        &choice,
        |app: &mut TestApp| &mut app.picker,
        |app, color, _| app.picked.push(color),
    );
    let stack = toasts(
        theme,
        &app.toasts,
        |app: &mut TestApp| &mut app.toasts,
        |app, _, action, _| app.actions.push(action),
    );
    let name = inline_name(
        theme,
        &app.name,
        "Board name",
        1,
        el,
        |app: &mut TestApp| &mut app.name,
        |app, name, _| app.names.push(name),
    );
    col()
        .items_start()
        .gap(12.0)
        .child(buttons)
        .child(segments)
        .child(el().w(120.0).child(field("Note").build(theme)))
        .child(el().w(120.0).key("name").child(name))
        .child(row().items_start().gap(8.0).child(picker).child(stack))
}

fn tapped_on(tokens: Tokens) -> Rig {
    let mut app = TestApp::default();
    let error = Toast::new(ToastTone::Error, "Couldn't merge")
        .detail("Checks failed.")
        .action(ToastAction::new("retry", "Go"))
        .action(
            ToastAction::new("open", "Open")
                .tier(Tier::Icon)
                .icon(&icons::ARROW_UP_RIGHT),
        )
        .stays();
    app.toasts.show(error, 0.0);
    app.name = InlineName::Editing {
        original: "Checkout".into(),
        edit: Box::new(TextEdit::new("Checkout")),
    };
    Rig::new(
        app,
        if tokens.platform == Tokens::IPHONE.platform {
            |app, _| tapped(app, &Theme::new(Palette::CLASSIC, Tokens::IPHONE))
        } else {
            |app, _| tapped(app, &Theme::new(Palette::CLASSIC, Tokens::MAC))
        },
    )
}

/// What a tap or a drag does something to: its role and name, and where it is, as x, y, width and height.
fn tap_areas(rig: &Rig) -> Vec<(String, [f32; 4])> {
    const TAPPED: [&str; 5] = ["button", "radio", "tab", "slider", "textbox"];
    let elements = rig.0.elements().into_iter();
    elements
        .filter(|each| TAPPED.contains(&each.role))
        .map(|each| {
            let name = each.label.unwrap_or_default();
            (format!("{} {name}", each.role), each.rect)
        })
        .collect()
}

/// Points just inside the corners of the largest area with this name, the first of them if two are as large.
fn corners(rig: &Rig, name: &str) -> [(f32, f32); 4] {
    let areas = tap_areas(rig).into_iter();
    let [x, y, w, h] = areas
        .filter(|each| each.0 == name)
        .map(|each| each.1)
        .reduce(|a, b| if b[2] * b[3] > a[2] * a[3] { b } else { a })
        .unwrap_or_else(|| panic!("no {name}"));
    let (left, top, right, bottom) = (x + 1.0, y + 1.0, x + w - 1.0, y + h - 1.0);
    [(left, top), (right, top), (left, bottom), (right, bottom)]
}

#[test]
fn everything_tapped_on_an_iphone_is_44_points_or_more_each_way() {
    let areas = tap_areas(&tapped_on(Tokens::IPHONE));
    let fits = |[_, _, w, h]: [f32; 4]| w >= 44.0 && h >= 44.0;
    let role = |name: &str| name.split(' ').next().unwrap().to_owned();
    // The text in a field and the hue strip are drawn smaller, in the middle of an area of their kind.
    let inside = |a: [f32; 4], b: [f32; 4]| {
        a[0] >= b[0] && a[1] >= b[1] && a[0] + a[2] <= b[0] + b[2] && a[1] + a[3] <= b[1] + b[3]
    };
    for (name, area) in &areas {
        let around = areas.iter().any(|(other, outer)| {
            role(other) == role(name) && fits(*outer) && inside(*area, *outer)
        });
        assert!(around, "{name} is {} by {}", area[2], area[3]);
    }
    assert_eq!(areas.len(), 33, "{areas:?}");
}

#[test]
fn a_tap_at_the_corner_of_a_control_counts() {
    let mut rig = tapped_on(Tokens::IPHONE);
    for (index, name) in ["radio A", "radio B", "radio C"].into_iter().enumerate() {
        for (x, y) in corners(&rig, name) {
            rig.0.state.choice = 9;
            rig.0.invalidate();
            rig.frames(2);
            rig.tap(x, y);
            assert_eq!(rig.state().choice, index, "{name} at {x}, {y}");
        }
    }
    for name in [
        "button Slate",
        "button Indigo",
        "button Reset",
        "slider Hue",
    ] {
        for (x, y) in corners(&rig, name) {
            let before = rig.state().picked.len();
            rig.tap(x, y);
            let picked = rig.state().picked.len();
            assert_eq!(picked, before + 1, "{name} at {x}, {y}");
        }
    }
    // The box around a field's text has no name of its own.
    for (x, y) in corners(&rig, "textbox ") {
        rig.click("secondary");
        assert!(!rig.state().note.focused);
        rig.tap(x, y);
        assert!(rig.state().note.focused, "the field at {x}, {y}");
    }
}

#[test]
fn a_mac_keeps_its_sizes() {
    let areas = tap_areas(&tapped_on(Tokens::MAC));
    let size = |name: &str| {
        let area = areas.iter().find(|each| each.0 == name);
        let [_, _, w, h] = area.unwrap_or_else(|| panic!("no {name}")).1;
        [w, h].map(|side| (side * 100.0).round() / 100.0)
    };
    let was = [
        ("button Go", [34.94, 24.0]),
        ("button A", [26.02, 24.0]),
        ("button Share", [24.0, 24.0]),
        ("radio A", [33.14, 28.0]),
        ("radio B", [33.14, 28.0]),
        ("radio C", [33.14, 28.0]),
        ("textbox ", [120.0, 27.63]),
        ("textbox Note", [104.0, 15.63]),
        ("textbox Board name", [110.0, 15.63]),
        ("button Slate", [24.0, 24.0]),
        ("button Indigo", [24.0, 24.0]),
        ("slider Saturation and brightness", [190.0, 96.0]),
        ("slider Hue", [190.0, 12.0]),
        ("textbox Hex color", [84.0, 13.75]),
        ("button Apply", [49.19, 22.75]),
        ("button Reset", [190.0, 17.75]),
        ("button Dismiss notification", [24.0, 24.0]),
        ("button Copy full error", [24.0, 24.0]),
    ];
    for (name, before) in was {
        assert_eq!(size(name), before, "{name}");
    }
    assert_eq!(areas.len(), 32, "{areas:?}");
}

#[test]
fn a_skeleton_is_no_wider_than_its_room() {
    let view = |room: &f32, _: &mut Cx<f32>| {
        let theme = Theme::new(Palette::CLASSIC, Tokens::MAC);
        let skeleton = LoadingState::Skeleton {
            label: "Loading".to_owned(),
            rows: 2,
            row_height: 40.0,
            width: 640.0,
        };
        // The outermost takes the whole window.
        row().child(el().w(*room).child(skeleton.build(&theme)))
    };
    // The longer line is 0.8 of the row, 12 in from either edge.
    for (room, middle, line) in [(300.0, 150.0, 122.4), (900.0, 320.0, 258.4)] {
        let mut rt = Runtime::new(room, view, (1000.0, 300.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let (x, _) = rt.find("skeleton-0").expect("a row");
        assert!((x - middle).abs() < 0.5, "{room}: {x}");
        let (x, _) = rt.find("skeleton-line-0.8").expect("a line");
        assert!(
            (x - line).abs() < 1.0,
            "{room}: the line's middle is at {x}"
        );
    }
}
