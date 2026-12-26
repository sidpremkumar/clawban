// Test only: play.sh loads this library into the app, so the app itself holds nothing of it. It plays a script of real
// NSEvents into the app's own queue; from there they take the path a hand's would.
//
// It keeps the app out of the user's way: no Dock icon, never active, its windows behind all others and deaf to the real
// pointer, and a pasteboard of its own. All events go into the app's own queue: no other app can get one, whatever is in front.
//
// With DRIVE_FOCUS=1 (play.sh --takes-focus) the app comes forward and takes the keyboard. play.sh asks first whether it may,
// and ends the app when someone touches the Mac; this file knows nothing of that.
//
// With DRIVE_INSIDE=1 (play.sh --locked) inside.m answers what eyes.swift answers else.
//
// One command a line; points from the content's top left:
//   win TITLE (waits for it; the rest goes to this window) · size W H · wait MS · say WORDS
//   move X Y · down X Y · drag X Y MS · up · click X Y [COUNT] · right X Y · wheel X Y DY [TIMES]
//   heard WORDS (as if whoever listens had heard them: they wait in heard.txt in the app's folder, and the app looks there while it is played)
//   keys (from here on the window believes that it has the keyboard; the user's app keeps it. Plain keys then bypass AppKit's
//   key path and macOS's text input, see believe_in_keys: this shows what a view does with a key, not that one gets there) ·
//   key CODE [cmd,shift,opt,ctrl] [then TEXT] (TEXT waits already when the key is read, as on a busy Mac) · type TEXT ·
//   clip TEXT (puts it on the app's own pasteboard) · clip-picture W H RRGGBB (the same with a picture of one colour, as TIFF only) · shot NAME · ax NAME · press LABEL (through accessibility)
//   expect WORDS (waits for them in the accessibility tree) · see WORDS (waits for them in the window's picture, which can be
//   a few tenths of a second behind that tree: use it before a shot)
//   gone WORDS (waits until they aren't in that tree) · opened URL (the web address that the app last gave to the user's browser,
//   which never gets it here)
//   drop N (the display takes none of the next N frames) · turns MS LEAST MOST (fails unless the app looks for events that many
//   times meanwhile)
//   pixel X Y RRGGBB (waits until the window's picture has about that colour there)
//   trap (the box to write in says that its caret is past its text, and "!" is typed: that traps in Blood) ·
//   guard kill|stop (the process that watches the app) · flood BYTES (to standard error, on the main thread) · procs N (fails
//   unless that many processes of the app run, guards too) · lacks WORDS (not in the accessibility tree now) · quit (as from the
//   Dock or an updater; the app has to end by itself)
//   cover on|off (as if other windows lay over it or not; it counts as seen until then) · hide · show · menu PATH (picks
//   an item of the menu bar, such as View/Theme/Light) · calm on|off (as if Reduce Motion were on in macOS's settings, or not) · slow N (what Core Animation moves takes N times as long, for a picture on its way; 1 as ever) · pick PATH (the same in the right-click menu that opens next)
// The app ends after the last line. Exit codes: 0 all done, 1 a command failed, 3 the focus isn't to be had, 4 the app
// became active though it shouldn't, 5 macOS doesn't let us take pictures, 6 eyes.swift hung, 142 the script took over two minutes, or 8 seconds with the focus.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
#include <dlfcn.h>
#include <libproc.h>
#include <pthread.h>
#include <spawn.h>
#include <stdatomic.h>
#include <sys/wait.h>
#include <time.h>

extern char **environ;
NSString *inside(NSString *what, NSString *name, NSString *path, NSWindow *window);
void inside_frame(CAMetalLayer *layer, id<CAMetalDrawable> frame);
static NSWindow *g_win;
static double g_x, g_y;
static NSEventModifierFlags g_mods;
static bool g_focus, g_inside;
static NSPasteboard *g_clip;
static bool g_covered;
static NSString *g_pick, *g_opened;
static bool g_right;
static atomic_int g_drop, g_turns;

enum { LIMIT_SECONDS = 120, FOCUS_SECONDS = 10, PER_SECOND = 120 };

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

// MARK: The keyboard

// The user's own pasteboard, only ever asked how often it changed; the app that was in front, and whose window was.
static NSPasteboard *g_users;
static NSInteger g_changes;
static NSRunningApplication *g_front;
static pid_t g_top;

// Whose the front one of the ordinary windows on the screen is.
static pid_t top(void) {
    NSArray *all = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    all = [all filteredArrayUsingPredicate:[NSPredicate predicateWithFormat:@"%K == 0", (id)kCGWindowLayer]];
    return [all.firstObject[(id)kCGWindowOwnerPID] intValue];
}

// Before every event: the app and its window have the keyboard. Otherwise nothing is sent.
static void must_have_it(void) {
    if (g_focus && (!NSApp.isActive || !g_win.isKeyWindow)) stop(3, "stopped: the window doesn't have the keyboard", "");
}

static void take_keyboard(void) {
    g_users = NSPasteboard.generalPasteboard, g_changes = g_users.changeCount;
    g_front = NSWorkspace.sharedWorkspace.frontmostApplication, g_top = top();
    // alarm() is there should this hang.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (FOCUS_SECONDS - 2) * NSEC_PER_SEC), dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0),
                   ^{ stop(142, "stopped: it took too long", ""); });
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
    // While an app starts, AppKit itself asks macOS to bring it to the front, and gets that when the terminal's own app is in front.
    // One that is "prohibited" can't come there, so it is that until it has started.
    __block NSApplicationActivationPolicy now = NSApplicationActivationPolicyProhibited;
    void (^obey)(void) = ^{ set_policy(NSApp, @selector(setActivationPolicy:), now); };
    replace(NSApplication.class, @selector(setActivationPolicy:), ^BOOL(id app, NSInteger wanted) { (void)app, (void)wanted; obey(); return YES; });
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserverForName:NSApplicationWillFinishLaunchingNotification object:nil queue:nil usingBlock:^(NSNotification *n) { (void)n; obey(); }];
    [center addObserverForName:NSApplicationDidFinishLaunchingNotification object:nil queue:nil usingBlock:^(NSNotification *n) {
        (void)n;
        dispatch_async(dispatch_get_main_queue(), ^{ now = NSApplicationActivationPolicyAccessory, obey(); });
    }];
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
        modifierFlags:g_mods timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil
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
    replace(CAMetalLayer.class, @selector(nextDrawable), ^id(CAMetalLayer *layer) {
        if (atomic_load(&g_drop) > 0) { atomic_fetch_sub(&g_drop, 1); return nil; }
        // Else nothing but the display may read the frame.
        if (g_inside && layer.framebufferOnly) layer.framebufferOnly = NO;
        id frame = real(layer, @selector(nextDrawable));
        if (g_inside) inside_frame(layer, frame);
        return frame;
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
static int same_program(pid_t *guard) {
    char own[PROC_PIDPATHINFO_MAXSIZE] = "", path[PROC_PIDPATHINFO_MAXSIZE], beside[PROC_PIDPATHINFO_MAXSIZE + 32];
    pid_t all[8192];
    proc_pidpath(getpid(), own, sizeof own);
    snprintf(beside, sizeof beside, "%.*sclawban-guard", (int)(strrchr(own, '/') + 1 - own), own);
    int n = proc_listallpids(all, sizeof all), found = 0;
    for (int i = 0; i < n; i++) {
        if (proc_pidpath(all[i], path, sizeof path) <= 0 || (strcmp(path, own) && strcmp(path, beside))) continue;
        found++;
        if (!strcmp(path, beside)) *guard = all[i];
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

// The window lies behind the user's, so the display takes none of its frames, and macOS may leave the last one the app sent out of a picture
// until something else of the window changes. This changes nothing that shows, and a frame that the app never sent stays missing.
static void take_last_frame(void) {
    static bool less;
    less = !less;
    [CATransaction begin];
    CATransaction.disableActions = YES;
    g_win.contentView.layer.opacity = less ? 0.9999f : 1;
    [CATransaction commit];
}

// Runs eyes.swift beside the app, so its window goes on drawing meanwhile.
static void eyes(NSString *what, NSString *name) {
    NSString *out = @(getenv("DRIVE_OUT") ?: "."), *pid = @(getpid()).stringValue;
    if (g_inside) {
        NSString *why = inside(what, name, [NSString stringWithFormat:@"%@/%@.%@", out, name, [what isEqual:@"ax"] ? @"ax" : @"png"], g_win);
        if (why) stop(1, "this failed: ", [NSString stringWithFormat:@"%@ %@: %@", what, name, why].UTF8String);
        return;
    }
    NSString *program = @(getenv("DRIVE_EYES") ?: "eyes");
    NSArray<NSString *> *args = @[program, what, pid];
    if ([what isEqual:@"shot"]) args = [args arrayByAddingObjectsFromArray:@[g_win.title ?: @"", [NSString stringWithFormat:@"%@/%@.png", out, name]]];
    if ([what isEqual:@"pixel"]) args = [[args arrayByAddingObject:g_win.title ?: @""] arrayByAddingObjectsFromArray:[name componentsSeparatedByString:@" "]];
    if ([what isEqual:@"see"]) args = [args arrayByAddingObjectsFromArray:@[g_win.title ?: @"", name]];
    if ([what isEqual:@"press"] || [what isEqual:@"expect"] || [what isEqual:@"gone"]) args = [args arrayByAddingObject:name];
    char *argv[8] = { 0 };
    for (NSUInteger i = 0; i < args.count; i++) argv[i] = strdup(args[i].UTF8String);
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
    if ([what isEqual:@"ax"]) {
        posix_spawn_file_actions_addopen(&files, 1, [NSString stringWithFormat:@"%@/%@.ax", out, name].fileSystemRepresentation, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    }
    // eyes ends by itself after 8 seconds at most, unless it can't. play.sh finds its number here should this app end first.
    enum { TRIES = 500, EACH = 20000, AGAIN = 10, REFUSED = 5, HUNG = 6 };
    NSString *number = [out stringByAppendingPathComponent:@"eyes.pid"];
    pid_t child;
    int status = -1;
    if (posix_spawn(&child, program.fileSystemRepresentation, &files, NULL, argv, environ) == 0) {
        [@(child).stringValue writeToFile:number atomically:YES encoding:NSUTF8StringEncoding error:NULL];
        int tries = 0;
        while (waitpid(child, &status, WNOHANG) == 0 && tries < TRIES) {
            if (tries++ % AGAIN == 0) dispatch_async(dispatch_get_main_queue(), ^{ take_last_frame(); });
            usleep(EACH);
        }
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
    else if (is(@"shot") || is(@"ax") || is(@"press") || is(@"pixel") || is(@"expect") || is(@"gone") || is(@"see")) eyes(name, words);
    else if (is(@"size")) on_main(^{ [g_win setContentSize:NSMakeSize(a, b)]; });
    else if (is(@"trap")) {
        on_main(^{ plant_trap(), key(0, 0, @"!"); });
        usleep(5000000), stop(1, "it didn't trap", "");
    }
    else if (is(@"heard")) {
        NSString *path = [@(getenv("CLAWBAN_HOME") ?: ".") stringByAppendingPathComponent:@"heard.txt"];
        if (![words writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:NULL]) stop(1, "can't write what is heard: ", path.UTF8String);
        // So that the app's loop turns.
        on_main(^{ mouse(NSEventTypeMouseMoved, g_x, g_y, 0); });
    }
    else if (is(@"opened")) {
        __block bool same;
        on_main(^{ same = [g_opened isEqual:words]; });
        if (!same) stop(1, "it didn't open ", words.UTF8String);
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
    } else if (is(@"calm")) on_main(^{
        BOOL calm = [words isEqual:@"on"];
        method_setImplementation(class_getInstanceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion)), imp_implementationWithBlock(^BOOL(id me) { (void)me; return calm; }));
        [NSWorkspace.sharedWorkspace.notificationCenter postNotificationName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil];
    });
    else if (is(@"slow")) on_main(^{ g_win.contentView.layer.speed = a > 0 ? (float)(1 / a) : 1; });
    else if (is(@"cover")) on_main(^{ g_covered = [words isEqual:@"on"], tell_seen(); });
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
    else if (is(@"flags")) on_main(^{
        g_mods = ([words containsString:@"opt"] ? NSEventModifierFlagOption : 0) | ([words containsString:@"cmd"] ? NSEventModifierFlagCommand : 0)
            | ([words containsString:@"shift"] ? NSEventModifierFlagShift : 0) | ([words containsString:@"ctrl"] ? NSEventModifierFlagControl : 0);
        [NSApp postEvent:[NSEvent keyEventWithType:NSEventTypeFlagsChanged location:NSMakePoint(g_x, NSHeight(g_win.contentView.bounds) - g_y)
            modifierFlags:g_mods timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil
            characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:58] atStart:NO];
    });
    else if (is(@"keys")) on_main(^{ believe_in_keys(); });
    else if (is(@"key")) {
        NSArray<NSString *> *parts = [words componentsSeparatedByString:@" then "];
        on_main(^{
            key((CGKeyCode)a, flags_in(parts[0]), nil);
            if (parts.count == 2) letters(parts[1], ^(NSString *one) { key(0, 0, one); });
        });
    }
    else if (is(@"clip")) [g_clip clearContents], [g_clip setString:words forType:NSPasteboardTypeString];
    else if (is(@"clip-picture")) {
        unsigned rgb = (unsigned)strtoul([words componentsSeparatedByString:@" "].lastObject.UTF8String, NULL, 16);
        NSImage *one = [NSImage imageWithSize:NSMakeSize(a, b) flipped:NO drawingHandler:^BOOL(NSRect all) {
            [[NSColor colorWithSRGBRed:(rgb >> 16 & 255) / 255.0 green:(rgb >> 8 & 255) / 255.0 blue:(rgb & 255) / 255.0 alpha:1] setFill];
            return NSRectFill(all), YES;
        }];
        [g_clip clearContents], [g_clip setData:one.TIFFRepresentation forType:NSPasteboardTypeTIFF];
    }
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
    g_focus = !strcmp(getenv("DRIVE_FOCUS") ?: "0", "1");
    g_inside = !strcmp(getenv("DRIVE_INSIDE") ?: "0", "1");
    alarm(g_focus ? FOCUS_SECONDS : LIMIT_SECONDS);
    if (g_focus) take_keyboard();
    else stay_behind(), answer_menus();
    refuse_frames();
    count_turns();
    g_clip = [NSPasteboard pasteboardWithUniqueName];
    replace(object_getClass(NSPasteboard.class), @selector(generalPasteboard), ^NSPasteboard *(id class) { (void)class; return g_clip; });
    // A case may press a link, but nothing opens in the user's browser.
    replace(object_getClass(NSWorkspace.sharedWorkspace), @selector(openURL:), ^BOOL(id space, NSURL *url) { (void)space; g_opened = url.absoluteString; return YES; });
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
