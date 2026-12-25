// The box to write in is in its slot at the slot's size with its hint drawn, whichever of the two came first, on the
// page and in a dialog. And an app that stays behind does not come to the front. No window is shown.
// scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/message.h>
#import <objc/runtime.h>

@interface DragProbe : NSObject
@property NSPoint draggingLocation;
@property NSPasteboard *draggingPasteboard;
@property NSDragOperation draggingSourceOperationMask;
@property NSWindow *draggingDestinationWindow;
@end
@implementation DragProbe
@end

static id drag_target(NSWindow *win, NSPasteboard *pb, NSPoint in_content) {
    DragProbe *d = [DragProbe new];
    d.draggingPasteboard = pb, d.draggingSourceOperationMask = NSDragOperationCopy, d.draggingDestinationWindow = win;
    d.draggingLocation = [win.contentView convertPoint:in_content toView:nil];
    return ((id (*)(id, SEL, id))objc_msgSend)(win, NSSelectorFromString(@"_findDragTargetFrom:"), d);
}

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
            NSView *in = g_win.contentView;
            if (dialog) for (NSView *v in in.subviews) if ([NSStringFromClass(v.class) isEqual:@"ShellFront"]) in = v;
            NSView *box = nil;
            for (NSView *v in in.subviews) if ([v.subviews.firstObject isKindOfClass:NSScrollView.class]) box = v.subviews.firstObject;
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
        // What takes files dropped on a chat, as the chat goes and comes back.
        shell_composer_open(7, 1);
        SlotAt drops = { .slot = 1 | DROP_SLOTS, .shown = true, .light = 1, .x = 20, .y = 60, .w = 300, .h = 200 };
        for (int i = 0; i < 3; i++) {
            shell_slots_place(7, &drops, i != 1);
            NSView *zone = nil;
            for (NSView *slot in g_win.contentView.subviews) if (!slot.hidden && NSWidth(slot.frame) == 300) zone = slot.subviews.firstObject;
            ok = i == 1 ? !zone : zone.registeredDraggedTypes.count > 0 && !moving(g_win.contentView);
            failed += !ok;
            printf("%s a chat that is %s takes files\n", ok ? "ok  " : "FAIL", i == 1 ? "gone no longer" : i ? "back" : "there");
        }

        // AppKit finds a freshly opened composer and its drop zone for drags both on the page and inside a dialog (ShellFront),
        // skips covered or cut-out slots, and a drop zone that hides for a frame never turns into a ShellMoving.
        NSPasteboard *pb = [NSPasteboard pasteboardWithUniqueName];
        for (int dialog = 0; dialog < 2; dialog++) {
            g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
            g_win.releasedWhenClosed = NO;
            shell_watch(8 + (uint64_t)dialog);
            shell_composer_open(8 + (uint64_t)dialog, 1);
            SlotAt both[2] = {
                { .slot = 1, .shown = 1, .over = (uint32_t)dialog, .light = 1, .x = 40, .y = 40, .w = 200, .h = 60 },
                { .slot = 1 | DROP_SLOTS, .shown = 1, .over = (uint32_t)dialog, .light = 1, .x = 20, .y = 20, .w = 320, .h = 220 },
            };
            shell_slots_place(8 + (uint64_t)dialog, both, 2);
            // Hide the drop zone for a frame, then show it again: it must stay a DropZone, never become ShellMoving.
            shell_slots_place(8 + (uint64_t)dialog, both, 1);
            shell_slots_place(8 + (uint64_t)dialog, both, 2);
            NSPoint on_box = NSMakePoint(100, 230), beside_box = NSMakePoint(280, 150);
            [pb clearContents], [pb writeObjects:@[[NSURL fileURLWithPath:@"/etc/hosts"]]];
            id f_box = drag_target(g_win, pb, on_box), f_zone = drag_target(g_win, pb, beside_box);
            [pb clearContents], [pb addTypes:NSFilePromiseReceiver.readableDraggedTypes owner:nil];
            id p_box = drag_target(g_win, pb, on_box), p_zone = drag_target(g_win, pb, beside_box);
            [pb clearContents], [pb setString:@"hello" forType:NSPasteboardTypeString];
            id t_box = drag_target(g_win, pb, on_box), t_zone = drag_target(g_win, pb, beside_box);
            bool hit = f_box && p_box && [NSStringFromClass([t_box class]) isEqual:@"Composer"]
                && [NSStringFromClass([f_zone class]) isEqual:@"DropZone"] && [NSStringFromClass([p_zone class]) isEqual:@"DropZone"] && !t_zone;
            // Covered or cut out: neither box nor drop zone catches the drag.
            both[0].under = 1, both[1].under = 1, shell_slots_place(8 + (uint64_t)dialog, both, 2);
            [pb clearContents], [pb writeObjects:@[[NSURL fileURLWithPath:@"/etc/hosts"]]];
            bool blocked = !drag_target(g_win, pb, on_box) && !drag_target(g_win, pb, beside_box);
            both[0].under = 0, both[1].under = 0, both[0].cut_x = 40, both[0].cut_y = 40, both[0].cut_w = 200, both[0].cut_h = 60;
            both[1].cut_x = 20, both[1].cut_y = 20, both[1].cut_w = 320, both[1].cut_h = 220, shell_slots_place(8 + (uint64_t)dialog, both, 2);
            blocked &= !drag_target(g_win, pb, on_box) && !drag_target(g_win, pb, beside_box);
            failed += !(hit && blocked);
            printf("%s %s drag hit-testing finds composer and drop zone and skips covered slots\n", hit && blocked ? "ok  " : "FAIL", dialog ? "in a dialog," : "on the page,");
        }
        [pb releaseGlobally];
    }
    return failed > 0;
}
