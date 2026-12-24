//! Tests that load real pages. WebKit needs a login session with a display, so they are ignored by default:
//!
//! ```sh
//! cargo test -p clawban-kit webview -- --ignored
//! ```
//!
//! WebKit also needs the process's main thread, and the test runner keeps that one for itself. So each test starts this
//! binary again with nothing to run, and does its work on the main thread once the runner there has returned.

use std::net::{TcpListener, UdpSocket};
use std::process::Command;
use std::ptr;
use std::sync::{Arc, Mutex};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, DefinedClass, Encoding, MainThreadOnly, RefEncode, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBitmapImageRep, NSEvent, NSEventModifierFlags,
    NSEventType, NSMenu, NSMenuItem, NSResponder, NSUserInterfaceItemIdentification, NSView,
    NSWindow,
};
use objc2_foundation::{
    NSData, NSDate, NSDefaultRunLoopMode, NSNumber, NSPoint, NSRect, NSRunLoop, NSSize, NSString,
};
use serde_json::{Value, json};

use super::*;

mod press;
use press::hidden_window;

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
        Self::with(|web| web.load_canvas(html, palette))
    }

    /// `document` as it is.
    fn document(document: &str) -> Self {
        Self::with(|web| web.load_html(document, None))
    }

    fn with(load: impl FnOnce(&WebView)) -> Self {
        let web = WebView::new().unwrap();
        let events = Arc::new(Mutex::new(vec![]));
        let log = events.clone();
        web.on_event(move |event| log.lock().unwrap().push(event));
        // Rune gives a page its size when it lays the window out.
        web.inner
            .page
            .view()
            .setFrameSize(NSSize::new(800.0, 600.0));
        load(&web);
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

define_class!(
    // SAFETY: NSView may be subclassed, and the class doesn't implement `Drop`.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<u32>]
    struct Scroller;

    impl Scroller {
        // SAFETY: the signature matches NSResponder's.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, _event: &NSEvent) {
            self.ivars().set(self.ivars().get() + 1);
        }
    }
);

/// What scrolls around a page, and the window both are in.
struct Around<'a> {
    open: &'a Open,
    scroller: Retained<Scroller>,
    _window: Retained<NSWindow>,
}

/// CoreGraphics' event, which AppKit makes its own from.
#[repr(C)]
struct CGEvent([u8; 0]);

// SAFETY: this is how Objective-C names the type `CGEventRef` points to.
unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

unsafe extern "C" {
    fn CGEventCreateScrollWheelEvent2(
        source: *const u8,
        units: u32,
        wheels: u32,
        first: i32,
        second: i32,
        third: i32,
    ) -> *mut CGEvent;
    fn CFRelease(object: *mut CGEvent);
}

impl<'a> Around<'a> {
    fn holding(open: &'a Open) -> Self {
        let main = MainThreadMarker::new().unwrap();
        let frame = NSRect::new(NSPoint::new(-9000.0, -9000.0), NSSize::new(800.0, 600.0));
        let scroller = Scroller::alloc(main).set_ivars(Cell::new(0));
        // SAFETY: NSView's designated initializer, on the main thread.
        let scroller: Retained<Scroller> =
            unsafe { msg_send![super(scroller), initWithFrame: frame] };
        let window = hidden_window(frame);
        window.setContentView(Some(&scroller));
        scroller.addSubview(open.web.inner.page.view());
        window.orderBack(None);
        Self {
            open,
            scroller,
            _window: window,
        }
    }

    /// Whether the wheel, turned by `dy` over the page, reaches what is around it.
    fn hears(&self, dy: i32) -> bool {
        let before = self.scroller.ivars().get();
        // SAFETY: makes an event, hands it to AppKit, which keeps its own, and lets go of it.
        unsafe {
            let event = CGEventCreateScrollWheelEvent2(ptr::null(), 0, 1, dy, 0, 0);
            let wheel: Option<Retained<NSEvent>> =
                msg_send![NSEvent::class(), eventWithCGEvent: event];
            self.open.web.inner.page.view().scrollWheel(&wheel.unwrap());
            CFRelease(event);
        }
        self.scroller.ivars().get() > before
    }

    /// The page tells where it can scroll a moment after it did.
    fn wait_for(&self, dy: i32, heard: bool, what: &str) {
        for _ in 0..200 {
            if self.hears(dy) == heard {
                return;
            }
            pause(0.02);
        }
        panic!(
            "{what} (at {}): the wheel never {}",
            self.open.eval("scrollY"),
            if heard { "went on" } else { "stayed" }
        );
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

fn paints_background(page: &NSView) -> bool {
    let key = NSString::from_str("drawsBackground");
    // SAFETY: a key WKWebView has on macOS; it answers with a live number.
    let value: Retained<NSNumber> = unsafe { msg_send![page, valueForKey: &*key] };
    value.as_bool()
}

/// Whether the page has one of the features WebKit lists.
fn is_on(open: &Open, feature: &AnyObject) -> bool {
    // SAFETY: a live view on the main thread, and a feature that WebKit itself listed.
    unsafe {
        let preferences = open.web.inner.page.view().configuration().preferences();
        msg_send![&*preferences, _isEnabledForFeature: feature]
    }
}

/// `page` as a canvas, a page of an agent's own and an inbox item's.
fn wrapped(page: &str) -> [String; 3] {
    let palette = &Palette::CLASSIC;
    [
        canvas_html::document(page, palette),
        canvas_html::plain_document(page),
        canvas_html::inbox_document(page, palette),
    ]
}

/// The frames a page can make. The app refuses to load the first two, which leaves them empty but there.
const FRAMES: [&str; 4] = ["srcdoc", "blob", "about:blank", "none"];

/// Makes a frame of one of the [`FRAMES`] that would show `html`, and runs `script` with it.
fn in_frame(kind: &str, html: &str, script: &str) -> String {
    let html = Value::from(html);
    let source = match kind {
        "srcdoc" => format!("frame.srcdoc = {html}"),
        "blob" => {
            format!("frame.src = URL.createObjectURL(new Blob([{html}], {{ type: 'text/html' }}))")
        }
        "about:blank" => "frame.src = 'about:blank'".to_owned(),
        _ => String::new(),
    };
    format!(
        "<script>{{ const frame = document.createElement('iframe'); {source};
            document.body.append(frame); {script} }}</script>"
    )
}

/// Which of these canvases reach a port on this Mac, by name. Each has its own ports, in place of `%TCP%` and `%UDP%`.
fn gets_out<'a>(pages: &[(&'a str, String)]) -> Vec<&'a str> {
    let mut open = vec![];
    for (name, page) in pages {
        let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
        let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
        tcp.set_nonblocking(true).unwrap();
        udp.set_nonblocking(true).unwrap();
        let page = page
            .replace("%TCP%", &tcp.local_addr().unwrap().port().to_string())
            .replace("%UDP%", &udp.local_addr().unwrap().port().to_string());
        open.push((name, tcp, udp, Open::canvas(&page, &Palette::CLASSIC)));
    }
    // Without the block they are heard within a second.
    pause(3.0);
    open.iter()
        .filter(|(_, tcp, udp, _)| tcp.accept().is_ok() || udp.recv_from(&mut [0; 2048]).is_ok())
        .map(|(name, ..)| **name)
        .collect()
}

webkit_tests! {
    fn a_page_opens_no_connection_ahead_of_a_request() {
        const LINK: &str = "<link rel=preconnect href='http://127.0.0.1:%TCP%'>";
        // Adds the link to a document: the page's own, or that of a frame it made.
        const ADD: &str = "<script>const add = doc => doc.head.append(Object.assign(doc.createElement('link'),
            { rel: 'preconnect', href: 'http://127.0.0.1:%TCP%' }))</script>";
        let mut pages = vec![
            ("in the page", LINK.to_owned()),
            ("over TLS", LINK.replace("http:", "https:")),
            ("with CORS", LINK.replace("<link", "<link crossorigin")),
            ("by script", format!("{ADD}<script>add(document)</script>")),
            ("in a srcdoc frame's page", format!("<iframe srcdoc=\"{LINK}\"></iframe>")),
            ("in a blob frame's page", in_frame("blob", LINK, "")),
            ("written into a frame", in_frame("none", "", &format!("frame.contentDocument.write(\"{LINK}\")"))),
        ];
        for kind in FRAMES {
            pages.push((kind, format!("{ADD}{}", in_frame(kind, "x", "add(frame.contentDocument)"))));
        }
        assert_eq!(gets_out(&pages), [""; 0]);
    }

    fn a_page_sends_no_packets() {
        // An offer makes WebRTC ask the STUN server for this Mac's own address.
        const CALL: &str = "<script>const call = from => {
            const peer = window.peer = new from.RTCPeerConnection({ iceServers: [{ urls: 'stun:127.0.0.1:%UDP%' }] });
            peer.createDataChannel('x');
            peer.createOffer().then(offer => peer.setLocalDescription(offer));
        }</script>";
        let mut pages = vec![("in the page", format!("{CALL}<script>call(window)</script>"))];
        for kind in FRAMES {
            pages.push((kind, format!("{CALL}{}", in_frame(kind, "x", "call(frame.contentWindow)"))));
        }
        assert_eq!(gets_out(&pages), [""; 0]);
    }

    fn a_page_opens_nothing_by_itself() { press::nothing_by_itself() }

    fn a_press_opens_one_link() { press::one_link() }

    fn a_page_cannot_swallow_or_undo_what_tells_of_a_press() { press::unhindered() }

    fn the_menu_of_a_page_only_copies_and_looks_up() {
        let main = MainThreadMarker::new().unwrap();
        let open = Open::canvas("<p>x</p>", &Palette::CLASSIC);
        let menu = NSMenu::new(main);
        for name in ["OpenLink", "DownloadLinkedFile", "CopyLink", "", "ShareMenu", "SearchWeb", "Copy", "LookUp"] {
            let item = NSMenuItem::new(main);
            if !name.is_empty() {
                item.setIdentifier(Some(&NSString::from_str(&format!("WKMenuItemIdentifier{name}"))));
            }
            menu.addItem(&item);
        }
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
            NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, 0, None, &NSString::new(), &NSString::new(), false, 0,
        );
        open.web.inner.page.view().willOpenMenu_withEvent(&menu, &event.unwrap());
        let left: Vec<_> = menu.itemArray().iter().map(|item| item.identifier().unwrap().to_string()).collect();
        assert_eq!(left, ["CopyLink", "Copy", "LookUp"].map(|name| format!("WKMenuItemIdentifier{name}")));
    }

    fn a_page_lies_on_the_window_or_on_white() {
        let open = Open::canvas("<p>hi</p>", &Palette::CLASSIC);
        let paints = || paints_background(open.web.inner.page.view());
        assert!(!paints());
        open.web.set_opaque(true);
        assert!(paints());
        open.web.set_opaque(false);
        assert!(!paints());
    }

    fn board_data_reaches_the_page_and_its_messages_come_back() {
            let open = Open::canvas(FIXTURE, &Palette::CLASSIC);
            for cards in [3, 4] {
                open.web.push_board(&sample_board(cards)).unwrap();
                open.wait_for_text("#cards", &cards.to_string());
            }
            assert_eq!(open.eval("document.querySelectorAll('#rows tr').length"), 1);

            // One real click anywhere, and a page may open a link of its choice for it.
            open.click("#cards");
            pause(0.2);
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

        open.click("#link");
        open.wait_for_event(&link("https://example.com/clawban-sample"));

        open.click("#popup");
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
        // Port 9 of this Mac: nothing real is asked, even without a policy.
        let probe = "<script>addEventListener('securitypolicyviolation', () => document.title = 'refused');
            fetch('http://127.0.0.1:9/x')</script>";
        for page in canvas_html::PAGES {
            let page = format!("{page}{probe}");
            for shown in wrapped(&page) {
                let open = Open::document(&shown);
                let title = wait_for("a refusal", || {
                    Some(open.eval("document.title")).filter(|title| title != "" && title != "t")
                });
                assert_eq!(title, "refused", "{page}");
                let policies = "document.head.querySelectorAll('meta[http-equiv=\"Content-Security-Policy\"]').length";
                assert_eq!(open.eval(policies), 1, "{page}");
            }
        }
    }

    fn a_whole_document_keeps_its_styles_title_and_attributes() {
        let page = "<!doctype html><html lang=\"fr\"><head><title>Mine</title>
            <style>.b p{color:rgb(200, 10, 20)}</style></head><body class=\"b\"><p id=\"p\">x</p></body></html>";
        for shown in &wrapped(page)[..2] {
            let open = Open::document(shown);
            assert_eq!(color(&open, "#p"), "rgb(200, 10, 20)");
            let kept = "[document.documentElement.lang, document.body.className, document.title,
                document.getElementsByTagName('body').length]";
            assert_eq!(open.eval(kept), json!(["fr", "b", "Mine", 1]));
        }
    }

    fn a_script_without_a_body_around_it_still_finds_one() {
        let page = "<script>document.body.dataset.ok = '1'</script><p>x</p>";
        let open = Open::canvas(page, &Palette::CLASSIC);
        assert_eq!(open.eval("document.body.dataset.ok"), "1");
    }

    fn a_diagram_can_be_walked_and_its_parts_looked_at() {
        let open = Open::canvas(
            "<div id=d></div><script>
            window.wrong = []; window.onerror = why => { wrong.push(String(why)) };
            clawban.diagram('#d', {
              nodes: [{id:'a',label:'Engineer',status:'done',group:'Edge'},
                {id:'b',label:'NLB',sub:'internal',status:'done',group:'Edge'},
                {id:'c',label:'Okta proxy',status:'running',detail:'Lets in Engineering only'},
                {id:'d',label:'Webserver'},{id:'e',label:'Daemon'},{id:'f',label:'Launcher'},
                {id:'g',label:'Pod',status:'blocked'}],
              edges: [['a','b','HTTPS'],['b','c'],{from:'c',to:'d',live:true},['c','e'],['d','f'],['e','f'],
                ['f','g','starts']],
              legend: {done:'live already'},
              steps: [{from:'a',to:'b',say:'Opens it',payload:'GET /'},{node:'c',say:'Checks the group'},
                {from:'f',to:'g',say:'Runs'}]});
            </script>",
            &Palette::CLASSIC,
        );
        let count = |part: &str| open.eval(&format!("document.querySelectorAll('#d {part}').length"));
        let text = |part: &str| open.eval(&format!("document.querySelector('#d {part}').textContent"));
        wait_for("the diagram", || (count(".cbf-n") == 7).then_some(()));
        assert_eq!((count(".cbf-e"), count(".cbf-g")), (json!(7), json!(1)));
        assert_eq!(count(".cbf-mini"), 1, "a big diagram has a small map");
        // Only the statuses in use, in the author's words where there are some.
        assert_eq!(text(".cbf-lg"), "live alreadyRunningBlocked");
        let layers = "[...document.querySelectorAll('#d .cbf-n')].slice(0, 3).map(n => n.offsetLeft)";
        let layers: Vec<f64> = serde_json::from_value(open.eval(layers)).unwrap();
        assert!(layers[0] < layers[1] && layers[1] < layers[2], "{layers:?}");
        let ask = open.eval("document.querySelector('#d .cbf-n').dataset.ask");
        assert!(ask.as_str().unwrap().starts_with("Engineer"));

        open.eval("document.getElementById('d').__flow.select('c'); 1");
        let panel = text(".cbf-panel");
        for part in ["Okta proxy", "Lets in Engineering only", "NLB", "Webserver"] {
            assert!(panel.as_str().unwrap().contains(part), "{part}");
        }
        assert_eq!(count(".cbf-panel:not([hidden])"), 1);
        assert_eq!(count(".cbf-n.on"), 4, "it and its three neighbours");

        let press = |button: &str| open.eval(&format!("document.querySelector('#d [data-a={button}]').click(); 1"));
        press("next");
        assert_eq!((text(".cbf-say"), text(".cbf-pay")), (json!("Opens it"), json!("GET /")));
        assert_eq!((count(".cbf-pkt"), count(".cbf-n.on")), (json!(1), json!(2)));
        assert_eq!((count(".cbf-e.hot"), count(".cbf-panel[hidden]")), (json!(1), json!(1)));
        press("next");
        press("next");
        assert_eq!(count("[data-a=next]:disabled"), 1);
        press("back");
        assert_eq!(text(".cbf-say"), "Checks the group");
        assert_eq!(open.eval("wrong"), json!([]));
    }

    fn what_no_policy_covers_is_off() {
        // A lookup of a name ahead of a click can't be heard on this Mac, so this asks for its switch.
        let open = Open::canvas("<p>x</p>", &Palette::CLASSIC);
        let mut found: Vec<_> = page::uncovered()
            .into_iter()
            .map(|(name, feature)| (name, is_on(&open, &feature)))
            .collect();
        found.sort();
        let mut off = page::UNCOVERED.map(|name| (name.to_owned(), false));
        off.sort();
        assert_eq!(found, off);
        assert_eq!(open.eval("typeof RTCPeerConnection"), "undefined");
    }

    fn a_line_chart_is_as_wide_as_its_card_and_says_what_is_under_the_pointer() {
        let open = Open::canvas(
            "<div id=c style='width:300px'></div><script>clawban.chart.line('#c',
            {columns:['time','a','b'],rows:[[1000,1,5],[2000,3,6],[3000,2,4]]})</script>",
            &Palette::CLASSIC,
        );
        let width = wait_for("the chart", || {
            open.eval("document.querySelector('#c svg')?.viewBox.baseVal.width").as_f64()
        });
        assert!((width - 300.0).abs() <= 1.0, "{width}");
        open.eval("const s = document.querySelector('#c svg'), r = s.getBoundingClientRect();
            s.dispatchEvent(new MouseEvent('mousemove', { clientX: r.left + r.width / 2, clientY: r.top + 20 })); 1");
        assert_eq!(open.eval("document.querySelector('#c .cb-tip').style.display"), "");
        assert_eq!(open.eval("document.querySelectorAll('#c .cb-tip div').length"), 2);
    }

    fn a_page_shows_that_it_waits_until_its_queries_are_answered() {
        let open = Open::canvas(
            "<div id=a></div><div id=b></div><div id=n></div><script>
            clawban.chart.line('#n', null);
            clawban.live('q1', { el: '#a' }, () => {});
            clawban.live('q2', { el: '#b' }, () => {});</script>",
            &Palette::CLASSIC,
        );
        let waiting = |part: &str| open.eval(&format!("document.querySelectorAll('{part} .cb-skel').length"));
        let bar = || open.eval("document.documentElement.classList.contains('cb-busy')");
        wait_for("both to be asked", || (open.eval("window.__clawbanBusy()") == 2).then_some(()));
        assert_eq!((waiting("#a"), waiting("#b"), waiting("#n")), (json!(1), json!(1), json!(1)));
        assert_eq!(bar(), true);

        open.web.reply(1, Ok(&json!({"columns": ["time", "x"], "rows": [[1, 2]]}))).unwrap();
        open.web.reply(2, Err::<&Value, _>("boom")).unwrap();
        open.wait_for_text("#b .cb-empty", "Couldn't load: boom");
        assert_eq!((waiting("#a"), bar()), (json!(0), json!(false)));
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
        let click = |target| {
            open.click_with(target, NSEventModifierFlags::Command);
            pause(0.2);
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

    fn a_made_up_command_click_picks_nothing() {
        let open = Open::canvas("<p id=a>one</p>", &Palette::CLASSIC);
        open.eval("document.querySelector('#a').dispatchEvent(
            new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1, metaKey: true })); 1");
        pause(0.3);
        assert!(!open.events().iter().any(|event| matches!(event, PageEvent::Picked(_))));
    }

    fn what_the_app_runs_in_a_page_is_not_the_users_doing() {
        // WebKit lets a page copy, for one, only when the user did something.
        let page = "<p id=a>one</p><script>const may = () => {
            getSelection().selectAllChildren(document.querySelector('#a'));
            return [navigator.userActivation.isActive, document.queryCommandEnabled('copy')] };
            let told; clawban.onBoard(() => { told = may() });
            addEventListener('click', () => { told = may() })</script>";
        let open = Open::canvas(page, &Palette::CLASSIC);
        open.web.push_board(&sample_board(1)).unwrap();
        wait_for("the board", || (open.eval("told") == json!([false, false])).then_some(()));
        open.web.set_command_key(true);
        assert_eq!(open.eval("may()"), json!([false, false]));
        open.click("#a");
        wait_for("a real click", || (open.eval("told") == json!([true, true])).then_some(()));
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

    fn a_page_cannot_post_a_pick_of_its_own() {
        let page = "<p id=a>one</p><script>
            const all = window.webkit.messageHandlers;
            document.title = ['clawban', 'clawbanPick', 'clawbanRoom', 'clawbanClick'].map(name => !!all[name]).join();
            try { all.clawbanPick.postMessage({ type: 'pick', text: 'forged', selector: 'p', tag: 'p' }) } catch (_) {}
            </script>";
        let open = Open::canvas(page, &Palette::CLASSIC);
        assert_eq!(open.eval("document.title"), "true,false,false,false");
        assert_eq!(open.eval("typeof window.__clawbanCommand"), "undefined");
        pause(0.2);
        let picked = |event: &PageEvent| matches!(event, PageEvent::Picked(_));
        assert!(!open.events().iter().any(picked));
    }

    fn the_wheel_goes_on_at_the_pages_end() {
        let open = Open::canvas("<div style=\"height:3000px\">long</div>", &Palette::CLASSIC);
        let around = Around::holding(&open);
        around.wait_for(-10, false, "there is more below");
        around.wait_for(-900, true, "at the end it goes on");
        assert!(open.eval("scrollY").as_f64().unwrap() > 2000.0);
        assert!(!around.hears(10), "back up is the page's");
        around.wait_for(900, true, "at the top it goes on too");
        assert!(open.eval("scrollY").as_f64().unwrap() < 1.0);
        // A new page starts with room again.
        open.web.load_canvas("<div style=\"height:3000px\">other</div>", &Palette::CLASSIC);
        around.wait_for(-10, false, "the next page");
        open.web.set_wheel(Wheel::Pass);
        around.wait_for(-10, true, "a page that never scrolls");
    }

    fn a_page_without_anything_to_scroll_passes_the_wheel_on() {
        let open = Open::canvas("<p>short</p>", &Palette::CLASSIC);
        let around = Around::holding(&open);
        around.wait_for(-10, true, "down");
        around.wait_for(10, true, "up");
    }

    fn a_zoomed_page_keeps_its_own_height() {
        let open = Open::canvas("<div style=\"height:900px\">x</div>", &Palette::CLASSIC);
        let height = || {
            let slot = Rc::new(Cell::new(None));
            let done = slot.clone();
            open.web.content_height(move |height| done.set(Some(height)));
            wait_for("a height", || slot.take())
        };
        let before = height();
        assert!((900.0..1000.0).contains(&before), "{before}");
        open.web.set_zoom(1.5);
        pause(0.2);
        assert!((height() - before).abs() < 2.0);
    }

    // The renderer, as in CanvasPNGTests.

    fn a_waiting_thread_gets_its_picture_with_the_queries_answered() {
        let page = "<div id=x></div><script>
            const tall = (id, height) => { const d = document.createElement('div'); d.style.height = height + 'px';
                document.getElementById('x').append(d) };
            clawban.query('cpu', { range: '6h' }).then(r => tall('a', r.height));
            clawban.query('none').catch(why => tall('b', String(why.message || why).includes('No such') ? 200 : 1));
            </script>";
        let drawing = Drawing {
            html: page.to_owned(),
            palette: Palette::LIGHT,
            board: "{}".to_owned(),
            size: sized(400, 1),
        };
        let asked = Arc::new(Mutex::new(vec![]));
        let log = asked.clone();
        let answers: Answers = Arc::new(move |name, range| {
            log.lock().unwrap().push(format!("{name} {range}"));
            if name == "cpu" { Ok("{\"height\": 500}".to_owned()) } else { Err("No such query".to_owned()) }
        });
        let here = draw(drawing.clone(), answers.clone());
        assert!(matches!(here, Err(SnapshotError::DrawFailed(_))), "not on the main thread");
        let waiting = std::thread::spawn(move || draw(drawing, answers));
        wait_for("the thread", || waiting.is_finished().then_some(()));
        let picture = waiting.join().unwrap().unwrap();
        assert!((700..800).contains(&picture.height), "{}", picture.height);
        let mut asked = asked.lock().unwrap().clone();
        asked.sort();
        assert_eq!(asked, ["cpu 6h", "none 1h"]);
    }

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
