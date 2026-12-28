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
@property id draggingSource;
@property NSInteger draggingSequenceNumber;
@end
@implementation DragProbe
@end

void shell_start(void), shell_watch(uint64_t), shell_moving_run(uint64_t, uint64_t);
void shell_composer_open(uint64_t, uint32_t), shell_composer_name(uint64_t, uint32_t, const uint8_t *, size_t, const uint8_t *, size_t);

uint64_t shell_composer_heard(uint64_t, uint32_t);
void shell_composer_close(uint64_t, uint32_t);

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

static int moving(NSView *view) {
    int n = 0;
    for (CALayer *layer in view.layer.sublayers) n += layer.animationKeys.count > 0;
    for (NSView *in in view.subviews) n += moving(in);
    return n;
}

// The same with the layers in layers, and what cuts them.
static int stirs(CALayer *layer) {
    int n = (layer.animationKeys.count > 0) + (layer.mask ? stirs(layer.mask) : 0);
    for (CALayer *in in layer.sublayers) n += stirs(in);
    return n;
}

// The window of the test. The first `slots` of: the chat's drop zone and box, the dialog's box and drop zone. The chat lies behind the dialog when there is one. With `cut`
// Blood draws something over all of them.
static uint64_t host = 7;
// How far the dialog lies from its place, and how much wider it is.
static float g_away, g_wider;
static void lay_out(int slots, bool cut) {
    bool dialog = slots > 2;
    SlotAt at[] = {
        { .slot = 1 | DROP_SLOTS, .shown = 1, .under = dialog, .light = 1, .x = 10, .y = 10, .w = 350, .h = 270 },
        { .slot = 1, .shown = 1, .under = dialog, .light = 1, .x = 40, .y = 40, .w = 200, .h = 40 },
        { .slot = 2, .shown = 1, .over = 1, .light = 1, .x = 60 + g_away, .y = 100, .w = 100 + g_wider, .h = 40 },
        { .slot = 2 | DROP_SLOTS, .shown = 1, .over = 1, .light = 1, .x = 50 + g_away, .y = 90, .w = 200 + g_wider, .h = 100 },
    };
    for (int i = 0; i < 4 && cut; i++) at[i].cut_w = 400, at[i].cut_h = 300;
    shell_slots_place(host, at, (size_t)slots);
}

static NSTextView *g_texts[3];
static void find_texts(NSView *in, uint32_t slot) {
    if ([in isKindOfClass:NSTextView.class] && in != g_texts[2]) g_texts[slot] = (NSTextView *)in;
    for (NSView *view in in.subviews) find_texts(view, slot);
}

// Stands in for Blood's own view, which gets what no slot wants.
static NSView *g_over;
static void page_and_dialog(int slots, bool cut) {
    shell_composer_close(host, 1), shell_composer_close(host, 2);
    g_win.contentView = [NSView new];
    // The dialog's box is there first, so the chat's lie above its drop zone until a frame has them.
    shell_composer_open(host, 2), find_texts(g_win.contentView, 2);
    lay_out(slots, cut), lay_out(0, cut);
    shell_composer_open(host, 1), find_texts(g_win.contentView, 1);
    lay_out(slots, cut);
    g_over = [[NSView alloc] initWithFrame:g_win.contentView.bounds];
    [g_win.contentView addSubview:g_over];
    shell_slots_raise(g_win);
}

static int g_lit;
// What came to the two boxes: their text, or how often files did. And how many are still lit up.
static NSString *came(bool words) {
    enum { FILES = 15, OVER = 17, AWAY };
    int n[3] = { 0 };
    g_lit = 0;
    for (uint32_t slot = 1; slot < 3; slot++) for (uint64_t what; (what = shell_composer_heard(host, slot));) n[slot] += what == FILES, g_lit += (what == OVER) - (what == AWAY);
    // A file never comes as text.
    return words || g_texts[1].string.length + g_texts[2].string.length ? [NSString stringWithFormat:@"1:%@ 2:%@", g_texts[1].string, g_texts[2].string] : [NSString stringWithFormat:@"1:%d 2:%d", n[1], n[2]];
}

static NSPoint in_window(NSPoint at) { return [g_win.contentView convertPoint:NSMakePoint(at.x, NSHeight(g_win.contentView.bounds) - at.y) toView:nil]; }

enum { OPENS = 1, GOES, BOX_GOES, MOVES, GROWS };
// `meanwhile` happens to the dialog once the drag is over what AppKit finds, which then hears of it once more, whatever it said before.
static void drop(NSPasteboard *pb, NSPoint in_content, int meanwhile) {
    DragProbe *d = [DragProbe new];
    d.draggingPasteboard = pb, d.draggingSourceOperationMask = NSDragOperationCopy, d.draggingDestinationWindow = g_win, d.draggingSequenceNumber = 1;
    d.draggingLocation = in_window(in_content);
    id<NSDraggingInfo> drag = (id)d;
    NSView *to = ((id (*)(id, SEL, id))objc_msgSend)(g_win, NSSelectorFromString(@"_findDragTargetFrom:"), d);
    bool may = [to draggingEntered:drag] != NSDragOperationNone && [to draggingUpdated:drag] != NSDragOperationNone;
    g_away = meanwhile == MOVES ? 150 : 0, g_wider = meanwhile == GROWS ? 50 : 0;
    if (meanwhile) lay_out(meanwhile == GOES || meanwhile == BOX_GOES ? 2 : 4, false);
    if (meanwhile == BOX_GOES) shell_composer_close(host, 2);
    if (meanwhile) may = [to draggingUpdated:drag] != NSDragOperationNone;
    g_away = g_wider = 0;
    if (may && [to prepareForDragOperation:drag] && [to performDragOperation:drag]) [to concludeDragOperation:drag];
}

static void fill(NSPasteboard *pb, bool words) {
    [pb clearContents];
    words ? [pb setString:@"words" forType:NSPasteboardTypeString] : [pb writeObjects:@[[NSURL fileURLWithPath:@"/etc/hosts"]]];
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
        // A theme's ground and rain lie under Blood's own view, in that order, and the rest over it. It rains only while the app is in front.
        Class of = objc_allocateClassPair(NSView.class, "UiMetalView", 0);
        objc_registerClassPair(of);
        NSView *blood = [of new];
        [g_win.contentView addSubview:blood];
        SlotAt flair[3];
        for (uint32_t i = 0, motions[] = { 12, 13, 19 }; i < 3; i++) flair[i] = (SlotAt){ .slot = MOVING_SLOTS + motions[i] * 256, .shown = 1, .light = 1, .w = 200, .h = 100, .radius = 2 };
        int rains[2];
        for (int front = 0; front < 2; front++) {
            class_replaceMethod(object_getClass(NSApp), @selector(isActive), imp_implementationWithBlock(^BOOL(id app) { (void)app; return front; }), "c@:");
            shell_slots_place(7, flair, 0), shell_slots_place(7, flair, 3);
            rains[front] = 0;
            for (CALayer *drop in g_win.contentView.subviews[1].subviews.firstObject.layer.sublayers.firstObject.sublayers) rains[front] += drop.animationKeys.count > 0;
        }
        bool under = [g_win.contentView.subviews indexOfObject:blood] == 2 && g_win.contentView.subviews.count == 4;
        ok = under && rains[0] == 0 && rains[1] == 22;
        failed += !ok;
        printf("%s a theme's ground and rain lie under Blood's view, and rain only falls in the app in front%s\n", ok ? "ok  " : "FAIL", ok ? "" : [NSString stringWithFormat:@": %@, %d, %d", g_win.contentView.subviews, rains[0], rains[1]].UTF8String);
        CALayer *light = g_win.contentView.subviews.lastObject.subviews.firstObject.layer.sublayers.firstObject;
        ok = light.animationKeys.count == 1;
        failed += !ok;
        printf("%s the light over a finished card goes over it once it has a size\n", ok ? "ok  " : "FAIL");
        // With Reduce Motion everything a theme moves stands still, and is there.
        class_replaceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion), imp_implementationWithBlock(^BOOL(id space) { (void)space; return YES; }), "c@:");
        shell_slots_place(7, flair, 0);
        SlotAt still[5];
        for (uint32_t i = 0, motions[] = { 11, 13, 19, 20, 21 }; i < 5; i++) still[i] = (SlotAt){ .slot = MOVING_SLOTS + motions[i] * 256, .shown = 1, .light = 1, .w = 200, .h = 100, .radius = 2 };
        shell_slots_place(7, still, 5);
        int moves = 0, there = 0;
        for (NSView *slot in g_win.contentView.subviews) moves += stirs(slot.subviews.firstObject.layer), there += slot.subviews.firstObject.layer.sublayers.count > 0;
        ok = moves == 0 && there == 5;
        failed += !ok;
        printf("%s with Reduce Motion no drop fills, no rain falls, and light, stamp and creature stand still%s\n", ok ? "ok  " : "FAIL", ok ? "" : [NSString stringWithFormat:@": %d move, %d there", moves, there].UTF8String);
        class_replaceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion), imp_implementationWithBlock(^BOOL(id space) { (void)space; return NO; }), "c@:");
        // Without it a drop and rain move, and nothing does in a window that nobody sees.
        int seen_or_not[2];
        shell_slots_place(7, flair, 0), shell_slots_place(7, still, 2);
        for (uint32_t run = 0; run < 2; run++) {
            shell_moving_run(7, 1 - run);
            seen_or_not[run] = 0;
            for (NSView *slot in g_win.contentView.subviews) seen_or_not[run] += stirs(slot.subviews.firstObject.layer);
        }
        shell_moving_run(7, 1);
        ok = seen_or_not[0] > 20 && seen_or_not[1] == 0;
        failed += !ok;
        printf("%s a drop and rain rest while the window isn't seen%s\n", ok ? "ok  " : "FAIL", ok ? "" : [NSString stringWithFormat:@": %d, %d", seen_or_not[0], seen_or_not[1]].UTF8String);
        shell_slots_place(7, flair, 0);
        [blood removeFromSuperview];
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

        // A chat in slot 1 with its drop zone, and a dialog's box in slot 2 with one drawn for it or not. Blood's view lies over the page.
        // Each drop goes as AppKit has it: to what it finds, which is asked and then given it. What came to each box is counted.
        NSPasteboard *pb = [NSPasteboard pasteboardWithUniqueName];
        const struct { const char *name; int slots, cut, x, y; const char *files, *words; } drops_at[] = {
            { "a chat's box takes both", 2, 0, 100, 60, "1:1 2:0", "1:words 2:" },
            { "the rest of a chat takes files", 2, 0, 280, 150, "1:1 2:0", "1: 2:" },
            { "beside a chat nothing is taken", 2, 0, 390, 290, "1:0 2:0", "1: 2:" },
            { "a dialog's box takes both", 4, 0, 100, 110, "1:0 2:1", "1: 2:words" },
            { "the rest of a dialog takes files, and the chat behind it nothing", 4, 0, 200, 170, "1:0 2:1", "1: 2:" },
            { "beside a dialog the chat behind it takes nothing", 4, 0, 330, 60, "1:0 2:0", "1: 2:" },
            { "a dialog's box without a drop zone of its own takes both", 3, 0, 100, 110, "1:0 2:1", "1: 2:words" },
            { "the rest of that dialog takes nothing", 3, 0, 200, 170, "1:0 2:0", "1: 2:" },
            { "what is drawn over a dialog takes nothing", 4, 1, 100, 110, "1:0 2:0", "1: 2:" },
            { "nor what is drawn over a chat", 2, 1, 100, 60, "1:0 2:0", "1: 2:" },
        };
        for (size_t i = 0; i < sizeof drops_at / sizeof *drops_at; i++) for (int words = 0; words < 2; words++) {
            typeof(*drops_at) *it = &drops_at[i];
            page_and_dialog(it->slots, it->cut);
            fill(pb, words);
            NSPoint at = NSMakePoint(it->x, it->y);
            drop(pb, at, 0);
            NSString *got = came(words), *want = @(words ? it->words : it->files);
            // What is clicked and scrolled there: the box that takes words, or else what Blood draws. Never the drop zone.
            g_over.hidden = YES;
            NSView *hit = [g_win.contentView hitTest:[g_win.contentView.superview convertPoint:in_window(at) fromView:nil]];
            ok = [got isEqual:want] && hit == ([@(it->words) hasPrefix:@"1:words"] ? g_texts[1] : [@(it->words) hasSuffix:@":words"] ? g_texts[2] : g_win.contentView);
            failed += !ok;
            printf("%s %s: %s%s\n", ok ? "ok  " : "FAIL", it->name, words ? "words" : "files", ok ? "" : [NSString stringWithFormat:@": %@, not %@, %@", got, want, hit].UTF8String);
        }
        // Two boxes in one dialog, neither with a drop zone drawn for it: each takes its own.
        for (uint32_t mine = 1; mine < 3; mine++) for (int words = 0; words < 2; words++) {
            page_and_dialog(0, false);
            SlotAt both[] = { { .slot = 1, .shown = 1, .over = 1, .light = 1, .x = 60, .y = 40, .w = 100, .h = 40 }, { .slot = 2, .shown = 1, .over = 1, .light = 1, .x = 60, .y = 100, .w = 100, .h = 40 } };
            shell_slots_place(host, both, 2);
            fill(pb, words), drop(pb, NSMakePoint(100, mine == 1 ? 60 : 110), 0);
            NSString *got = came(words), *want = words ? mine == 1 ? @"1:words 2:" : @"1: 2:words" : mine == 1 ? @"1:1 2:0" : @"1:0 2:1";
            ok = [got isEqual:want];
            failed += !ok;
            printf("%s of two boxes in a dialog, number %u takes its own: %s%s\n", ok ? "ok  " : "FAIL", mine, words ? "words" : "files", ok ? "" : [NSString stringWithFormat:@": %@", got].UTF8String);
        }
        const struct { const char *name; int slots, what, x, y; const char *files, *words; } meanwhile[] = {
            { "a dialog that opens during a drag over a chat stops the drop", 2, OPENS, 100, 60, "1:0 2:0", "1: 2:" },
            { "a drop on a dialog that just went goes nowhere", 4, GOES, 100, 110, "1:0 2:0", "1: 2:" },
            { "nor on one whose box is gone", 4, BOX_GOES, 100, 110, "1:0 2:0", "1: 2:" },
            { "nor on one that moved away", 4, MOVES, 100, 110, "1:0 2:0", "1: 2:" },
            { "one that grew still takes it", 4, GROWS, 100, 110, "1:0 2:1", "1: 2:words" },
            { "a chat whose dialog goes during the drag takes it again", 4, GOES, 100, 60, "1:1 2:0", "1:words 2:" },
        };
        for (size_t i = 0; i < sizeof meanwhile / sizeof *meanwhile; i++) for (int words = 0; words < 2; words++) {
            page_and_dialog(meanwhile[i].slots, false);
            fill(pb, words), drop(pb, NSMakePoint(meanwhile[i].x, meanwhile[i].y), meanwhile[i].what);
            NSString *got = came(words), *want = @(words ? meanwhile[i].words : meanwhile[i].files);
            ok = [got isEqual:want] && g_lit == 0;
            failed += !ok;
            printf("%s %s: %s%s\n", ok ? "ok  " : "FAIL", meanwhile[i].name, words ? "words" : "files", ok ? "" : [NSString stringWithFormat:@": %@, %d", got, g_lit].UTF8String);
        }
        [pb releaseGlobally];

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

        // shell_cursor hooks UiMetalView's resetCursorRects and cursorUpdate: for open hand (1) and closed hand (2), and falls through on default (0).
        Class metal_cls = NSClassFromString(@"UiMetalView");
        NSView *mv = [[metal_cls alloc] initWithFrame:NSMakeRect(0, 0, 400, 300)];
        [g_win.contentView addSubview:mv];
        __block NSCursor *added = nil;
        __block int adds = 0;
        void (*orig_add)(NSView *, SEL, NSRect, NSCursor *) = (void (*)(NSView *, SEL, NSRect, NSCursor *))class_getMethodImplementation(metal_cls, @selector(addCursorRect:cursor:));
        class_replaceMethod(metal_cls, @selector(addCursorRect:cursor:), imp_implementationWithBlock(^(NSView *it, NSRect r, NSCursor *c) {
            added = c, adds++;
            orig_add(it, @selector(addCursorRect:cursor:), r, c);
        }), "v@:{CGRect={CGPoint=dd}{CGSize=dd}}@");

        shell_cursor(8, 1);
        added = nil, adds = 0;
        [mv resetCursorRects];
        bool grab_ok = adds == 1 && added == NSCursor.openHandCursor;

        shell_cursor(8, 2);
        added = nil, adds = 0;
        [mv resetCursorRects];
        bool grabbing_ok = adds == 1 && added == NSCursor.closedHandCursor;

        shell_cursor(8, 3);
        added = nil, adds = 0;
        [mv resetCursorRects];
        bool ibeam_ok = adds == 1 && added == NSCursor.IBeamCursor;

        shell_cursor(8, 0);
        added = nil, adds = 0;
        [mv resetCursorRects];
        bool default_ok = adds == 0 && added == nil;

        bool cursor_ok = grab_ok && grabbing_ok && ibeam_ok && default_ok;
        failed += !cursor_ok;
        printf("%s shell_cursor overrides UiMetalView cursor rects for grab/grabbing/ibeam and restores default%s\n", cursor_ok ? "ok  " : "FAIL", cursor_ok ? "" : [NSString stringWithFormat:@": grab=%d grabbing=%d ibeam=%d default=%d", grab_ok, grabbing_ok, ibeam_ok, default_ok].UTF8String);
    }
    return failed > 0;
}
