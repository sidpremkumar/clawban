// Compare uncovers a World's page from beneath the pane beside it (shell/native/slots.m): only a mask and a thin shadow move, the page has
// its place and its size at once, and nothing of either is left at rest. The pages are real ones, and one of them answers late.
// No window is shown. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_start(void), shell_watch(uint64_t);

enum { HOST = 1, WIDE = 1440, HIGH = 900, TOP = 90, GAP = 6, MOST = 3, STILL = 0, LEFT = 1, RIGHT = 2 };
static int g_failed, g_late;
static void see(bool ok, NSString *what, NSString *is) { g_failed += !ok, printf("%s %s%s\n", ok ? "ok  " : "FAIL", what.UTF8String, ok ? "" : [@": " stringByAppendingString:is ?: @"nothing"].UTF8String); }
// Not a fault of the shell: box_tests.sh then ends with 75 and check.sh runs it again, alone.
static void busy(NSString *what) { g_late++, printf("late %s: this Mac was too busy to look\n", what.UTF8String); }
static void run(double seconds) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false); }
static bool until(double seconds, bool (^so)(void)) {
    for (double end = CACurrentMediaTime() + seconds; !so() && CACurrentMediaTime() < end;) run(0.004);
    return so();
}

// The panes of `many` Worlds beside each other in one frame, as the loop lays them.
static NSRect pane(int i, int many, double wide) { double w = (wide - GAP * (many - 1)) / many; return NSMakeRect(i * (w + GAP), TOP, w, HIGH - TOP); }
static void lay(int many, double wide) {
    SlotAt at[MOST] = { 0 };
    for (int i = 0; i < many; i++) {
        NSRect to = pane(i, many, wide);
        at[i] = (SlotAt){ .slot = (uint32_t)i + 1, .shown = 1, .light = 1, .x = (float)NSMinX(to), .y = (float)NSMinY(to), .w = (float)NSWidth(to), .h = (float)NSHeight(to) };
    }
    shell_slots_place(HOST, at, (size_t)many), [CATransaction flush];
}
static WKWebView *g_pages[MOST];
static void put(int many, const uint64_t *edges) {
    for (int i = 0; i < many; i++) shell_slot_put(HOST, (uint32_t)i + 1, g_pages[i]), shell_slot_uncover(HOST, (uint32_t)i + 1, edges[i]);
}
static void close_all(int many) { for (int i = 0; i < many; i++) shell_slot_put(HOST, (uint32_t)i + 1, nil); }

static CALayer *mask(int i) { return g_pages[i].layer.mask; }
static NSRect shows(int i) { CALayer *m = mask(i); return m ? (m.presentationLayer ?: m).frame : g_pages[i].bounds; }
static CAAnimation *moves(int i) { return [mask(i) animationForKey:@"fly"]; }
static NSView *seam(int i) { return g_pages[i].superview.subviews.count > 1 ? g_pages[i].superview.subviews.lastObject : nil; }
static CALayer *shade(int i) { CALayer *s = seam(i).layer.sublayers.firstObject; return s.presentationLayer ?: s; }
static bool rests(int i) { return !mask(i) && !seam(i) && !g_pages[i].layer.animationKeys.count && !g_pages[i].superview.layer.animationKeys.count; }
static bool all_rest(int many) { for (int i = 0; i < many; i++) if (!rests(i)) return false; return true; }
// The page itself is flat, whole and in its place, however much of it shows.
static bool flat(int i, int many, double wide) {
    NSSize is = g_pages[i].frame.size, to = pane(i, many, wide).size;
    CALayer *now = g_pages[i].layer.presentationLayer ?: g_pages[i].layer;
    return fabs(is.width - to.width) < 0.01 && fabs(is.height - to.height) < 0.01 && NSEqualPoints(g_pages[i].frame.origin, NSZeroPoint)
        && CATransform3DIsIdentity(now.transform) && CATransform3DIsIdentity(g_pages[i].superview.layer.transform) && fabs(now.bounds.size.width - to.width) < 0.01;
}
static NSString *said(int i) { return [NSString stringWithFormat:@"shows %@, %@, %@", NSStringFromRect(shows(i)), moves(i), g_pages[i].superview.subviews]; }

// The test's own clock: the window's layers stand still from before an uncovering begins, so it begins at that moment and is looked at where
// the test says, however few frames a busy Mac gives this program. `let_go` gives them the real time again, and it ends.
static const double STILL_AT = 1000;
// Up to this long in real time, for what is seen to take the clock's new time, and for what is left to be gone once it goes on.
static const double REST = 20;
static CALayer *root(void) { return g_win.contentView.layer; }
// Whether what is seen took that time: on a busy Mac that may come late, and after REST this program couldn't look.
static bool at(double seconds) {
    double want = STILL_AT + seconds;
    [CATransaction begin], [CATransaction setDisableActions:YES], root().speed = 0, root().timeOffset = want, [CATransaction commit], [CATransaction flush];
    for (double end = CACurrentMediaTime() + REST; CACurrentMediaTime() < end;) {
        run(0.001);
        CALayer *seen = root().presentationLayer;
        if (seen && seen.speed == 0 && fabs(seen.timeOffset - want) < 1e-6) return true;
    }
    return false;
}
static void let_go(void) { [CATransaction begin], [CATransaction setDisableActions:YES], root().speed = 1, root().timeOffset = 0, [CATransaction commit], [CATransaction flush]; }
// Whether the uncovering of page I began when the clock stood still: else this program can't step through it.
static bool still(int i) { return moves(i) && fabs(moves(i).beginTime - STILL_AT) < 0.001; }

// Answers "slow:" only once it is told to, as a World whose server still starts.
@interface Slow : NSObject <WKURLSchemeHandler>
@property id<WKURLSchemeTask> asked;
@end
@implementation Slow
- (void)webView:(WKWebView *)w startURLSchemeTask:(id<WKURLSchemeTask>)task { (void)w, self.asked = task; }
- (void)webView:(WKWebView *)w stopURLSchemeTask:(id<WKURLSchemeTask>)task { (void)w, (void)task, self.asked = nil; }
- (void)answer {
    [self.asked didReceiveResponse:[[NSURLResponse alloc] initWithURL:self.asked.request.URL MIMEType:@"text/html" expectedContentLength:-1 textEncodingName:@"utf-8"]];
    [self.asked didReceiveData:[@"<title>base</title>" dataUsingEncoding:NSUTF8StringEncoding]], [self.asked didFinish];
}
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
        Slow *slow = [Slow new];
        for (int i = 0; i < MOST; i++) {
            WKWebViewConfiguration *how = [WKWebViewConfiguration new];
            [how setURLSchemeHandler:slow forURLScheme:@"slow"];
            g_pages[i] = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 100, 100) configuration:how];
            if (i) [g_pages[i] loadHTMLString:@"<title>fix</title>" baseURL:nil];
        }
        until(20, ^bool { return [g_pages[1].title isEqual:@"fix"] && [g_pages[2].title isEqual:@"fix"]; });

        // base | fix: the World that was on the canvas stays, and base comes from beneath it, though its server hasn't answered.
        [g_pages[0] loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:@"slow://base/"]]];
        const uint64_t two[] = { RIGHT, STILL }, three[] = { RIGHT, STILL, LEFT };
        at(0), put(2, two), lay(2, WIDE);
        see(moves(0).duration == 0.175, @"base uncovers in 175 ms", said(0));
        see(rests(1), @"the World that was there already doesn't move", said(1));
        see(flat(0, 2, WIDE) && flat(1, 2, WIDE), @"both pages are flat and have their place and size at once", said(0));
        double full = NSWidth(pane(0, 2, WIDE)), last = 0, thick = 4.01;
        int steps = 0;
        bool held = true, grew = true, thinned = true, looked = still(0);
        // At 18 moments of its 175 ms by the test's own clock.
        for (int i = 0; looked && i < 18; i++) {
            if (!(looked = at(i * 0.01))) break;
            NSRect is = shows(0);
            if (mask(0).presentationLayer && NSWidth(is) < full - 1) {
                steps += NSWidth(is) > last, held &= fabs(NSMaxX(is) - full) < 0.5, grew &= NSWidth(is) >= last - 0.01, last = NSWidth(is);
                double now = shade(0).bounds.size.width;
                thinned &= now <= thick + 0.01 && now >= 0.99, thick = now;
            }
            held &= flat(0, 2, WIDE);
        }
        if (!looked) busy([@"what shows of it grows from the divider, and its shadow thins, as it didn't begin when the clock stood still or what is seen didn't take the test's time: " stringByAppendingString:said(0)]);
        else {
            see(steps >= 3 && held && grew, @"what shows of it grows from the divider, which stays where it is", [NSString stringWithFormat:@"%d steps, held %d, grew %d", steps, held, grew]);
            see(thinned && thick < 2, @"its shadow there goes from 4 pt to a hairline", @(thick).stringValue);
            // At 170 of its 175 ms it is still there: it doesn't end before its time.
            see(moves(0) && seam(0), @"it is there until its time is up", said(0));
        }
        let_go();
        see(until(REST, ^bool { return rests(0); }), @"nothing of either is left then", said(0));
        until(10, ^bool { return slow.asked != nil; });
        see(g_pages[0].loading && slow.asked, @"base still loads after that, as its server hasn't answered", g_pages[0].title);
        [slow answer];
        see(until(10, ^bool { return [g_pages[0].title isEqual:@"base"]; }) && rests(0), @"and comes up in its place without another uncovering", said(0));

        // Three Worlds: both seams open in the same frame, away from the one in the middle.
        // They are looked at 30 ms into their 175, by the test's own clock.
        bool both = false, away = false, own = false, quiet = false, follows = false;
        NSString *ways = nil, *shadow = nil, *after = nil;
        close_all(3), lay(0, WIDE);
        at(0), put(3, three), lay(3, WIDE);
        if ((looked = still(0) && at(0.03))) {
            double left = NSWidth(shows(0)), right = NSWidth(shows(2));
            both = moves(0) && moves(2) && rests(1) && moves(0).beginTime == moves(2).beginTime;
            away = fabs(left - right) < 1 && fabs(NSMaxX(shows(0)) - NSWidth(g_pages[0].bounds)) < 0.5 && fabs(NSMinX(shows(2))) < 0.5;
            own = NSMinX(seam(2).frame) == 0 && fabs(NSMaxX(seam(0).frame) - NSWidth(g_pages[0].frame)) < 0.01;
            quiet = ![seam(0) hitTest:NSMakePoint(NSMaxX(seam(0).frame) - 1, 200)] && !seam(0).accessibilityElement;
            ways = [said(0) stringByAppendingString:said(2)], shadow = seam(2).description;
            lay(3, WIDE - 90);
            follows = moves(0) && flat(0, 3, WIDE - 90) && fabs(mask(0).bounds.size.width - NSWidth(g_pages[0].bounds)) < 0.01 && fabs(NSMaxX(seam(0).frame) - NSWidth(g_pages[0].frame)) < 0.01;
            after = said(0);
        }
        if (!looked) busy([@"with three Worlds both seams open together, as they didn't begin when the clock stood still or what is seen didn't take the test's time: " stringByAppendingString:said(0)]); else {
            see(both, @"with three Worlds both seams open together", ways);
            see(away, @"each away from the World between them", ways);
            see(own, @"and each shadow lies at its own divider", shadow);
            see(quiet, @"which takes no clicks and says nothing", @"it does");
            see(follows, @"another size of the window on the way is followed at once", after);
        }
        let_go();
        see(until(REST, ^bool { return all_rest(3); }), @"three Worlds rest too", said(2));

        // Shift Command M again and again: each time it starts anew, and nothing of the last one stays.
        int ran = 0;
        for (int i = 0; i < 20; i++) {
            close_all(3), lay(0, WIDE);
            ran += all_rest(3);
            put(3, three), lay(3, WIDE), ran += moves(0) && moves(2) && g_pages[0].superview.subviews.count == 2;
            run(0.02);
        }
        see(ran == 40, @"20 times closed and opened on the way starts anew each time, with one shadow", @(ran).stringValue);
        see(until(REST, ^bool { return all_rest(3); }) && flat(0, 3, WIDE), @"and rests at the end", said(0));

        // Looked at 20 ms into its 175, by the test's own clock.
        at(0), put(3, three);
        looked = at(0.02);
        bool uncovers = moves(0) && moves(2);
        if (looked) see(uncovers, @"a pane that is there already uncovers without another frame", said(0)); else busy(@"a pane that is there already uncovers");
        let_go();
        lay(0, WIDE);
        see(all_rest(3) && g_pages[0].superview.hidden, @"it ends when Workshop goes", said(0));
        lay(3, WIDE);
        see(all_rest(3), @"and what comes back later is simply there", said(0));
        shell_slot_uncover(HOST, 1, RIGHT), run(0.02);
        [NSApp postEvent:[NSEvent mouseEventWithType:NSEventTypeLeftMouseDown location:NSMakePoint(20, 400) modifierFlags:0 timestamp:0 windowNumber:g_win.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1] atStart:YES];
        [NSApp nextEventMatchingMask:NSEventMaskLeftMouseDown untilDate:nil inMode:NSDefaultRunLoopMode dequeue:YES];
        NSView *hit = [g_pages[0].superview hitTest:NSMakePoint(20, 400)];
        see([hit isDescendantOf:g_pages[0]] && rests(0), @"a click in it shows all of it at once", said(0));

        calm = YES;
        close_all(3), lay(0, WIDE), put(3, three), lay(3, WIDE);
        see(all_rest(3) && flat(0, 3, WIDE) && flat(2, 3, WIDE), @"with Reduce Motion it is there at once, in the same places", said(0));
        shell_slot_uncover(HOST, 1, RIGHT);
        see(rests(0), @"and stays so", said(0));
        calm = NO, run(0.05), lay(3, WIDE);
        see(all_rest(3), @"none of it waits until later", said(0));
    }
    return g_failed ? 1 : g_late ? 75 : 0;
}
