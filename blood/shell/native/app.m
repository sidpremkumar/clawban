// The app and its windows as AppKit has them: whether anyone can see a window, what the system looks like, right clicks,
// and how to end the loop's wait.
#import "shell.h"
#import <Metal/Metal.h>
#import <Carbon/Carbon.h>
#import <objc/runtime.h>

enum { MAX_WINDOWS = 16 };
// `lights` is where the buttons begin, or zero for where macOS has them, which is `own` once they were moved.
static struct { uint64_t host; __weak NSWindow *window; NSPoint lights, own; bool secret; uint64_t cursor; } g_windows[MAX_WINDOWS];

NSWindow *shell_window(uint64_t host) {
    for (int i = 0; i < MAX_WINDOWS; i++) if (host && g_windows[i].host == host) return g_windows[i].window;
    return nil;
}

uint64_t shell_host(NSWindow *window) {
    for (int i = 0; i < MAX_WINDOWS; i++) if (window && g_windows[i].window == window) return g_windows[i].host;
    return 0;
}

static NSEvent *nothing(void) {
    return [NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0 timestamp:0
        windowNumber:0 context:nil subtype:0 data1:0 data2:0];
}

// With a pool of its own: another thread may have none.
void shell_wake(void) { @autoreleasepool { [NSApp postEvent:nothing() atStart:NO]; } }

// What AppKit hands out lives until the pool around it is emptied, and nothing but this puts one around the loop: a closed window
// would stay for good. The loop swaps it right before each wait, when nothing of the last turn is in use any more. Blood's calls
// have pools of their own inside.
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);
void shell_drain(void) {
    static void *pool;
    if (pool) objc_autoreleasePoolPop(pool);
    pool = objc_autoreleasePoolPush();
}

// MARK: Right clicks

// Blood 0.0.19 hands right clicks to AppKit instead of its app. This never knows what was clicked: it gives the click back to
// Blood as a press of the right button, Blood finds the view under it as it does for the left one, and that view answers.
// A native view in a slot keeps its own. Blood's views are the ones named Ui….
static bool take_right_click(NSEvent *e) {
    uint64_t host = shell_host(e.window);
    NSView *content = e.window.contentView;
    NSView *hit = [content hitTest:[content.superview convertPoint:e.locationInWindow fromView:nil]];
    if (!host || !hit || (hit != content && ![NSStringFromClass(hit.class) hasPrefix:@"Ui"])) return false;
    if (e.type == NSEventTypeRightMouseUp) return true;
    enum { MOVE = 3, DOWN = 4, UP = 5, RIGHT = 1 << 16, PER_POINT = 16 };
    int64_t x = llround(e.locationInWindow.x * PER_POINT), y = llround((NSHeight(content.bounds) - e.locationInWindow.y) * PER_POINT);
    blood_ui_post_event(host, MOVE, 0, x, y);
    blood_ui_post_event(host, DOWN, RIGHT, x, y);
    // The menu takes the real release, so Blood gets its own now and doesn't keep the button down.
    blood_ui_post_event(host, UP, RIGHT, x, y);
    return true;
}

// Blood reads all that waits at once, but the loop answers only once it has. So what comes after a press that needs an answer
// first waits in the queue: the press may move the keyboard to another box, or send or change what is typed in.
static bool g_held;
void shell_hold(void) { g_held = true; }
void shell_listen(void) { g_held = false; }

static bool is_stage_responder(NSResponder *r) {
    Class stage = NSClassFromString(@"ShellStage");
    if (!stage || ![r isKindOfClass:NSView.class]) return false;
    for (NSView *v = (NSView *)r; v; v = v.superview) if ([v isKindOfClass:stage]) return true;
    return false;
}

// Keys typed into a native text box or a live Workshop stage can come all at once. The box holds the rest back itself where it has to.
static bool needs_answer(NSEvent *e) {
    if (e.type == NSEventTypeLeftMouseDown || e.type == NSEventTypeLeftMouseUp) return true;
    return e.type == NSEventTypeKeyDown && ((e.modifierFlags & NSEventModifierFlagCommand)
        || (![e.window.firstResponder isKindOfClass:NSTextView.class] && !is_stage_responder(e.window.firstResponder)));
}

// MARK: Coming forward by itself

// The user may be typing or clicking in another app when an agent has the window come forward, and none of that is meant for it. So from
// the moment it really has the keyboard no key counts for a while, whatever it would do, and no press for a shorter one. Whoever types on
// has the keys rest longer, until there was a pause: a held key that repeats is none. macOS may take its time to bring it, or not do so at all. `live` are the keys that went down where they count: a key that was held before stays dead
// until it is let go. What counts is when a key was pressed, not when it is read.
enum { KEY_CODES = 128, BUTTONS = 32 };
static const double KEYS_REST = 1.5, PAUSE = 0.5, LONG_PAUSE = 2, PRESSES_REST = 0.5, GIVES_UP = 5;
static struct { bool on, waits, gone, live[KEY_CODES]; double since, front, typed; uint32_t dead; } g_led;

static double up_for(void) { return NSProcessInfo.processInfo.systemUptime; }

void shell_led(void) {
    memset(&g_led, 0, sizeof g_led);
    g_led.on = g_led.waits = true, g_led.since = up_for();
}

void shell_led_front(void) { g_led.waits = false, g_led.front = up_for(); }

// What the user types in has just gone, and the rest of it is meant for nothing else there: a "1" in it would answer another question. So no
// key counts until they press somewhere or go on with Tab, or until a pause that is longer than one within a sentence. An arrow is part of a
// sentence, as it goes back to a typo. Shortcuts with ⌘ are none and have the short pause, but Return with it still sends something.
void shell_rest(double from) {
    if (!g_led.on) memset(&g_led, 0, sizeof g_led);
    memset(g_led.live, 0, sizeof g_led.live);
    g_led.on = g_led.gone = true, g_led.typed = from;
}
// In another window the user goes on typing.
void shell_typing_gone(uint64_t host) { if (shell_window(host).isKeyWindow) shell_rest(up_for()); }
void shell_rest_ends(void) { if (g_led.gone) g_led.typed = 0; }
void shell_typing_back(uint64_t host) { if (shell_window(host).isKeyWindow) shell_rest_ends(); }
void shell_typing_brought(uint64_t host) { if (shell_slot_typed(shell_window(host))) shell_typing_back(host); }
uint64_t shell_typing(uint64_t host) { return shell_slot_typed(shell_window(host)); }

static void look_whether_led(void) {
    if (!g_led.waits) return;
    // Then it is the user who brings it.
    if (up_for() - g_led.since > GIVES_UP) g_led.on = g_led.waits = false;
    else if (NSApp.isActive && shell_host(NSApp.keyWindow)) shell_led_front();
}

void shell_lead(void) {
    shell_led();
    shell_to_front();
    look_whether_led();
}

static bool is_not_meant(NSEvent *e) {
    look_whether_led();
    if (!g_led.on) return false;
    double at = e.timestamp > 0 ? e.timestamp : up_for(), after = at - g_led.front;
    switch (e.type) {
        case NSEventTypeKeyDown: {
            bool *live = &g_led.live[e.keyCode % KEY_CODES];
            bool is_return = e.keyCode == 36 || e.keyCode == 76;
            if (e.keyCode == 48 && !e.isARepeat) shell_rest_ends();
            bool is_long = g_led.gone && (is_return || !(e.modifierFlags & NSEventModifierFlagCommand));
            bool rests = g_led.waits || after < KEYS_REST || at - g_led.typed < (is_long ? LONG_PAUSE : PAUSE);
            if (rests) *live = false;
            else if (!e.isARepeat) *live = true;
            if (rests && !e.isARepeat) g_led.typed = at;
            return !*live;
        }
        case NSEventTypeKeyUp: {
            bool was = g_led.live[e.keyCode % KEY_CODES];
            g_led.live[e.keyCode % KEY_CODES] = false;
            return !was;
        }
        case NSEventTypeLeftMouseDown: case NSEventTypeRightMouseDown: case NSEventTypeOtherMouseDown: {
            uint32_t button = 1u << (e.buttonNumber % BUTTONS);
            bool dead = g_led.waits || after < PRESSES_REST;
            g_led.dead = dead ? g_led.dead | button : g_led.dead & ~button;
            if (!dead) shell_rest_ends();
            return dead;
        }
        case NSEventTypeLeftMouseDragged: case NSEventTypeRightMouseDragged: case NSEventTypeOtherMouseDragged:
            return g_led.dead & 1u << (e.buttonNumber % BUTTONS);
        case NSEventTypeLeftMouseUp: case NSEventTypeRightMouseUp: case NSEventTypeOtherMouseUp: {
            uint32_t button = 1u << (e.buttonNumber % BUTTONS), was = g_led.dead;
            g_led.dead &= ~button;
            return was & button;
        }
        default: return false;
    }
}

// The mouse's own back and forward buttons, in the order they were pressed. Nothing else in the app hears of them.
static NSMutableArray<NSNumber *> *g_sides;
static bool take_side(NSEvent *e) {
    enum { BACK = 3, FORWARD = 4 };
    bool down = e.type == NSEventTypeOtherMouseDown;
    if ((!down && e.type != NSEventTypeOtherMouseUp) || (e.buttonNumber != BACK && e.buttonNumber != FORWARD)) return false;
    if (!g_sides) g_sides = [NSMutableArray new];
    if (down) [g_sides addObject:@(e.buttonNumber == BACK ? 1 : 2)];
    return true;
}
// 1 for back, 2 for forward, 0 when there is none left.
uint64_t shell_side_next(void) {
    uint64_t first = g_sides.firstObject.unsignedLongLongValue;
    if (first) [g_sides removeObjectAtIndex:0];
    return first;
}

// Every event leaves the queue here. A monitor would be too late: Blood drops a right click over a popover before that.
@interface ShellApplication : NSApplication
@end
@implementation ShellApplication
- (NSEvent *)nextEventMatchingMask:(NSEventMask)mask untilDate:(NSDate *)until inMode:(NSRunLoopMode)mode dequeue:(BOOL)dequeue {
    bool ours = dequeue && [mode isEqual:NSDefaultRunLoopMode];
    if (ours && g_held) return nil;
    NSEvent *e;
    // Before menus, sheets, native views and input methods: none of them ever sees it.
    do e = [super nextEventMatchingMask:mask untilDate:until inMode:mode dequeue:dequeue]; while (dequeue && e && is_not_meant(e));
    // A key that waited while its window closed was for no other window.
    if (ours && (e.type == NSEventTypeKeyDown || e.type == NSEventTypeKeyUp) && e.windowNumber > 0 && !e.window) return nothing();
    if (ours && take_side(e)) return nothing();
    if (ours && shell_voice_event(e)) return nothing();
    if (ours && shell_host(e.window) && needs_answer(e)) shell_hold();
    if (ours) shell_slots_raise(e.window);
    bool right = e.type == NSEventTypeRightMouseDown || e.type == NSEventTypeRightMouseUp
        || (e.type == NSEventTypeLeftMouseDown && (e.modifierFlags & NSEventModifierFlagControl));
    // Menus read their events in another mode and keep them.
    if (!right || !ours || !take_right_click(e)) return e;
    shell_hold();
    return nothing();
}
@end

// MARK: What the system looks like

static uint64_t g_system;

static void read_system(void) {
    enum { DARK = 1, CONTRAST = 2, CALM = 4, BARS = 8 };
    NSAppearanceName name = [NSApp.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]];
    NSWorkspace *space = NSWorkspace.sharedWorkspace;
    uint64_t now = ([name isEqual:NSAppearanceNameDarkAqua] ? DARK : 0) | (space.accessibilityDisplayShouldIncreaseContrast ? CONTRAST : 0)
        | (space.accessibilityDisplayShouldReduceMotion ? CALM : 0)
        | (NSScroller.preferredScrollerStyle == NSScrollerStyleLegacy ? BARS : 0);
    if (now != g_system) g_system = now, shell_wake();
}

uint64_t shell_system(void) { return g_system; }

uint64_t shell_front(void) { return NSApp.isActive; }

// MARK: Mac-wide away detection (sleep, screen lock, display sleep, HID idle)

static uint64_t g_display_asked;

// What is shorter is no being away, and the app hears nothing of it. Home's own rule begins at 30 minutes.
enum { AWAY_LEAST_MS = 60 * 1000 };
// All in milliseconds: `since` is when the Mac went to sleep, 0 while it is awake, `was` the longest sleep that nobody was told of yet, and
// `idle` how long no key or mouse had moved at the last look. `told` is set while that same stretch without input was told of as a sleep.
static struct { uint64_t since, was, idle; bool told; } g_away;

// The Mac slept, or was locked, for so long.
void shell_away_was(uint64_t ms) { g_away.was = MAX(g_away.was, ms); }

// The loop looks around, `idle` after the last input: how long the user was away, once for each time and only from a minute on, else 0.
uint64_t shell_away_look(uint64_t idle) {
    uint64_t slept = g_away.was, still = 0;
    // There was input since the last look, so the stretch before it is over.
    if (idle < g_away.idle) {
        if (!g_away.told) still = g_away.idle;
        g_away.told = false;
    }
    g_away.idle = idle, g_away.was = 0;
    // The first key after a sleep ends a stretch that has the sleep in it.
    if (slept >= AWAY_LEAST_MS && idle >= AWAY_LEAST_MS) g_away.told = true;
    uint64_t away = MAX(slept, still);
    return away < AWAY_LEAST_MS ? 0 : away;
}

uint64_t shell_mac_away_ms(void) {
    double idle = CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateCombinedSessionState, kCGAnyInputEventType);
    // When macOS has no such time, nothing changed since the last look.
    bool is_known = idle >= 0 && idle < 86400.0 * 30;
    return shell_away_look(is_known ? (uint64_t)(idle * 1000) : g_away.idle);
}

// The Mac, its display or the user's session goes to sleep or comes back. The loop looks around each time, also when nothing was measured:
// macOS may say that the Mac woke while the display is still off, and only the notification after it finds the window seen again.
// Bit 1 = OS sleep/wake, bit 2 = system clock changed (`NSSystemClockDidChangeNotification`).
static uint64_t g_system_wake;

uint64_t shell_system_wake_kind(void) {
    uint64_t kind = g_system_wake;
    g_system_wake = 0;
    return kind;
}

static void sleeps_or_wakes(bool sleeps) {
    uint64_t now = (uint64_t)(NSDate.date.timeIntervalSince1970 * 1000);
    if (!sleeps && g_away.since && now > g_away.since) shell_away_was(now - g_away.since);
    if (!sleeps) g_away.since = 0, g_system_wake |= 1;
    else if (!g_away.since) g_away.since = now;
    g_display_asked = 0;
    shell_wake();
}

// MARK: Keys that are a secret

// While a field for a secret has the keyboard, macOS gives the keys to no other program. That holds for the whole Mac, also with
// another app in front, so it ends as soon as the keys go elsewhere: this looks again whenever a window or the app gets or loses them.
static void keep_keys(void) {
    static bool kept;
    bool keep = false;
    for (int i = 0; i < MAX_WINDOWS; i++) {
        NSWindow *window = g_windows[i].secret ? g_windows[i].window : nil;
        // Only such a panel has the keyboard while another app is in front.
        bool front = NSApp.isActive || (window.styleMask & NSWindowStyleMaskNonactivatingPanel);
        keep |= window.isKeyWindow && front && !shell_slot_typed(window);
    }
    // macOS counts the calls.
    if (keep != kept && (keep ? EnableSecureEventInput() : DisableSecureEventInput()) == noErr) kept = keep;
}

void shell_secret(uint64_t host, uint64_t is) {
    for (int i = 0; i < MAX_WINDOWS; i++) if (host && g_windows[i].host == host) g_windows[i].secret = is;
    keep_keys();
}

void shell_dress(uint64_t host, uint64_t dark) {
    // Not NSApp's: `read_system` asks that one what the user has chosen in System Settings.
    shell_window(host).appearance = [NSAppearance appearanceNamed:dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
}

// MARK: Pointer cursor overrides (open / closed hand for pannable canvases, I-beam for selectable text)

enum { CURSOR_DEFAULT = 0, CURSOR_GRAB = 1, CURSOR_GRABBING = 2, CURSOR_IBEAM = 3 };

static NSCursor *cursor_for(uint64_t kind) {
    switch (kind) {
        case CURSOR_GRAB:     return NSCursor.openHandCursor;
        case CURSOR_GRABBING: return NSCursor.closedHandCursor;
        case CURSOR_IBEAM:    return NSCursor.IBeamCursor;
        default:              return nil;
    }
}

static uint64_t window_cursor(NSWindow *window) {
    for (int i = 0; i < MAX_WINDOWS; i++) if (window && g_windows[i].window == window) return g_windows[i].cursor;
    return CURSOR_DEFAULT;
}

static NSView *metal_view_of(NSWindow *window) {
    if (!window.contentView) return nil;
    NSMutableArray<NSView *> *views = [NSMutableArray arrayWithObject:window.contentView];
    for (NSUInteger i = 0; i < views.count; i++) {
        if ([NSStringFromClass(views[i].class) isEqual:@"UiMetalView"]) return views[i];
        [views addObjectsFromArray:views[i].subviews];
    }
    return nil;
}

// Installs a cursor override hook once on Blood's UiMetalView class. When a window has CURSOR_DEFAULT,
// both methods fall straight through to Blood's original implementations (including I-beam rects).
static void hook_cursor(NSView *view) {
    static Class hooked_cls;
    if (!view) return;
    Class cls = object_getClass(view);
    while (cls && [NSStringFromClass(cls) hasPrefix:@"NSKVONotifying_"]) cls = class_getSuperclass(cls);
    if (!cls || cls == hooked_cls) return;
    hooked_cls = cls;
    void (*orig_reset)(NSView *, SEL) = (void (*)(NSView *, SEL))class_getMethodImplementation(cls, @selector(resetCursorRects));
    class_replaceMethod(cls, @selector(resetCursorRects), imp_implementationWithBlock(^(NSView *it) {
        NSCursor *cur = cursor_for(window_cursor(it.window));
        if (cur) {
            if (!NSIsEmptyRect(it.bounds)) [it addCursorRect:it.bounds cursor:cur];
            return;
        }
        orig_reset(it, @selector(resetCursorRects));
    }), "v@:");
    void (*orig_update)(NSView *, SEL, NSEvent *) = (void (*)(NSView *, SEL, NSEvent *))class_getMethodImplementation(cls, @selector(cursorUpdate:));
    class_replaceMethod(cls, @selector(cursorUpdate:), imp_implementationWithBlock(^(NSView *it, NSEvent *event) {
        NSCursor *cur = cursor_for(window_cursor(it.window));
        if (cur) {
            [cur set];
            return;
        }
        orig_update(it, @selector(cursorUpdate:), event);
    }), "v@:@");
}

void shell_cursor(uint64_t host, uint64_t kind) {
    if (kind > CURSOR_IBEAM) kind = CURSOR_DEFAULT;
    NSWindow *window = nil;
    for (int i = 0; i < MAX_WINDOWS; i++) {
        if (host && g_windows[i].host == host && g_windows[i].window) {
            if (g_windows[i].cursor == kind) return;
            g_windows[i].cursor = kind;
            window = g_windows[i].window;
            break;
        }
    }
    if (!window) return;
    NSView *mv = metal_view_of(window);
    if (!mv) return;
    hook_cursor(mv);
    bool over_metal = false;
    bool dragging = false;
    if (NSApp.isActive) {
        NSPoint at = [window convertPointFromScreen:NSEvent.mouseLocation];
        NSView *content = window.contentView;
        NSView *hit = content.superview ? [content hitTest:[content.superview convertPoint:at fromView:nil]] : nil;
        over_metal = (hit == mv);
        dragging = ([NSEvent pressedMouseButtons] & 1u) != 0u;
    }
    if (kind == CURSOR_DEFAULT) {
        if (over_metal) [NSCursor.arrowCursor set];
        [window invalidateCursorRectsForView:mv];
        return;
    }
    [window invalidateCursorRectsForView:mv];
    if (over_metal || ((kind == CURSOR_GRABBING || kind == CURSOR_IBEAM) && dragging)) {
        NSCursor *cur = cursor_for(kind);
        if (cur) [cur set];
    }
}

@interface ShellWatcher : NSObject
@end
@implementation ShellWatcher
- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object change:(NSDictionary *)change context:(void *)context {
    (void)path, (void)object, (void)change, (void)context;
    read_system();
}
@end

// Before Blood opens anything: the first call to sharedApplication decides what NSApp is.
void shell_start(void) {
    static ShellWatcher *watcher;
    if (watcher) return;
    if (![[ShellApplication sharedApplication] isKindOfClass:ShellApplication.class]) {
        fprintf(stderr, "shell: something made NSApp first, so there are no right clicks\n");
    }
    watcher = [ShellWatcher new];
    [NSApp addObserver:watcher forKeyPath:@"effectiveAppearance" options:0 context:NULL];
    [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification
        object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; read_system(); }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSPreferredScrollerStyleDidChangeNotification
        object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; read_system(); }];
    for (NSNotificationName name in @[NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification]) {
        [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; keep_keys(), look_whether_led(), shell_wake(); }];
    }
    for (NSNotificationName name in @[NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification]) {
        [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; keep_keys(), look_whether_led(); }];
    }
    NSNotificationCenter *ws = NSWorkspace.sharedWorkspace.notificationCenter;
    for (NSNotificationName name in @[NSWorkspaceWillSleepNotification, NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceScreensDidSleepNotification]) {
        [ws addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; sleeps_or_wakes(true); }];
    }
    for (NSNotificationName name in @[NSWorkspaceDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification, NSWorkspaceScreensDidWakeNotification]) {
        [ws addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; sleeps_or_wakes(false); }];
    }
    [NSNotificationCenter.defaultCenter addObserverForName:NSSystemClockDidChangeNotification
        object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; g_system_wake |= 2; shell_wake(); }];
    read_system();
    shell_drain();
}

// MARK: The end

// When somebody else has the app quit, such as macOS as the user logs out or restarts the Mac, it is answered only once that is settled:
// by the end of this program, or by `shell_stays`. AppKit would say at once that the user cancelled it, for Blood has the app quit by itself
// a moment later, and macOS would give up the restart.
static NSAppleEventManagerSuspensionID g_quit;
void shell_stays(void) {
    if (!g_quit) return;
    NSAppleEventManager *events = NSAppleEventManager.sharedAppleEventManager;
    [[events replyAppleEventForSuspensionID:g_quit] setParamDescriptor:[NSAppleEventDescriptor descriptorWithInt32:userCanceledErr] forKeyword:keyErrorNumber];
    [events resumeWithSuspensionID:g_quit];
    g_quit = NULL;
}

@interface ShellQuits : NSObject
@end
@implementation ShellQuits
- (void)quit:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    (void)event, (void)reply;
    shell_stays();
    g_quit = [NSAppleEventManager.sharedAppleEventManager suspendCurrentAppleEvent];
    // Blood's own, which the menu bar has too: every window hears it, also one that is closed for the user. With nobody there to hear it, nobody waits.
    if (!NSApp.delegate || ![NSApp sendAction:NSSelectorFromString(@"cmdQuit:") to:NSApp.delegate from:nil]) shell_stays();
}
@end

// Once AppKit has its own handler, which this takes the place of.
void shell_hear_quits(void) {
    static ShellQuits *quits;
    if (quits) return;
    quits = [ShellQuits new];
    [NSAppleEventManager.sharedAppleEventManager setEventHandler:quits andSelector:@selector(quit:reply:) forEventClass:kCoreEventClass andEventID:kAEQuitApplication];
}

// Only for tests: has this program itself told to quit, as macOS would, and says whether that waits for its answer. With 2 Blood's own is there to
// hear it, as it is once a window was open.
uint64_t shell_quit_waits(uint64_t comes) {
    static id hears;
    if (comes == 2) NSApp.delegate = hears = [NSClassFromString(@"UiAppDelegate") new];
    AppleEvent reply = {typeNull, NULL};
    NSAppleEventDescriptor *own = NSAppleEventDescriptor.currentProcessDescriptor;
    NSAppleEventDescriptor *quit = [NSAppleEventDescriptor appleEventWithEventClass:kCoreEventClass eventID:kAEQuitApplication targetDescriptor:own returnID:kAutoGenerateReturnID transactionID:kAnyTransactionID];
    if (comes && !AECreateAppleEvent(kCoreEventClass, kAEAnswer, own.aeDesc, kAutoGenerateReturnID, kAnyTransactionID, &reply)) {
        [NSAppleEventManager.sharedAppleEventManager dispatchRawAppleEvent:quit.aeDesc withRawReply:&reply handlerRefCon:(SRefCon)&reply];
        AEDisposeDesc(&reply);
    }
    return g_quit != NULL;
}

// MARK: Windows

// Whether the display is off. A Mac that sleeps wakes for a moment now and then with it off, and the window in front counts as seen then.
// The answer costs some 30 microseconds, so it is kept for a second, on a clock that goes on in the Mac's sleep.
static bool display_sleeps(void) {
    static bool is;
    uint64_t now = clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW);
    if (!g_display_asked || now - g_display_asked > NSEC_PER_SEC) g_display_asked = now, is = CGDisplayIsAsleep(CGMainDisplayID());
    return is;
}

// Blood opens a window with three pictures of its full size for the display to swap between. Two lose no frame, and the third is 20 MB at 1440 x 900 points.
static void two_pictures(NSWindow *window) {
    NSMutableArray<NSView *> *views = [NSMutableArray arrayWithObject:window.contentView];
    for (NSUInteger i = 0; i < views.count; i++) {
        [views addObjectsFromArray:views[i].subviews];
        if ([views[i].layer isKindOfClass:CAMetalLayer.class]) ((CAMetalLayer *)views[i].layer).maximumDrawableCount = 2;
    }
}

void shell_watch(uint64_t host) {
    NSWindow *window = (__bridge NSWindow *)blood_mac_nswindow(host);
    if (!window || shell_window(host)) return;
    int free = 0;
    while (free < MAX_WINDOWS && g_windows[free].window) free++;
    if (free == MAX_WINDOWS) { fprintf(stderr, "shell: more than %d windows\n", MAX_WINDOWS); return; }
    g_windows[free].host = host;
    g_windows[free].window = window;
    g_windows[free].lights = NSZeroPoint;
    g_windows[free].secret = false;
    g_windows[free].cursor = CURSOR_DEFAULT;
    two_pictures(window);
    // Once for all windows, as some open again and again.
    static id seen;
    if (seen) return;
    shell_hear_quits();
    // When a window behind others is hidden or minimised, nothing changes in what can be seen of it.
    for (NSNotificationName name in @[NSWindowDidChangeOcclusionStateNotification, NSApplicationDidHideNotification, NSApplicationDidUnhideNotification, NSWindowDidMiniaturizeNotification, NSWindowDidDeminiaturizeNotification])
        seen = [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; shell_wake(); }];
}

// Where the user left the main window: its content, on the screens as they are to macOS, and whether it was in full screen. It is written down at each
// move, change of size and full-screen transition, so that no way out, an update's or a crash, loses it. It is a setting of this app's own: a program
// without an id has none.
static NSString *const PLACE = @"ClawbanWindow";
static NSString *const FULL = @"ClawbanWindowFullScreen";
// Posted by Blood's UiWinDelegate when AppKit reports a failed full-screen transition (pkg/ui/mac/ui_abi.h).
static NSString *const FULL_ENTER_FAILED = @"BloodUiWindowDidFailToEnterFullScreenNotification";
static NSString *const FULL_EXIT_FAILED = @"BloodUiWindowDidFailToExitFullScreenNotification";

enum { PLACE_RECT = 1, PLACE_FULL = 2 };

// `at` within the one of `rooms` that it lies on most. In none of them it goes into the first.
NSRect shell_fits(NSRect at, NSArray<NSValue *> *rooms) {
    NSRect room = rooms.firstObject ? rooms[0].rectValue : at;
    CGFloat most = 0;
    for (NSValue *one in rooms) {
        NSSize both = NSIntersectionRect(at, one.rectValue).size;
        if (both.width * both.height > most) most = both.width * both.height, room = one.rectValue;
    }
    at.size = NSMakeSize(MIN(NSWidth(at), NSWidth(room)), MIN(NSHeight(at), NSHeight(room)));
    return NSMakeRect(MAX(NSMinX(room), MIN(NSMinX(at), NSMaxX(room) - NSWidth(at))), MAX(NSMinY(room), MIN(NSMinY(at), NSMaxY(room) - NSHeight(at))), NSWidth(at), NSHeight(at));
}

// In: the least width and height. Out, with PLACE_RECT: x, y, width and height; with PLACE_FULL: it was in full screen. 0 when nothing was kept.
uint64_t shell_place_kept(double *is, size_t n) {
    if (!is || n < 4 || !NSBundle.mainBundle.bundleIdentifier) return 0;
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    id raw = [defaults objectForKey:FULL];
    uint64_t kept = ([raw isKindOfClass:NSNumber.class] && [raw isEqual:@YES]) ? PLACE_FULL : 0;
    NSRect at = NSRectFromString([defaults stringForKey:PLACE] ?: @"");
    if (NSWidth(at) >= is[0] && NSHeight(at) >= is[1]) {
        NSMutableArray *rooms = [NSMutableArray array];
        for (NSScreen *screen in NSScreen.screens) [rooms addObject:@(screen.visibleFrame)];
        at = shell_fits(at, rooms);
        is[0] = NSMinX(at), is[1] = NSMinY(at), is[2] = NSWidth(at), is[3] = NSHeight(at);
        kept |= PLACE_RECT;
    }
    return kept;
}

// From now on this window's place and full-screen state are kept. With PLACE_RECT in `was` it goes to x, y, w and h first.
void shell_place_keep(uint64_t host, const double *is, size_t n, uint64_t was) {
    NSWindow *window = shell_window(host);
    if (!window || !NSBundle.mainBundle.bundleIdentifier) return;
    if ((was & PLACE_RECT) && is && n >= 4) {
        NSRect frame = [window frameRectForContentRect:NSMakeRect(is[0], is[1], is[2], is[3])];
        // Move onto the target screen first so setFrame: constrains against that screen, not the primary one.
        [window setFrameOrigin:frame.origin];
        [window setFrame:frame display:NO];
    }
    __block bool full = (window.styleMask & NSWindowStyleMaskFullScreen) != 0;
    NSArray<NSNotificationName> *names = @[
        NSWindowDidMoveNotification, NSWindowDidResizeNotification,
        NSWindowWillEnterFullScreenNotification, NSWindowDidEnterFullScreenNotification,
        NSWindowWillExitFullScreenNotification, NSWindowDidExitFullScreenNotification,
        FULL_ENTER_FAILED, FULL_EXIT_FAILED,
    ];
    for (NSNotificationName name in names)
        [NSNotificationCenter.defaultCenter addObserverForName:name object:window queue:nil usingBlock:^(NSNotification *note) {
            NSWindow *it = note.object;
            NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
            bool save_place = false;
            if ([name isEqual:NSWindowWillEnterFullScreenNotification] || [name isEqual:NSWindowWillExitFullScreenNotification]) {
                full = true;
            } else if ([name isEqual:NSWindowDidEnterFullScreenNotification]) {
                full = true;
                [defaults setBool:YES forKey:FULL];
            } else if ([name isEqual:NSWindowDidExitFullScreenNotification]) {
                full = false;
                [defaults setBool:NO forKey:FULL];
                save_place = true;
            } else if ([name isEqual:FULL_ENTER_FAILED] || [name isEqual:FULL_EXIT_FAILED]) {
                full = (it.styleMask & NSWindowStyleMaskFullScreen) != 0;
                [defaults setBool:full forKey:FULL];
            } else {
                save_place = true;
            }
            if (save_place && !full && !(it.styleMask & NSWindowStyleMaskFullScreen))
                [defaults setObject:NSStringFromRect([it contentRectForFrameRect:it.frame]) forKey:PLACE];
        }];
}

// Enters native full screen on the next turn of the main run loop, once the window is on screen and live-resize is ready.
void shell_place_full(uint64_t host) {
    __weak NSWindow *window = shell_window(host);
    if (!window) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        NSWindow *it = window;
        if (it.isVisible && !(it.styleMask & NSWindowStyleMaskFullScreen)) [it toggleFullScreen:nil];
    });
}

// The red, yellow and green button from the window's `lights` on, and the box round them as much higher.
static void place_lights(NSWindow *window) {
    static bool placing;
    int at = 0;
    while (at < MAX_WINDOWS && (!window || g_windows[at].window != window)) at++;
    // In full screen they are in a window of AppKit's own.
    if (placing || at == MAX_WINDOWS || !g_windows[at].lights.y || (window.styleMask & NSWindowStyleMaskFullScreen)) return;
    NSView *close = [window standardWindowButton:NSWindowCloseButton], *mini = [window standardWindowButton:NSWindowMiniaturizeButton];
    NSView *zoom = [window standardWindowButton:NSWindowZoomButton], *box = close.superview.superview;
    if (!box || !mini || !zoom) return;
    placing = true;
    CGFloat x = g_windows[at].lights.x, y = g_windows[at].lights.y;
    CGFloat step = NSMinX(mini.frame) - NSMinX(close.frame), high = NSHeight(close.frame) + 2 * y;
    box.frame = NSMakeRect(NSMinX(box.frame), NSHeight(window.frame) - high, NSWidth(box.frame), high);
    [close setFrameOrigin:NSMakePoint(x, y)];
    [mini setFrameOrigin:NSMakePoint(x + step, y)];
    [zoom setFrameOrigin:NSMakePoint(x + 2 * step, y)];
    placing = false;
}

// AppKit puts them back whenever it lays the title bar out, not only as the window changes its size, and says so nowhere. So they
// are placed again right after each such layout, as the older app did.
static void place_after_layout(NSView *view) {
    static NSMutableSet<Class> *done;
    if (!done) done = [NSMutableSet new];
    Class of = object_getClass(view);
    // What AppKit observes has a class of its own over the real one.
    while ([NSStringFromClass(of) hasPrefix:@"NSKVONotifying_"]) of = class_getSuperclass(of);
    if ([done containsObject:of]) return;
    [done addObject:of];
    void (*layout)(NSView *, SEL) = (void (*)(NSView *, SEL))class_getMethodImplementation(of, @selector(layout));
    class_replaceMethod(of, @selector(layout), imp_implementationWithBlock(^(NSView *it) { layout(it, @selector(layout)), place_lights(it.window); }), "v@:");
}

void shell_lights(uint64_t host, float x, float y) {
    NSWindow *window = shell_window(host);
    NSView *bar = [window standardWindowButton:NSWindowCloseButton].superview;
    if (!bar.superview) return;
    int at = 0;
    while (at < MAX_WINDOWS && g_windows[at].window != window) at++;
    if (at == MAX_WINDOWS) return;
    if (!g_windows[at].lights.y) g_windows[at].own = [window standardWindowButton:NSWindowCloseButton].frame.origin;
    g_windows[at].lights = y ? NSMakePoint(x, y) : g_windows[at].own;
    place_after_layout(bar), place_after_layout(bar.superview);
    place_lights(window);
    if (!y) g_windows[at].lights = NSZeroPoint;
}

// 1 while someone can see the window. The window in front counts, whatever AppKit says of it.
static bool is_seen(NSWindow *window) {
    if (!window.isVisible || window.isMiniaturized || display_sleeps()) return false;
    return window.isKeyWindow || (window.occlusionState & NSWindowOcclusionStateVisible) != 0;
}
uint64_t shell_seen(uint64_t host) { return is_seen(shell_window(host)); }

uint64_t shell_away(uint64_t host) {
    NSWindow *window = shell_window(host);
    return window && (!window.isVisible || window.isMiniaturized);
}

// A window keeps two pictures of its full size for each of Blood's views, also while nobody can see it. They only go once others have
// taken their places, so as many small clear ones do. The window's own background is behind them.
// Where nothing takes the pictures, macOS may be asked for a small one for a second. So another thread asks and draws, and this one waits a moment at
// most, for all of them together. What isn't given back by then stays until the next time.
void shell_pictures_give(uint64_t host, uint64_t back) {
    enum { SMALL = 16, LONGEST_MS = 40 };
    dispatch_time_t until = dispatch_time(DISPATCH_TIME_NOW, LONGEST_MS * NSEC_PER_MSEC);
    NSWindow *window = shell_window(host);
    // A display that sleeps takes none for hours, and the first frame after it would wait behind the small ones.
    if (!window || (back && display_sleeps())) return;
    NSMutableArray<NSView *> *views = [NSMutableArray arrayWithObject:window.contentView];
    for (NSUInteger i = 0; i < views.count; i++) {
        [views addObjectsFromArray:views[i].subviews];
        CAMetalLayer *layer = (CAMetalLayer *)views[i].layer;
        if (![layer isKindOfClass:CAMetalLayer.class]) continue;
        if (!back) {
            // Blood gave it a size of its own if the window has another by now.
            if (layer.drawableSize.width == SMALL) layer.drawableSize = [views[i] convertSizeToBacking:views[i].bounds.size];
            continue;
        }
        layer.drawableSize = CGSizeMake(SMALL, SMALL);
        id<MTLCommandQueue> queue = [layer.device newCommandQueue];
        for (NSUInteger k = 0; k < layer.maximumDrawableCount; k++) {
            __block id<CAMetalDrawable> next;
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{ @autoreleasepool {
                id<CAMetalDrawable> small = [layer nextDrawable];
                if (small) {
                    MTLRenderPassDescriptor *plain = [MTLRenderPassDescriptor renderPassDescriptor];
                    MTLRenderPassColorAttachmentDescriptor *all = plain.colorAttachments[0];
                    all.texture = small.texture, all.loadAction = MTLLoadActionClear, all.storeAction = MTLStoreActionStore;
                    // By itself it would be black.
                    all.clearColor = MTLClearColorMake(0, 0, 0, 0);
                    id<MTLCommandBuffer> work = [queue commandBuffer];
                    [[work renderCommandEncoderWithDescriptor:plain] endEncoding];
                    [work commit];
                    [work waitUntilScheduled];
                }
                next = small;
                dispatch_semaphore_signal(done);
            } });
            // One that comes too late is never shown, so it can't lie over what is drawn when the window is back.
            if (dispatch_semaphore_wait(done, until) || !next) return;
            [next present];
            [CATransaction flush];
        }
    }
}

bool shell_any_seen(void) {
    for (int i = 0; i < MAX_WINDOWS; i++) if (g_windows[i].host && is_seen(g_windows[i].window)) return true;
    return false;
}

void shell_show_other(uint64_t pid) {
    @autoreleasepool { [[NSRunningApplication runningApplicationWithProcessIdentifier:(pid_t)pid] activateWithOptions:NSApplicationActivateAllWindows]; }
}
