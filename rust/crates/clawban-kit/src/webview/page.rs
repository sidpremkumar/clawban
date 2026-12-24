//! One locked-down `WKWebView` and its delegate, shared by the web view in the window and the off-screen pictures.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{NSEvent, NSMenu, NSResponder, NSUserInterfaceItemIdentification, NSView};
use objc2_foundation::{
    NSArray, NSError, NSNumber, NSObjectNSKeyValueCoding, NSObjectProtocol, NSPoint, NSRect,
    NSSize, NSString, NSTimer, NSURL,
};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationType, WKPreferences, WKScriptMessage, WKScriptMessageHandler,
    WKUIDelegate, WKUserContentController, WKUserScript, WKUserScriptInjectionTime, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore, WKWindowFeatures,
};
use rune::NativeView;
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::Value;

use super::WebViewError;
use super::click::{self, Click};
use super::gate::{self, Gate, Target};
use super::json;
use super::message::{self, MessageError, PageEvent, PageMessage};
use super::wheel::{self, Room, Wheel};

const BLANK: &str = "about:blank";

type Handler = Rc<dyn Fn(PageEvent)>;

/// What a script returned, or its error.
type Answer = DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>;

pub(super) struct DelegateState {
    gate: Cell<Gate>,
    /// The address our own load has.
    base: RefCell<String>,
    /// The newest load, to tell its end from that of one it replaced.
    latest: RefCell<Option<Retained<WKNavigation>>>,
    handler: RefCell<Option<Handler>>,
    room: Rc<Cell<Room>>,
    click: Rc<Cell<Click>>,
    /// Ends the last click.
    timer: RefCell<Option<Retained<NSTimer>>>,
}

pub(super) struct WheelState {
    rule: Cell<Wheel>,
    room: Rc<Cell<Room>>,
}

define_class!(
    // SAFETY: WKWebView may be subclassed, and the class doesn't implement `Drop`.
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = WheelState]
    pub(super) struct PageView;

    impl PageView {
        // SAFETY: the signature matches NSResponder's.
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
            let WheelState { rule, room } = self.ivars();
            if wheel::passes(rule.get(), room.get(), dx, dy) {
                // SAFETY: a responder's next one is live or nil, on the main thread.
                if let Some(next) = unsafe { self.nextResponder() } {
                    next.scrollWheel(event);
                }
                return;
            }
            // SAFETY: WKWebView's own handling of the event AppKit passed.
            unsafe { msg_send![super(self), scrollWheel: event] }
        }

        // SAFETY: the signature matches NSView's.
        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, event: &NSEvent) {
            // SAFETY: WKWebView's own handling of the menu AppKit passed.
            let _: () = unsafe { msg_send![super(self), willOpenMenu: menu, withEvent: event] };
            for item in menu.itemArray() {
                let name = item.identifier().map(|name| name.to_string());
                if !name.is_some_and(|name| MENU.contains(&name.as_str())) {
                    menu.removeItem(&item);
                }
            }
        }
    }
);

impl PageView {
    fn new(
        main: MainThreadMarker,
        frame: NSRect,
        configuration: &WKWebViewConfiguration,
        room: Rc<Cell<Room>>,
    ) -> Retained<Self> {
        let rule = Cell::default();
        let this = Self::alloc(main).set_ivars(WheelState { rule, room });
        // SAFETY: WKWebView's designated initializer, with a live configuration on the main thread.
        unsafe { msg_send![super(this), initWithFrame: frame, configuration: configuration] }
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class doesn't implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DelegateState]
    struct PageDelegate;

    // SAFETY: `NSObjectProtocol` has no safety requirements.
    unsafe impl NSObjectProtocol for PageDelegate {}

    // SAFETY: the signatures match WKNavigationDelegate's, and the decision handler is called exactly once.
    unsafe impl WKNavigationDelegate for PageDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _web: &WKWebView,
            action: &WKNavigationAction,
            decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            decide.call((if self.allows(action) {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, _web: &WKWebView, navigation: Option<&WKNavigation>) {
            if self.is_latest(navigation) {
                self.shut();
                self.send(PageEvent::Loaded);
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn failed(&self, _web: &WKWebView, navigation: Option<&WKNavigation>, error: &NSError) {
            self.load_failed(navigation, error);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn failed_early(
            &self,
            _web: &WKWebView,
            navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.load_failed(navigation, error);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn stopped(&self, _web: &WKWebView) {
            self.shut();
            self.send(PageEvent::LoadFailed(
                "the page's process stopped".to_owned(),
            ));
        }
    }

    // SAFETY: the signature matches WKUIDelegate's; returning nil is how a new window is refused.
    unsafe impl WKUIDelegate for PageDelegate {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(
            &self,
            _web: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            self.send(PageEvent::WindowRefused {
                url: address(action),
            });
            None
        }
    }

    // SAFETY: the signature matches WKScriptMessageHandler's.
    unsafe impl WKScriptMessageHandler for PageDelegate {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn received(&self, _controller: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: WebKit passes a live message, on the main thread.
            let (name, frame, body) =
                unsafe { (message.name(), message.frameInfo(), message.body()) };
            // A frame's message is refused without reading what it says.
            let main_frame = is_main(&frame);
            // A click in a frame counts for the page: what is in its frames is the page's own. Only the app's
            // script world has this name.
            if name.to_string() == click::CLICK {
                let is_new = json::from_object(&body) == Some(Value::Bool(true));
                self.clicked(is_new);
                return;
            }
            let body = main_frame
                .then(|| json::from_object(&body))
                .flatten()
                .unwrap_or(Value::Null);
            if main_frame && name.to_string() == wheel::ROOM {
                self.ivars().room.set(Room::decode(body));
                return;
            }
            let event = message::decode(&name.to_string(), main_frame, body);
            let opens = matches!(event, PageEvent::Message(PageMessage::Open { .. }));
            self.send(if opens && !self.may_open() {
                PageEvent::MessageRefused(MessageError::NoClick)
            } else {
                event
            });
        }
    }
);

impl PageDelegate {
    fn new(main: MainThreadMarker, room: Rc<Cell<Room>>) -> Retained<Self> {
        let this = Self::alloc(main).set_ivars(DelegateState {
            room,
            gate: Cell::default(),
            base: RefCell::new(BLANK.to_owned()),
            latest: RefCell::default(),
            handler: RefCell::default(),
            click: Rc::default(),
            timer: RefCell::default(),
        });
        // SAFETY: `init` of NSObject takes nothing and returns the object it was sent to.
        unsafe { msg_send![super(this), init] }
    }

    fn send(&self, event: PageEvent) {
        // Let go of the borrow first: the handler may set another one.
        let handler = self.ivars().handler.borrow().clone();
        if let Some(handler) = handler {
            handler(event);
        }
    }

    fn step(&self, event: &gate::Event) -> bool {
        let (gate, allowed) = gate::step(self.ivars().gate.get(), event);
        self.ivars().gate.set(gate);
        allowed
    }

    fn clicked(&self, is_new: bool) {
        let click = self.ivars().click.clone();
        click.set(click::step(click.get(), click::Event::Clicked { is_new }).0);
        let over = RcBlock::new(move |_: NonNull<NSTimer>| click.set(Click::None));
        // SAFETY: the timer is added to the main thread's run loop, so the block never leaves it.
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(click::LASTS, false, &over)
        };
        if let Some(last) = self.ivars().timer.replace(Some(timer)) {
            last.invalidate();
        }
    }

    /// Whether the user has just clicked and nothing was opened for it yet. Then this is what the click was for.
    fn may_open(&self) -> bool {
        let (click, allowed) = click::step(self.ivars().click.get(), click::Event::Opens);
        self.ivars().click.set(click);
        allowed
    }

    fn shut(&self) {
        self.step(&gate::Event::LoadFinished);
    }

    fn is_latest(&self, navigation: Option<&WKNavigation>) -> bool {
        self.ivars().latest.borrow().as_deref() == navigation
    }

    fn load_failed(&self, navigation: Option<&WKNavigation>, error: &NSError) {
        if self.is_latest(navigation) {
            self.shut();
            self.send(PageEvent::LoadFailed(
                error.localizedDescription().to_string(),
            ));
        }
    }

    fn allows(&self, action: &WKNavigationAction) -> bool {
        // SAFETY: WebKit passes a live action, on the main thread.
        let (frame, kind) = unsafe { (action.targetFrame(), action.navigationType()) };
        let target = match frame {
            None => Target::NewWindow,
            Some(frame) if is_main(&frame) => Target::MainFrame,
            Some(_) => Target::Subframe,
        };
        let url = address(action);
        let allowed = self.step(&gate::Event::Navigation {
            target,
            url: &url,
            ours: &self.ivars().base.borrow(),
        });
        if !allowed {
            self.send(if target == Target::NewWindow {
                PageEvent::WindowRefused { url }
            } else {
                // A script's `click()` activates a link too.
                let clicked = kind == WKNavigationType::LinkActivated && self.may_open();
                PageEvent::NavigationRefused { url, clicked }
            });
        }
        allowed
    }
}

/// Where the app's own scripts run.
fn world(main: MainThreadMarker) -> Retained<WKContentWorld> {
    // SAFETY: makes or finds the world of that name, on the main thread.
    unsafe { WKContentWorld::worldWithName(&NSString::from_str("clawban"), main) }
}

fn is_main(frame: &WKFrameInfo) -> bool {
    // SAFETY: reads a property of a live object, on the main thread.
    unsafe { frame.isMainFrame() }
}

fn address(action: &WKNavigationAction) -> String {
    // SAFETY: WebKit passes a live action, on the main thread.
    let request = unsafe { action.request() };
    request
        .URL()
        .and_then(|url| url.absoluteString())
        .map(|url| url.to_string())
        .unwrap_or_default()
}

/// What a right click in a page offers. The rest of WebKit's menu opens, sends or downloads something.
const MENU: [&str; 4] = [
    "WKMenuItemIdentifierCopy",
    "WKMenuItemIdentifierCopyLink",
    "WKMenuItemIdentifierCopyImage",
    "WKMenuItemIdentifierLookUp",
];

/// What reaches the network without a request, so no Content-Security-Policy covers it: `<link rel=preconnect>`,
/// `<link rel=dns-prefetch>` and WebRTC. The names are WebKit's own.
pub(super) const UNCOVERED: [&str; 3] = [
    "LinkPreconnect",
    "LinkDNSPrefetchEnabled",
    "PeerConnectionEnabled",
];

/// WebKit's switches for what is [`UNCOVERED`], as far as this version has them. It has no public ones.
pub(super) fn uncovered() -> Vec<(String, Retained<AnyObject>)> {
    let class = WKPreferences::class();
    if !class.metaclass().responds_to(sel!(_features)) {
        return vec![];
    }
    // SAFETY: the class has the method, which returns an array of `_WKFeature`, and each of those has a `key`.
    let features: Retained<NSArray<AnyObject>> = unsafe { msg_send![class, _features] };
    let named = features.iter().map(|feature| {
        // SAFETY: as above.
        let key: Retained<NSString> = unsafe { msg_send![&*feature, key] };
        (key.to_string(), feature)
    });
    named
        .filter(|(key, _)| UNCOVERED.contains(&key.as_str()))
        .collect()
}

/// Turns off what is [`UNCOVERED`], in the page and in every frame it makes.
fn stay_offline(configuration: &WKWebViewConfiguration) {
    let switches = uncovered();
    // SAFETY: live objects, on the main thread; a WebKit that lists its features can also set them.
    unsafe {
        let preferences = configuration.preferences();
        for (_, feature) in &switches {
            let _: () = msg_send![&*preferences, _setEnabled: false, forFeature: &**feature];
        }
        // Lockdown mode has no WebRTC either, but slower scripts.
        if !switches
            .iter()
            .any(|(key, _)| key == "PeerConnectionEnabled")
        {
            configuration
                .defaultWebpagePreferences()
                .setLockdownModeEnabled(true);
        }
    }
}

/// Closes the page when dropped.
pub(super) struct Page {
    web: Retained<PageView>,
    delegate: Retained<PageDelegate>,
}

/// What shows where a page paints nothing.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Backdrop {
    /// The window, so a page doesn't flash white while it loads.
    Clear,
    /// WebKit's own, light or dark with the page: for a picture, which has nothing behind it, and a page that expects a
    /// browser's white.
    Opaque,
}

impl Page {
    pub(super) fn new(main: MainThreadMarker, width: f64, height: f64, backdrop: Backdrop) -> Self {
        let room = Rc::new(Cell::new(Room::UNKNOWN));
        let delegate = PageDelegate::new(main, room.clone());
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(width, height));
        // SAFETY: all of these are live objects used on the main thread.
        let web = unsafe {
            let configuration = WKWebViewConfiguration::new(main);
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(main));
            stay_offline(&configuration);
            let controller = configuration.userContentController();
            let handler = ProtocolObject::from_ref(&*delegate);
            let clawban = NSString::from_str(message::CLAWBAN);
            controller.addScriptMessageHandler_name(handler, &clawban);
            // Only the app's own scripts can post to these: the page's are in another world.
            for name in [message::PICK, wheel::ROOM, click::CLICK] {
                controller.addScriptMessageHandler_contentWorld_name(
                    handler,
                    &world(main),
                    &NSString::from_str(name),
                );
            }
            let web = PageView::new(main, frame, &configuration, room);
            web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            web.setUIDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            web
        };
        let page = Self { web, delegate };
        page.set_scripts(None);
        page.set_backdrop(backdrop);
        page
    }

    pub(super) fn set_backdrop(&self, backdrop: Backdrop) {
        let opaque = NSNumber::new_bool(backdrop == Backdrop::Opaque);
        // SAFETY: a live view on the main thread. `drawsBackground` is a key WKWebView has on macOS and takes a boolean
        // number.
        unsafe {
            self.web
                .setValue_forKey(Some(&opaque), &NSString::from_str("drawsBackground"));
        }
    }

    pub(super) fn set_wheel(&self, rule: Wheel) {
        self.web.ivars().rule.set(rule);
    }

    /// How big the page is drawn, next to its own size.
    pub(super) fn set_zoom(&self, zoom: f64) {
        // SAFETY: live objects, on the main thread.
        unsafe { self.web.setPageZoom(zoom) };
    }

    pub(super) fn main(&self) -> MainThreadMarker {
        self.web.mtm()
    }

    /// The view itself, for the off-screen window.
    pub(super) fn view(&self) -> &PageView {
        &self.web
    }

    /// Puts the page into `slot`, which keeps it at its own size from then on.
    pub(super) fn attach(&self, slot: &NativeView) -> Result<(), WebViewError> {
        let handle = slot.window_handle().map_err(|_| WebViewError::NoSlot)?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return Err(WebViewError::NoSlot);
        };
        // SAFETY: an AppKit handle holds a valid NSView, which `slot` keeps alive for the length of this borrow, and
        // `self` can only exist on the main thread.
        let container: &NSView = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        container.addSubview(&self.web);
        self.web.setFrame(container.bounds());
        Ok(())
    }

    pub(super) fn on_event(&self, handler: impl Fn(PageEvent) + 'static) {
        *self.delegate.ivars().handler.borrow_mut() = Some(Rc::new(handler));
    }

    pub(super) fn load(&self, html: &str, base: Option<&str>) {
        let base = base.and_then(|base| NSURL::URLWithString(&NSString::from_str(base)));
        let state = self.delegate.ivars();
        *state.base.borrow_mut() = base
            .as_ref()
            .and_then(|url| url.absoluteString())
            .map_or(BLANK.to_owned(), |url| url.to_string());
        self.delegate.step(&gate::Event::LoadStarted);
        state.room.set(Room::UNKNOWN);
        state.click.set(Click::None);
        // SAFETY: live objects, on the main thread.
        let navigation = unsafe {
            self.web
                .loadHTMLString_baseURL(&NSString::from_str(html), base.as_deref())
        };
        *state.latest.borrow_mut() = navigation;
    }

    /// The scripts the app adds to a page, from the next load on. They run in a world of their own: a page
    /// can neither see them nor say what they say.
    pub(super) fn set_scripts(&self, picker: Option<&str>) {
        let main = self.main();
        // SAFETY: live objects, on the main thread.
        unsafe {
            let controller = self.web.configuration().userContentController();
            controller.removeAllUserScripts();
            let (start, end) = (
                WKUserScriptInjectionTime::AtDocumentStart,
                WKUserScriptInjectionTime::AtDocumentEnd,
            );
            // The user can click in a frame the page made, too.
            let scripts = [
                (Some(click::SCRIPT), start, false),
                (Some(wheel::SCRIPT), end, true),
                (picker, end, true),
            ];
            for (script, time, only_main_frame) in scripts {
                let Some(script) = script else { continue };
                let script =
                    WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                        WKUserScript::alloc(main),
                        &NSString::from_str(script),
                        time,
                        only_main_frame,
                        &world(main),
                    );
                controller.addUserScript(&script);
            }
        }
    }

    /// Runs a script beside the app's own ones.
    pub(super) fn evaluate_in_our_world(&self, js: &str) {
        self.run(js, &world(self.main()), None);
    }

    /// Runs a script in one of the page's worlds. WebKit takes what an app runs for something the user did, unless it is
    /// told otherwise, which has no public name.
    fn run(&self, js: &str, world: &WKContentWorld, done: Option<&Answer>) {
        let js = NSString::from_str(js);
        let can_tell = self.web.respondsToSelector(sel!(
            _evaluateJavaScript:withSourceURL:inFrame:inContentWorld:withUserGesture:completionHandler:
        ));
        // SAFETY: live objects, on the main thread; WebKit copies the block and calls it there. The first method is there
        // and takes these types, nil for the address and the main frame.
        unsafe {
            if can_tell {
                let _: () = msg_send![
                    &*self.web,
                    _evaluateJavaScript: &*js,
                    withSourceURL: None::<&NSURL>,
                    inFrame: None::<&WKFrameInfo>,
                    inContentWorld: world,
                    withUserGesture: false,
                    completionHandler: done,
                ];
            } else {
                self.web
                    .evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                        &js, None, world, done,
                    );
            }
        }
    }

    pub(super) fn evaluate(
        &self,
        js: &str,
        done: impl FnOnce(Result<Value, WebViewError>) + 'static,
    ) {
        let done = Cell::new(Some(done));
        let block = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit passes each as nil or a live object, valid until the block returns.
            let (value, error) = unsafe { (value.as_ref(), error.as_ref()) };
            let result = match (value, error) {
                (_, Some(error)) => Err(WebViewError::Script(describe(error))),
                (None, None) => Ok(Value::Null),
                (Some(value), None) => json::from_object(value)
                    .ok_or_else(|| WebViewError::Json("the result isn't JSON".to_owned())),
            };
            if let Some(done) = done.take() {
                done(result);
            }
        });
        // SAFETY: the world of the page's own scripts, on the main thread.
        let world = unsafe { WKContentWorld::pageWorld(self.main()) };
        self.run(js, &world, Some(&block));
    }
}

/// A script's own error text, which WebKit keeps beside its general description.
fn describe(error: &NSError) -> String {
    error
        .userInfo()
        .objectForKey(&NSString::from_str("WKJavaScriptExceptionMessage"))
        .and_then(|text| text.downcast::<NSString>().ok())
        .unwrap_or_else(|| error.localizedDescription())
        .to_string()
}

impl Drop for Page {
    fn drop(&mut self) {
        *self.delegate.ivars().handler.borrow_mut() = None;
        if let Some(timer) = self.delegate.ivars().timer.take() {
            timer.invalidate();
        }
        // SAFETY: live objects, on the main thread, which `Page` can't leave.
        unsafe {
            self.web.stopLoading();
            self.web.setNavigationDelegate(None);
            self.web.setUIDelegate(None);
            // The controller holds the delegate until this.
            self.web
                .configuration()
                .userContentController()
                .removeAllScriptMessageHandlers();
        }
        self.web.removeFromSuperview();
    }
}
