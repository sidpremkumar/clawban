// When macOS is told to give the keys to no other program, with its two calls for it, the app in front and the window with the
// keyboard played here: nothing is kept from any program, shown or brought to the front. box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

void shell_start(void), shell_watch(uint64_t), shell_secret(uint64_t, uint64_t);

static NSWindow *g_win[2], *g_key;
static bool g_active = true;
static int g_kept, g_failed;
static OSStatus g_answer = noErr;

void *blood_mac_nswindow(uint64_t host) { return (__bridge void *)g_win[host - 1]; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
// box_tests.sh has app.m call these two in the place of macOS's own.
OSStatus keys_kept(void) { if (!g_answer) g_kept++; return g_answer; }
OSStatus keys_let_go(void) { if (!g_answer) g_kept--; return g_answer; }

static void check(const char *name, int want) {
    g_failed += g_kept != want;
    printf("%s %s", g_kept == want ? "ok  " : "FAIL", name);
    if (g_kept == want) puts(""); else printf(": %d, wanted %d\n", g_kept, want);
}

static void say(NSNotificationName name, id of) { [NSNotificationCenter.defaultCenter postNotificationName:name object:of]; }
static void to_window(NSWindow *window) {
    NSWindow *old = g_key;
    g_key = window;
    if (old) say(NSWindowDidResignKeyNotification, old);
    if (window) say(NSWindowDidBecomeKeyNotification, window);
}
static void to_app(bool front) {
    g_active = front;
    say(front ? NSApplicationDidBecomeActiveNotification : NSApplicationDidResignActiveNotification, NSApp);
}

int main(void) { @autoreleasepool {
    shell_start();
    NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
    class_replaceMethod(object_getClass(NSApp), @selector(isActive), imp_implementationWithBlock(^BOOL(id app) { (void)app; return g_active; }), "c@:");
    for (Class of in @[NSWindow.class, NSPanel.class]) {
        class_replaceMethod(of, @selector(isKeyWindow), imp_implementationWithBlock(^BOOL(id window) { return window == g_key; }), "c@:");
    }
    for (int i = 0; i < 2; i++) {
        NSWindowStyleMask style = NSWindowStyleMaskTitled | (i ? NSWindowStyleMaskNonactivatingPanel : 0);
        g_win[i] = [[i ? NSPanel.class : NSWindow.class alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:style backing:NSBackingStoreBuffered defer:NO];
        g_win[i].releasedWhenClosed = NO;
        shell_watch(i + 1);
    }
    to_window(g_win[0]);
    check("a window with the keyboard and no secret keeps nothing", 0);
    shell_secret(1, 1), shell_secret(1, 1);
    check("a secret that is typed is kept, once however often it is said", 1);
    to_app(false);
    check("nothing is kept once the app goes to the back", 0);
    to_app(true);
    check("it is again when the app comes back to the field", 1);
    to_window(g_win[1]);
    check("nor while another window has the keyboard", 0);
    shell_secret(2, 1);
    to_app(false);
    check("a panel keeps its secret with another app in front, as the keys still go there", 1);
    shell_secret(2, 0);
    check("and only for as long as it has one", 0);
    to_app(true), to_window(g_win[0]);
    NSTextView *box = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 100, 20)];
    shell_slot_put(1, 1, box);
    shell_slots_place(1, &(SlotAt){ .slot = 1, .shown = 1, .light = 1, .w = 100, .h = 20 }, 1);
    [g_win[0] makeFirstResponder:box];
    shell_secret(1, 1);
    check("a native view that took the keyboard has no secret of the field's", 0);
    [g_win[0] makeFirstResponder:nil];
    g_answer = -1, shell_secret(1, 1);
    check("macOS may refuse", 0);
    g_answer = noErr, shell_secret(1, 1);
    check("and is asked again", 1);
    to_window(nil);
    check("no window with the keyboard, nothing kept", 0);
    to_window(g_win[0]), shell_secret(1, 0);
    check("the field left, nothing kept", 0);
} return g_failed > 0; }
