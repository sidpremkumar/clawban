//! A canvas in a `WKWebView` inside a Rune window: the live board going in, messages coming out, and Rune's own popover,
//! toast and modal over it. `docs/spikes/webview.md` has the findings.

use std::path::PathBuf;
use std::time::Duration;

use clawban_kit::webview::{
    PageEvent, PageMessage, Palette, SnapshotSize, WebView, WebViewError, picker,
};
use rune::{Cx, El, FileDialogOptions, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ControlSize, Dialog, Kit, Placement, Popover, Toast, ToastRegion, root};
use serde_json::{Value, json};

use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};

pub const PANE: Pane = Pane {
    id: ID,
    title: "Web view spike",
    init: |states| states.insert(Spike::default()),
    view,
    scenes: &[(ID, |w| w.open(ID))],
    commands: &[],
};

const ID: &str = "webview_spike";
const FIXTURE: &str = include_str!("../../fixtures/canvas-sample.html");
const LOG_LINES: usize = 200;

struct Spike {
    /// Made when the pane first opens; kept while another pane shows.
    page: Page,
    /// A second web view beside the first.
    second: Option<WebView>,
    canvas: Canvas,
    dark: bool,
    host: Host,
    overlay: Overlay,
    toast: bool,
    ticking: bool,
    /// Seconds the sample board has been running.
    seconds: u32,
    log: Vec<String>,
}

enum Page {
    NotMade,
    Ready(WebView),
    Failed(WebViewError),
}

struct Canvas {
    name: String,
    html: String,
}

/// How the window holds the web view.
#[derive(Clone, Copy, PartialEq)]
enum Host {
    /// Above everything Rune draws, filling the pane.
    Above,
    /// The same, taller than the pane and inside a Rune scroll container.
    Scrolled,
    /// Beneath Rune's drawing.
    Under,
}

#[derive(Clone, Copy, PartialEq)]
enum Overlay {
    Closed,
    Popover,
    Modal,
}

impl Default for Spike {
    fn default() -> Self {
        Self {
            page: Page::NotMade,
            second: None,
            canvas: Canvas {
                name: "canvas-sample.html".to_owned(),
                html: FIXTURE.to_owned(),
            },
            dark: true,
            host: Host::Above,
            overlay: Overlay::Closed,
            toast: false,
            ticking: false,
            seconds: 0,
            log: vec![],
        }
    }
}

impl Spike {
    fn web_views(&self) -> impl Iterator<Item = &WebView> {
        let first = match &self.page {
            Page::Ready(web) => Some(web),
            _ => None,
        };
        first.into_iter().chain(&self.second)
    }

    fn load(&self) {
        for web in self.web_views() {
            web.load_canvas(&self.canvas.html, &Palette::for_appearance(self.dark));
        }
    }

    fn push_board(&mut self) {
        let board = sample_board(self.seconds);
        let failed = self
            .web_views()
            .find_map(|web| web.push_board(&board).err());
        if let Some(error) = failed {
            self.note(format!("board not sent: {error}"));
        }
    }

    fn note(&mut self, line: String) {
        self.log.push(line);
        let extra = self.log.len().saturating_sub(LOG_LINES);
        self.log.drain(..extra);
    }
}

/// Runs `act` on the pane's state, which `init` always inserts.
fn with(w: &mut Workbench, act: impl FnOnce(&mut Spike)) {
    if let Some(spike) = w.states.get_mut::<Spike>() {
        act(spike);
    }
}

// What happens.

fn opened(w: &mut Workbench, _: &mut Tx) {
    let first = match w.states.get::<Spike>() {
        Some(spike) if matches!(spike.page, Page::NotMade) => Some(make_web_view(w, "")),
        _ => None,
    };
    with(w, |spike| {
        if let Some(page) = first {
            spike.page = match page {
                Ok(web) => Page::Ready(web),
                Err(error) => Page::Failed(error),
            };
            spike.load();
        }
        spike.push_board();
    });
    start_ticking(w);
}

fn make_web_view(w: &Workbench, prefix: &'static str) -> Result<WebView, WebViewError> {
    let web = WebView::new()?;
    if let Some(handle) = &w.handle {
        web.on_message(handle, move |w: &mut Workbench, event, _| {
            with(w, |spike| {
                spike.note(format!("{prefix}{}", describe(&event)))
            });
            if let PageEvent::Message(PageMessage::Query { id, .. }) = event {
                answer(w, prefix, id);
            }
        });
    }
    Ok(web)
}

fn answer(w: &mut Workbench, prefix: &str, id: u32) {
    with(w, |spike| {
        // The second view is the one whose lines have a prefix.
        let web = spike.web_views().nth(usize::from(!prefix.is_empty()));
        if let Some(Err(error)) = web.map(|web| web.reply(id, Ok(&json!({ "value": 42 })))) {
            spike.note(format!("query not answered: {error}"));
        }
    });
}

fn describe(event: &PageEvent) -> String {
    match event {
        PageEvent::Loaded => "page loaded".to_owned(),
        PageEvent::LoadFailed(reason) => format!("load failed: {reason}"),
        PageEvent::Message(PageMessage::Open { link }) => format!("message: open {link}"),
        PageEvent::Message(PageMessage::Query { id, name, range }) => {
            format!("message: query {id} \"{name}\" over {range}")
        }
        PageEvent::Picked(pick) => picker::quote(pick, &picker::canvas_source("Sample canvas", 1)),
        PageEvent::NavigationRefused { url, .. } => format!("refused to go to {url}"),
        PageEvent::WindowRefused { url } => format!("refused a new window for {url}"),
        PageEvent::MessageRefused(reason) => format!("ignored a message: {reason}"),
    }
}

/// Moves the sample board on once a second for as long as the pane is open.
fn start_ticking(w: &mut Workbench) {
    let handle = w.handle.clone();
    with(w, |spike| {
        if let Some(handle) = handle.filter(|_| !spike.ticking) {
            spike.ticking = true;
            tick_later(handle, spike);
        }
    });
}

fn tick_later(handle: rune::AppHandle<Workbench>, spike: &mut Spike) {
    let again = handle.clone();
    let tick = move || {
        again.update(move |w, _| {
            let open = w.pane().id == ID;
            with(w, |spike| {
                spike.ticking = open;
                if open {
                    spike.seconds += 1;
                    spike.push_board();
                    tick_later(handle, spike);
                }
            });
        });
    };
    if let Err(error) = rune::task::spawn_after("sample-board", Duration::from_secs(1), tick) {
        spike.ticking = false;
        spike.note(format!("the board stopped: {error}"));
    }
}

/// Made up. The shape is `CanvasBoardData.snapshot`'s, cut to what the sample page reads.
fn sample_board(seconds: u32) -> Value {
    let card = |title: &str, priority: &str, agent: Option<&str>| {
        json!({
            "title": title,
            "priority": priority,
            "agent": agent.map(|state| json!({ "state": state })),
        })
    };
    let done = 1 + seconds;
    json!({
        "name": "Sample board",
        "columns": [
            { "name": "Backlog", "count": 2, "cards": [
                card("Write the import guide", "low", None),
                card("Rename the settings tab", "none", None),
            ]},
            { "name": "In progress", "count": 2, "cards": [
                card("Cache the avatar images", "high", Some("Working")),
                card("Fix the empty search state", "medium", Some("Needs input")),
            ]},
            { "name": "Done", "count": done, "cards": [card("Add a keyboard shortcut", "low", None)] },
        ],
        "counts": { "cards": 4 + done, "agentsWorking": 1, "waitingOnUser": 1 },
    })
}

fn switch_theme(w: &mut Workbench) {
    with(w, |spike| {
        spike.dark = !spike.dark;
        spike.load();
    });
}

fn toggle_second(w: &mut Workbench) {
    let open = w.states.get::<Spike>().is_some_and(|s| s.second.is_some());
    let second = (!open).then(|| make_web_view(w, "second: "));
    with(w, |spike| {
        match second {
            None => spike.second = None,
            Some(Ok(web)) => {
                web.load_canvas(&spike.canvas.html, &Palette::for_appearance(spike.dark));
                spike.second = Some(web);
            }
            Some(Err(error)) => spike.note(format!("no second web view: {error}")),
        }
        spike.push_board();
    });
}

fn choose_file(w: &mut Workbench, tx: &mut Tx) {
    let Some(handle) = w.handle.clone() else {
        return;
    };
    let options = FileDialogOptions::new().filter("Web page", &["html", "htm"]);
    tx.open_file(options, move |w: &mut Workbench, answer, _| match answer {
        Ok(Some(path)) => read_file(handle, path, w),
        Ok(None) => {}
        Err(error) => with(w, |spike| spike.note(format!("no file dialog: {error}"))),
    });
}

fn read_file(handle: rune::AppHandle<Workbench>, path: PathBuf, w: &mut Workbench) {
    let read = move || {
        let html = std::fs::read_to_string(&path);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        handle.update(move |w, _| {
            with(w, |spike| match html {
                Ok(html) => {
                    spike.canvas = Canvas { name, html };
                    spike.load();
                }
                Err(error) => spike.note(format!("can't read {name}: {error}")),
            });
        });
    };
    if let Err(error) = rune::task::spawn("read-canvas", read) {
        with(w, |spike| {
            spike.note(format!("can't read the file: {error}"))
        });
    }
}

fn take_snapshot(w: &mut Workbench) {
    let Some(handle) = w.handle.clone() else {
        return;
    };
    with(w, |spike| {
        spike.note("drawing a picture".to_owned());
        let Some(web) = spike.web_views().next() else {
            return;
        };
        web.snapshot_png(SnapshotSize::width(860), move |picture| match picture {
            Ok(picture) => {
                let size = format!("{}×{} at 2x", picture.width, picture.height);
                save_picture(handle, picture.png, size);
            }
            Err(error) => handle.update(move |w, _| {
                with(w, |spike| spike.note(error.to_string()));
            }),
        });
    });
}

fn save_picture(handle: rune::AppHandle<Workbench>, png: Vec<u8>, size: String) {
    let reply = handle.clone();
    let save = move || {
        let name = "clawban-webview-snapshot.png";
        let line = match std::fs::write(std::env::temp_dir().join(name), png) {
            Ok(()) => format!("saved {size}: {name} in the temporary folder"),
            Err(error) => format!("can't save the picture: {error}"),
        };
        reply.update(move |w, _| with(w, |spike| spike.note(line)));
    };
    if let Err(error) = rune::task::spawn("save-picture", save) {
        handle.update(move |w, _| {
            with(w, |spike| {
                spike.note(format!("can't save the picture: {error}"))
            });
        });
    }
}

// What shows.

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let Some(spike) = w.states.get::<Spike>() else {
        return empty_state(k, "Nothing to show", "The pane has no state.", None);
    };
    if let Page::Failed(error) = &spike.page {
        return empty_state(k, "No web view", error.to_string(), None);
    }
    let mut overlays = vec![];
    let content = col()
        .key("webview-spike")
        .w_full()
        .h_full()
        .min_h(0.0)
        .px(24.0)
        .pb(20.0)
        .gap(12.0)
        .on_mount(opened)
        .child(toolbar(spike, k, &mut overlays))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .items_stretch()
                .gap(12.0)
                .children(spike.web_views().map(|web| canvas(spike, web, k)))
                .child(log(spike, k)),
        );
    if spike.toast {
        overlays.push(toast(k));
    }
    modal(spike, k, &mut overlays);
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(root(content, overlays))
}

fn toolbar(spike: &Spike, k: &Kit, overlays: &mut Vec<El>) -> El {
    let button = |label: &str, press: fn(&mut Workbench)| {
        Button::new(label)
            .control_size(ControlSize::Regular)
            .on_press(move |w: &mut Workbench, _: &mut Tx| press(w))
            .build(k)
            .key(label)
    };
    let popover = Popover::new("over-canvas")
        .trigger(button("Open popover", |w| {
            with(w, |spike| spike.overlay = Overlay::Popover);
        }))
        .title("A popover over the canvas")
        .description("Rune draws this over the page.")
        .child(button("Close", close_overlay))
        .placement(Placement::BottomStart)
        .close_on_escape(true)
        .width(300.0)
        .open(spike.overlay == Overlay::Popover)
        .on_close(close_overlay)
        .build(k, overlays);
    let host = |label: &str, host: Host| {
        let chosen = if spike.host == host { "● " } else { "" };
        Button::new(format!("{chosen}{label}"))
            .control_size(ControlSize::Regular)
            .on_press(move |w: &mut Workbench, _: &mut Tx| with(w, |spike| spike.host = host))
            .build(k)
            .key(label)
    };
    let first = row()
        .gap(6.0)
        .child(popover)
        .child(button("Show toast", |w| {
            with(w, |spike| spike.toast = !spike.toast);
        }))
        .child(button("Open modal", |w| {
            with(w, |spike| spike.overlay = Overlay::Modal);
        }))
        .child(button("Snapshot to PNG", take_snapshot))
        .child(
            Button::new("Open file…")
                .control_size(ControlSize::Regular)
                .on_press(choose_file)
                .build(k)
                .key("Open file"),
        );
    let second = row()
        .gap(6.0)
        .child(button("Switch theme", switch_theme))
        .child(button("Second web view", toggle_second))
        .child(host("Above", Host::Above))
        .child(host("In a scroller", Host::Scrolled))
        .child(host("Under", Host::Under));
    col().gap(6.0).child(first).child(second)
}

fn close_overlay(w: &mut Workbench) {
    with(w, |spike| spike.overlay = Overlay::Closed);
}

fn canvas(spike: &Spike, web: &WebView, k: &Kit) -> El {
    let framed = |page: El| page.w_full().radius(8.0).border(1.0, k.c.border_base);
    let mut holder = col().grow(1.0).flex_basis(0.0).min_w(0.0).min_h(0.0);
    if spike.overlay == Overlay::Popover {
        // Lets a click on the page reach Rune, which closes the popover, and keeps Esc out of the page.
        holder = holder.inert();
    }
    match spike.host {
        Host::Above => holder.child(framed(web.element()).grow(1.0)),
        Host::Under => holder.child(framed(web.element_under()).grow(1.0)),
        Host::Scrolled => holder
            .key("scroller")
            .scroll(ScrollSpec::default())
            .gap(12.0)
            .child(note(k, "This text and the canvas scroll together."))
            .child(framed(web.element()).h(700.0))
            .child(note(k, "The end of the scroller."))
            .child(el().h(200.0)),
    }
}

fn note(k: &Kit, line: &str) -> El {
    text(line.to_owned()).font(k.ty.ui).color(k.c.text_muted)
}

fn log(spike: &Spike, k: &Kit) -> El {
    let lines = spike.log.iter().map(|line| {
        text(line.as_str())
            .font(k.ty.ui)
            .color(k.c.text_base)
            .wrap()
            .w_full()
    });
    col()
        .w(230.0)
        .h_full()
        .gap(8.0)
        .child(note(k, &format!("Messages from {}", spike.canvas.name)))
        .child(
            col()
                .key("page-log")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: true })
                .gap(6.0)
                .children(lines),
        )
}

fn toast(k: &Kit) -> El {
    let toast = Toast::new("over-canvas-toast", "A toast over the canvas")
        .description("Rune draws this one too.")
        .on_close(|w: &mut Workbench| with(w, |spike| spike.toast = false))
        .build(k);
    // Over the canvas, clear of the log.
    ToastRegion::new()
        .pin(None, None, Some(300.0), Some(48.0))
        .toast(toast)
        .build(k)
}

fn modal(spike: &Spike, k: &Kit, overlays: &mut Vec<El>) {
    Dialog::new("over-canvas-modal", "A modal over the canvas")
        .description(
            "The canvas is hidden while this is open, unless it is hosted under Rune's drawing.",
        )
        .open(spike.overlay == Overlay::Modal)
        .on_close(close_overlay)
        .build(k, overlays);
}

#[cfg(test)]
mod tests {
    use rune::Env;

    use super::*;

    #[test]
    fn without_the_main_thread_the_pane_says_why_it_is_empty() {
        let mut rt = crate::window::app().headless_runtime((900.0, 600.0), Env::new(true, 1.0));
        rt.state.open(ID);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("empty-state").is_some());
    }

    #[test]
    fn the_sample_board_counts_up() {
        for (seconds, cards) in [(0, 5), (1, 6), (60, 65)] {
            assert_eq!(sample_board(seconds)["counts"]["cards"], cards);
        }
    }

    #[test]
    fn the_log_keeps_its_newest_lines() {
        let mut spike = Spike::default();
        for line in 0..LOG_LINES + 5 {
            spike.note(line.to_string());
        }
        assert_eq!((spike.log.len(), spike.log[0].as_str()), (LOG_LINES, "5"));
    }
}
