// Loaded into whichever app is measured (DYLD_INSERT_LIBRARIES), so that both sides are treated and counted alike. It
//   counts frames: every drawable the app takes from a CAMetalLayer. What Core Animation itself moves is in no app's count
//   keeps the app from taking the focus, unless MEASURE_FOCUS is set: its window floats over the others, never becomes
//     key, and lets the real pointer through
//   opens the window at 1400 x 900, whatever size the app asked for
//   answers "no" for the user when the app asks to send notifications
//   tells usage.swift, through the file MEASURE_SHARED, how often its window was covered or the focus changed hands.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
#include <stdatomic.h>
#include <sys/mman.h>

typedef struct { _Atomic uint64_t frames, active, covered, changes; } Shared;
static Shared *shared;
static bool focus;

static IMP swap(Class c, SEL name, id block) {
    Method m = class_getInstanceMethod(c, name);
    return m ? method_setImplementation(m, imp_implementationWithBlock(block)) : NULL;
}

static void look(void) {
    bool active = NSApp.active, covered = false;
    for (NSWindow *w in NSApp.windows)
        if (w.visible && w.level <= NSFloatingWindowLevel && w.frame.size.width > 600)
            covered |= !(w.occlusionState & NSWindowOcclusionStateVisible);
    if (active != shared->active || covered != shared->covered) shared->changes++;
    shared->active = active;
    shared->covered = covered;
}

static void place(NSWindow *w) {
    static bool sized;
    if (w.frame.size.width <= 600) return;
    if (!sized) [w setContentSize:NSMakeSize(1400, 900)];
    sized = true;
    if (focus) return;
    w.level = NSFloatingWindowLevel;
    w.ignoresMouseEvents = YES;
}

__attribute__((constructor)) static void begin(void) {
    unsetenv("DYLD_INSERT_LIBRARIES");  // What the app starts is not the app.
    const char *path = getenv("MEASURE_SHARED");
    int file = path ? open(path, O_RDWR) : -1;
    if (file < 0) return;
    shared = mmap(NULL, sizeof *shared, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
    focus = getenv("MEASURE_FOCUS") != NULL;

    __block id (*next)(id, SEL) = NULL;
    next = (void *)swap(CAMetalLayer.class, @selector(nextDrawable), ^id(id layer) {
        id drawable = next(layer, @selector(nextDrawable));
        if (drawable) shared->frames++;
        return drawable;
    });
    __block void (*front)(id, SEL) = NULL, (*key)(id, SEL, id) = NULL;
    front = (void *)swap(NSWindow.class, @selector(orderFrontRegardless), ^(NSWindow *w) {
        place(w);
        front(w, @selector(orderFrontRegardless));
    });
    key = (void *)swap(NSWindow.class, @selector(makeKeyAndOrderFront:), ^(NSWindow *w, id sender) {
        place(w);
        if (focus) key(w, @selector(makeKeyAndOrderFront:), sender);
        else front(w, @selector(orderFrontRegardless));
    });
    if (!focus) {
        swap(NSApplication.class, @selector(activateIgnoringOtherApps:), ^(id app, BOOL f) {});
        swap(NSApplication.class, @selector(activate), ^(id app) {});
        swap(NSWindow.class, @selector(makeKeyWindow), ^(id w) {});
        // Asked where the real pointer is, macOS says far away. The events usage.swift sends carry their own place.
        swap(object_getClass(NSEvent.class), @selector(mouseLocation), ^(id c) { return NSMakePoint(-9000, -9000); });
        swap(NSWindow.class, @selector(mouseLocationOutsideOfEventStream), ^(id w) { return NSMakePoint(-9000, -9000); });
    }
    Class center = NSClassFromString(@"UNUserNotificationCenter");
    swap(center, NSSelectorFromString(@"requestAuthorizationWithOptions:completionHandler:"),
         ^(id c, NSUInteger options, void (^done)(BOOL, NSError *)) { if (done) done(NO, nil); });
    NSNotificationCenter *news = NSNotificationCenter.defaultCenter;
    for (NSNotificationName name in @[NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification,
                                      NSWindowDidChangeOcclusionStateNotification])
        [news addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { look(); }];
}
