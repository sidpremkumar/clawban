// The app's item in the menu bar.
#import "shell.h"

// The claw of the app's icon, by itself: its cable, the housing with the visor cut out, the stub under it and two prongs. Once something waits on the
// user it holds a block. macOS tints it for the menu bar.
static NSImage *tray_icon(bool holds) {
    NSImage *image = [NSImage imageWithSize:NSMakeSize(20, 22) flipped:YES drawingHandler:^BOOL(NSRect all) {
        (void)all;
        [NSColor.blackColor set];
        NSBezierPath *body = [NSBezierPath bezierPathWithRect:NSMakeRect(9, 1.5, 2, 4)];
        [body appendBezierPathWithRoundedRect:NSMakeRect(8.5, 9, 3, 3.5) xRadius:1 yRadius:1];
        [body fill];
        NSBezierPath *head = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(5.5, 4.5, 9, 6) xRadius:2.75 yRadius:2.75];
        [head appendBezierPathWithRoundedRect:NSMakeRect(7.5, 6.5, 5, 1.5) xRadius:0.75 yRadius:0.75];
        head.windingRule = NSWindingRuleEvenOdd;
        [head fill];
        for (int side = -1; side <= 1; side += 2) {
            NSBezierPath *prong = [NSBezierPath bezierPath];
            [prong moveToPoint:NSMakePoint(10 + side * 3.5, 10)];
            [prong appendBezierPathWithArcFromPoint:NSMakePoint(10 + side * 9.25, 12.75) toPoint:NSMakePoint(10 + side * 5.75, 19.25) radius:2];
            [prong lineToPoint:NSMakePoint(10 + side * 5.75, 19.25)];
            prong.lineWidth = 2.25, prong.lineCapStyle = NSLineCapStyleRound;
            [prong stroke];
        }
        if (holds) [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(7, 14, 6, 6) xRadius:1.5 yRadius:1.5] fill];
        return YES;
    }];
    image.template = YES;
    return image;
}

static NSStatusItem *g_item;

// The first call puts the item there. It stays until the app ends.
void shell_tray(const uint8_t *text, size_t len, const uint8_t *count, size_t count_len, const uint8_t *label, size_t label_len) {
    if (!g_item) g_item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    g_item.menu = shell_make_menu(text, len, shell_menus(1));
    g_item.button.title = shell_text(count, count_len);
    g_item.button.image = tray_icon(count_len > 0);
    g_item.button.imagePosition = count_len ? NSImageLeading : NSImageOnly;
    g_item.button.toolTip = @"Clawban";
    g_item.button.accessibilityLabel = shell_text(label, label_len);
}

void shell_to_front(void) {
    for (NSWindow *window in NSApp.windows) if (window.isMiniaturized) [window deminiaturize:nil];
    [NSApp activateIgnoringOtherApps:YES];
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
