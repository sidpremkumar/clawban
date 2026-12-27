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
    for (double end = CACurrentMediaTime() + 2; !rests() && CACurrentMediaTime() < end;) run(0.004);
    return rests();
}
static NSString *said(void) { return [NSString stringWithFormat:@"%lu views, %@, seen %.2f lower at %.2f", views().count, moves(0), now(0).frame.origin.y, now(0).opacity]; }

// How long a motion is begun again because this program got to look too late. After that the test says that it was late, not that it is well.
static const double PATIENCE = 60;

// What is seen of a backing on its way since `from`: how far down it is and how strong, in steps. Says whether this program got to look at
// its beginning, on the way and near its end, by the clock and whatever it saw: a motion that is missing is seen in time too.
static bool watch(double from, int *steps, bool *lower, bool *paler, double *first, double *last) {
    double y = -1, light = -1, at = 0, soonest = 0, latest = 0;
    int looks = 0;
    *steps = 0, *lower = *paler = true, *first = -1;
    // Until the window server has it, Core Animation only guesses when it began.
    run(0.02);
    while (view() || at < 0.12) {
        if (moves(0) && backing(0).presentationLayer) {
            double is = now(0).frame.origin.y, much = now(0).opacity;
            if (*first < 0) *first = is; else *steps += is != y && much < light, *lower &= is >= y - 0.001, *paler &= much <= light + 0.001;
            y = is, light = much;
        }
        at = CACurrentMediaTime() - from;
        if (!looks++) soonest = at;
        if (at < 0.12) latest = at;
        run(0.004);
    }
    *last = y;
    return soonest < 0.05 && latest > 0.09 && looks > 5;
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

        double began = CACurrentMediaTime();
        go(SINKS, 3);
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
        bool in_time = watch(began, &steps, &lower, &paler, &first, &last);
        // A busy Mac may leave this program no time to look while it moves, or let it look only when it is far down or at rest.
        for (double end = CACurrentMediaTime() + PATIENCE; !in_time && lower && paler && CACurrentMediaTime() < end;) {
            double from = CACurrentMediaTime();
            go(SINKS, 3), in_time = watch(from, &steps, &lower, &paler, &first, &last);
        }
        if (!in_time && lower && paler) busy(@"it goes down by 2 points and gets paler on the way");
        else see(steps >= 3 && lower && paler && first >= 0 && first < 1.2 && last <= 2 && last > 1.5, @"it goes down by 2 points and gets paler on the way", [NSString stringWithFormat:@"%d steps from %.2f to %.2f, lower %d, paler %d", steps, first, last, lower, paler]);
        see(rests() && CACurrentMediaTime() - began > 0.13, @"and nothing of it is left then", said());

        go(LIFTS, 1);
        see(moves(0).duration == 0.145 && backing(0).frame.origin.y == 0, @"taken back, it comes up in 145 ms", said());
        bool below = false, looked = false;
        NSString *seen = nil;
        for (double end = CACurrentMediaTime() + PATIENCE; !looked && CACurrentMediaTime() < end;) {
            double from = CACurrentMediaTime();
            go(LIFTS, 1), run(0.02), below = now(0).frame.origin.y > 0 && now(0).frame.origin.y <= 2, seen = said();
            looked = CACurrentMediaTime() - from < 0.1;
        }
        if (!looked) busy(@"from 2 points lower");
        else see(below, @"from 2 points lower", seen);
        // Blood has the words there already, so only the edge of a line that comes up may be drawn on.
        CALayer *lies = backing(0);
        bool clear = !lies.backgroundColor || CGColorGetAlpha(lies.backgroundColor) == 0;
        for (CALayer *one in lies.sublayers) clear &= NSMaxY(one.frame) <= 6 || NSMinY(one.frame) >= 74;
        see(clear, @"and nothing lies on its words", lies.sublayers.description);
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
    }
    return g_failed ? 1 : g_late ? 75 : 0;
}
