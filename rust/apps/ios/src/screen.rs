//! The spike's one screen: a title, a counter, 200 rows, and a text field at the bottom, where the keyboard would
//! cover it if the screen ignored the keyboard inset.

use rune::{
    App, AppSpec, Cx, El, GrowthSpec, KeyboardDismissMode, ScrollSpec, TextEdit, col, row, text,
};
use rune_kit::{Button, ButtonVariant, Kit, KitCx, TextInput};

const SIZE: (f32, f32) = (393.0, 852.0);
const ROWS: usize = 200;
const GUTTER: f32 = 16.0;

#[derive(Default)]
pub struct Screen {
    count: u32,
    note: TextEdit,
}

pub fn app() -> App<Screen> {
    App::new(AppSpec::new(
        "Clawban Rune Spike",
        SIZE,
        Screen::default,
        view,
    ))
}

fn view(s: &Screen, cx: &mut Cx<Screen>) -> El {
    // `cx.kit()` follows dark mode and 44-point touch targets, but Dynamic Type has to be asked for.
    let k = cx.kit().with_text_scale(cx.system_text_scale());
    let [top, right, bottom, left] = cx.safe_area();
    col()
        .key("screen")
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom.max(cx.keyboard_inset()))
        .pl(left)
        .fill(k.c.bg_base)
        .child(header(s, &k))
        .child(rows(&k))
        .child(composer(s, &k))
}

fn header(s: &Screen, k: &Kit) -> El {
    let title = text("Clawban Rune Spike")
        .key("title")
        .role("heading")
        .font(k.ty.body_medium)
        .color(k.c.text_strong);
    let counter = Button::new(format!("Count: {}", s.count))
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut Screen| s.count += 1)
        .build(k)
        .key("counter");
    row()
        .key("header")
        .w_full()
        .center_y()
        .gap(GUTTER)
        .px(GUTTER)
        .py(8.0)
        .child(title.wrap().grow(1.0).min_w(0.0))
        .child(counter)
}

fn rows(k: &Kit) -> El {
    let (font, ink) = (k.ty.body, k.c.text_base);
    let rows = col()
        .key("rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            ROWS,
            44.0,
            |_: &Screen, i| format!("row-{}", i + 1).into(),
            move |_: &Screen, i| {
                row()
                    .w_full()
                    .min_h(44.0)
                    .px(GUTTER)
                    .center_y()
                    .child(text(format!("Row {}", i + 1)).font(font).color(ink))
            },
        );
    col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .keyboard_dismiss_mode(KeyboardDismissMode::Interactive)
        .child(rows)
}

fn composer(s: &Screen, k: &Kit) -> El {
    let note = TextInput::new(&s.note)
        .label("Note")
        .placeholder("Write a note")
        .on_edit(|s: &mut Screen| &mut s.note)
        .build(k)
        .key("note")
        .w_full();
    col()
        .key("composer")
        .w_full()
        .px(GUTTER)
        .py(8.0)
        .child(note)
}

#[cfg(test)]
mod tests {
    use rune::{Env, Key, KeyEvent, Runtime};

    use super::*;

    const KEYBOARD: f32 = 336.0;

    fn phone() -> Runtime<Screen> {
        let mut rt = app().headless_runtime(SIZE, Env::new(true, 3.0));
        rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
        rt.frame(0.0);
        rt
    }

    fn tap(rt: &mut Runtime<Screen>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    }

    #[test]
    fn a_tap_on_the_counter_adds_one() {
        let mut rt = phone();
        tap(&mut rt, "counter");
        assert_eq!(rt.state.count, 1);
    }

    #[test]
    fn text_follows_dynamic_type() {
        let mut rt = phone();
        let (_, before) = rt.find("list").expect("the list");
        rt.set_system_text_scale(3.0);
        rt.frame(1.0 / 60.0);
        let (_, after) = rt.find("list").expect("the list");
        assert_ne!(before, after, "a larger header moves the list");
    }

    #[test]
    fn the_field_takes_text_and_stays_above_the_keyboard() {
        let mut rt = phone();
        let (_, resting) = rt.find("note").expect("the field");
        assert!(
            resting > SIZE.1 - KEYBOARD,
            "without the inset the keyboard would cover the field"
        );
        tap(&mut rt, "note");
        rt.key(KeyEvent::from(Key::Text("Rune".into())));
        rt.set_keyboard_inset(KEYBOARD);
        // The screen eases up with the keyboard; half a second is plenty.
        for frame in 2..32 {
            rt.frame(f64::from(frame) / 60.0);
        }
        assert_eq!(rt.state.note.text, "Rune");
        let (_, raised) = rt.find("note").expect("the field");
        assert!(raised < SIZE.1 - KEYBOARD, "the field is at {raised}");
    }
}
