// Web pages on the phone, locked down as shell/native/page.m does it on the Mac.
#import "PageView.h"
#import "PhoneView.h"
#import "../../shell/native/ahead.h"
#import <Network/Network.h>
#import <WebKit/WebKit.h>

// A page may post as much as it likes, but no longer message than this gets to the app, and no more in a second.
enum { MostBytes = 4 << 20, MostASecond = 200 };

// Tells of the user's taps, VoiceOver's too. A script's own events are never `isTrusted`. This runs before the page's first script, in a
// world the page can't see. Frames open nothing.
static NSString *const PRESS = @"addEventListener('click', e => { if (e.isTrusted) webkit.messageHandlers.ours.postMessage('press'); }, true)";

// WebKit takes a script that the app runs in a page for the user's press, and after a press a page may copy. So the app runs none: these two
// ask for what there is to do, and get it as the answer, which is no press. The first calls the page's own functions. The second, in our
// world, sets how wide the page is laid out and says how high it is.
static NSString *const HEARS = @"(async () => {"
    "const ear = webkit.messageHandlers.clawbanTells, ask = ear.postMessage.bind(ear), parse = JSON.parse;"
    "for (;;) {"
    "let told; try { told = await ask(''); } catch { return; }"
    "try { if (typeof window[told[0]] === 'function') window[told[0]](parse(told[1])); } catch (e) { console.error(e); }"
    "} })()";
static NSString *const FITS = @"(async () => { for (;;) {"
    "let wide; try { wide = await webkit.messageHandlers.fits.postMessage(''); } catch { return; }"
    "if (wide) document.querySelector('meta[name=viewport]')?.setAttribute('content', wide);"
    "webkit.messageHandlers.ours.postMessage(Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0));"
    "} })()";

// The rule of ahead.h. Each page has it before it loads anything.
static WKContentRuleList *g_ahead;

static WKContentWorld *ours(void) { return [WKContentWorld worldWithName:@"clawban"]; }
static NSTimeInterval seconds(void) { return NSProcessInfo.processInfo.systemUptime; }

BOOL pageOpens(NSURL *url, NSTimeInterval since) {
    return since >= 0 && since < 1 && [@[@"https", @"http", @"clawban"] containsObject:url.scheme.lowercaseString ?: @""];
}

/// WebKit's controller holds on to who hears a page, so that is this and not the view.
@interface Ear : NSObject <WKScriptMessageHandler>
@property(nonatomic, copy) void (^heard)(WKScriptMessage *message);
@end
@implementation Ear
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message { (void)controller; self.heard(message); }
@end

/// What the app has to say to a script that waits for it, one thing at a time.
@interface Mouth : NSObject <WKScriptMessageHandlerWithReply>
@end
@implementation Mouth {
    NSMutableArray *_queue;
    void (^_waits)(id, NSString *);
}
- (instancetype)init { if ((self = [super init])) _queue = [NSMutableArray array]; return self; }
- (void)say:(id)words {
    [_queue addObject:words];
    [self answer];
}
- (void)answer {
    if (!_waits || !_queue.count) return;
    void (^waits)(id, NSString *) = _waits;
    id words = _queue.firstObject;
    _waits = nil;
    [_queue removeObjectAtIndex:0];
    waits(words, nil);
}
/// Another page comes: nothing of this is for it.
- (void)forget {
    [_queue removeAllObjects];
    if (_waits) _waits(nil, @"gone");
    _waits = nil;
}
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)message replyHandler:(void (^)(id, NSString *))reply {
    (void)controller;
    if (!message.frameInfo.isMainFrame) { reply(nil, @"not for frames"); return; }
    // Only the last that asks is answered, however often a page does.
    if (_waits) _waits(nil, @"gone");
    _waits = [reply copy];
    [self answer];
}
@end

@interface PageView () <WKNavigationDelegate>
@end

@implementation PageView {
    WKWebView *_web;
    void (^_did)(PageDid, NSString *);
    // The load that counts, and how many of ours WebKit hasn't asked about yet: a second can start before it asks about the first.
    WKNavigation *_load;
    int _loads, _posts;
    BOOL _loaded;
    /// How many times its own size the page is.
    CGFloat _zoom;
    /// The app has set how wide this page is laid out. From then on it says so each time, at the page's own size too.
    BOOL _fitted;
    /// What the app said before the page could hear it.
    NSMutableArray<NSArray<NSString *> *> *_told;
    /// To the page's own functions, and to our script that fits it.
    Mouth *_tells, *_fits;
    /// When the user last pressed something in it; 0 once that has opened something. And since when posts are counted.
    NSTimeInterval _pressed, _counted, _restarted;
    NSString *_html;
    /// What is to be shown once `g_ahead` is there.
    NSString *_waits;
    /// iOS ends the page's process when it needs the memory. Such a page comes back by itself, unless it only just did.
    BOOL _clear;
}

static WKWebViewConfiguration *lockedDown(void) {
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    WKWebsiteDataStore *store = WKWebsiteDataStore.nonPersistentDataStore;
    // Nothing listens at this proxy, so a connection ends there.
    nw_proxy_config_t nowhere = nw_proxy_config_create_socksv5(nw_endpoint_create_host("127.0.0.1", "9"));
    nw_proxy_config_set_failover_allowed(nowhere, false);
    store.proxyConfigurations = @[nowhere];
    config.websiteDataStore = store;
    // WebRTC would go around the proxy. Lockdown mode has none, and is the only published way to do without. Its scripts are slower.
    config.defaultWebpagePreferences.lockdownModeEnabled = YES;
    config.dataDetectorTypes = WKDataDetectorTypeNone;
    config.allowsInlineMediaPlayback = YES;
    config.mediaTypesRequiringUserActionForPlayback = WKAudiovisualMediaTypeAll;
    return config;
}

static PageView *g_next;
+ (void)prepareIn:(UIView *)view {
    if (g_next.superview == view) return;
    if (!g_next) g_next = [[PageView alloc] initWithScrolls:NO did:^(PageDid what, NSString *text) { (void)what, (void)text; }];
    g_next.hidden = YES;
    // WebKit loads more the first time a page gets into a window.
    [view insertSubview:g_next atIndex:0];
}
+ (PageView *)pageWithScrolls:(BOOL)scrolls did:(void (^)(PageDid, NSString *))did {
    PageView *page = g_next;
    g_next = nil;
    if (!page) return [[PageView alloc] initWithScrolls:scrolls did:did];
    page->_scrolls = page->_web.scrollView.scrollEnabled = scrolls;
    page->_did = did;
    return page;
}

- (instancetype)initWithScrolls:(BOOL)scrolls did:(void (^)(PageDid, NSString *))did {
    if (!(self = [super initWithFrame:CGRectMake(0, 0, 390, 60)])) return nil;
    self.clipsToBounds = YES;
    _scrolls = scrolls;
    _zoom = 1;
    _did = did;
    WKWebViewConfiguration *config = lockedDown();
    __weak PageView *view = self;
    Ear *said = [Ear new], *press = [Ear new];
    said.heard = ^(WKScriptMessage *message) { [view said:message]; };
    press.heard = ^(WKScriptMessage *message) {
        PageView *page = view;
        if (!page) return;
        if ([message.body isEqual:@"press"]) page->_pressed = seconds();
        // In the page's own points, however large it shows. The page before this one says nothing any more.
        else if (page->_loaded && [message.body isKindOfClass:NSNumber.class]) [page did:PageLoaded text:[message.body description]];
    };
    _tells = [Mouth new];
    _fits = [Mouth new];
    [config.userContentController addScriptMessageHandlerWithReply:_tells contentWorld:WKContentWorld.pageWorld name:@"clawbanTells"];
    [config.userContentController addScriptMessageHandlerWithReply:_fits contentWorld:ours() name:@"fits"];
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:HEARS injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                                                    forMainFrameOnly:YES inContentWorld:WKContentWorld.pageWorld]];
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:FITS injectionTime:WKUserScriptInjectionTimeAtDocumentEnd
                                                                    forMainFrameOnly:YES inContentWorld:ours()]];
    [config.userContentController addScriptMessageHandler:said name:@"clawban"];
    [config.userContentController addScriptMessageHandler:press contentWorld:ours() name:@"ours"];
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:PRESS injectionTime:WKUserScriptInjectionTimeAtDocumentStart
                                                                    forMainFrameOnly:YES inContentWorld:ours()]];
    _web = [[WKWebView alloc] initWithFrame:self.bounds configuration:config];
    _web.navigationDelegate = self;
    _web.allowsLinkPreview = NO; // A long press on a link would load what it leads to.
    _web.scrollView.scrollEnabled = scrolls;
    _web.scrollView.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    [self addSubview:_web];
    return self;
}

// What the page doesn't use isn't for what is behind it.
- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)touches, (void)event; }
- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)touches, (void)event; }
- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)touches, (void)event; }
- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)touches, (void)event; }

#if DEBUG
// For the UI tests: the page says whether the user pressed something and whether it may copy, as it is told of the board, right after
// that, as it is turned, and at a press. It copies nothing. It also says how wide it is laid out, and its scale.
static NSString *const ASKS = @"<script>{ const say = when => { const p = document.createElement('p'), it = navigator.userActivation;"
    "p.textContent = when + [it.isActive, it.hasBeenActive, document.queryCommandEnabled('copy')].join(); document.body.prepend(p); };"
    "window.__clawbanBoard = () => { say('told '); setTimeout(() => say('after ')); };"
    "const wide = document.createElement('p'), lays = () => { wide.textContent = 'wide ' + [innerWidth, visualViewport.scale.toFixed(2)]; }; document.body.prepend(wide); lays();"
    "visualViewport.addEventListener('resize', lays); addEventListener('resize', () => { lays(); setTimeout(() => say('turned '), 200); });"
    "const press = document.createElement('button'); press.textContent = 'Press'; press.onclick = () => say('pressed '); document.body.prepend(press); }</script>";
#endif

- (void)show:(NSString *)html version:(uint64_t)version clear:(BOOL)clear {
#if DEBUG
    if (_scrolls && asked(@"-press")) html = [html stringByAppendingString:ASKS];
#endif
    _version = version;
    _html = html;
    _clear = clear;
    _told = [NSMutableArray array];
    _loaded = _fitted = NO;
    [_tells forget];
    [_fits forget];
    _pressed = 0;
    // Without it a page flashes white while it loads.
    _web.opaque = !clear;
    _web.backgroundColor = _web.scrollView.backgroundColor = clear ? UIColor.clearColor : UIColor.whiteColor;
    _waits = html;
    if (g_ahead) { [self begin:html failed:nil]; return; }
    // Without it nothing is shown. The next page tries it again.
    __weak PageView *view = self;
    make_ahead(^(WKContentRuleList *list, NSError *error) {
        if (list) g_ahead = list;
        [view begin:html failed:error];
    });
}

/// Unless another page came meanwhile, or this one was closed.
- (void)begin:(NSString *)html failed:(NSError *)error {
    if (_waits != html) return;
    _waits = nil;
    if (!g_ahead || asked(@"-norule")) { [self did:PageFailed text:error.localizedDescription ?: @"no rules"]; return; }
    [_web.configuration.userContentController addContentRuleList:g_ahead];
    _loads++;
    _load = [_web loadHTMLString:html baseURL:nil];
}

- (void)place:(CGRect)rect clip:(CGRect)clip zoom:(CGFloat)zoom {
    CGRect shows = CGRectIntersection(rect, clip);
    if (CGRectIsNull(shows)) shows = CGRectMake(rect.origin.x, rect.origin.y, rect.size.width, 0);
    CGRect page = CGRectOffset(rect, -shows.origin.x, -shows.origin.y);
    if (!CGRectEqualToRect(self.frame, shows)) self.frame = shows;
    // On its side the phone leaves more room for each line, and with it the page has another height.
    BOOL other = _web.frame.size.width != page.size.width || _zoom != zoom;
    if (!CGRectEqualToRect(_web.frame, page)) _web.frame = page;
    _zoom = zoom;
    if (other && _loaded) [self fit];
}

/// Larger text gets shorter lines, not a page that is cut off at the right, as `pageZoom` would leave it.
- (void)fit {
    _fitted |= _zoom != 1;
    [_fits say:!_fitted ? @"" : _zoom == 1 ? @"width=device-width, initial-scale=1" : [NSString stringWithFormat:@"width=%.0f, initial-scale=%.3f", floor(_web.frame.size.width / _zoom), _zoom]];
}

- (void)tell:(NSString *)name json:(NSString *)json {
    if (!_loaded) { [_told addObject:@[name, json]]; return; }
    [_tells say:@[name, json]];
}

- (void)asPDF:(void (^)(NSData *))done {
    [_web createPDFWithConfiguration:nil completionHandler:^(NSData *pdf, NSError *error) { (void)error; done(pdf); }];
}

- (void)close {
    _did = nil;
    _waits = nil;
    [_web stopLoading];
    _web.navigationDelegate = nil;
    [_tells forget];
    [_fits forget];
    [_web.configuration.userContentController removeAllScriptMessageHandlers];
    [self removeFromSuperview];
}

- (void)did:(PageDid)what text:(NSString *)text { if (_did) _did(what, text); }

- (void)said:(WKScriptMessage *)message {
    if (seconds() - _counted >= 1) { _counted = seconds(); _posts = 0; }
    if (++_posts > MostASecond || !message.frameInfo.isMainFrame || ![message.body isKindOfClass:NSString.class]) return;
    if ([message.body lengthOfBytesUsingEncoding:NSUTF8StringEncoding] <= MostBytes) [self did:PageSaid text:message.body];
}

// Only our own loads go through. A link the user pressed goes to the app. Scripts, forms, reloads and windows end here.
- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    (void)web;
    NSURL *url = action.request.URL;
    BOOL blank = [url.absoluteString isEqual:@"about:blank"], main = action.targetFrame.isMainFrame;
    BOOL mine = blank && main && _loads > 0;
    if (mine) _loads--;
    // An empty frame has nothing to fetch, and its messages aren't heard.
    BOOL empty = blank && action.targetFrame && !main;
    if (!mine && !empty && action.navigationType == WKNavigationTypeLinkActivated && action.sourceFrame.isMainFrame && pageOpens(url, seconds() - _pressed)) {
        _pressed = 0;
        [self did:PageLink text:url.absoluteString];
    }
    decide(mine || empty ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}

- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)navigation {
    (void)web;
    if (navigation != _load) return;
    _loads = 0;
    _loaded = YES;
    for (NSArray<NSString *> *one in _told) [self tell:one[0] json:one[1]];
    _told = nil;
    [self fit];
}
- (void)webView:(WKWebView *)web didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    (void)web;
    if (navigation == _load) { _loads = 0; [self did:PageFailed text:error.localizedDescription]; }
}
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error { [self webView:web didFailNavigation:navigation withError:error]; }
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)web {
    (void)web;
    _loads = 0;
    _loaded = NO;
    if (seconds() - _restarted < 10) { [self did:PageFailed text:@"The page stopped working."]; return; }
    _restarted = seconds();
    [self show:_html version:_version clear:_clear];
}
@end
