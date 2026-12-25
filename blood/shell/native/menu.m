// The menu bar and right-click menus, from the lines of text that menu.blood writes: depth, flags, keys, title.
#import "shell.h"

@implementation ShellMenus
- (void)pick:(NSMenuItem *)item {
    [self.picks addObject:@(item.tag)];
    if (self.bar) shell_wake();
}
@end

// "⇧⌘N" as AppKit has it. The last character is the key.
static void set_keys(NSMenuItem *item, NSString *keys) {
    if (!keys.length) return;
    NSDictionary<NSString *, NSNumber *> *marks = @{ @"⌃": @(NSEventModifierFlagControl), @"⌥": @(NSEventModifierFlagOption),
        @"⇧": @(NSEventModifierFlagShift), @"⌘": @(NSEventModifierFlagCommand) };
    NSEventModifierFlags flags = 0;
    for (NSUInteger i = 0; i + 1 < keys.length; i++) flags |= marks[[keys substringWithRange:NSMakeRange(i, 1)]].unsignedIntegerValue;
    item.keyEquivalent = [keys substringFromIndex:keys.length - 1].lowercaseString;
    item.keyEquivalentModifierMask = flags;
}

static NSMenuItem *make_item(NSArray<NSString *> *parts, ShellMenus *target, NSInteger tag) {
    NSArray<NSString *> *how = [parts[1] componentsSeparatedByString:@":"];
    NSString *flags = how[0], *title = parts[3];
    if ([title isEqual:@"-"]) return NSMenuItem.separatorItem;
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:title action:@selector(pick:) keyEquivalent:@""];
    set_keys(item, parts[2]);
    item.target = target;
    item.tag = tag;
    if (how.count > 1) item.image = [NSImage imageWithSystemSymbolName:how[1] accessibilityDescription:nil];
    item.enabled = [flags containsString:@"e"];
    item.state = [flags containsString:@"c"] ? NSControlStateValueOn : NSControlStateValueOff;
    if ([flags containsString:@"d"]) {
        item.attributedTitle = [[NSAttributedString alloc] initWithString:title
            attributes:@{ NSForegroundColorAttributeName: NSColor.systemRedColor, NSFontAttributeName: [NSFont menuFontOfSize:0] }];
    }
    return item;
}

static NSMenu *empty_menu(NSString *title) {
    NSMenu *menu = [[NSMenu alloc] initWithTitle:title];
    menu.autoenablesItems = NO;
    return menu;
}

NSMenu *shell_make_menu(const uint8_t *text, size_t len, ShellMenus *target) {
    // The menu being filled, and those around it.
    NSMutableArray<NSMenu *> *open = [NSMutableArray arrayWithObject:empty_menu(@"")];
    NSInteger tag = 0;
    for (NSString *line in [[[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding] componentsSeparatedByString:@"\n"]) {
        NSArray<NSString *> *parts = [line componentsSeparatedByString:@"\t"];
        if (parts.count != 4) continue;
        NSUInteger depth = MIN((NSUInteger)parts[0].integerValue, open.count);
        if (depth == open.count) {
            NSMenuItem *over = open.lastObject.itemArray.lastObject;
            over.submenu = empty_menu(over.title);
            [open addObject:over.submenu];
        }
        [open removeObjectsInRange:NSMakeRange(depth + 1, open.count - depth - 1)];
        NSMenuItem *item = make_item(parts, target, tag++);
        [open[depth] addItem:item];
        if (![item.keyEquivalent isEqual:@"+"]) continue;
        // "+" is "=" with shift, and people press it without.
        NSMenuItem *plain = [item copy];
        plain.keyEquivalent = @"=";
        plain.hidden = plain.allowsKeyEquivalentWhenHidden = YES;
        [open[depth] addItem:plain];
    }
    return open[0];
}

// Shows a menu at a point of the window's content and waits for it. Answers the picked line, or -1.
int64_t shell_popup(uint64_t host, float x, float y, const uint8_t *text, size_t len) {
    NSView *view = shell_window(host).contentView;
    if (!view) return -1;
    ShellMenus *target = [ShellMenus new];
    target.picks = [NSMutableArray new];
    NSMenu *menu = shell_make_menu(text, len, target);
    [menu popUpMenuPositioningItem:nil atLocation:NSMakePoint(x, view.isFlipped ? y : NSHeight(view.bounds) - y) inView:view];
    return target.picks.count ? target.picks[0].longLongValue : -1;
}

ShellMenus *shell_menus(uint64_t tray) {
    static ShellMenus *all[2];
    ShellMenus *target = all[tray != 0];
    if (!target) target = all[tray != 0] = [ShellMenus new], target.bar = true, target.picks = [NSMutableArray new];
    return target;
}

// The line that was picked in the menu bar, or with 1 in the menu of the app's item there. -1 when there is none left.
int64_t shell_menu_picked(uint64_t tray) {
    NSMutableArray<NSNumber *> *picks = shell_menus(tray).picks;
    NSNumber *first = picks.firstObject;
    if (first) [picks removeObjectAtIndex:0];
    return first ? first.longLongValue : -1;
}

// Blood made the menus every Mac app has when the first window opened, and wired Edit and Close to itself. Ours go in between:
// the first menu into the app's own, others into the one of the same name, or before Window; File first and Help last.
void shell_bar(const uint8_t *text, size_t len) {
    static NSMutableArray<NSMenuItem *> *ours;
    for (NSMenuItem *item in ours) [item.menu removeItem:item];
    ours = [NSMutableArray new];
    NSMenu *main = NSApp.mainMenu;
    bool first = true;
    for (NSMenuItem *made in shell_make_menu(text, len, shell_menus(0)).itemArray.copy) {
        NSMenuItem *into = nil;
        for (NSMenuItem *item in main.itemArray) if ([item.submenu.title isEqual:made.title]) into = item;
        if (first) into = main.itemArray.firstObject;
        first = false;
        if (!into) {
            [made.menu removeItem:made];
            NSInteger window = [main indexOfItemWithSubmenu:NSApp.windowsMenu];
            NSInteger at = [made.title isEqual:@"File"] ? 1 : [made.title isEqual:@"Help"] || window < 0 ? main.numberOfItems : window;
            made.enabled = YES;
            [main insertItem:made atIndex:at];
            [ours addObject:made];
            if ([made.title isEqual:@"Help"]) NSApp.helpMenu = made.submenu;
            continue;
        }
        NSInteger at = 0;
        for (NSMenuItem *item in made.submenu.itemArray.copy) {
            [made.submenu removeItem:item];
            [into.submenu insertItem:item atIndex:at++];
            [ours addObject:item];
        }
        if (at) {
            NSMenuItem *line = NSMenuItem.separatorItem;
            [into.submenu insertItem:line atIndex:at];
            [ours addObject:line];
        }
    }
}
