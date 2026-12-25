// The box to write in is in its slot at the slot's size with its hint drawn, whichever of the two came first, on the
// page and in a dialog. And an app that stays behind does not come to the front. No window is shown.
// scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

void shell_start(void), shell_watch(uint64_t), shell_stay_back(uint64_t), shell_moving_run(uint64_t, uint64_t);
void shell_composer_open(uint64_t, uint32_t), shell_composer_name(uint64_t, uint32_t, const uint8_t *, size_t, const uint8_t *, size_t);

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

static int moving(NSView *view) {
    int n = 0;
    for (CALayer *layer in view.layer.sublayers) n += layer.animationKeys.count > 0;
    for (NSView *in in view.subviews) n += moving(in);
    return n;
}

static NSView *slot_view(NSView *in, uint32_t want) {
    for (NSView *v in in.subviews) {
        if ([v respondsToSelector:NSSelectorFromString(@"slot")] && [[v valueForKey:@"slot"] unsignedIntValue] == want) return v.subviews.firstObject;
        NSView *deep = slot_view(v, want);
        if (deep) return deep;
    }
    return nil;
}

int main(void) {
    int failed = 0;
    @autoreleasepool {
        shell_start();
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        // Nothing comes to the front here: what is counted is AppKit's own method, played.
        static int fronts;
        method_setImplementation(class_getInstanceMethod(NSApplication.class, @selector(activateIgnoringOtherApps:)), imp_implementationWithBlock(^(id app, BOOL others) { (void)app, (void)others, fronts++; }));
        const int wants[] = { 1, 0, 0, 1, 1 };
        const uint64_t says[] = { 0, 1, 1, 0, 0 };
        for (int i = 0; i < 5; i++) {
            fronts = 0, shell_stay_back(says[i]), [NSApp activateIgnoringOtherApps:YES];
            failed += fronts != wants[i];
            printf("%s an app that %s\n", fronts == wants[i] ? "ok  " : "FAIL", says[i] ? "stays behind" : "comes to the front");
        }
        const char *names[] = { "the slot is there first", "the box is opened before there is a slot", "the slot is there and hidden" };
        for (uint64_t i = 0; i < 6; i++) {
            uint64_t first = i % 3;
            bool dialog = i > 2;
            g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
            g_win.releasedWhenClosed = NO;
            shell_watch(i + 1);
            SlotAt at = { .slot = 1, .shown = first == 0, .over = dialog, .light = 1, .x = 20, .y = 20, .w = 300, .h = 20 };
            if (first != 1) shell_slots_place(i + 1, &at, 1);
            shell_composer_open(i + 1, 1), shell_composer_name(i + 1, 1, (const uint8_t *)"Box", 3, (const uint8_t *)"Hint", 4);
            at.shown = 1, shell_slots_place(i + 1, &at, 1);
            NSView *box = slot_view(g_win.contentView, 1);
            NSBitmapImageRep *drawn = box && NSWidth(box.bounds) > 0 ? [box bitmapImageRepForCachingDisplayInRect:box.bounds] : nil;
            [box cacheDisplayInRect:box.bounds toBitmapImageRep:drawn];
            int ink = 0;
            for (NSInteger x = 0; x < drawn.pixelsWide; x++) ink += [drawn colorAtX:x y:drawn.pixelsHigh / 2].alphaComponent > 0.1;
            bool ok = NSEqualSizes(box.frame.size, NSMakeSize(300, 20)) && ink > 0;
            failed += !ok;
            printf("%s %s%s%s\n", ok ? "ok  " : "FAIL", dialog ? "in a dialog, " : "", names[first], ok ? "" : [NSString stringWithFormat:@": %@, %d points of the hint", box, ink].UTF8String);
        }
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        g_win.releasedWhenClosed = NO;
        shell_watch(7);
        // A spinner, which turns with less motion too. The loop says 0 with the first frame of a window that nobody sees yet.
        SlotAt spins = { .slot = MOVING_SLOTS, .shown = true, .light = 1, .x = 20, .y = 20, .w = 20, .h = 20 };
        shell_slots_place(7, &spins, 1);
        int first = moving(g_win.contentView);
        shell_moving_run(7, 0);
        int hidden = moving(g_win.contentView);
        shell_moving_run(7, 1);
        int seen = moving(g_win.contentView);
        bool ok = first == 1 && hidden == 0 && seen == 1;
        failed += !ok;
        printf("%s what moves rests until the window is seen%s\n", ok ? "ok  " : "FAIL", ok ? "" : [NSString stringWithFormat:@": %d, %d, %d", first, hidden, seen].UTF8String);
        // A chat's drop zone stays a drop zone before open, after hiding and when shown again, and never turns into a spinner.
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        g_win.releasedWhenClosed = NO;
        shell_watch(8);
        SlotAt chat[] = {
            { .slot = 1, .shown = 1, .light = 1, .x = 20, .y = 260, .w = 360, .h = 20 },
            { .slot = 1 | DROP_SLOTS, .shown = 1, .light = 1, .x = 0, .y = 0, .w = 400, .h = 250 },
        };
        shell_slots_place(8, chat, 2);
        int before = moving(g_win.contentView);
        shell_composer_open(8, 1);
        shell_slots_place(8, chat, 2);
        shell_slots_place(8, chat, 0);
        shell_slots_place(8, chat, 2);
        NSView *zone = slot_view(g_win.contentView, 1u | DROP_SLOTS);
        int after = moving(g_win.contentView);
        NSView *bad = [NSView new];
        shell_slot_put(8, MOVING_SLOTS + 1, bad);
        bool drop_ok = before == 0 && after == 0 && zone && ![zone isKindOfClass:ShellMoving.class] && !bad.superview;
        failed += !drop_ok;
        printf("%s a chat's drop zone never collides with moving slots%s\n", drop_ok ? "ok  " : "FAIL", drop_ok ? "" : [NSString stringWithFormat:@": before=%d after=%d zone=%@ bad=%@", before, after, zone, bad.superview].UTF8String);
    }
    return failed > 0;
}
