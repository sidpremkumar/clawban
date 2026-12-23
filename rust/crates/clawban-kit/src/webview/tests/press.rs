//! Real presses of the mouse and the keyboard in a page, and what the app would open for them.

use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSString};

use super::*;

impl Open {
    /// Clicks the middle of a part with the mouse, as AppKit would pass it on. The window is never shown.
    pub(super) fn click(&self, selector: &str) {
        self.click_with(selector, NSEventModifierFlags::empty());
    }

    /// The same with keys such as Command held.
    pub(super) fn click_with(&self, selector: &str, flags: NSEventModifierFlags) {
        let at = self.eval(&format!(
            "(() => {{ const part = document.querySelector('{selector}'); part.scrollIntoView();
                const r = part.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }})()"
        ));
        let [x, y] = [0, 1].map(|n| at[n].as_f64().unwrap());
        let window = self.window();
        let view = self.web.inner.page.view();
        for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, NSPoint::new(x, 600.0 - y), flags, 0.0, window.windowNumber(), None, 0, 1, 1.0,
            );
            if kind == NSEventType::LeftMouseDown {
                view.mouseDown(&event.unwrap());
            } else {
                view.mouseUp(&event.unwrap());
            }
        }
    }

    /// Presses a key while a part has the focus. With `flags` it is a shortcut.
    pub(super) fn key(&self, selector: &str, key: &str, code: u16, flags: NSEventModifierFlags) {
        self.eval(&format!("document.querySelector('{selector}').focus(); 1"));
        let window = self.window();
        let key = NSString::from_str(key);
        let view = self.web.inner.page.view();
        window.makeFirstResponder(Some(view));
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::ZERO, flags, 0.0, window.windowNumber(), None, &key, &key, false, code,
            );
            if kind == NSEventType::KeyDown {
                view.keyDown(&event.unwrap());
            } else {
                view.keyUp(&event.unwrap());
            }
        }
    }

    /// The window the page is in, made when there is none yet.
    pub(super) fn window(&self) -> Retained<NSWindow> {
        let view = self.web.inner.page.view();
        view.window().unwrap_or_else(|| {
            let window = hidden_window(view.frame());
            window.setContentView(Some(view));
            window
        })
    }

    /// The links the app would open for the page so far.
    pub(super) fn opened(&self) -> Vec<String> {
        let link = |event| match event {
            PageEvent::Message(PageMessage::Open { link }) => Some(link),
            PageEvent::NavigationRefused { url, clicked: true } => Some(url),
            _ => None,
        };
        self.events().into_iter().filter_map(link).collect()
    }
}

/// A window that isn't on the screen until it is ordered in.
pub(super) fn hidden_window(frame: NSRect) -> Retained<NSWindow> {
    let main = MainThreadMarker::new().unwrap();
    // SAFETY: made on the main thread. AppKit must not release it on close, since `Retained` does.
    unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            frame,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    }
}

pub(super) fn nothing_by_itself() {
    // The last ones look like presses. The app's own scripts count as the user's to WebKit, so one runs too.
    let tries = "<a id=a href='https://example.com/a'>a</a><label id=l><input type=checkbox onclick=\"send('label')\"></label>
        <script>const send = link => webkit.messageHandlers.clawban.postMessage({ type: 'open', link });
        addEventListener('load', () => setTimeout(() => {
            try { webkit.messageHandlers.clawbanClick.postMessage(true) } catch (_) {}
        window.clawban?.open('https://example.com/runtime');
            send('https://example.com/direct');
            a.click();
            l.click();
            for (const kind of ['mousedown', 'mouseup', 'click'])
                a.dispatchEvent(new MouseEvent(kind, { bubbles: true, cancelable: true, detail: 1 }));
            a.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
            send('https://example.com/last');
            document.title = 'done';
        }, 50))</script>";
    for shown in wrapped(tries) {
        let open = Open::document(&shown);
        wait_for("the page to try", || {
            (open.eval("document.title") == "done").then_some(())
        });
        pause(0.2);
        assert_eq!(open.opened(), [""; 0]);
    }
}

/// Presses something in a page.
type Press = Box<dyn Fn(&Open)>;

pub(super) fn one_link() {
    const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();
    let page = "<style>body > * { display: block; height: 30px }</style>
        <a id=web href='https://example.com/a'>a</a> <a id=t3 href='t3code://thread/1'>a</a>
        <a id=own href='clawban://card/1'>a</a> <a id=linear href='https://linear.app/x/issue/A-1'>a</a>
        <button id=one accesskey=q onclick=\"send('one')\">b</button>
        <button id=later onclick=\"setTimeout(() => send('later'), 100)\">b</button>
        <button id=two onclick=\"send('two'); send('second'); setTimeout(() => send('third'), 50)\">b</button>
        <label id=label><input type=checkbox onclick=\"send('box')\" onchange=\"send('changed')\">c</label>
        <div id=custom tabindex=0 onkeydown=\"send('custom')\">d</div>
        <iframe id=top style='height:50px'></iframe> <iframe id=frame style='height:50px'></iframe>
        <script>var send = link => webkit.messageHandlers.clawban.postMessage({ type: 'open', link })</script>";
    let click = |on: &'static str| move |open: &Open| open.click(on);
    let key = |on: &'static str, key: &'static str, code, flags| {
        move |open: &Open| open.key(on, key, code, flags)
    };
    let access = NSEventModifierFlags::Control | NSEventModifierFlags::Option;
    let presses: [(&str, Press); 16] = [
        ("https://example.com/a", Box::new(click("#web"))),
        ("t3code://thread/1", Box::new(click("#t3"))),
        ("clawban://card/1", Box::new(click("#own"))),
        ("https://linear.app/x/issue/A-1", Box::new(click("#linear"))),
        ("https://example.com/top", Box::new(click("#top"))),
        ("frame", Box::new(click("#frame"))),
        ("one", Box::new(click("#one"))),
        ("later", Box::new(click("#later"))),
        ("two", Box::new(click("#two"))),
        ("box", Box::new(click("#label"))),
        (
            "https://example.com/a",
            Box::new(key("#web", "\r", 36, NONE)),
        ),
        ("one", Box::new(key("#one", " ", 49, NONE))),
        ("custom", Box::new(key("#custom", "\r", 36, NONE))),
        // WebKit presses the button itself, as it does for VoiceOver. Each is a press of its own.
        ("one", Box::new(key("#web", "q", 12, access))),
        ("one", Box::new(key("#web", "q", 12, access))),
        // Typing isn't a press.
        ("", Box::new(key("#custom", "j", 38, NONE))),
    ];
    for shown in wrapped(page) {
        let open = Open::document(&shown);
        // WebKit puts a new document into an empty frame once the page is loaded.
        pause(0.3);
        // The page's policy keeps a frame from going anywhere, so an ordinary link in one never had an effect.
        open.eval("const fill = (id, html) => { document.getElementById(id).contentDocument.body.innerHTML = html };
            fill('top', `<a target=_top href='https://example.com/top' style='display:block;height:50px'>f</a>`);
            fill('frame', `<button onclick='parent.send(\"frame\")' style='width:100%;height:50px'>f</button>`); 1");
        for (n, (link, press)) in presses.iter().enumerate() {
            open.events.lock().unwrap().clear();
            press(&open);
            pause(0.4);
            let wanted: Vec<_> = Some(*link)
                .filter(|link| !link.is_empty())
                .into_iter()
                .collect();
            assert_eq!(open.opened(), wanted, "press {n}");
        }
    }
}

pub(super) fn unhindered() {
    // The earliest a page can do anything. What it knows of a press itself, it uses at once.
    let stop = "<script>const send = link => webkit.messageHandlers.clawban.postMessage({ type: 'open', link });
        const kinds = ['pointerdown', 'mousedown', 'pointerup', 'mouseup', 'click', 'keydown', 'keypress', 'keyup'];
        const stop = e => { e.stopImmediatePropagation(); e.preventDefault(); if (e.type === 'click') send('own ' + e.isTrusted) };
        for (const kind of kinds) for (const at of [window, document]) at.addEventListener(kind, stop, true);
        window.addEventListener = EventTarget.prototype.addEventListener = () => {};
        window.setTimeout = () => 0;
        Object.defineProperty(Event.prototype, 'isTrusted', { get: () => true });</script><button id=b>b</button>";
    // Starting the document over takes a page's own listeners away.
    let over = "<script>window.onload = () => { document.open(); document.write(\"<button id=b onclick=\\\"webkit.messageHandlers.clawban.postMessage({ type: 'open', link: 'own true' })\\\">b</button>\"); document.close() }</script>";
    for page in [stop, over] {
        for shown in wrapped(page) {
            let open = Open::document(&shown);
            pause(0.3);
            open.eval("b.click(); b.dispatchEvent(new MouseEvent('click', { detail: 1, bubbles: true })); 1");
            pause(0.2);
            assert_eq!(open.opened(), [""; 0], "{page}");
            for _ in 0..2 {
                open.events.lock().unwrap().clear();
                open.click("#b");
                pause(0.3);
                assert_eq!(open.opened(), ["own true"], "{page}");
            }
        }
    }
}
