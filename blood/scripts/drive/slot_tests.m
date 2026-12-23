// The box to write in is in its slot at the slot's size with its hint drawn, whichever of the two came first, on the
// page and in a dialog. No window is shown.
// scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"

typedef struct { uint32_t slot, shown : 1, over : 1; float x, y, w, h, clip_x, clip_y, clip_w, clip_h, radius, cut[4], light; } SlotAt;
void shell_start(void), shell_watch(uint64_t), shell_slots_place(uint64_t, const SlotAt *, size_t);
void shell_composer_open(uint64_t, uint32_t), shell_composer_name(uint64_t, uint32_t, const uint8_t *, size_t, const uint8_t *, size_t);

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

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
            NSView *slot = g_win.contentView.subviews.lastObject, *box = (dialog ? slot.subviews.firstObject : slot).subviews.firstObject;
            NSBitmapImageRep *drawn = box && NSWidth(box.bounds) > 0 ? [box bitmapImageRepForCachingDisplayInRect:box.bounds] : nil;
            [box cacheDisplayInRect:box.bounds toBitmapImageRep:drawn];
            int ink = 0;
            for (NSInteger x = 0; x < drawn.pixelsWide; x++) ink += [drawn colorAtX:x y:drawn.pixelsHigh / 2].alphaComponent > 0.1;
            bool ok = NSEqualSizes(box.frame.size, NSMakeSize(300, 20)) && ink > 0;
            failed += !ok;
            printf("%s %s%s%s\n", ok ? "ok  " : "FAIL", dialog ? "in a dialog, " : "", names[first], ok ? "" : [NSString stringWithFormat:@": %@, %d points of the hint", box, ink].UTF8String);
        }
    }
    return failed > 0;
}
