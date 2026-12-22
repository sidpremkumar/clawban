//! Tests that load real pages. WebKit needs a login session with a display, so they are ignored by default:
//!
//! ```sh
//! cargo test -p clawban-kit webview -- --ignored
//! ```
//!
//! WebKit also needs the process's main thread, and the test runner keeps that one for itself. So each test starts this
//! binary again with nothing to run, and does its work on the main thread once the runner there has returned.

use std::process::Command;
use std::sync::{Arc, Mutex};

use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBitmapImageRep};
use objc2_foundation::{NSData, NSDate, NSDefaultRunLoopMode, NSRunLoop, NSSize};
use serde_json::{Value, json};

use super::*;

const FIXTURE: &str = include_str!("../../../../apps/workbench/fixtures/canvas-sample.html");

/// Goes before the test's name in the arguments of the process that runs it. To the test runner it is a filter that
/// matches nothing.
const MARK: &str = "on-main-thread:";

macro_rules! webkit_tests {
    ($($(#[$note:meta])* fn $name:ident() $body:block)*) => {
        $(
            $(#[$note])*
            #[test]
            #[ignore = "needs a display"]
            fn $name() {
                run_in_own_process(stringify!($name));
            }
        )*

        const TESTS: &[(&str, fn())] = &[$((stringify!($name), || $body)),*];
    };
}

#[expect(
    clippy::disallowed_methods,
    reason = "runs this test binary again, so WebKit gets a main thread"
)]
fn run_in_own_process(name: &str) {
    let output = Command::new(std::env::current_exe().expect("this test's own binary"))
        .args(["--list", &format!("{MARK}{name}")])
        .output()
        .expect("the test's own process starts");
    let text = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(PASSED), "{text}");
}

/// Not 0, so a process that never got to its test doesn't count as a pass.
const PASSED: i32 = 42;

unsafe extern "C" {
    fn atexit(handler: extern "C" fn()) -> i32;
    fn _exit(status: i32) -> !;
}

// SAFETY: the loader calls each function in this section once, on the main thread, before `main`.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static BEFORE_MAIN: extern "C" fn() = {
    extern "C" fn before_main() {
        if std::env::args().any(|arg| arg.starts_with(MARK)) {
            // SAFETY: registers a function that lives as long as the process.
            unsafe { atexit(after_main) };
        }
    }
    before_main
};

extern "C" fn after_main() {
    let passed = std::panic::catch_unwind(|| {
        let name = std::env::args().find_map(|arg| arg.strip_prefix(MARK).map(str::to_owned));
        let test = TESTS.iter().find(|test| Some(test.0) == name.as_deref());
        let main = MainThreadMarker::new().expect("exit handlers run on the main thread");
        // No Dock icon, no focus taken.
        NSApplication::sharedApplication(main)
            .setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        test.expect("a test of that name").1();
    });
    // SAFETY: ends the process at once; there is nothing left to clean up.
    unsafe { _exit(if passed.is_ok() { PASSED } else { 1 }) };
}

/// Lets WebKit work until `ready` has something, for 30 seconds at most.
fn wait_for<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    for _ in 0..3000 {
        if let Some(value) = ready() {
            return value;
        }
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.01);
        // SAFETY: a constant AppKit defines.
        let mode = unsafe { NSDefaultRunLoopMode };
        NSRunLoop::currentRunLoop().runMode_beforeDate(mode, &soon);
    }
    panic!("gave up waiting for {what}");
}

struct Open {
    web: WebView,
    events: Arc<Mutex<Vec<PageEvent>>>,
}

impl Open {
    fn canvas(html: &str, palette: &Palette) -> Self {
        let web = WebView::new().unwrap();
        let events = Arc::new(Mutex::new(vec![]));
        let log = events.clone();
        web.on_event(move |event| log.lock().unwrap().push(event));
        // Rune gives a page its size when it lays the window out.
        web.inner
            .page
            .view()
            .setFrameSize(NSSize::new(800.0, 600.0));
        web.load_canvas(html, palette);
        let open = Self { web, events };
        open.wait_for_event(&PageEvent::Loaded);
        open
    }

    fn events(&self) -> Vec<PageEvent> {
        self.events.lock().unwrap().clone()
    }

    fn wait_for_event(&self, event: &PageEvent) {
        for _ in 0..500 {
            if self.events().contains(event) {
                return;
            }
            pause(0.01);
        }
        panic!("no {event:?} in {:?}", self.events());
    }

    fn eval(&self, js: &str) -> Value {
        let slot = Rc::new(Cell::new(None));
        let done = slot.clone();
        self.web
            .evaluate_then::<Value>(js, move |value| done.set(Some(value)));
        wait_for(js, || slot.take()).unwrap()
    }

    fn wait_for_text(&self, selector: &str, wanted: &str) {
        let js = format!("document.querySelector('{selector}')?.textContent");
        let mut last = Value::Null;
        for _ in 0..200 {
            last = self.eval(&js);
            if last == wanted {
                return;
            }
            pause(0.02);
        }
        panic!("{selector} says {last}, not {wanted}");
    }
}

fn pause(seconds: f64) {
    let until = NSDate::dateWithTimeIntervalSinceNow(seconds);
    NSRunLoop::currentRunLoop().runUntilDate(&until);
}

fn sample_board(cards: u32) -> Value {
    json!({
        "name": "Sample board",
        "counts": {"cards": cards, "agentsWorking": 1, "waitingOnUser": 0},
        "columns": [{"name": "Backlog", "count": cards, "cards": [
            {"title": "Write the import guide", "priority": "low"},
        ]}],
    })
}

fn link(link: &str) -> PageEvent {
    PageEvent::Message(PageMessage::Open { link: link.into() })
}

fn render(html: &str, board: &Value, size: SnapshotSize) -> Result<Picture, SnapshotError> {
    let web = WebView::new().unwrap();
    web.load_canvas(html, &Palette::CLASSIC);
    web.push_board(board).unwrap();
    let slot = Rc::new(Cell::new(None));
    let done = slot.clone();
    web.snapshot_png(size, move |picture| done.set(Some(picture)));
    wait_for("a picture", || slot.take())
}

fn sized(width: u32, scale: u32) -> SnapshotSize {
    SnapshotSize {
        scale,
        ..SnapshotSize::width(width)
    }
}

fn pixels(picture: &Picture) -> (isize, isize) {
    assert_eq!(picture.png[..4], [0x89, b'P', b'N', b'G']);
    let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&picture.png)).unwrap();
    (rep.pixelsWide(), rep.pixelsHigh())
}

fn color(open: &Open, selector: &str) -> Value {
    open.eval(&format!(
        "getComputedStyle(document.querySelector('{selector}')).color"
    ))
}

webkit_tests! {
    fn board_data_reaches_the_page_and_its_messages_come_back() {
            let open = Open::canvas(FIXTURE, &Palette::CLASSIC);
            for cards in [3, 4] {
                open.web.push_board(&sample_board(cards)).unwrap();
                open.wait_for_text("#cards", &cards.to_string());
            }
            assert_eq!(open.eval("document.querySelectorAll('#rows tr').length"), 1);

            open.eval("document.querySelector('#flow [data-id=build]').click()");
            open.wait_for_event(&link("clawban://sample/node/build"));

            let query = PageEvent::Message(PageMessage::Query {
                id: 1,
                name: "sample".into(),
                range: "1h".into(),
            });
            open.wait_for_event(&query);
            open.web.reply(1, Ok(&json!({"value": 42}))).unwrap();
            open.wait_for_text("#query-result", "answered: 42");
    }

    fn a_board_pushed_while_the_page_loads_is_there_when_it_has() {
            let web = WebView::new().unwrap();
            web.load_canvas(FIXTURE, &Palette::CLASSIC);
            web.push_board(&sample_board(7)).unwrap();
            let events = Arc::default();
            Open { web, events }.wait_for_text("#cards", "7");
    }

    fn the_page_cannot_reach_the_network_or_leave() {
        // The violation shows the policy refused it, which being offline would not.
        let listen = "<script>window.refused = [];
            document.addEventListener('securitypolicyviolation', e => refused.push(e.effectiveDirective))</script>";
        let open = Open::canvas(&format!("{listen}{FIXTURE}"), &Palette::CLASSIC);
        open.wait_for_text("#fetch-result", "blocked");
        assert_eq!(open.eval("refused"), json!(["connect-src"]));

        open.wait_for_event(&PageEvent::MessageRefused(MessageError::NotMainFrame));
        assert!(!open.events().contains(&link("clawban://sample/from-frame")));

        open.eval("document.querySelector('#link').click()");
        open.wait_for_event(&link("https://example.com/clawban-sample"));

        open.eval("document.querySelector('#popup').click()");
        open.wait_for_text("#popup-result", "refused");
        open.wait_for_event(&PageEvent::WindowRefused {
            url: "https://example.com/popup".into(),
        });

        // Ways round the runtime's own click handler, which only sees http and clawban links.
        for (js, url) in [
            (
                "location.href = 'https://example.com/a'",
                "https://example.com/a",
            ),
            ("location.href = 'about:blank'", "about:blank"),
            ("location.reload()", "about:blank"),
        ] {
            open.events.lock().unwrap().clear();
            open.eval(&format!("setTimeout(() => {{ {js} }}); 1"));
            open.wait_for_event(&PageEvent::NavigationRefused {
                url: url.into(),
                clicked: false,
            });
        }
        open.eval(
            "const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.append(f); 1",
        );
        open.wait_for_event(&PageEvent::NavigationRefused {
            url: "about:srcdoc".into(),
            clicked: false,
        });
        // WebKit refuses this one before it asks the app.
        open.eval("setTimeout(() => { location.href = 'file:///etc/hosts' }); 1");
        pause(0.3);
        assert_eq!(
            open.eval("document.querySelector('h1').textContent"),
            "Sample canvas"
        );
    }

    fn the_policy_holds_however_the_page_is_written() {
        let script =
            "<script>addEventListener('securitypolicyviolation', () => document.title = 'refused');
            fetch('https://example.invalid/')</script>";
        for page in [
            format!("<header>x</header>{script}"),
            format!("<!-- <head> -->{script}"),
            format!("<!-->{script}<head> -->"),
            format!("<html data-a='>'><head>{script}</head>"),
            format!("<!doctype html><html lang=\"en\"><head>{script}</head><body>x</body></html>"),
        ] {
            let open = Open::canvas(&page, &Palette::CLASSIC);
            let title = wait_for("a refusal", || {
                Some(open.eval("document.title")).filter(|title| title != "")
            });
            assert_eq!(title, "refused", "{page}");
        }
    }

    fn loading_again_at_once_shows_the_second_page() {
        let open = Open::canvas("<p id=a>one</p>", &Palette::CLASSIC);
        open.web.load_canvas("<p id=a>two</p>", &Palette::LIGHT);
        open.web.load_canvas("<p id=a>three</p>", &Palette::CLASSIC);
        pause(0.5);
        assert_eq!(
            open.eval("document.querySelector('#a').textContent"),
            "three"
        );
    }

    fn command_click_picks_the_part_under_it() {
        let open = Open::canvas(FIXTURE, &Palette::CLASSIC);
        open.web.push_board(&sample_board(1)).unwrap();
        open.wait_for_text("#cards", "1");
        let click = |target: &str| {
            open.eval(&format!(
                "document.querySelector('{target}').dispatchEvent(
                    new MouseEvent('click', {{ bubbles: true, cancelable: true, metaKey: true }}))"
            ));
        };
        click("#rows td");
        click("#cards");
        open.wait_for_event(&PageEvent::Picked(Pick {
            text: "Write the import guide".into(),
            selector: "tbody#rows > tr".into(),
            tag: "tr".into(),
        }));
        open.wait_for_event(&PageEvent::Picked(Pick {
            text: "1".into(),
            selector: "div#cards".into(),
            tag: "div".into(),
        }));
    }

    fn holding_command_outlines_what_a_click_would_pick() {
        let open = Open::canvas("<p id=a>one</p>", &Palette::CLASSIC);
        open.eval("document.querySelector('#a').dispatchEvent(new MouseEvent('mousemove', { bubbles: true }))");
        let outlined = || {
            open.eval(
                "[...document.querySelectorAll('*')].some(e =>
                    e.textContent === 'Click to ask about this' && e.style.display === 'block')",
            )
        };
        for down in [true, false] {
            open.web.set_command_key(down);
            assert_eq!(outlined(), json!(down));
        }
    }

    // The renderer, as in CanvasPNGTests.

    fn renders_the_whole_page_at_the_asked_width_and_scale() {
            let page = "<div style=\"height:500px\">tall</div>";
            for scale in [1, 2] {
                let picture = render(page, &json!({}), sized(600, scale)).unwrap();
                assert_eq!(picture.width, 600);
                assert!(picture.height >= 500);
                assert!(!picture.truncated);
                let expected = (600 * scale, picture.height * scale);
                assert_eq!(pixels(&picture), (expected.0 as isize, expected.1 as isize));
            }
            let mut fixed = sized(640, 2);
            fixed.height = Some(480);
            let picture = render(page, &json!({}), fixed).unwrap();
            assert_eq!((pixels(&picture), picture.height), ((1280, 960), 480));
    }

    fn a_short_page_has_no_blank_space_under_it() {
        let picture = render("<p>short</p>", &json!({}), sized(600, 1)).unwrap();
        assert!((21..200).contains(&picture.height), "{}", picture.height);
    }

    fn a_page_with_no_background_is_not_see_through() {
        let page = "<style>html, body { background: none !important }</style><p>plain</p>";
        let picture = render(page, &json!({}), sized(300, 1)).unwrap();
        let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(&picture.png)).unwrap();
        assert_eq!(rep.colorAtX_y(1, 1).unwrap().alphaComponent(), 1.0);
    }

    fn renders_only_the_selected_part() {
        let page = "<div style=\"height:900px\">top</div>
            <div id=part style=\"width:300px;height:120px;background:#c33\">part</div>";
        let mut size = sized(800, 1);
        size.selector = Some("#part".into());
        let picture = render(page, &json!({}), size).unwrap();
        assert_eq!((picture.width, picture.height), (300, 120));
        assert_eq!(pixels(&picture), (300, 120));
    }

    fn a_selector_that_matches_nothing_is_an_error() {
        for selector in ["#missing", "[[bad"] {
            let mut size = SnapshotSize::width(1100);
            size.selector = Some(selector.into());
            let error = render("<p>x</p>", &json!({}), size).unwrap_err();
            assert!(error.to_string().contains(selector), "{error}");
        }
    }

    fn the_board_is_there_when_the_page_draws() {
        let page = "<div id=x></div><script>clawban.onBoard(b => {
            document.getElementById('x').style.height = b.counts.cards * 100 + 'px' })</script>";
        let picture = render(page, &json!({"counts": {"cards": 4}}), sized(400, 1)).unwrap();
        assert!(picture.height >= 400);
    }

    fn waits_for_queries_and_caps_the_height() {
        let page =
            "<div id=x style=\"height:50px\"></div><script>clawban.query('cpu').catch(() => {
            document.getElementById('x').style.height = '3000px' })</script>";
        let mut size = sized(400, 1);
        size.max_height = 1000;
        let picture = render(page, &json!({}), size).unwrap();
        assert_eq!((picture.height, picture.truncated), (1000, true));
    }

    // The contrast guard, as in CanvasReadabilityTests.

    fn white_text_on_the_light_theme_becomes_readable() {
        let page = "<h1 id=t style=\"color:rgba(255,255,255,.92)\">Status</h1>";
        let color = color(&Open::canvas(page, &Palette::LIGHT), "#t");
        assert!(!color.to_string().contains("255, 255, 255"), "{color}");
    }

    fn readable_colors_are_left_alone() {
        let page = "<p id=a style=\"color:#FAB838\">warn</p>
            <div style=\"background:#1D1D22\"><span id=b style=\"color:#fff\">on a dark panel</span></div>";
        let (dark, light) = (&Palette::CLASSIC, &Palette::LIGHT);
        assert_eq!(color(&Open::canvas(page, dark), "#a"), "rgb(250, 184, 56)");
        assert_eq!(
            color(&Open::canvas(page, light), "#b"),
            "rgb(255, 255, 255)"
        );
    }

    fn text_added_later_is_fixed_too() {
        let page = "<div id=root></div><script>setTimeout(() => {
            document.getElementById('root').innerHTML = '<b id=x style=\"color:#eee\">late</b>' }, 10)</script>";
        let open = Open::canvas(page, &Palette::LIGHT);
        pause(0.3);
        assert_ne!(color(&open, "#x"), "rgb(238, 238, 238)");
    }
}
