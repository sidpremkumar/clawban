// The app's item in the menu bar.
#import "shell.h"
#import <objc/runtime.h>

static ShellMenus *tray(void) {
    static ShellMenus *target;
    if (!target) target = [ShellMenus new], target.bar = true, target.picks = [NSMutableArray new];
    return target;
}

int64_t shell_tray_picked(void) {
    NSNumber *first = tray().picks.firstObject;
    if (first) [tray().picks removeObjectAtIndex:0];
    return first ? first.longLongValue : -1;
}

// A small board of three columns: outlines, or filled. macOS tints it for the menu bar.
static NSImage *tray_icon(bool filled) {
    NSImage *image = [NSImage imageWithSize:NSMakeSize(22, 22) flipped:YES drawingHandler:^BOOL(NSRect all) {
        (void)all;
        const NSRect columns[] = { { { 2, 4 }, { 5.5, 14 } }, { { 8.5, 4 }, { 5.5, 9 } }, { { 15, 4 }, { 5.5, 11.5 } } };
        for (int i = 0; i < 3; i++) {
            NSBezierPath *path = [NSBezierPath bezierPathWithRoundedRect:filled ? columns[i] : NSInsetRect(columns[i], 0.75, 0.75) xRadius:1 yRadius:1];
            path.lineWidth = 1.5;
            if (filled) [path fill]; else [path stroke];
        }
        return YES;
    }];
    image.template = YES;
    return image;
}

static NSString *text_of(const uint8_t *text, size_t len) { return [[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding] ?: @""; }

static NSStatusItem *g_item;

// The first call puts the item there. It stays until the app ends.
void shell_tray(const uint8_t *text, size_t len, const uint8_t *count, size_t count_len, const uint8_t *label, size_t label_len) {
    if (!g_item) g_item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    g_item.menu = shell_make_menu(text, len, tray());
    g_item.button.title = text_of(count, count_len);
    g_item.button.image = tray_icon(count_len > 0);
    g_item.button.imagePosition = count_len ? NSImageLeading : NSImageOnly;
    g_item.button.toolTip = @"Clawban";
    g_item.button.accessibilityLabel = text_of(label, label_len);
}

void shell_to_front(void) {
    for (NSWindow *window in NSApp.windows) if (window.isMiniaturized) [window deminiaturize:nil];
    [NSApp activateIgnoringOtherApps:YES];
}

// Blood's host calls this each time it shows a window, and has no other way to show one.
static void stays(id app, SEL call, BOOL others) { (void)app, (void)call, (void)others; }
void shell_stay_back(uint64_t on) {
    static IMP was;
    Method front = class_getInstanceMethod(NSApplication.class, @selector(activateIgnoringOtherApps:));
    if (on && !was) was = method_setImplementation(front, (IMP)stays);
    else if (!on && was) method_setImplementation(front, was), was = NULL;
}

// The window under the item, and what waits for it to lose the keyboard.
static uint64_t g_under;
static id g_leaves;

// Nothing waits for that any more. It is called when it happened, and before the window closes, which takes the keyboard from it too.
void shell_left_tray(uint64_t host) {
    if (!g_leaves || host != g_under) return;
    [NSNotificationCenter.defaultCenter removeObserver:g_leaves];
    g_leaves = nil;
}

// Under the item, and with the keyboard. It is asked to close as soon as something else gets that, as a menu does.
void shell_under_tray(uint64_t host) {
    NSWindow *window = shell_window(host);
    if (!window) return;
    NSWindow *bar = g_item.button.window;
    if (bar.screen) {
        NSRect at = [bar convertRectToScreen:[g_item.button convertRect:g_item.button.bounds toView:nil]], all = bar.screen.visibleFrame;
        CGFloat left = MAX(NSMinX(all), MIN(NSMidX(at) - NSWidth(window.frame) / 2, NSMaxX(all) - NSWidth(window.frame)));
        [window setFrameTopLeftPoint:NSMakePoint(left, NSMinY(at))];
    } else [window center];
    [window makeKeyAndOrderFront:nil];
    shell_left_tray(g_under);
    g_under = host;
    g_leaves = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidResignKeyNotification object:window queue:nil usingBlock:^(NSNotification *n) {
        (void)n;
        uint64_t left = host;
        shell_left_tray(left);
        enum { QUIT = 10 };
        if (shell_window(left)) blood_ui_post_event(left, QUIT, 0, 0, 0);
        shell_wake();
    }];
}
