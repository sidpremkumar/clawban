// Home's clear-to-calm dissolution (`shell_home_clear` in shell/native/recess.m): departing split panes or narrow cards dissolve with a
// radial focal pulse, pass clicks through, stay invisible to VoiceOver, cancel cleanly, respect live resize and Reduce Motion, and leave
// nothing behind at rest. No window is shown. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_start(void), shell_watch(uint64_t), shell_tints(const float *parts, size_t count);

enum { HOST = 1, WIDE = 800, HIGH = 600 };
static int g_failed;
static void see(bool ok, NSString *what, NSString *is) { g_failed += !ok, printf("%s %s%s\n", ok ? "ok  " : "FAIL", what.UTF8String, ok ? "" : [@": " stringByAppendingString:is ?: @"nothing"].UTF8String); }
static void run(double seconds) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false); }

static NSArray<NSView *> *clear_views(void) {
    return [g_win.contentView.subviews filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSView *v, id no) { (void)no; return [v isKindOfClass:NSClassFromString(@"ShellClear")]; }]];
}
static int moving(CALayer *layer) {
    int many = (int)layer.animationKeys.count;
    for (CALayer *one in layer.sublayers) many += moving(one);
    return many;
}
static bool rests(void) { return clear_views().count == 0 && moving(g_win.contentView.layer) == 0; }
static bool settles(void) {
    for (double end = CACurrentMediaTime() + 20; !rests() && CACurrentMediaTime() < end;) run(0.004);
    return rests();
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

        // Narrow card dissolution settles cleanly to zero views and zero running animations at rest.
        static const ClearPart CARD_PARTS[] = {
            { 40, 100, 560, 120, 10, 3 },
            { 40, 232, 560, 120, 10, 3 },
        };
        shell_home_clear(HOST, 1, CARD_PARTS, 2, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 1 && clear_views().firstObject.layer.sublayers.count == 4, @"narrow clear adds 2 focal pulse layers + 2 card ghosts", @"unexpected layer count");
        see(settles(), @"clear overlay removes itself and rests at zero animations", @"still active");

        // Live resize and Reduce Motion suppress clear overlay.
        sized = YES;
        shell_home_clear(HOST, 1, SPLIT_PARTS, 3, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 0, @"live resize skips clear overlay", @"present");
        sized = NO, calm = YES;
        shell_home_clear(HOST, 1, SPLIT_PARTS, 3, 210, 140, 1, 1, 1, 1, 1), [CATransaction flush];
        see(clear_views().count == 0, @"Reduce Motion skips clear overlay", @"present");
        calm = NO;
    }
    return g_failed ? 1 : 0;
}
