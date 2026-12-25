// Web pages for the slots of a window: HTML that an agent wrote, so nothing in here trusts it. A page is loaded from memory
// and gets no network, no files, no storage that outlives it, no window of its own and no frame with anything in it.
// Loop.sync_pages opens and closes them, page.blood has the messages.
#import "shell.h"
#import <Network/Network.h>
#import <WebKit/WebKit.h>

// As in page.blood.
enum { LOADED = 1, FAILED, SAID, LINK, REFUSED, PICKED };
// A page may post as much as it likes, but only this much is kept until the app looks.
enum { MOST_EVENTS = 1000, MOST_BYTES = 4 << 20 };
static NSString *const BLANK = @"about:blank";

@interface ShellPage : WKWebView <WKNavigationDelegate, WKScriptMessageHandler>
@property uint64_t host;
@property uint32_t slot;
// The load that counts, and how many of ours WebKit hasn't asked about yet: a second can start before it asks about the first.
@property WKNavigation *load;
@property int loads;
@property bool loaded;
// What the app said before the page could hear it.
@property NSMutableArray<NSArray<NSString *> *> *told;
@property bool up, down;
// When PRESS last told of one, as systemUptime; 0 once that has opened something.
@property NSTimeInterval pressed;
// What is to be shown once `g_ahead` is there.
@property NSString *waits;
- (void)add:(int)kind text:(NSString *)text;
- (void)begin:(NSString *)html;
@end

static NSMutableDictionary<NSString *, ShellPage *> *g_pages;
static NSMutableArray<NSArray *> *g_events;
// Refuses what WebKit asks the network for ahead of a click. Each page has it before it loads anything.
static WKContentRuleList *g_ahead;

// Tells where there is something left to scroll to under the pointer. It runs beside the page, which can't see it or post
// in its name. What scrolls by itself inside the page keeps the wheel while it can use it.
static NSString *const ROOM = @"(() => {"
    "let at = null, last = '';"
    "const scrolls = el => /auto|scroll/.test(getComputedStyle(el).overflowY);"
    "const tell = () => {"
    "  const root = document.scrollingElement || document.documentElement, all = [];"
    "  for (let el = at; el instanceof Element && el !== document.body && el !== root; el = el.parentElement)"
    "    if (scrolls(el)) all.push(el);"
    "  if (getComputedStyle(document.documentElement).overflowY !== 'hidden') all.push(root);"
    "  const up = all.some(el => el.scrollTop > 0);"
    "  const down = all.some(el => el.scrollTop + el.clientHeight < el.scrollHeight - 1);"
    "  if (last === (last = up + ',' + down)) return;"
    "  webkit.messageHandlers.ours.postMessage({ up, down });"
    "};"
    "addEventListener('mousemove', e => { at = e.target; tell(); }, true);"
    "addEventListener('scroll', tell, true);"
    "addEventListener('resize', tell);"
    "addEventListener('load', tell);"
    "const sizes = new ResizeObserver(tell);"
    "for (const el of [document.documentElement, document.body]) if (el) sizes.observe(el);"
    "tell();"
    "})()";
// Tells of the user's clicks (VoiceOver's too), Return and Space. A script's own events are never `isTrusted`. This runs before the
// page's first script, so its listeners come first. A press counts once, though a key or a label brings a click of its own. Frames
// open nothing.
static NSString *const PRESS = @"(() => {"
    "let held = false, told = false;"
    "const tell = () => { if (!told) webkit.messageHandlers.ours.postMessage({ press: told = true }), setTimeout(() => { told = false; }); };"
    "addEventListener('keydown', e => { if (e.isTrusted && !e.repeat && (e.key === 'Enter' || e.key === ' ')) held = true, tell(); }, true);"
    "addEventListener('keyup', e => { if (e.isTrusted) setTimeout(() => { held = false; }); }, true);"
    "addEventListener('click', e => { if (e.isTrusted && e.button === 0 && (e.detail || !held)) tell(); }, true);"
    "})()";
// Without a window there are no frames, so a script that draws in them would draw nothing.
static NSString *const FRAMES = @"window.requestAnimationFrame = f => setTimeout(() => f(performance.now()), 16);"
    "window.cancelAnimationFrame = clearTimeout;";
static NSString *const HEIGHT = @"() => Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0)";

static WKContentWorld *ours(void) { return [WKContentWorld worldWithName:@"clawban"]; }

// Sets what WebKit has but doesn't publish. False when a macOS no longer has it.
static bool set_unpublished(id object, NSString *key, bool value) {
    @try { [object setValue:@(value) forKey:key]; } @catch (NSException *e) { return false; }
    return true;
}

// What WebKit has for it but doesn't publish.
@interface WKPreferences (Clawban)
+ (NSArray *)_features;
- (void)_setEnabled:(BOOL)on forFeature:(id)feature;
@end
@interface WKWebView (Clawban)
- (void)_evaluateJavaScript:(NSString *)js withSourceURL:(NSURL *)url inFrame:(WKFrameInfo *)frame inContentWorld:(WKContentWorld *)world
    withUserGesture:(BOOL)gesture completionHandler:(void (^)(id, NSError *))then;
@end

// No connection to where a link leads ahead of a click on it, and no question for its address. A macOS that names its features in another
// way keeps the page as it is, and doesn't end the app. The rule refuses both as well, whatever switches there are.
static void no_connection_ahead(WKPreferences *preferences) {
    if (![WKPreferences respondsToSelector:@selector(_features)] || ![preferences respondsToSelector:@selector(_setEnabled:forFeature:)]) return;
    @try {
        for (id feature in [WKPreferences _features])
            if ([@[@"LinkPreconnect", @"LinkDNSPrefetchEnabled"] containsObject:[feature valueForKey:@"key"]]) [preferences _setEnabled:NO forFeature:feature];
    } @catch (NSException *e) { (void)e; }
}

// Makes `g_ahead` and then loads what waits for it. Without it nothing is shown. The next page tries it again.
static void refuse_ahead(void) {
    static bool asked;
    if (asked) return;
    asked = true;
    // A folder of its own: where two programs make it in one, it fails now and then. WebKit keeps the file open, so the folder can go.
    NSURL *folder = [NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString] isDirectory:YES];
    [[WKContentRuleListStore storeWithURL:folder] compileContentRuleListForIdentifier:@"ahead"
        encodedContentRuleList:@"[{\"trigger\":{\"url-filter\":\".*\",\"resource-type\":[\"ping\"]},\"action\":{\"type\":\"block\"}}]"
        completionHandler:^(WKContentRuleList *list, NSError *error) {
            [NSFileManager.defaultManager removeItemAtURL:folder error:nil];
            asked = false, g_ahead = list;
            for (ShellPage *page in g_pages.allValues) {
                NSString *html = page.waits;
                page.waits = nil;
                // Each page there is, also one that failed before, as it may show something later.
                if (list) [page.configuration.userContentController addContentRuleList:list];
                if (html && list) [page begin:html];
                else if (html) [page add:FAILED text:error.localizedDescription ?: @"no rules"];
            }
        }];
}

void shell_page_run(WKWebView *page, WKContentWorld *world, NSString *function, NSArray *values, void (^then)(id)) {
    // As JSON they are values of the script, and no text in them can end it. Without the list's own brackets.
    NSData *json = [NSJSONSerialization dataWithJSONObject:values options:0 error:nil];
    NSString *list = [[NSString alloc] initWithData:[json subdataWithRange:NSMakeRange(1, json.length - 2)] encoding:NSUTF8StringEncoding];
    NSString *js = [NSString stringWithFormat:@"(%@)(%@)", function, list];
    void (^done)(id, NSError *) = ^(id found, NSError *error) { (void)error; if (then) then(found); };
    if ([page respondsToSelector:@selector(_evaluateJavaScript:withSourceURL:inFrame:inContentWorld:withUserGesture:completionHandler:)])
        [page _evaluateJavaScript:js withSourceURL:nil inFrame:nil inContentWorld:world withUserGesture:NO completionHandler:done];
    else [page evaluateJavaScript:js inFrame:nil inContentWorld:world completionHandler:done];
}

// Nothing kept, and no way out. The page's policy (kit/webview) says the same in the page.
static WKWebViewConfiguration *locked_down(void) {
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    WKWebsiteDataStore *store = WKWebsiteDataStore.nonPersistentDataStore;
    // Nothing listens at this proxy, so a connection ends there.
    nw_proxy_config_t nowhere = nw_proxy_config_create_socksv5(nw_endpoint_create_host("127.0.0.1", "9"));
    nw_proxy_config_set_failover_allowed(nowhere, false);
    store.proxyConfigurations = @[nowhere];
    config.websiteDataStore = store;
    // No WebRTC. Lockdown mode has none either, but slower scripts.
    if (!set_unpublished(config.preferences, @"peerConnectionEnabled", false)) config.defaultWebpagePreferences.lockdownModeEnabled = YES;
    no_connection_ahead(config.preferences);
    return config;
}

// 1 when the wheel is for what is around the page, as there is no room that way. AppKit's deltas: up and left are positive.
uint64_t shell_page_passes(uint64_t up, uint64_t down, double dx, double dy) {
    return fabs(dy) >= fabs(dx) && ((dy > 0 && !up) || (dy < 0 && !down));
}

static NSString *text(const uint8_t *bytes, size_t len) {
    return [[NSString alloc] initWithBytes:bytes length:len encoding:NSUTF8StringEncoding] ?: @"";
}

// Whether a page may have `url` opened outside of it, `since` seconds after the user pressed something in it.
uint64_t shell_page_opens(const uint8_t *url, size_t len, double since) {
    NSString *kind = [NSURL URLWithString:text(url, len)].scheme.lowercaseString ?: @"";
    return since >= 0 && since < 1 && [@[@"https", @"http", @"clawban"] containsObject:kind];
}

@implementation ShellPage
// AppKit finds a page for a drag behind a dialog too.
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)drag { return shell_slot_takes(self, drag.draggingLocation) ? [super draggingEntered:drag] : NSDragOperationNone; }
- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)drag { return shell_slot_takes(self, drag.draggingLocation) ? [super draggingUpdated:drag] : NSDragOperationNone; }
- (void)add:(int)kind text:(NSString *)text {
    if (g_events.count >= MOST_EVENTS) return;
    [g_events addObject:@[@(kind), @(self.host), @(self.slot), [text dataUsingEncoding:NSUTF8StringEncoding] ?: NSData.data]];
    shell_wake();
}

// What the page said before is no longer about what it shows.
- (void)forget {
    [g_events filterUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSArray *event, NSDictionary *none) {
        (void)none;
        return ![event[1] isEqual:@(self.host)] || ![event[2] isEqual:@(self.slot)];
    }]];
}

- (void)show:(NSString *)html {
    [self forget];
    self.told = [NSMutableArray new];
    self.loaded = false;
    self.up = self.down = true, self.pressed = 0;
    if (g_ahead) return [self begin:html];
    self.waits = html;
    refuse_ahead();
}

- (void)begin:(NSString *)html {
    self.loads++;
    self.load = [self loadHTMLString:html baseURL:nil];
}

// A name, and JSON for the function of that name.
- (void)tell:(NSArray<NSString *> *)words {
    shell_page_run(self, WKContentWorld.pageWorld, @"(name, json) => { if (typeof window[name] === 'function') window[name](JSON.parse(json)); }", words, nil);
}

- (void)close {
    [self forget];
    [self stopLoading];
    self.navigationDelegate = nil;
    // They hold the page.
    [self.configuration.userContentController removeAllScriptMessageHandlers];
    [self removeFromSuperview];
}

// A click on a window behind others does something at once, as it does on what Blood draws.
- (BOOL)acceptsFirstMouse:(NSEvent *)e { (void)e; return YES; }

// WebKit opens and downloads what is picked here by itself, so only these stay.
- (void)willOpenMenu:(NSMenu *)menu withEvent:(NSEvent *)e {
    [super willOpenMenu:menu withEvent:e];
    NSArray *kept = @[@"Copy", @"CopyLink", @"CopyImage", @"LookUp", @"SpeechMenu"];
    for (NSMenuItem *item in menu.itemArray.copy)
        if (![kept containsObject:[item.identifier componentsSeparatedByString:@"WKMenuItemIdentifier"].lastObject ?: @""]) [menu removeItem:item];
}

// WebKit keeps every wheel event, also at the page's end. Blood gets those as if they had been its own.
- (void)scrollWheel:(NSEvent *)e {
    double dx = e.scrollingDeltaX, dy = e.scrollingDeltaY;
    if (!shell_page_passes(self.up, self.down, dx, dy)) return [super scrollWheel:e];
    enum { MOVE = 3, SCROLL = 6, PRECISE = 1 << 22, PER_POINT = 16, POINTS_A_LINE = 40 };
    double unit = e.hasPreciseScrollingDeltas ? PER_POINT : PER_POINT * POINTS_A_LINE;
    double y = NSHeight(self.window.contentView.bounds) - e.locationInWindow.y;
    blood_ui_post_event(self.host, MOVE, 0, llround(e.locationInWindow.x * PER_POINT), llround(y * PER_POINT));
    blood_ui_post_event(self.host, SCROLL, e.hasPreciseScrollingDeltas ? PRECISE : 0, llround(dx * unit), llround(dy * unit));
}

- (void)userContentController:(WKUserContentController *)c didReceiveScriptMessage:(WKScriptMessage *)m {
    (void)c;
    if ([m.name isEqual:@"ours"]) {
        if (m.body[@"picked"]) [self add:PICKED text:m.body[@"picked"]];
        else if (m.body[@"press"]) self.pressed = NSProcessInfo.processInfo.systemUptime;
        else self.up = [m.body[@"up"] boolValue], self.down = [m.body[@"down"] boolValue];
        return;
    }
    bool fits = [m.body isKindOfClass:NSString.class] && [m.body lengthOfBytesUsingEncoding:NSUTF8StringEncoding] <= MOST_BYTES;
    if (!m.frameInfo.isMainFrame) [self add:REFUSED text:@"a message from a frame"];
    else if (!fits) [self add:REFUSED text:@"a message that isn't text, or is too long"];
    else [self add:SAID text:m.body];
}

// Only our own loads go through. A link the user pressed goes to the app. Scripts, forms, reloads and windows end here.
- (void)webView:(WKWebView *)w decidePolicyForNavigationAction:(WKNavigationAction *)a
    decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    (void)w;
    NSString *url = a.request.URL.absoluteString ?: @"";
    bool blank = [url isEqual:BLANK], main = a.targetFrame.isMainFrame;
    bool mine = blank && main && self.loads > 0;
    if (mine) self.loads--;
    // An empty frame has nothing to fetch, and its messages are refused.
    bool empty = blank && a.targetFrame && !main;
    if (!mine && !empty) {
        NSData *to = [url dataUsingEncoding:NSUTF8StringEncoding];
        bool link = a.navigationType == WKNavigationTypeLinkActivated && a.sourceFrame.isMainFrame;
        bool opens = link && shell_page_opens(to.bytes, to.length, NSProcessInfo.processInfo.systemUptime - self.pressed);
        if (opens) self.pressed = 0;
        [self add:opens ? LINK : REFUSED text:url];
    }
    decide(mine || empty ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}

- (void)webView:(WKWebView *)w didFinishNavigation:(WKNavigation *)n {
    (void)w;
    if (n != self.load) return;
    self.loads = 0;
    self.loaded = true;
    for (NSArray<NSString *> *words in self.told) [self tell:words];
    self.told = nil;
    __weak ShellPage *page = self;
    shell_page_run(self, ours(), HEIGHT, @[], ^(id height) {
        if (page.load == n) [page add:LOADED text:[height description] ?: @"0"];
    });
}

- (void)webView:(WKWebView *)w didFailNavigation:(WKNavigation *)n withError:(NSError *)error {
    (void)w;
    if (n == self.load) self.loads = 0, [self add:FAILED text:error.localizedDescription];
}
- (void)webView:(WKWebView *)w didFailProvisionalNavigation:(WKNavigation *)n withError:(NSError *)error {
    [self webView:w didFailNavigation:n withError:error];
}
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)w {
    (void)w;
    self.loads = 0, self.loaded = false;
    [self add:FAILED text:@"the page's process stopped"];
}
@end

static NSString *key(uint64_t host, uint32_t slot) { return [NSString stringWithFormat:@"%llu/%u", host, slot]; }

// ⌘ went down or up.
void shell_pages_command(uint64_t down) {
    for (ShellPage *page in g_pages.allValues) shell_page_run(page, ours(), @"down => { command(down); }", @[@(down != 0)], nil);
}

// Shows `html` in a slot, in the page that is there or a new one. `clear` lets the window show where the page paints nothing.
// Gives back the page's address, which only a test looks at.
uint64_t shell_page_show(uint64_t host, uint32_t slot, const uint8_t *html, size_t len, uint64_t clear) {
    if (!g_pages) {
        g_pages = [NSMutableDictionary new], g_events = [NSMutableArray new];
        // A page hears of keys only while it has the keyboard.
        [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskFlagsChanged handler:^(NSEvent *e) {
            shell_pages_command((e.modifierFlags & NSEventModifierFlagCommand) != 0);
            return e;
        }];
    }
    ShellPage *page = g_pages[key(host, slot)];
    if (!page) {
        WKWebViewConfiguration *config = locked_down();
        page = [[ShellPage alloc] initWithFrame:NSMakeRect(0, 0, 800, 600) configuration:config];
        page.host = host, page.slot = slot;
        page.navigationDelegate = page;
        page.allowsLinkPreview = NO; // A hard press on a link would load what it leads to.
        if (g_ahead) [config.userContentController addContentRuleList:g_ahead];
        [config.userContentController addScriptMessageHandler:page name:@"clawban"];
        [config.userContentController addScriptMessageHandler:page contentWorld:ours() name:@"ours"];
        [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:PRESS
            injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:ours()]];
        [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:SHELL_PICK
            injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:ours()]];
        [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:ROOM
            injectionTime:WKUserScriptInjectionTimeAtDocumentEnd forMainFrameOnly:YES inContentWorld:ours()]];
        g_pages[key(host, slot)] = page;
        // One to be drawn as a picture is in no window.
        if (host != SHELL_APART) shell_slot_put(host, slot, page);
        else [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:FRAMES
            injectionTime:WKUserScriptInjectionTimeAtDocumentStart forMainFrameOnly:YES inContentWorld:WKContentWorld.pageWorld]];
    }
    // Without it a page flashes white while it loads.
    set_unpublished(page, @"drawsBackground", !clear);
    [page show:text(html, len)];
    return (uint64_t)(__bridge void *)page;
}

NSView *shell_page_view(uint64_t host, uint32_t slot) { return g_pages[key(host, slot)]; }

void shell_page_zoom(uint64_t host, uint32_t slot, float zoom) { g_pages[key(host, slot)].pageZoom = zoom; }

// Calls the function `name` of the page, if it has one, now or as soon as it is loaded.
void shell_page_tell(uint64_t host, uint32_t slot, const uint8_t *name, size_t name_len, const uint8_t *json, size_t json_len) {
    ShellPage *page = g_pages[key(host, slot)];
    NSArray<NSString *> *words = @[text(name, name_len), text(json, json_len)];
    if (page.loaded) [page tell:words]; else [page.told addObject:words];
}

// Closes a window's pages but those in `slots`. The page's process ends with it, and the network process with the last page.
// WebKit's GPU process stays, at about 5 MB, until the app ends.
void shell_page_keep(uint64_t host, const uint32_t *slots, size_t count) {
    for (NSString *name in g_pages.allKeys) {
        ShellPage *page = g_pages[name];
        bool kept = page.host != host;
        for (size_t i = 0; i < count; i++) kept |= page.slot == slots[i];
        if (kept) continue;
        [page close];
        [g_pages removeObjectForKey:name];
    }
}

// Fills `head` with the oldest event's kind, window, slot and length of its text; 0 when there is none.
uint64_t shell_page_next(uint64_t *head, size_t count) {
    NSArray *event = g_events.firstObject;
    if (!event || count < 4) return 0;
    for (int i = 0; i < 3; i++) head[i] = [event[i] unsignedLongLongValue];
    head[3] = [event[3] length];
    return 1;
}

// Copies that event's text and lets go of it.
void shell_page_take(uint8_t *out, size_t len) {
    [g_events.firstObject[3] getBytes:out length:len];
    if (g_events.count) [g_events removeObjectAtIndex:0];
}
