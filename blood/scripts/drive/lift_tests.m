// "Try it" grows from its place on the page to the whole window and goes back there (shell/native/slots.m): it starts from where it is
// seen, its size is the last one at once, and nothing of it is left when it is there. The page in it is a real one, which counts how often
// it was loaded. No window is shown. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_start(void), shell_watch(uint64_t);

enum { HOST = 1, STAGE = 1, WIDE = 1440, HIGH = 900 };
static const NSRect INLINE = { { 760, 180 }, { 620, 380 } }, WHOLE = { { 0, 52 }, { WIDE, HIGH - 52 } };
static const NSRect SCROLLED = { { 760, -100 }, { 620, 380 } }, PART = { { 760, 52 }, { 620, 228 } };
static int g_failed;
static void see(bool ok, NSString *what, NSString *is) { g_failed += !ok, printf("%s %s%s\n", ok ? "ok  " : "FAIL", what.UTF8String, ok ? "" : [@": " stringByAppendingString:is].UTF8String); }
static void run(double seconds) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false); }
static bool until(double seconds, bool (^so)(void)) {
    for (double end = CACurrentMediaTime() + seconds; !so() && CACurrentMediaTime() < end;) run(0.005);
    return so();
}

// As the loop does: what the frame has, and all of it in one transaction.
static void lay(NSRect to, NSRect clip) {
    SlotAt at = { .slot = STAGE, .shown = 1, .light = 1, .x = (float)NSMinX(to), .y = (float)NSMinY(to), .w = (float)NSWidth(to), .h = (float)NSHeight(to),
        .clip_x = (float)NSMinX(clip), .clip_y = (float)NSMinY(clip), .clip_w = (float)NSWidth(clip), .clip_h = (float)NSHeight(clip) };
    shell_slots_place(HOST, &at, 1), [CATransaction flush];
}
static void fly(NSRect to, bool grows) { shell_slot_fly(HOST, STAGE, grows), lay(to, NSZeroRect); }

static NSView *box_of(NSView *page) { return page.superview; }
static CALayer *seen(NSView *view) { return view.layer.presentationLayer ?: view.layer; }
// From the window's top left, whichever way its layers count.
static NSRect down(CGRect at) { return box_of(g_win.contentView.subviews.lastObject.subviews.firstObject).superview.isFlipped ? at : NSMakeRect(NSMinX(at), HIGH - NSMaxY(at), NSWidth(at), NSHeight(at)); }
static NSRect where(NSView *page) { return down(seen(box_of(page)).frame); }
static bool near(NSRect a, NSRect b, double by) { return fabs(NSMinX(a) - NSMinX(b)) <= by && fabs(NSMinY(a) - NSMinY(b)) <= by && fabs(NSWidth(a) - NSWidth(b)) <= by && fabs(NSHeight(a) - NSHeight(b)) <= by; }
static bool between(NSRect at) { return NSWidth(at) > NSWidth(INLINE) + 2 && NSWidth(at) < WIDE - 2 && NSMinX(at) > 1 && NSMinX(at) < NSMinX(INLINE) - 1; }
static bool rests(NSView *page) { return !box_of(page).layer.animationKeys.count && !page.layer.animationKeys.count && !box_of(page).layer.backgroundColor && g_win.contentView.subviews.count == 1; }
static NSView *under(NSView *page) { return g_win.contentView.subviews.firstObject == box_of(page) ? nil : g_win.contentView.subviews.firstObject; }

static id asks(WKWebView *page, NSString *js) {
    __block id is = nil;
    __block bool done = false;
    [page evaluateJavaScript:js completionHandler:^(id found, NSError *no) { (void)no, is = found, done = true; }];
    until(5, ^bool { return done; });
    return is;
}

@interface Loads : NSObject <WKNavigationDelegate>
@property int many;
@end
@implementation Loads
- (void)webView:(WKWebView *)w didFinishNavigation:(WKNavigation *)n { (void)w, (void)n, self.many++; }
@end

int main(void) {
    @autoreleasepool {
        shell_start();
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        __block BOOL calm = NO;
        method_setImplementation(class_getInstanceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion)), imp_implementationWithBlock(^BOOL(id me) { (void)me; return calm; }));
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, WIDE, HIGH) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        g_win.releasedWhenClosed = NO, g_win.contentView.wantsLayer = YES;
        shell_watch(HOST);
        Loads *loads = [Loads new];
        WKWebView *page = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 100, 100)];
        page.navigationDelegate = loads;
        shell_slot_put(HOST, STAGE, page), lay(INLINE, NSZeroRect);
        [page loadHTMLString:@"<body style='height:4000px;margin:0'><input id=i style='position:fixed'><script>born = Math.random()</script>" baseURL:nil];
        until(20, ^bool { return loads.many > 0; });
        id born = asks(page, @"i.focus(); i.value = 'Take the left one, and'; scrollTo(0, 700); born");

        lay(NSOffsetRect(INLINE, 0, 8), NSZeroRect);
        see(rests(page) && near(where(page), NSOffsetRect(INLINE, 0, 8), 0.5), @"what only scrolls along with the page doesn't fly", NSStringFromRect(where(page)));
        lay(INLINE, NSZeroRect);

        double began = CACurrentMediaTime();
        fly(WHOLE, true);
        see(near(where(page), INLINE, 60), @"it leaves from exactly its place on the page", NSStringFromRect(where(page)));
        see(NSEqualSizes(page.frame.size, WHOLE.size) && NSEqualSizes(box_of(page).frame.size, WHOLE.size), @"its page has the last size at once", NSStringFromRect(page.frame));
        see([box_of(page).layer animationForKey:@"fly"].duration == 0.21, @"it grows in 210 ms", [box_of(page).layer animationForKey:@"fly"].description ?: @"no animation");
        see(until(0.2, ^bool { return between(where(page)); }), @"it is seen on its way", NSStringFromRect(where(page)));
        NSView *lift = under(page);
        see(lift && seen(lift).shadowOpacity > 0 && near(down(seen(lift).frame), where(page), 1), @"its shadow goes along under it", lift.description ?: @"there is none");
        see(![lift hitTest:NSMakePoint(700, 400)], @"which takes no clicks", @"it does");
        see(until(2, ^bool { return rests(page); }) && CACurrentMediaTime() - began > 0.15, @"nothing of it is left once it is there", g_win.contentView.subviews.description);
        see(near(where(page), WHOLE, 0.5), @"it has the whole window", NSStringFromRect(where(page)));

        fly(INLINE, false);
        see([box_of(page).layer animationForKey:@"fly"].duration == 0.155, @"it goes back in 155 ms", [box_of(page).layer animationForKey:@"fly"].description ?: @"no animation");
        see(NSEqualSizes(page.frame.size, INLINE.size), @"and its page has that size at once too", NSStringFromRect(page.frame));
        see(until(2, ^bool { return rests(page); }) && near(where(page), INLINE, 0.5), @"it is back in its place", NSStringFromRect(where(page)));

        // Each one turns the one before it round where that is seen, and none waits for another.
        double jump = 0;
        int flew = 0;
        for (int i = 0; i < 20; i++) {
            NSRect was = where(page);
            fly(i % 2 ? INLINE : WHOLE, i % 2 == 0);
            NSRect is = where(page);
            jump = MAX(jump, fabs(NSWidth(is) - NSWidth(was)));
            flew += [box_of(page).layer animationForKey:@"fly"] != nil && g_win.contentView.subviews.count == 2;
            run(0.05);
        }
        see(flew == 20 && jump < 200, @"10 times there and back at once go on from where it is seen, with one shadow", [NSString stringWithFormat:@"%d flew, a jump of %.0f", flew, jump]);
        see(until(2, ^bool { return rests(page); }) && near(where(page), INLINE, 0.5), @"and end where the last one goes", NSStringFromRect(where(page)));
        NSArray *is = asks(page, @"[born, i.value, scrollY, document.activeElement.id]");
        see(loads.many == 1 && [is isEqual:(@[born ?: @0, @"Take the left one, and", @700, @"i"])], @"the page was loaded once, and has its words, its focus and its place",
            [NSString stringWithFormat:@"%d loads, %@", loads.many, is]);

        // The task's page is scrolled, so that only a part of the app shows.
        lay(SCROLLED, PART), fly(WHOLE, true), until(2, ^bool { return rests(page); });
        shell_slot_fly(HOST, STAGE, false), lay(SCROLLED, PART);
        double off = NSMinY(seen(page).frame);
        see(off > -152 && near(where(page), WHOLE, 90), @"its page slides along to a place that is cut off", [NSString stringWithFormat:@"%.0f in %@", off, NSStringFromRect(where(page))]);
        until(2, ^bool { return rests(page); });
        see(near(where(page), PART, 0.5) && NSMinY(page.frame) == -152, @"and ends there", NSStringFromRect(page.frame));
        lay(INLINE, NSZeroRect);

        fly(WHOLE, true), run(0.05), lay(NSInsetRect(WHOLE, 20, 0), NSZeroRect);
        see(rests(page) && near(where(page), NSInsetRect(WHOLE, 20, 0), 0.5), @"another size of the window ends it at once", NSStringFromRect(where(page)));
        lay(INLINE, NSZeroRect), fly(WHOLE, true), run(0.05), lay(WHOLE, NSZeroRect);
        see(!rests(page), @"a frame that changes nothing about it doesn't", @"it ended");
        [NSApp postEvent:[NSEvent mouseEventWithType:NSEventTypeLeftMouseDown location:NSMakePoint(700, 400) modifierFlags:0 timestamp:0 windowNumber:g_win.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1] atStart:YES];
        [NSApp nextEventMatchingMask:NSEventMaskLeftMouseDown untilDate:nil inMode:NSDefaultRunLoopMode dequeue:YES];
        NSView *hit = [box_of(page) hitTest:NSMakePoint(700, 400)];
        see([hit isDescendantOf:page] && rests(page), @"a click in it ends it at once, and is where it is seen", hit.description);
        lay(INLINE, NSZeroRect), fly(WHOLE, true), run(0.05), shell_slots_place(HOST, NULL, 0);
        see(rests(page) && box_of(page).hidden, @"it ends when its page goes", g_win.contentView.subviews.description);
        fly(INLINE, false);
        see(rests(page) && near(where(page), INLINE, 0.5), @"what wasn't there comes without a flight", NSStringFromRect(where(page)));
        fly(WHOLE, true), run(0.05), shell_slot_put(HOST, STAGE, nil);
        see(g_win.contentView.subviews.count == 1, @"nothing stays when the app is closed on its way", g_win.contentView.subviews.description);
        shell_slot_put(HOST, STAGE, page), lay(INLINE, NSZeroRect);

        calm = YES;
        NSRect last[2];
        for (int i = 0; i < 2; i++) fly(i ? INLINE : WHOLE, !i), last[i] = where(page), g_failed += !rests(page);
        see(near(last[0], WHOLE, 0.5) && near(last[1], INLINE, 0.5) && rests(page), @"with Reduce Motion it is there at once, in the same places", NSStringFromRect(last[0]));
        see(loads.many == 1, @"all of that loaded the page once", @(loads.many).stringValue);
    }
    return g_failed > 0;
}
