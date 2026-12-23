// Test only: play.sh loads this library into the app, so the app itself holds nothing of it. It plays a script of real
// NSEvents into the app's own queue; from there they take the path a hand's would.
//
// It keeps the app out of the user's way: no Dock icon, never active, its windows behind all others and deaf to the real
// pointer, and a pasteboard of its own. With DRIVE_FOCUS=1 (play.sh --takes-focus) the app may come forward and take the
// keyboard, but only on a Mac nobody has touched for 5 minutes, and it stops as soon as someone does.
//
// One command a line; points from the content's top left:
//   win TITLE (waits for it; the rest goes to this window) · size W H · wait MS · say WORDS
//   move X Y · down X Y · drag X Y MS · up · click X Y [COUNT] · right X Y · wheel X Y DY [TIMES]
//   key CODE [cmd,shift,opt,ctrl] · type TEXT · shot NAME · ax NAME · press LABEL (through accessibility)
//   expect WORDS (waits for them in the accessibility tree) · see WORDS (waits for them in the window's picture, which can be
//   a few tenths of a second behind that tree: use it before a shot)
// The app ends after the last line. Exit codes: 0 all done, 1 a command failed, 3 the focus isn't to be had, 4 the app
// became active though it shouldn't, 142 the script took over two minutes.
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#include <spawn.h>
#include <sys/wait.h>
#include <time.h>

extern char **environ;
static NSWindow *g_win;
static double g_x, g_y;
static bool g_focus;
static NSPasteboard *g_clip;

enum { IDLE_SECONDS = 300, LIMIT_SECONDS = 120, PER_SECOND = 120 };

_Noreturn static void stop(int code, const char *why, const char *what) {
    fprintf(stderr, "drive: %s%s\n", why, what);
    _exit(code);
}

// Seconds since the keyboard, mouse or trackpad was last touched. Events posted in here don't count.
static double untouched(void) { return CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kCGAnyInputEventType); }

// MARK: Out of the user's way

static void replace(Class class, SEL name, id block) {
    Method m = class_getInstanceMethod(class, name);
    if (!m) stop(1, "AppKit has no ", sel_getName(name));
    method_setImplementation(m, imp_implementationWithBlock(block));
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
    g_x = x, g_y = y;
    bool pressed = type == NSEventTypeLeftMouseDown || type == NSEventTypeLeftMouseDragged || type == NSEventTypeRightMouseDown;
    [NSApp postEvent:[NSEvent mouseEventWithType:type location:NSMakePoint(x, NSHeight(g_win.contentView.bounds) - y)
        modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil
        eventNumber:0 clickCount:clicks pressure:pressed ? 1 : 0] atStart:NO];
}

// Private: AppKit takes an event's place in its window from here, not from CGEventSetLocation.
extern void CGEventSetWindowLocation(CGEventRef e, CGPoint p);

static void post(CGEventRef e) {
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

// MARK: The script

static void find_window(NSString *title) {
    for (int tries = 0; tries < 200; tries++) {
        on_main(^{
            for (NSWindow *w in NSApp.windows) if (w.isVisible && [w.title isEqual:title]) g_win = w;
            g_win.ignoresMouseEvents = YES;
        });
        if ([g_win.title isEqual:title]) return;
        usleep(50000);
    }
    stop(1, "no window ", title.UTF8String);
}

// Runs eyes.swift beside the app, so its window goes on drawing meanwhile.
static void eyes(NSString *what, NSString *name) {
    NSString *out = @(getenv("DRIVE_OUT") ?: "."), *pid = @(getpid()).stringValue;
    NSArray<NSString *> *args = @[@"eyes", what, pid];
    if ([what isEqual:@"shot"]) args = [args arrayByAddingObjectsFromArray:@[g_win.title ?: @"", [NSString stringWithFormat:@"%@/%@.png", out, name]]];
    if ([what isEqual:@"see"]) args = [args arrayByAddingObjectsFromArray:@[g_win.title ?: @"", name]];
    if ([what isEqual:@"press"] || [what isEqual:@"expect"]) args = [args arrayByAddingObject:name];
    char *argv[8] = { 0 };
    for (NSUInteger i = 0; i < args.count; i++) argv[i] = strdup(args[i].UTF8String);
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
    if ([what isEqual:@"ax"]) {
        posix_spawn_file_actions_addopen(&files, 1, [NSString stringWithFormat:@"%@/%@.ax", out, name].fileSystemRepresentation, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    }
    pid_t child;
    int status = -1;
    if (posix_spawn(&child, getenv("DRIVE_EYES") ?: "eyes", &files, NULL, argv, environ) == 0) waitpid(child, &status, 0);
    posix_spawn_file_actions_destroy(&files);
    for (NSUInteger i = 0; i < args.count; i++) free(argv[i]);
    if (status != 0) stop(1, "this failed: ", [NSString stringWithFormat:@"%@ %@", what, name].UTF8String);
}

static CGEventFlags flags_in(NSString *s) {
    return ([s containsString:@"cmd"] ? kCGEventFlagMaskCommand : 0) | ([s containsString:@"shift"] ? kCGEventFlagMaskShift : 0)
        | ([s containsString:@"opt"] ? kCGEventFlagMaskAlternate : 0) | ([s containsString:@"ctrl"] ? kCGEventFlagMaskControl : 0);
}

static void run_line(NSString *line) {
    NSRange space = [line rangeOfString:@" "];
    NSString *name = space.length ? [line substringToIndex:space.location] : line;
    NSString *words = space.length ? [line substringFromIndex:NSMaxRange(space)] : @"";
    double a = 0, b = 0, c = 0, d = 0;
    sscanf(words.UTF8String, "%lf %lf %lf %lf", &a, &b, &c, &d);
    bool (^is)(NSString *) = ^bool(NSString *what) { return [name isEqual:what]; };
    if (!name.length || [name hasPrefix:@"#"] || is(@"launch")) return;
    if (is(@"win")) find_window(words);
    else if (is(@"wait")) usleep((useconds_t)(a * 1000));
    else if (is(@"say")) fprintf(stderr, "drive: %s\n", words.UTF8String);
    else if (!g_win) stop(1, "name a window with win before ", name.UTF8String);
    else if (is(@"shot") || is(@"ax") || is(@"press") || is(@"expect") || is(@"see")) eyes(name, words);
    else if (is(@"size")) on_main(^{ [g_win setContentSize:NSMakeSize(a, b)]; });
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
    else if (is(@"right")) on_main(^{ mouse(NSEventTypeRightMouseDown, a, b, 1), mouse(NSEventTypeRightMouseUp, a, b, 1); });
    else if (is(@"wheel")) evenly(MAX(1, (int)d), ^(int i) { (void)i; wheel(a, b, c); });
    else if (is(@"key")) on_main(^{ key((CGKeyCode)a, flags_in(words), nil); });
    else if (is(@"type")) {
        [words enumerateSubstringsInRange:NSMakeRange(0, words.length) options:NSStringEnumerationByComposedCharacterSequences
            usingBlock:^(NSString *one, NSRange r, NSRange e, BOOL *end) {
            (void)r, (void)e, (void)end;
            on_main(^{ key(0, 0, one); });
            usleep(8000);
        }];
    } else stop(1, "no command ", name.UTF8String);
}

__attribute__((constructor)) static void start(void) {
    // Not for eyes, nor for anything the app starts.
    unsetenv("DYLD_INSERT_LIBRARIES");
    const char *path = getenv("DRIVE_SCRIPT");
    NSString *script = path ? [NSString stringWithContentsOfFile:@(path) encoding:NSUTF8StringEncoding error:NULL] : nil;
    if (!script) stop(1, "can't read the script ", path ?: "(DRIVE_SCRIPT isn't set)");
    g_focus = getenv("DRIVE_FOCUS") && !strcmp(getenv("DRIVE_FOCUS"), "1");
    if (g_focus && untouched() < IDLE_SECONDS) {
        stop(3, "refused --takes-focus: someone used this Mac less than 5 minutes ago", "");
    }
    alarm(LIMIT_SECONDS);
    if (!g_focus) stay_behind();
    g_clip = [NSPasteboard pasteboardWithUniqueName];
    replace(object_getClass(NSPasteboard.class), @selector(generalPasteboard), ^NSPasteboard *(id class) { (void)class; return g_clip; });
    double before = untouched();
    uint64_t began = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
        for (NSString *line in [script componentsSeparatedByString:@"\n"]) {
            double passed = (double)(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - began) / NSEC_PER_SEC;
            if (g_focus && untouched() < before + passed - 1) stop(3, "stopped: someone is using this Mac", "");
            run_line(line);
        }
        on_main(^{ [g_clip releaseGlobally]; });
        exit(0);
    });
}
