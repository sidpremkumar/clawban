// The app's item in the menu bar.
#import "shell.h"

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

// The first call puts the item there. It stays until the app ends.
void shell_tray(const uint8_t *text, size_t len, const uint8_t *count, size_t count_len, const uint8_t *label, size_t label_len) {
    static NSStatusItem *item;
    if (!item) item = [NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];
    item.menu = shell_make_menu(text, len, tray());
    item.button.title = text_of(count, count_len);
    item.button.image = tray_icon(count_len > 0);
    item.button.imagePosition = count_len ? NSImageLeading : NSImageOnly;
    item.button.toolTip = @"Clawban";
    item.button.accessibilityLabel = text_of(label, label_len);
}

void shell_to_front(void) {
    for (NSWindow *window in NSApp.windows) if (window.isMiniaturized) [window deminiaturize:nil];
    [NSApp activateIgnoringOtherApps:YES];
}
