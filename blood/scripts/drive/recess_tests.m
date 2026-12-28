// Home's lines as "Caught up" is pressed and taken back (shell/native/recess.m): a backing sinks by 2 points in 135 ms or comes up again in
// 145 ms, cut off to the pieces of its line that nothing lies on. It takes no clicks, and nothing of it is left at rest.
// No window is shown. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_start(void), shell_watch(uint64_t), shell_tints(const float *parts, size_t count);

enum { HOST = 1, WIDE = 800, HIGH = 600, SINKS = 0, LIFTS = 1, FACE = 1 };
static int g_failed, g_late;
static void see(bool ok, NSString *what, NSString *is) { g_failed += !ok, printf("%s %s%s\n", ok ? "ok  " : "FAIL", what.UTF8String, ok ? "" : [@": " stringByAppendingString:is ?: @"nothing"].UTF8String); }
// Not a fault of the shell: box_tests.sh then ends with 75 and check.sh runs it again, alone.
static void busy(NSString *what) { g_late++, printf("late %s: this Mac was too busy to look\n", what.UTF8String); }
static void run(double seconds) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false); }

// Two lines: all of the first shows, and of the second only what is left and right of something that lies on it.
static const RecessAt ROWS[] = {
    { 40, 100, 720, 80, 40, 100, 720, 80, 8 },
    { 40, 190, 720, 32, 40, 190, 200, 32, 6 },
    { 40, 190, 720, 32, 500, 190, 260, 32, 6 },
};
static void go(uint64_t lifts, size_t many) { shell_recess(HOST, lifts, ROWS, many, FACE), [CATransaction flush]; }

static NSArray<NSView *> *views(void) {
    return [g_win.contentView.subviews filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSView *v, id no) { (void)no; return [v isKindOfClass:NSClassFromString(@"ShellRecess")]; }]];
}
static NSArray<NSView *> *clear_views(void) {
    return [g_win.contentView.subviews filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSView *v, id no) { (void)no; return [v isKindOfClass:NSClassFromString(@"ShellClear")]; }]];
}
static NSView *view(void) { return views().firstObject; }
static CALayer *part(NSUInteger i) { NSArray *all = view().layer.sublayers; return i < all.count ? all[i] : nil; }
static CALayer *backing(NSUInteger i) { return part(i).sublayers.firstObject; }
static CALayer *now(NSUInteger i) { return backing(i).presentationLayer ?: backing(i); }
static CAAnimation *moves(NSUInteger i) { return [backing(i) animationForKey:@"fly"]; }
static int moving(CALayer *layer) {
    int many = (int)layer.animationKeys.count;
    for (CALayer *one in layer.sublayers) many += moving(one);
    return many;
}
static bool rests(void) { return views().count == 0 && moving(g_win.contentView.layer) == 0; }
static bool settles(void) {
    for (double end = CACurrentMediaTime() + 20; !rests() && CACurrentMediaTime() < end;) run(0.004);
    return rests();
}
static NSString *said(void) { return [NSString stringWithFormat:@"%lu views, %@, seen %.2f lower at %.2f", views().count, moves(0), now(0).frame.origin.y, now(0).opacity]; }

#include "still.h"
// Whether the motion began when the clock stood still: else this program can't step through it.
static bool held(void) { return moves(0) && fabs(moves(0).beginTime - STILL_AT) < 0.001; }

// What is seen of a backing on its way, at 14 moments of its 135 ms by the test's own clock: how far down it is and how strong, in steps.
// Says whether it could look at each of them.
static bool watch(int *steps, bool *lower, bool *paler, double *first, double *last) {
    double y = -1, light = -1;
    *steps = 0, *lower = *paler = true, *first = -1;
    for (int i = 0; i < 14; i++) {
        if (!at(i * 0.01)) return false;
        if (!moves(0) || !backing(0).presentationLayer) continue;
        double is = now(0).frame.origin.y, much = now(0).opacity;
        if (*first < 0) *first = is; else *steps += is != y && much < light, *lower &= is >= y - 0.001, *paler &= much <= light + 0.001;
        y = is, light = much;
    }
    *last = y;
    return true;
}

int main(void) {
    @autoreleasepool {
        shell_start();
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        __block BOOL calm = NO, sized = NO;
        method_setImplementation(class_getInstanceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion)), imp_implementationWithBlock(^BOOL(id me) { (void)me; return calm; }));
        method_setImplementation(class_getInstanceMethod(NSWindow.class, @selector(inLiveResize)), imp_implementationWithBlock(^BOOL(id me) { (void)me; return sized; }));
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, WIDE, HIGH) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        g_win.releasedWhenClosed = NO, g_win.contentView.wantsLayer = YES;
        shell_watch(HOST);
        shell_tints((float[8]){ [4] = 1, [7] = 1 }, 8);

        at(0), go(SINKS, 3);
        see(views().count == 1 && view().layer.sublayers.count == 3, @"one view has a layer for each piece", said());
        see(moves(0).duration == 0.135 && moves(1).duration == 0.135 && moves(2).duration == 0.135, @"caught up, all of them sink in 135 ms", said());
        CGPoint off = [view().layer convertPoint:CGPointZero fromLayer:part(0)];
        see(off.x == 40 && off.y == 100 && NSEqualSizes(part(0).bounds.size, NSMakeSize(720, 80)) && part(0).masksToBounds, @"a line's backing stands where the line was and is cut off there", said());
        see(part(2).masksToBounds && part(2).frame.origin.x == 500 && part(2).bounds.size.width == 260 && backing(2).bounds.size.width == 720 && backing(2).frame.origin.x == -460,
            @"of one that something lies on only the rest shows, and that isn't squeezed", NSStringFromRect(backing(2).frame));
        see(![g_win.contentView hitTest:NSMakePoint(100, HIGH - 120)] || ![[g_win.contentView hitTest:NSMakePoint(100, HIGH - 120)] isDescendantOf:view()], @"a click goes through it", @"it doesn't");
        see(!view().accessibilityElement && view().accessibilityChildren.count == 0, @"and VoiceOver says nothing of it", @"it does");
        int steps;
        bool lower, paler;
        double first, last;
        if (!held()) busy([@"it goes down by 2 points and gets paler on the way, as it didn't begin when the clock stood still: " stringByAppendingString:said()]);
        else if (!watch(&steps, &lower, &paler, &first, &last)) busy(@"it goes down by 2 points and gets paler on the way, as what is seen didn't take the test's time");
        else {
            see(steps >= 3 && lower && paler && first >= 0 && first < 1.2 && last <= 2 && last > 1.5, @"it goes down by 2 points and gets paler on the way", [NSString stringWithFormat:@"%d steps from %.2f to %.2f, lower %d, paler %d", steps, first, last, lower, paler]);
            // At 130 of its 135 ms it is still there: it doesn't end before its time.
            see(views().count == 1 && moves(0), @"it is there until its time is up", said());
        }
        let_go();
        see(settles(), @"and nothing of it is left then", said());

        at(0), go(LIFTS, 1);
        see(moves(0).duration == 0.145 && backing(0).frame.origin.y == 0, @"taken back, it comes up in 145 ms", said());
        if (!held()) busy([@"from 2 points lower, as it didn't begin when the clock stood still: " stringByAppendingString:said()]);
        else {
            bool looked = at(0);
            double from = now(0).frame.origin.y;
            looked &= at(0.02);
            double on = now(0).frame.origin.y;
            if (!looked) busy(@"from 2 points lower, as what is seen didn't take the test's time");
            else see(fabs(from - 2) < 0.01 && on > 0 && on < 2, @"from 2 points lower", [NSString stringWithFormat:@"%.2f lower at first, %.2f after 20 ms; %@", from, on, said()]);
        }
        // Blood has the words there already, so only the edge of a line that comes up may be drawn on.
        CALayer *lies = backing(0);
        bool clear = !lies.backgroundColor || CGColorGetAlpha(lies.backgroundColor) == 0;
        for (CALayer *one in lies.sublayers) clear &= NSMaxY(one.frame) <= 6 || NSMinY(one.frame) >= 74;
        see(clear, @"and nothing lies on its words", lies.sublayers.description);
        let_go();
        see(settles(), @"it rests too", said());

        int ran = 0;
        for (int i = 0; i < 40; i++) go(i % 2, 3), ran += views().count == 1 && moves(0).duration == (i % 2 ? 0.145 : 0.135), run(0.01);
        see(ran == 40, @"40 quick turns leave only the last one", @(ran).stringValue);
        see(settles(), @"and rest at the end", said());

        go(SINKS, 3), run(0.02), go(SINKS, 0);
        see(rests(), @"told of no line, it ends at once", said());
        go(SINKS, 0);
        see(rests(), @"and nothing begins without one", said());

        NSMutableArray *looks = [NSMutableArray new];
        for (NSAppearanceName name in @[NSAppearanceNameDarkAqua, NSAppearanceNameAqua]) {
            g_win.appearance = [NSAppearance appearanceNamed:name], run(0.02), go(SINKS, 1);
            CAGradientLayer *lip = (CAGradientLayer *)backing(0).sublayers.firstObject;
            see([lip isKindOfClass:CAGradientLayer.class] && lip.colors.count == 2 && NSMinY(lip.frame) == 0 && NSHeight(lip.frame) <= 6, @"its upper edge lies in the shade of what is above", backing(0).sublayers.description);
            if (lip) [looks addObject:[NSColor colorWithCGColor:(CGColorRef)[lip colors].firstObject]];
            settles();
        }
        see(looks.count == 2 && [looks[0] alphaComponent] > [looks[1] alphaComponent] && [looks[0] redComponent] < [looks[1] redComponent], @"dark in the dark, and a pale gray in light", looks.description);

        sized = YES, go(SINKS, 3);
        see(rests(), @"while the window changes its size nothing moves", said());
        sized = NO, calm = YES, go(SINKS, 3);
        bool still = rests();
        go(LIFTS, 3);
        see(still && rests(), @"nor with Reduce Motion", said());
        calm = NO, run(0.05);
        see(rests(), @"and none of it waits until later", said());

        // Home's clear-to-calm dissolution and caught-up horizon sweep (`shell_home_clear`).
        static const ClearPart SPLIT_PARTS[] = {
            { 0, 56, 320, 544, 0, 0 },
            { 320, 56, 1, 544, 0, 1 },
            { 321, 56, 479, 544, 0, 2 },
        };
        shell_home_clear(HOST, 1, SPLIT_PARTS, 3, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        NSView *cv = clear_views().firstObject;
        see(clear_views().count == 1 && cv.layer.sublayers.count == 5, @"split-pane clear adds 2 focal pulse layers + queue, divider, and desk ghosts", [NSString stringWithFormat:@"%lu views, %lu layers", clear_views().count, cv.layer.sublayers.count]);
        see(![g_win.contentView hitTest:NSMakePoint(200, 200)] || ![[g_win.contentView hitTest:NSMakePoint(200, 200)] isDescendantOf:cv], @"clear overlay passes clicks through", @"it didn't");
        see(!cv.accessibilityElement, @"clear overlay is invisible to VoiceOver", @"it wasn't");
        // Cancel immediately with kind = 0.
        shell_home_clear(HOST, 0, NULL, 0, 0, 0, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 0, @"cancel removes clear overlay immediately", @"still present");

        // Caught-up horizon sweep mode (kind = 2).
        static const ClearPart SWEEP_PART[] = { { 0, 56, 800, 544, 0, 4 } };
        shell_home_clear(HOST, 2, SWEEP_PART, 1, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 1 && clear_views().firstObject.layer.sublayers.count == 3, @"caught-up sweep adds focal pulse + clipped sweep ribbon", @"unexpected layer count");
        shell_home_clear(HOST, 0, NULL, 0, 0, 0, 1, 1, 1, 1, 1), [CATransaction flush];

        // Live resize and Reduce Motion suppress clear overlay.
        sized = YES;
        shell_home_clear(HOST, 1, SPLIT_PARTS, 3, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 0, @"live resize skips clear overlay", @"present");
        sized = NO, calm = YES;
        shell_home_clear(HOST, 1, SPLIT_PARTS, 3, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 0, @"Reduce Motion skips clear overlay", @"present");
        calm = NO;
    }
    return g_failed ? 1 : g_late ? 75 : 0;
}
