// A web page beside Blood's own view: placed where Blood laid out its slot, cut to what shows of it, and offline.
#import "board.h"
#import <WebKit/WebKit.h>

@interface BoardPage : WKWebView
@property uint64_t host;
@property bool roomUp, roomDown;
@end

@implementation BoardPage
// WebKit keeps every wheel event, also at the page's end, so the page says how much room it has left.
- (void)scrollWheel:(NSEvent *)e {
    double dx = e.scrollingDeltaX, dy = e.scrollingDeltaY;
    bool past = fabs(dy) >= fabs(dx) && ((dy > 0 && !self.roomUp) || (dy < 0 && !self.roomDown));
    if (!past) return [super scrollWheel:e];
    double unit = e.hasPreciseScrollingDeltas ? 16 : 640;
    NSPoint p = board_point(self.window, e.locationInWindow);
    blood_ui_post_event(self.host, BLOOD_MOVE, 0, (int64_t)p.x, (int64_t)p.y);
    blood_ui_post_event(self.host, BLOOD_SCROLL, e.hasPreciseScrollingDeltas ? BLOOD_PRECISE : 0, (int64_t)(dx * unit), (int64_t)(dy * unit));
}
@end

@interface BoardPageHost : NSObject <WKScriptMessageHandler, WKNavigationDelegate, WKUIDelegate>
@property BoardPage *page;
@property NSView *clip;
@property NSMutableArray<NSData *> *inbox;
@property bool loaded;
@end

@implementation BoardPageHost
- (void)userContentController:(WKUserContentController *)c didReceiveScriptMessage:(WKScriptMessage *)m {
    if ([m.name isEqual:@"room"]) {
        if (![m.body isKindOfClass:NSDictionary.class]) return;
        self.page.roomUp = [m.body[@"up"] boolValue];
        self.page.roomDown = [m.body[@"down"] boolValue];
    } else if ([m.body isKindOfClass:NSString.class]) {
        [self.inbox addObject:[m.body dataUsingEncoding:NSUTF8StringEncoding]];
        // Any event ends Blood's wait; its loop then calls board_page_next.
        [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0
            timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
    }
}
// The first load is ours. Nothing after it goes anywhere: no links, forms, frames or new windows.
- (void)webView:(WKWebView *)w decidePolicyForNavigationAction:(WKNavigationAction *)a
    decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    bool ours = !self.loaded && a.targetFrame.isMainFrame && [a.request.URL.absoluteString isEqual:@"about:blank"];
    self.loaded = true;
    decide(ours ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}
- (WKWebView *)webView:(WKWebView *)w createWebViewWithConfiguration:(WKWebViewConfiguration *)c
    forNavigationAction:(WKNavigationAction *)a windowFeatures:(WKWindowFeatures *)f { return nil; }
@end

static BoardPageHost *g_page;

static NSString *const ROOM = @"const tell = () => webkit.messageHandlers.room.postMessage({ up: scrollY > 0,"
    " down: scrollY + innerHeight < document.documentElement.scrollHeight - 1 });"
    "addEventListener('scroll', tell, { passive: true }); addEventListener('resize', tell); addEventListener('load', tell);";

// Opens the page once. `html` brings its own Content-Security-Policy, and a rule list blocks every load besides.
void board_page_open(uint64_t host, const uint8_t *html, size_t len) {
    NSWindow *window = (__bridge NSWindow *)blood_mac_nswindow(host);
    if (g_page || !window) return;
    BoardPageHost *h = g_page = [BoardPageHost new];
    h.inbox = [NSMutableArray new];
    WKWebViewConfiguration *config = [WKWebViewConfiguration new];
    config.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    [config.userContentController addScriptMessageHandler:h name:@"board"];
    [config.userContentController addScriptMessageHandler:h name:@"room"];
    [config.userContentController addUserScript:[[WKUserScript alloc] initWithSource:ROOM
        injectionTime:WKUserScriptInjectionTimeAtDocumentEnd forMainFrameOnly:YES]];
    BoardPage *page = h.page = [[BoardPage alloc] initWithFrame:NSZeroRect configuration:config];
    page.host = host;
    page.roomUp = page.roomDown = true;
    page.navigationDelegate = h;
    page.UIDelegate = h;
    h.clip = [NSView new];
    h.clip.clipsToBounds = YES;
    h.clip.hidden = YES;
    [h.clip addSubview:page];
    // A resize by hand holds Blood's loop until it ends; the slot fills the width, so AppKit can follow it meanwhile.
    h.clip.autoresizingMask = NSViewWidthSizable | NSViewMinYMargin;
    page.autoresizingMask = NSViewWidthSizable;
    [window.contentView addSubview:h.clip];
    NSString *text = [[NSString alloc] initWithBytes:html length:len encoding:NSUTF8StringEncoding];
    NSString *rules = @"[{\"trigger\":{\"url-filter\":\".*\"},\"action\":{\"type\":\"block\"}}]";
    [WKContentRuleListStore.defaultStore compileContentRuleListForIdentifier:@"board-offline"
        encodedContentRuleList:rules completionHandler:^(WKContentRuleList *list, NSError *error) {
        // Without the block there is no page.
        if (!list) return;
        [config.userContentController addContentRuleList:list];
        [page loadHTMLString:text baseURL:nil];
    }];
}

// Puts the page at `x y w h` of the content and shows the part inside the clip. No clip size hides it.
void board_page_place(float x, float y, float w, float h, float cx, float cy, float cw, float ch) {
    if (!g_page) return;
    NSView *content = g_page.clip.superview;
    CGFloat H = NSHeight(content.bounds);
    bool shown = cw > 0 && ch > 0;
    if (g_page.clip.hidden == shown) g_page.clip.hidden = !shown;
    if (!shown) return;
    NSRect clip = NSMakeRect(cx, content.isFlipped ? cy : H - cy - ch, cw, ch);
    NSRect page = NSMakeRect(x - cx, (cy + ch) - (y + h), w, h);
    if (NSEqualRects(clip, g_page.clip.frame) && NSEqualRects(page, g_page.page.frame)) return;
    g_page.clip.frame = clip;
    g_page.page.frame = page;
}

void board_page_send(const uint8_t *text, size_t len) {
    NSString *s = [[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding];
    [g_page.page callAsyncJavaScript:@"fromApp(text)" arguments:@{ @"text": s } inFrame:nil
        inContentWorld:WKContentWorld.pageWorld completionHandler:nil];
}

// Copies the oldest message into `out` and answers its length, 0 for none. A longer one is dropped.
uint64_t board_page_next(uint8_t *out, size_t cap) {
    while (g_page.inbox.count > 0) {
        NSData *m = g_page.inbox.firstObject;
        [g_page.inbox removeObjectAtIndex:0];
        if (m.length == 0 || m.length > cap) continue;
        memcpy(out, m.bytes, m.length);
        return m.length;
    }
    return 0;
}
