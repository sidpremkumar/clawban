//! The window: a sidebar of panes, and the open one beside it.

use rune::{App, AppSpec, Cx, El, col, el, row, text};
use rune_kit::Kit;
use rune_kit::shell::{Sidebar, SidebarRow};

use crate::pane::{Scene, Workbench};
use crate::panes;

const SIZE: (f32, f32) = (900.0, 600.0);

pub fn app() -> App<Workbench> {
    let scenes: Vec<Scene> = panes::ALL
        .iter()
        .flat_map(|pane| pane.scenes)
        .copied()
        .collect();
    let mut spec = AppSpec::without_init("Clawban Workbench", SIZE, view);
    // Rune wants the scenes for the life of the process, and this runs once in one.
    spec.scenes = scenes.leak();
    spec.poll = Some(panes::poll);
    let app = App::new(spec);
    let handle = app.handle();
    app.init(move || Workbench::new(Some(handle)))
}

fn view(w: &Workbench, cx: &mut Cx<Workbench>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let pane = w.pane();
    let rows = panes::ALL.iter().map(|each| {
        SidebarRow::new(each.title)
            .selected(each.id == pane.id)
            .on_select(|w: &mut Workbench, _| w.open(each.id))
            .build(&k)
            .key(each.id)
    });
    let sidebar = rows.fold(Sidebar::new().label("Panes"), Sidebar::child);
    let title = text(pane.title)
        .key("pane-title")
        .role("heading")
        .font(k.ty.body_medium)
        .color(k.c.text_base);
    let main = col()
        .key("pane")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(row().px(24.0).py(20.0).child(title))
        .child((pane.view)(w, cx, &k));
    row()
        .key("window")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(
            el().w(200.0)
                .h_full()
                .pt(12.0)
                .fill(k.c.bg_deep)
                .child(sidebar.build(&k)),
        )
        .child(main)
}

#[cfg(test)]
mod tests {
    use rune::Env;

    use super::*;

    #[test]
    fn the_sidebar_lists_every_pane_and_a_press_opens_it() {
        let mut rt = app().headless_runtime(SIZE, Env::new(true, 1.0));
        rt.frame(0.0);
        assert_eq!(panes::ALL.len(), 12);
        for pane in panes::ALL {
            let (x, y) = rt
                .find(pane.id)
                .unwrap_or_else(|| panic!("no sidebar row for {}", pane.id));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1.0 / 60.0);
            assert_eq!(rt.state.pane().id, pane.id);
        }
        assert!(
            rt.find("empty-state").is_some(),
            "a stub pane says it isn't built yet"
        );
    }
}
