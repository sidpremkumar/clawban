// Test only: play.sh loads this library into the app, so the app itself holds nothing of it. It plays a script of real
// NSEvents into the app's own queue; from there they take the path a hand's would.
//
// It keeps the app out of the user's way: no Dock icon, never active, its windows behind all others and deaf to the real
// pointer, and a pasteboard of its own. All events go into the app's own queue: no other app can get one, whatever is in front.
//
// With DRIVE_FOCUS=1 (play.sh --takes-focus) the app may come forward and take the keyboard. See "The keyboard" for when it
// may, and for what ends it. DRIVE_FOCUS=check only says whether it might now, and opens nothing.
//
// One command a line; points from the content's top left:
//   win TITLE (waits for it; the rest goes to this window) · size W H · wait MS · say WORDS
//   move X Y · down X Y · drag X Y MS · up · click X Y [COUNT] · right X Y · wheel X Y DY [TIMES]
//   keys (from here on the window believes that it has the keyboard; the user's app keeps it. Plain keys then bypass AppKit's
//   key path and macOS's text input, see believe_in_keys: this shows what a view does with a key, not that one gets there) ·
//   key CODE [cmd,shift,opt,ctrl] [then TEXT] (TEXT waits already when the key is read, as on a busy Mac) · type TEXT ·
//   clip TEXT (puts it on the app's own pasteboard) · shot NAME · ax NAME · press LABEL (through accessibility)
//   expect WORDS (waits for them in the accessibility tree) · see WORDS (waits for them in the window's picture, which can be
//   a few tenths of a second behind that tree: use it before a shot)
//   drop N (the display takes none of the next N frames) · turns MS LEAST MOST (fails unless the app looks for events that many
//   times meanwhile)
//   pixel X Y RRGGBB (waits until the window's picture has about that colour there)
//   trap (the box to write in says that its caret is past its text, "!" is typed and Mention pressed: that traps in Blood) ·
//   guard kill|stop (the process that watches the app) · flood BYTES (to standard error, on the main thread) · procs N (fails
//   unless that many processes of the app run, guards too) · lacks WORDS (not in the accessibility tree now) · quit (as from the
//   Dock or an updater; the app has to end by itself)
//   cover on|off (as if other windows lay over it or not; it counts as seen until then) · hide · show · menu PATH (picks
//   an item of the menu bar, such as View/Theme/Light) · pick PATH (the same in the right-click menu that opens next)
// The app ends after the last line. Exit codes: 0 all done, 1 a command failed, 3 the focus isn't to be had, 4 the app
// became active though it shouldn't, 5 macOS doesn't let us take pictures, 6 eyes.swift hung, 142 the script took over two minutes, or 8 seconds with the focus.
#import <AppKit/AppKit.h>
#import <CoreAudio/CoreAudio.h>
#import <QuartzCore/CAMetalLayer.h>
#import <objc/runtime.h>
#include <dlfcn.h>
#include <libproc.h>
#include <pthread.h>
#include <spawn.h>
#include <stdatomic.h>
#include <sys/wait.h>
#include <time.h>

extern char **environ;
static NSWindow *g_win;
static double g_x, g_y;
static bool g_focus;
static NSPasteboard *g_clip;
static bool g_covered;
static NSString *g_pick;
static bool g_right;
static atomic_int g_drop, g_turns;

enum { IDLE_SECONDS = 300, LIMIT_SECONDS = 120, FOCUS_SECONDS = 10, PER_SECOND = 120 };

static bool give_back(void);
static void mark(const char *name) { close(open([NSString stringWithFormat:@"%s/%s", getenv("DRIVE_OUT") ?: ".", name].fileSystemRepresentation, O_CREAT | O_WRONLY, 0644)); }

// Whoever ends the run holds this for good, so that no other thread ends it halfway through giving the keyboard back.
static pthread_mutex_t g_ending = PTHREAD_MUTEX_INITIALIZER;

_Noreturn static void stop(int code, const char *why, const char *what) {
    pthread_mutex_lock(&g_ending);
    fprintf(stderr, "drive: %s%s\n", why, what);
    // For play.sh, which can't ask a copy that it didn't start itself.
    mark("failed");
    give_back();
    _exit(code);
}

// Seconds since the keyboard, mouse or trackpad was last touched. Asked for any event at once, macOS also counts posted ones.
static double untouched(void) {
    double least = INFINITY;
    for (CGEventType kind = 1; kind < 32; kind++) least = MIN(least, CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kind));
    return least;
}

// MARK: The keyboard

// The user's own pasteboard, only ever asked how often it changed; the app that was in front, and whose window was.
static NSPasteboard *g_users;
static NSInteger g_changes;
static NSRunningApplication *g_front;
static pid_t g_top;

// The ordinary windows on the screen, the front one first.
static NSArray<NSDictionary *> *user_windows(void) {
    NSArray *all = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    return [all filteredArrayUsingPredicate:[NSPredicate predicateWithFormat:@"%K == 0", (id)kCGWindowLayer]];
}

static pid_t top(void) { return [user_windows().firstObject[(id)kCGWindowOwnerPID] intValue]; }

// A full-screen window leaves out the strip beside a notch, if the screen has one.
static bool covers_a_screen(void) {
    for (NSScreen *screen in NSScreen.screens) {
        CGRect all = CGDisplayBounds([screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue]);
        double notch = screen.safeAreaInsets.top;
        all.origin.y += notch, all.size.height -= notch;
        for (NSDictionary *w in user_windows()) {
            CGRect at = CGRectZero;
            CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)w[(id)kCGWindowBounds], &at);
            if (CGRectContainsRect(at, all)) return true;
        }
    }
    return false;
}

// Any microphone that some app listens to: a call, a recording, dictation.
static bool microphone_on(void) {
    AudioObjectPropertyAddress list = { kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain };
    AudioObjectID all[64];
    UInt32 size = sizeof all;
    if (AudioObjectGetPropertyData(kAudioObjectSystemObject, &list, 0, NULL, &size, all) != noErr) return true;
    for (UInt32 i = 0; i < size / sizeof *all; i++) {
        AudioObjectPropertyAddress in = { kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput, kAudioObjectPropertyElementMain };
        AudioObjectPropertyAddress runs = { kAudioDevicePropertyDeviceIsRunningSomewhere, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain };
        UInt32 streams = 0, on = 0, length = sizeof on;
        if (AudioObjectGetPropertyDataSize(all[i], &in, 0, NULL, &streams) != noErr || !streams) continue;
        if (AudioObjectGetPropertyData(all[i], &runs, 0, NULL, &length, &on) == noErr && on) return true;
    }
    return false;
}

// Why the keyboard isn't to be had now; NULL when it is.
static const char *not_now(void) {
    NSDictionary *session = CFBridgingRelease(CGSessionCopyCurrentDictionary());
    if (!session || ![session[(id)kCGSessionOnConsoleKey] boolValue]) return "nobody is logged in at the screen";
    if ([session[@"CGSSessionScreenIsLocked"] boolValue]) return "the screen is locked";
    if (untouched() < IDLE_SECONDS) return "someone used this Mac less than 5 minutes ago";
    if (covers_a_screen()) return "an app fills a screen";
    if (microphone_on()) return "a microphone is in use, as in a call";
    return NULL;
}

static void still_away(void) {
    if (untouched() < IDLE_SECONDS) stop(3, "stopped: someone is using this Mac", "");
}

// Before every event: nobody is there, and the app and its window have the keyboard. Otherwise nothing is sent.
static void must_have_it(void) {
    if (!g_focus) return;
    still_away();
    if (!NSApp.isActive || !g_win.isKeyWindow) stop(3, "stopped: the window doesn't have the keyboard", "");
}

// Ends the run at the user's first touch, and before FOCUS_SECONDS in any case. alarm() is there should this hang.
static void watch_the_user(void) {
    uint64_t began = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
        for (;; usleep(10000)) {
            still_away();
            if (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - began > (FOCUS_SECONDS - 2) * NSEC_PER_SEC) stop(142, "stopped: it took too long", "");
        }
    });
}

static void take_keyboard(void) {
    g_users = NSPasteboard.generalPasteboard, g_changes = g_users.changeCount;
    g_front = NSWorkspace.sharedWorkspace.frontmostApplication, g_top = top();
    watch_the_user();
}

// Puts the app that was in front there again, unless the user has gone to another since. False if it isn't there after a
// second, or if the user's pasteboard has changed.
static bool give_back(void) {
    if (!g_users) return true;
    if (top() == getpid()) [g_front activateWithOptions:0];
    for (int tries = 0; tries < 50 && top() != g_top; tries++) usleep(20000);
    bool back = top() == g_top;
    NSInteger changes = g_users.changeCount;
    fprintf(stderr, "drive: the app that was in front is %s\n", back ? "in front again" : "NOT in front");
    fprintf(stderr, "drive: the change count of the user's pasteboard was %ld before and is %ld now\n", (long)g_changes, (long)changes);
    return back && changes == g_changes;
}

// MARK: Out of the user's way

static void replace(Class class, SEL name, id block) {
    Method m = class_getInstanceMethod(class, name);
    if (!m) stop(1, "AppKit has no ", sel_getName(name));
    method_setImplementation(m, imp_implementationWithBlock(block));
}

// Only this process is told so, so the user's app keeps the keyboard and its window stays in front. This bypasses
// AppKit's key path (keys without command go straight to the window) and macOS's text input (letters go in by insertText:, so
// no dead keys, input methods, key repeat or autocorrection). Neither works in an app that isn't really active.
static void believe_in_keys(void) {
    if (g_focus) return;
    replace(NSWindow.class, @selector(isKeyWindow), ^BOOL(NSWindow *w) { return w == g_win; });
    replace(NSApplication.class, @selector(keyWindow), ^NSWindow *(id app) { (void)app; return g_win; });
    replace(NSApplication.class, @selector(isActive), ^BOOL(id app) { (void)app; return YES; });
    Method m = class_getInstanceMethod(NSTextView.class, @selector(keyDown:));
    void (*key_down)(id, SEL, NSEvent *) = (void *)method_getImplementation(m);
    method_setImplementation(m, imp_implementationWithBlock(^(NSTextView *t, NSEvent *e) {
        enum { NOT_TEXT = NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagFunction };
        unichar c = e.characters.length ? [e.characters characterAtIndex:0] : 0;
        if (c >= ' ' && c != NSDeleteCharacter && !(e.modifierFlags & NOT_TEXT)) [t insertText:e.characters replacementRange:NSMakeRange(NSNotFound, 0)];
        else key_down(t, @selector(keyDown:), e);
    }));
    // AppKit itself knows that the app isn't active, and would drop the plain keys.
    Method s = class_getInstanceMethod(NSApplication.class, @selector(sendEvent:));
    void (*send)(id, SEL, NSEvent *) = (void *)method_getImplementation(s);
    method_setImplementation(s, imp_implementationWithBlock(^(NSApplication *app, NSEvent *e) {
        bool plain = (e.type == NSEventTypeKeyDown || e.type == NSEventTypeKeyUp) && !(e.modifierFlags & NSEventModifierFlagCommand);
        if (plain) [g_win sendEvent:e];
        else send(app, @selector(sendEvent:), e);
    }));
    [g_win becomeKeyWindow];
}

static void stay_behind(void) {
    Method policy = class_getInstanceMethod(NSApplication.class, @selector(setActivationPolicy:));
    BOOL (*set_policy)(id, SEL, NSInteger) = (void *)method_getImplementation(policy);
    replace(NSApplication.class, @selector(setActivationPolicy:), ^BOOL(id app, NSInteger wanted) {
        (void)wanted;
        return set_policy(app, @selector(setActivationPolicy:), NSApplicationActivationPolicyAccessory);
    });
    replace(NSApplication.class, @selector(activateIgnoringOtherApps:), ^(id app, BOOL f) { (void)app, (void)f; });
    replace(NSApplication.class, @selector(activate), ^(id app) { (void)app; });
    replace(NSWindow.class, @selector(makeKeyWindow), ^(id w) { (void)w; });
    // An alert would lie over the user's windows.
    replace(NSWindow.class, @selector(setLevel:), ^(NSWindow *w, NSWindowLevel level) { (void)w, (void)level; });
    // They lie under the user's windows, which must not count, or the app would draw nothing.
    replace(NSWindow.class, @selector(occlusionState), ^NSWindowOcclusionState(NSWindow *w) {
        return w.isVisible && !g_covered ? NSWindowOcclusionStateVisible : 0;
    });
    // Asked for the real pointer and its button, macOS says far away and not pressed. The script's events carry their own.
    replace(object_getClass(NSEvent.class), @selector(mouseLocation), ^(id c) { (void)c; return NSMakePoint(-9000, -9000); });
    replace(object_getClass(NSEvent.class), @selector(pressedMouseButtons), ^NSUInteger(id c) { (void)c; return 0; });
    replace(NSWindow.class, @selector(mouseLocationOutsideOfEventStream), ^(id w) { (void)w; return NSMakePoint(-9000, -9000); });
    // The first window goes behind everything; the app's later ones just above it.
    __block __weak NSWindow *first = nil;
    void (^show)(NSWindow *) = ^(NSWindow *w) {
        w.ignoresMouseEvents = YES;
        NSWindow *under = first;
        if (under.isVisible && under != w) [w orderWindow:NSWindowAbove relativeTo:under.windowNumber];
        else [w orderWindow:NSWindowBelow relativeTo:0], first = w;
    };
    replace(NSWindow.class, @selector(makeKeyAndOrderFront:), ^(NSWindow *w, id sender) { (void)sender; show(w); });
    replace(NSWindow.class, @selector(orderFront:), ^(NSWindow *w, id sender) { (void)sender; show(w); });
    replace(NSWindow.class, @selector(orderFrontRegardless), ^(NSWindow *w) { show(w); });
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification object:nil queue:nil
        usingBlock:^(NSNotification *n) { (void)n; stop(4, "the app took the focus", ""); }];
}

// MARK: Events

static void on_main(dispatch_block_t work) { dispatch_sync(dispatch_get_main_queue(), work); }

static void mouse(NSEventType type, double x, double y, NSInteger clicks) {
    must_have_it();
    g_x = x, g_y = y;
    g_right = type == NSEventTypeRightMouseDown || type == NSEventTypeRightMouseUp;
    bool pressed = type == NSEventTypeLeftMouseDown || type == NSEventTypeLeftMouseDragged || type == NSEventTypeRightMouseDown;
    [NSApp postEvent:[NSEvent mouseEventWithType:type location:NSMakePoint(x, NSHeight(g_win.contentView.bounds) - y)
        modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil
        eventNumber:0 clickCount:clicks pressure:pressed ? 1 : 0] atStart:NO];
}

// Private: AppKit takes an event's place in its window from here, not from CGEventSetLocation.
extern void CGEventSetWindowLocation(CGEventRef e, CGPoint p);

static void post(CGEventRef e) {
    must_have_it();
    enum { WINDOW_NUMBER = 51 };
    CGEventSetIntegerValueField(e, WINDOW_NUMBER, g_win.windowNumber);
    CGEventSetTimestamp(e, clock_gettime_nsec_np(CLOCK_UPTIME_RAW));
    [NSApp postEvent:[NSEvent eventWithCGEvent:e] atStart:NO];
    CFRelease(e);
}

static void key(CGKeyCode code, CGEventFlags flags, NSString *text) {
    for (int down = 1; down >= 0; down--) {
        CGEventRef e = CGEventCreateKeyboardEvent(NULL, code, down);
        CGEventSetFlags(e, flags);
        if (text) {
            unichar units[32];
            NSUInteger n = MIN(text.length, 32u);
            [text getCharacters:units range:NSMakeRange(0, n)];
            CGEventKeyboardSetUnicodeString(e, n, units);
        }
        post(e);
    }
}

static void wheel(double x, double y, double dy) {
    CGEventRef e = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 1, (int32_t)dy);
    CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointer, g_win.windowNumber);
    CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointerThatCanHandleThisEvent, g_win.windowNumber);
    CGEventSetWindowLocation(e, CGPointMake(x, y));
    post(e);
}

// Calls `work` with 1 to `times`, evenly spread, on an absolute clock so late calls don't add up.
static void evenly(int times, void (^work)(int)) {
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    for (int i = 1; i <= times; i++) {
        on_main(^{ work(i); });
        uint64_t due = start + (uint64_t)i * NSEC_PER_SEC / PER_SECOND, now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        if (due > now) usleep((useconds_t)((due - now) / 1000));
    }
}

// MARK: Menus

static void choose(NSMenu *menu, NSString *path) {
    NSMenuItem *item = nil;
    for (NSString *title in [path componentsSeparatedByString:@"/"]) {
        if (item) menu = item.submenu;
        item = nil;
        for (NSMenuItem *one in menu.itemArray) if ([one.title isEqual:title] || [one.submenu.title isEqual:title]) item = one;
        if (!item || (!item.enabled && !item.submenu)) stop(1, item ? "this menu item is off: " : "no menu item ", path.UTF8String);
    }
    [NSApp sendAction:item.action to:item.target from:item];
}

// A real menu would open over the user's windows and take their next click, so its item is chosen without showing it.
static void answer_menus(void) {
    replace(NSMenu.class, @selector(popUpMenuPositioningItem:atLocation:inView:), ^BOOL(NSMenu *menu, NSMenuItem *item, NSPoint at, NSView *view) {
        (void)item;
        NSPoint in = [view convertPoint:at toView:nil];
        double x = in.x, y = NSHeight(g_win.contentView.bounds) - in.y;
        // A button's menu may open beside it, a right click's opens at the pointer.
        if (g_right && hypot(x - g_x, y - g_y) > 2) {
            stop(1, "the menu isn't at the click: ", [NSString stringWithFormat:@"%.0f %.0f for %.0f %.0f", x, y, g_x, g_y].UTF8String);
        }
        NSMutableArray *titles = [NSMutableArray new];
        for (NSMenuItem *one in menu.itemArray) [titles addObject:one.separatorItem ? @"-" : one.title];
        fprintf(stderr, "drive: menu at %.0f %.0f: %s\n", x, y, [titles componentsJoinedByString:@", "].UTF8String);
        NSString *path = g_pick;
        g_pick = nil;
        if (path) choose(menu, path);
        return path != nil;
    });
}

// MARK: Frames the display doesn't take

static void refuse_frames(void) {
    Method next = class_getInstanceMethod(CAMetalLayer.class, @selector(nextDrawable));
    id (*real)(id, SEL) = (void *)method_getImplementation(next);
    replace(CAMetalLayer.class, @selector(nextDrawable), ^id(id layer) {
        if (atomic_load(&g_drop) > 0) { atomic_fetch_sub(&g_drop, 1); return nil; }
        return real(layer, @selector(nextDrawable));
    });
}

// MARK: How busy the app is

static void count_turns(void) {
    SEL name = @selector(nextEventMatchingMask:untilDate:inMode:dequeue:);
    NSEvent *(*real)(id, SEL, NSEventMask, NSDate *, NSRunLoopMode, BOOL) = (void *)method_getImplementation(class_getInstanceMethod(NSApplication.class, name));
    replace(NSApplication.class, name, ^NSEvent *(id app, NSEventMask mask, NSDate *until, NSRunLoopMode mode, BOOL dequeue) {
        atomic_fetch_add(&g_turns, 1);
        return real(app, name, mask, until, mode, dequeue);
    });
}

static void turns(int ms, int least, int most) {
    atomic_store(&g_turns, 0);
    usleep((useconds_t)ms * 1000);
    int many = atomic_load(&g_turns);
    fprintf(stderr, "drive: %d turns in %d ms\n", many, ms);
    if (many < least || many > most) stop(1, "that is too few or too many", "");
}

// MARK: Faults

// Our own process and others of the same program; the one that isn't us is the guard.
static int same_program(pid_t *other) {
    char own[PROC_PIDPATHINFO_MAXSIZE] = "", path[PROC_PIDPATHINFO_MAXSIZE];
    pid_t all[8192];
    proc_pidpath(getpid(), own, sizeof own);
    int n = proc_listallpids(all, sizeof all), found = 0;
    for (int i = 0; i < n; i++) {
        if (proc_pidpath(all[i], path, sizeof path) <= 0 || strcmp(path, own)) continue;
        found++;
        if (all[i] != getpid()) *other = all[i];
    }
    return found;
}

static bool asked_by_app(void *from) { Dl_info info; return dladdr(from, &info) && strstr(info.dli_fname, "/Contents/MacOS/"); }

// Only what the app itself asks for is wrong, so AppKit goes on working.
static void plant_trap(void) {
    Class box = NSClassFromString(@"Composer");
    NSString *(*string)(id, SEL) = (void *)class_getMethodImplementation(box, @selector(string));
    NSRange (*selected)(id, SEL) = (void *)class_getMethodImplementation(box, @selector(selectedRange));
    __block int longer = 0;
    class_replaceMethod(box, @selector(selectedRange), imp_implementationWithBlock(^NSRange(id t) {
        if (!asked_by_app(__builtin_return_address(0))) return selected(t, @selector(selectedRange));
        longer = 2;
        return NSMakeRange(string(t, @selector(string)).length + 1, 0);
    }), "{_NSRange=QQ}@:");
    class_replaceMethod(box, @selector(string), imp_implementationWithBlock(^NSString *(id t) {
        NSString *real = string(t, @selector(string));
        return longer > 0 && asked_by_app(__builtin_return_address(0)) ? longer--, [real stringByAppendingString:@"x"] : real;
    }), "@@:");
}

// MARK: The script

static void find_window(NSString *title) {
    for (int tries = 0; tries < 200; tries++) {
        on_main(^{
            for (NSWindow *w in NSApp.windows) if (w.isVisible && [w.title isEqual:title]) g_win = w;
            g_win.ignoresMouseEvents = YES;
        });
        if ([g_win.title isEqual:title] && (!g_focus || (NSApp.isActive && g_win.isKeyWindow))) return;
        usleep(50000);
    }
    stop(1, g_focus ? "no window with the keyboard: " : "no window ", title.UTF8String);
}

// Runs eyes.swift beside the app, so its window goes on drawing meanwhile.
static void eyes(NSString *what, NSString *name) {
    NSString *out = @(getenv("DRIVE_OUT") ?: "."), *pid = @(getpid()).stringValue;
    NSString *program = @(getenv("DRIVE_EYES") ?: "eyes");
    NSArray<NSString *> *args = @[program, what, pid];
    if ([what isEqual:@"shot"]) args = [args arrayByAddingObjectsFromArray:@[g_win.title ?: @"", [NSString stringWithFormat:@"%@/%@.png", out, name]]];
    if ([what isEqual:@"pixel"]) args = [[args arrayByAddingObject:g_win.title ?: @""] arrayByAddingObjectsFromArray:[name componentsSeparatedByString:@" "]];
    if ([what isEqual:@"see"]) args = [args arrayByAddingObjectsFromArray:@[g_win.title ?: @"", name]];
    if ([what isEqual:@"press"] || [what isEqual:@"expect"]) args = [args arrayByAddingObject:name];
    char *argv[8] = { 0 };
    for (NSUInteger i = 0; i < args.count; i++) argv[i] = strdup(args[i].UTF8String);
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
    if ([what isEqual:@"ax"]) {
        posix_spawn_file_actions_addopen(&files, 1, [NSString stringWithFormat:@"%@/%@.ax", out, name].fileSystemRepresentation, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    }
    // eyes ends by itself after 8 seconds at most, unless it can't. play.sh finds its number here should this app end first.
    enum { TRIES = 500, EACH = 20000, REFUSED = 5, HUNG = 6 };
    NSString *number = [out stringByAppendingPathComponent:@"eyes.pid"];
    pid_t child;
    int status = -1;
    if (posix_spawn(&child, program.fileSystemRepresentation, &files, NULL, argv, environ) == 0) {
        [@(child).stringValue writeToFile:number atomically:YES encoding:NSUTF8StringEncoding error:NULL];
        int tries = 0;
        while (waitpid(child, &status, WNOHANG) == 0 && tries < TRIES) tries++, usleep(EACH);
        if (tries == TRIES) kill(child, SIGKILL), waitpid(child, NULL, 0), status = HUNG << 8;
        [NSFileManager.defaultManager removeItemAtPath:number error:NULL];
    }
    posix_spawn_file_actions_destroy(&files);
    for (NSUInteger i = 0; i < args.count; i++) free(argv[i]);
    int code = WIFEXITED(status) ? WEXITSTATUS(status) : 1;
    if (code == REFUSED) stop(REFUSED, "macOS refused the picture, the app is not at fault: ", what.UTF8String);
    if (code != 0) stop(code == HUNG ? HUNG : 1, code == HUNG ? "eyes got no answer: " : "this failed: ", [NSString stringWithFormat:@"%@ %@", what, name].UTF8String);
}

static CGEventFlags flags_in(NSString *s) {
    return ([s containsString:@"cmd"] ? kCGEventFlagMaskCommand : 0) | ([s containsString:@"shift"] ? kCGEventFlagMaskShift : 0)
        | ([s containsString:@"opt"] ? kCGEventFlagMaskAlternate : 0) | ([s containsString:@"ctrl"] ? kCGEventFlagMaskControl : 0);
}

// AppKit says so by itself only for a window that isn't behind others, as this one always is.
static void tell_seen(void) {
    [NSNotificationCenter.defaultCenter postNotificationName:NSWindowDidChangeOcclusionStateNotification object:g_win];
}

static void letters(NSString *text, void (^each)(NSString *)) {
    [text enumerateSubstringsInRange:NSMakeRange(0, text.length) options:NSStringEnumerationByComposedCharacterSequences
        usingBlock:^(NSString *one, NSRange r, NSRange e, BOOL *end) { (void)r, (void)e, (void)end, each(one); }];
}

static void run_line(NSString *line) {
    NSRange space = [line rangeOfString:@" "];
    NSString *name = space.length ? [line substringToIndex:space.location] : line;
    NSString *words = space.length ? [line substringFromIndex:NSMaxRange(space)] : @"";
    double a = 0, b = 0, c = 0, d = 0;
    sscanf(words.UTF8String, "%lf %lf %lf %lf", &a, &b, &c, &d);
    bool (^is)(NSString *) = ^bool(NSString *what) { return [name isEqual:what]; };
    if (!name.length || [name hasPrefix:@"#"] || is(@"launch") || is(@"again") || is(@"updated") || is(@"installed")) return;
    if (is(@"win")) find_window(words);
    else if (is(@"wait")) usleep((useconds_t)(a * 1000));
    else if (is(@"say")) fprintf(stderr, "drive: %s\n", words.UTF8String);
    else if (!g_win) stop(1, "name a window with win before ", name.UTF8String);
    else if (is(@"shot") || is(@"ax") || is(@"press") || is(@"pixel") || is(@"expect") || is(@"see")) eyes(name, words);
    else if (is(@"size")) on_main(^{ [g_win setContentSize:NSMakeSize(a, b)]; });
    else if (is(@"trap")) {
        on_main(^{ plant_trap(), key(0, 0, @"!"); });
        eyes(@"press", @"Mention");
        usleep(5000000), stop(1, "it didn't trap", "");
    }
    else if (is(@"flood")) on_main(^{ for (int i = 0; i < a; i += 1000) dprintf(2, "%999d\n", i); });
    else if (is(@"procs") || is(@"guard")) {
        pid_t guard = 0;
        int many = same_program(&guard);
        if (is(@"procs") && many != (int)a) stop(1, "processes of the app: ", @(many).stringValue.UTF8String);
        if (is(@"guard") && (!guard || kill(guard, [words isEqual:@"stop"] ? SIGSTOP : SIGKILL))) stop(1, "there is no guard", "");
        usleep(200000);
    } else if (is(@"lacks")) {
        eyes(@"ax", @"lacks");
        NSString *tree = [NSString stringWithContentsOfFile:[@(getenv("DRIVE_OUT") ?: ".") stringByAppendingPathComponent:@"lacks.ax"] encoding:NSUTF8StringEncoding error:NULL];
        if (!tree.length || [tree containsString:words]) stop(1, "it shouldn't say: ", words.UTF8String);
    } else if (is(@"quit")) {
        mark("done"), on_main(^{ [NSApp terminate:nil]; });
        usleep(10000000), stop(1, "it didn't quit", "");
    } else if (is(@"cover")) on_main(^{ g_covered = [words isEqual:@"on"], tell_seen(); });
    else if (is(@"hide")) on_main(^{ [g_win orderOut:nil], tell_seen(); });
    else if (is(@"show")) on_main(^{ [g_win orderFront:nil], tell_seen(); });
    else if (is(@"menu")) on_main(^{ choose(NSApp.mainMenu, words); });
    else if (is(@"pick")) on_main(^{ g_pick = words; });
    else if (is(@"move")) on_main(^{ mouse(NSEventTypeMouseMoved, a, b, 0); });
    else if (is(@"down")) on_main(^{ mouse(NSEventTypeLeftMouseDown, a, b, 1); });
    else if (is(@"up")) on_main(^{ mouse(NSEventTypeLeftMouseUp, g_x, g_y, 1); });
    else if (is(@"drag")) {
        double x = g_x, y = g_y;
        int steps = MAX(1, (int)(c * PER_SECOND / 1000));
        evenly(steps, ^(int i) { mouse(NSEventTypeLeftMouseDragged, x + (a - x) * i / steps, y + (b - y) * i / steps, 1); });
    } else if (is(@"click")) on_main(^{
        mouse(NSEventTypeMouseMoved, a, b, 0);
        for (int i = 1; i <= MAX(1, (int)c); i++) mouse(NSEventTypeLeftMouseDown, a, b, i), mouse(NSEventTypeLeftMouseUp, a, b, i);
    });
    else if (is(@"drop")) atomic_store(&g_drop, (int)a);
    else if (is(@"turns")) turns((int)a, (int)b, (int)c);
    else if (is(@"right")) on_main(^{ mouse(NSEventTypeRightMouseDown, a, b, 1), mouse(NSEventTypeRightMouseUp, a, b, 1); });
    else if (is(@"wheel")) evenly(MAX(1, (int)d), ^(int i) { (void)i; wheel(a, b, c); });
    else if (is(@"keys")) on_main(^{ believe_in_keys(); });
    else if (is(@"key")) {
        NSArray<NSString *> *parts = [words componentsSeparatedByString:@" then "];
        on_main(^{
            key((CGKeyCode)a, flags_in(parts[0]), nil);
            if (parts.count == 2) letters(parts[1], ^(NSString *one) { key(0, 0, one); });
        });
    }
    else if (is(@"clip")) [g_clip clearContents], [g_clip setString:words forType:NSPasteboardTypeString];
    else if (is(@"type")) {
        letters(words, ^(NSString *one) {
            on_main(^{ key(0, 0, one); });
            usleep(8000);
        });
    } else stop(1, "no command ", name.UTF8String);
}

__attribute__((constructor)) static void start(void) {
    // Not for eyes, nor for anything the app starts.
    unsetenv("DYLD_INSERT_LIBRARIES");
    const char *path = getenv("DRIVE_SCRIPT");
    NSString *script = path ? [NSString stringWithContentsOfFile:@(path) encoding:NSUTF8StringEncoding error:NULL] : nil;
    if (!script) stop(1, "can't read the script ", path ?: "(DRIVE_SCRIPT isn't set)");
    const char *focus = getenv("DRIVE_FOCUS") ?: "0", *why = !strcmp(focus, "0") ? NULL : not_now();
    if (!strcmp(focus, "check")) {
        fprintf(stderr, "drive: the keyboard %s%s\n", why ? "isn't to be had: " : "may be taken now", why ?: "");
        _exit(why ? 3 : 0);
    }
    if (why) stop(3, "refused --takes-focus: ", why);
    // Some of these windows may come up above the user's, so nobody may be there, in any copy, whoever opened it.
    if (getenv("DRIVE_AWAY")) {
        if ((why = not_now())) stop(3, "refused: ", why);
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{ for (;; usleep(10000)) still_away(); });
    }
    g_focus = !strcmp(focus, "1");
    alarm(g_focus ? FOCUS_SECONDS : LIMIT_SECONDS);
    if (g_focus) take_keyboard();
    else stay_behind(), answer_menus();
    refuse_frames();
    count_turns();
    g_clip = [NSPasteboard pasteboardWithUniqueName];
    replace(object_getClass(NSPasteboard.class), @selector(generalPasteboard), ^NSPasteboard *(id class) { (void)class; return g_clip; });
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
        for (NSString *line in [script componentsSeparatedByString:@"\n"]) run_line(line);
        if (atomic_load(&g_drop) > 0) stop(1, "frames were to be dropped, but the app never asked for that many", "");
        pthread_mutex_lock(&g_ending);
        if (!give_back()) _exit(1);
        mark("done");
        on_main(^{ [g_clip releaseGlobally]; });
        exit(0);
    });
}
