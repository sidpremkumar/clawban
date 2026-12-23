// Right clicks, which Blood 0.0.19 hands to AppKit instead of its app, and the menu they open.
//
// This code never knows which card was clicked. It posts the click to Blood as a right button event, Blood finds the
// node under it as it does for the left button, and the card's own handler answers.
#import "board.h"

enum { MAX_WINDOWS = 8 };
static struct { uint64_t host; __weak NSWindow *window; } g_windows[MAX_WINDOWS];

uint64_t board_host_of(NSWindow *window) {
    for (int i = 0; i < MAX_WINDOWS; i++) {
        if (window && g_windows[i].window == window) return g_windows[i].host;
    }
    return 0;
}

// A hosted view, such as a web page, keeps its own right click. Blood's views are the ones named Ui….
static bool on_blood(NSWindow *window, NSPoint p) {
    NSView *content = window.contentView;
    NSView *hit = [content hitTest:[content.superview convertPoint:p fromView:nil]];
    return hit && (hit == content || [NSStringFromClass(hit.class) hasPrefix:@"Ui"]);
}

// Whether the click was one of Blood's.
static bool take_right_click(NSEvent *e) {
    uint64_t host = board_host_of(e.window);
    if (!host || !on_blood(e.window, e.locationInWindow)) return false;
    if (e.type == NSEventTypeRightMouseDown) {
        NSPoint p = board_point(e.window, e.locationInWindow);
        blood_ui_post_event(host, BLOOD_MOVE, 0, (int64_t)p.x, (int64_t)p.y);
        blood_ui_post_event(host, BLOOD_DOWN, BLOOD_RIGHT, (int64_t)p.x, (int64_t)p.y);
        // The menu takes the real release, so Blood gets its own now and doesn't keep the button down.
        blood_ui_post_event(host, BLOOD_UP, BLOOD_RIGHT, (int64_t)p.x, (int64_t)p.y);
    }
    return true;
}

// An NSEvent monitor is not enough. Monitors run in sendEvent:, and Blood's shell drops a right click over a popover
// that lies on a web view before it gets there. Every event leaves the queue here.
@interface BoardApplication : NSApplication
@end
@implementation BoardApplication
- (NSEvent *)nextEventMatchingMask:(NSEventMask)mask untilDate:(NSDate *)until inMode:(NSRunLoopMode)mode dequeue:(BOOL)dequeue {
    NSEvent *e = [super nextEventMatchingMask:mask untilDate:until inMode:mode dequeue:dequeue];
    bool right = e.type == NSEventTypeRightMouseDown || e.type == NSEventTypeRightMouseUp;
    // Menus read their events in another mode and keep them.
    if (!right || !dequeue || ![mode isEqual:NSDefaultRunLoopMode] || !take_right_click(e)) return e;
    return [NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0 timestamp:0
        windowNumber:0 context:nil subtype:0 data1:0 data2:0];
}
@end

// Before Blood opens anything: the first call to sharedApplication decides what NSApp is.
void board_start(void) {
    if (![[BoardApplication sharedApplication] isKindOfClass:BoardApplication.class]) {
        fprintf(stderr, "board: NSApp was made before board_start, so there are no right clicks\n");
    }
}

void board_watch_window(uint64_t host) {
    NSWindow *window = (__bridge NSWindow *)blood_mac_nswindow(host);
    if (!window || board_host_of(window)) return;
    for (int i = 0; i < MAX_WINDOWS; i++) {
        if (g_windows[i].window) continue;
        g_windows[i].host = host;
        g_windows[i].window = window;
        return;
    }
}

@interface BoardMenuTarget : NSObject
@property NSInteger picked;
- (void)pick:(NSMenuItem *)item;
@end
@implementation BoardMenuTarget
- (void)pick:(NSMenuItem *)item { self.picked = item.tag; }
@end

// Shows a menu at a point of the window's content and waits for it. `items` is one title a line, "-" for a separator.
// Answers the picked line, or -1.
int64_t board_popup(uint64_t host, float x, float y, const uint8_t *items, size_t len) {
    NSWindow *window = (__bridge NSWindow *)blood_mac_nswindow(host);
    if (!window) return -1;
    NSString *text = [[NSString alloc] initWithBytes:items length:len encoding:NSUTF8StringEncoding];
    BoardMenuTarget *target = [BoardMenuTarget new];
    target.picked = -1;
    NSMenu *menu = [NSMenu new];
    NSInteger tag = 0;
    for (NSString *title in [text componentsSeparatedByString:@"\n"]) {
        NSMenuItem *item = [title isEqual:@"-"] ? NSMenuItem.separatorItem
            : [[NSMenuItem alloc] initWithTitle:title action:@selector(pick:) keyEquivalent:@""];
        item.target = target;
        item.tag = tag++;
        [menu addItem:item];
    }
    NSView *view = window.contentView;
    NSPoint at = NSMakePoint(x, view.isFlipped ? y : NSHeight(view.bounds) - y);
    [menu popUpMenuPositioningItem:nil atLocation:at inView:view];
    // A Control-click's release went to the menu too.
    blood_ui_post_event(host, BLOOD_UP, 0, (int64_t)(x * 16), (int64_t)(y * 16));
    return target.picked;
}
