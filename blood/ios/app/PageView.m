// Web pages on the phone, locked down as shell/native/page.m does it on the Mac.
#import "PageView.h"
#import <Network/Network.h>
#import <WebKit/WebKit.h>

// A page may post as much as it likes, but no longer message than this gets to the app, and no more in a second.
enum { MostBytes = 4 << 20, MostASecond = 200 };

// Tells of the user's taps, VoiceOver's too. A script's own events are never `isTrusted`. This runs before the page's first script, in a
// world the page can't see. Frames open nothing.
static NSString *const PRESS = @"addEventListener('click', e => { if (e.isTrusted) webkit.messageHandlers.ours.postMessage('press'); }, true)";
static NSString *const HEIGHT = @"Math.max(document.documentElement.scrollHeight, document.body?.scrollHeight ?? 0)";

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
    /// What the app said before the page could hear it.
    NSMutableArray<NSArray<NSString *> *> *_told;
    /// When the user last pressed something in it; 0 once that has opened something. And since when posts are counted.
    NSTimeInterval _pressed, _counted, _restarted;
    NSString *_html;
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
    press.heard = ^(WKScriptMessage *message) { (void)message; PageView *page = view; if (page) page->_pressed = seconds(); };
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

- (void)show:(NSString *)html version:(uint64_t)version clear:(BOOL)clear {
    _version = version;
    _html = html;
    _clear = clear;
    _told = [NSMutableArray array];
    _loaded = NO;
    _pressed = 0;
    _loads++;
    // Without it a page flashes white while it loads.
    _web.opaque = !clear;
    _web.backgroundColor = _web.scrollView.backgroundColor = clear ? UIColor.clearColor : UIColor.whiteColor;
    _load = [_web loadHTMLString:html baseURL:nil];
}

- (void)place:(CGRect)rect clip:(CGRect)clip zoom:(CGFloat)zoom {
    CGRect shows = CGRectIntersection(rect, clip);
    if (CGRectIsNull(shows)) shows = CGRectMake(rect.origin.x, rect.origin.y, rect.size.width, 0);
    CGRect page = CGRectOffset(rect, -shows.origin.x, -shows.origin.y);
    if (!CGRectEqualToRect(self.frame, shows)) self.frame = shows;
    BOOL other = _web.frame.size.width != page.size.width || _zoom != zoom;
    if (!CGRectEqualToRect(_web.frame, page)) _web.frame = page;
    _zoom = zoom;
    if (other && _loaded) [self fit];
}

/// Larger text gets shorter lines, not a page that is cut off at the right, as `pageZoom` would leave it.
- (void)fit {
    NSString *wide = [NSString stringWithFormat:@"width=%.0f, initial-scale=%.3f", floor(_web.frame.size.width / _zoom), _zoom];
    [_web callAsyncJavaScript:@"document.querySelector('meta[name=viewport]')?.setAttribute('content', wide)" arguments:@{ @"wide": wide }
                      inFrame:nil inContentWorld:ours() completionHandler:nil];
    // On its side the phone leaves more room for each line. What scrolls by itself needs no room.
    if (!_scrolls) [self measure];
}

- (void)tell:(NSString *)name json:(NSString *)json {
    if (!_loaded) { [_told addObject:@[name, json]]; return; }
    [_web callAsyncJavaScript:@"if (typeof window[name] === 'function') window[name](JSON.parse(json))" arguments:@{ @"name": name, @"json": json }
                      inFrame:nil inContentWorld:WKContentWorld.pageWorld completionHandler:nil];
}

- (void)asPDF:(void (^)(NSData *))done {
    [_web createPDFWithConfiguration:nil completionHandler:^(NSData *pdf, NSError *error) { (void)error; done(pdf); }];
}

- (void)close {
    _did = nil;
    [_web stopLoading];
    _web.navigationDelegate = nil;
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

- (void)measure {
    __weak PageView *view = self;
    WKNavigation *load = _load;
    [_web evaluateJavaScript:HEIGHT inFrame:nil inContentWorld:ours() completionHandler:^(id height, NSError *error) {
        (void)error;
        PageView *page = view;
        // In the page's own points, whatever its zoom.
        if (page && page->_load == load) [page did:PageLoaded text:[height description] ?: @"0"];
    }];
}

- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)navigation {
    (void)web;
    if (navigation != _load) return;
    _loads = 0;
    _loaded = YES;
    for (NSArray<NSString *> *one in _told) [self tell:one[0] json:one[1]];
    _told = nil;
    if (_zoom != 1) [self fit];
    if (_scrolls || _zoom == 1) [self measure];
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
