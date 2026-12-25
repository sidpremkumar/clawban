// A page looks nothing up ahead of a click, and none loads before its rule is there. The page is the app's own (page.m), with Blood played
// here: no window, and an address that never leaves this Mac. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

uint64_t shell_page_show(uint64_t, uint32_t, const uint8_t *, size_t, uint64_t), shell_page_next(uint64_t *, size_t);
void shell_page_keep(uint64_t, const uint32_t *, size_t);

void shell_wake(void) {}
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) { (void)host, (void)slot, (void)view; }
static bool g_behind;
bool shell_slot_takes(NSView *view, NSPoint at) { (void)view, (void)at; return !g_behind; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
NSString *const SHELL_PICK = @"";

@interface WKPreferences (Ahead)
+ (NSArray *)_features;
- (void)_setEnabled:(BOOL)on forFeature:(id)feature;
@end
@interface WKWebViewConfiguration (Ahead)
- (void)_setShouldSendConsoleLogsToUIProcessForTesting:(BOOL)on;
@end
@interface _WKWebsiteDataStoreConfiguration : NSObject
- (instancetype)initWithDirectory:(NSURL *)folder;
@end
@interface WKWebsiteDataStore (Ahead)
- (instancetype)_initWithConfiguration:(_WKWebsiteDataStoreConfiguration *)configuration;
@end

static int g_failed;
static void check(const char *name, NSString *have, NSString *want) {
    bool ok = [have isEqual:want];
    g_failed += !ok;
    printf("%s %s%s\n", ok ? "ok  " : "FAIL", name, ok ? "" : [NSString stringWithFormat:@": %@, wanted %@", have, want].UTF8String);
}

// What WebKit says of what its rules stopped.
@interface Listener : NSObject <WKUIDelegate>
@property int stopped;
@end
@implementation Listener
- (void)_webView:(WKWebView *)page didReceiveConsoleLogForTesting:(NSString *)said { (void)page; self.stopped += [said containsString:@"made-up.localhost"]; }
@end

// How WebKit answers when a page's rule is asked for.
typedef enum { AS_IT_IS, FAILS, LATE } Answer;
static Answer g_answer;
static dispatch_block_t g_late;
static bool g_has_rule = true;
static Listener *g_listener;

// Puts `body` in the place of a method and gives back what was there.
static IMP instead(Class class, SEL name, id body) { return method_setImplementation(class_getInstanceMethod(class, name), imp_implementationWithBlock(body)); }

static void wait_for(double seconds) {
    for (NSDate *end = [NSDate dateWithTimeIntervalSinceNow:seconds]; end.timeIntervalSinceNow > 0;) CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, true);
}

// The kinds of what the page in slot 1 did within ten seconds, up to the first: 1 when it loaded and 2 when it failed.
static NSString *news(double seconds) {
    uint64_t head[4] = {0};
    for (NSDate *end = [NSDate dateWithTimeIntervalSinceNow:seconds]; end.timeIntervalSinceNow > 0; wait_for(0.01))
        if (shell_page_next(head, 4)) return [NSString stringWithFormat:@"%llu", head[0]];
    return @"nothing";
}

static WKWebView *show(NSString *html) {
    NSData *data = [html dataUsingEncoding:NSUTF8StringEncoding];
    return (__bridge WKWebView *)(void *)shell_page_show(1, 1, data.bytes, data.length, 0);
}

int main(void) {
    @autoreleasepool {
        NSURL *folder = [NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString] isDirectory:YES];
        SEL compile = @selector(compileContentRuleListForIdentifier:encodedContentRuleList:completionHandler:);
        typedef void (^Then)(WKContentRuleList *, NSError *);
        __block IMP real = instead(WKContentRuleListStore.class, compile, ^(id store, NSString *name, NSString *rules, Then then) {
            if (g_answer == FAILS) return dispatch_async(dispatch_get_main_queue(), ^{ then(nil, [NSError errorWithDomain:@"made up" code:1 userInfo:nil]); });
            ((void (*)(id, SEL, NSString *, NSString *, Then))real)(store, compile, name, rules, ^(WKContentRuleList *list, NSError *error) {
                if (g_answer == LATE) g_late = ^{ then(list, error); }; else then(list, error);
            });
        });

        g_answer = FAILS;
        WKWebView *page = show(@"<p>x</p>");
        check("without its rule a page isn't loaded, and says that it failed", [NSString stringWithFormat:@"%@, loads %d", news(10), page.loading || page.URL], @"2, loads 0");
        g_answer = LATE;
        page = show(@"<p>x</p>");
        check("while its rule is being made a page loads nothing", [NSString stringWithFormat:@"%@, loads %d", news(0.5), page.loading || page.URL], @"nothing, loads 0");
        if (g_late) g_late();
        check("and then it loads", news(10), @"1");
        // WebKit's own two are played: it would ask the page.
        for (int i = 0; i < 2; i++) instead(WKWebView.class, i ? @selector(draggingUpdated:) : @selector(draggingEntered:), ^NSDragOperation(id on, id drag) { (void)on, (void)drag; return NSDragOperationCopy; });
        for (int behind = 0; behind < 2; behind++) {
            g_behind = behind;
            id<NSDraggingInfo> drag = nil;
            check(behind ? "and none behind a dialog" : "a page may take a drag", [NSString stringWithFormat:@"%lu %lu", [page draggingEntered:drag], [page draggingUpdated:drag]], behind ? @"0 0" : @"1 1");
        }
        shell_page_keep(1, NULL, 0);

        // WebKit's switch is on, if there is one, and it tells what its rules stop. It does that only of a page with a store of its own, here in a folder that goes again.
        SEL make = @selector(initWithFrame:configuration:), tells = @selector(_setShouldSendConsoleLogsToUIProcessForTesting:);
        id lookup = nil;
        for (id one in [WKPreferences _features]) if ([[one valueForKey:@"key"] isEqual:@"LinkDNSPrefetchEnabled"]) lookup = one;
        if (![WKWebViewConfiguration instancesRespondToSelector:tells]) printf("     this macOS doesn't tell what a rule stops: not looked at\n");
        else {
            WKWebsiteDataStore *store = [[WKWebsiteDataStore alloc] _initWithConfiguration:[[NSClassFromString(@"_WKWebsiteDataStoreConfiguration") alloc] initWithDirectory:folder]];
            g_listener = [Listener new];
            __block IMP make_it = instead(WKWebView.class, make, ^id(id view, CGRect frame, WKWebViewConfiguration *configuration) {
                configuration.websiteDataStore = store;
                [configuration _setShouldSendConsoleLogsToUIProcessForTesting:YES];
                if (lookup) [configuration.preferences _setEnabled:YES forFeature:lookup];
                WKWebView *made = ((id (*)(id, SEL, CGRect, WKWebViewConfiguration *))make_it)(view, make, frame, configuration);
                made.UIDelegate = g_listener;
                return made;
            });
            SEL add = @selector(addContentRuleList:);
            __block IMP add_it = instead(WKUserContentController.class, add, ^(id to, WKContentRuleList *list) {
                if (g_has_rule) ((void (*)(id, SEL, WKContentRuleList *))add_it)(to, add, list);
            });
            for (int turn = 0; turn < 2; turn++) {
                g_has_rule = turn == 0, g_listener.stopped = 0;
                page = show(@"<link rel=dns-prefetch href='http://made-up.localhost'>");
                NSString *loaded = news(10);
                wait_for(0.5);
                check(g_has_rule ? "a page looks nothing up ahead of a click: its rule alone stops it" : "nothing else stops it here", [NSString stringWithFormat:@"%@, stopped %d", loaded, g_listener.stopped], g_has_rule ? @"1, stopped 1" : @"1, stopped 0");
                shell_page_keep(1, NULL, 0);
            }
        }
        [NSFileManager.defaultManager removeItemAtURL:folder error:nil];
    }
    if (g_failed) printf("%d failed\n", g_failed);
    return g_failed > 0;
}
