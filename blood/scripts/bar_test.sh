#!/bin/bash
# Where shell/native/menu.m puts an app's menus in the menu bar, and that the loop gets the line that was picked and the link that
# macOS hands over (links.m). It is built by itself, with no window, no Dock icon and no Blood, and talks to no other process.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -Ishell/native -framework AppKit -x objective-c - shell/native/{menu,links}.m -o build/bar_test <<'END'
#import "shell.h"
NSWindow *shell_window(uint64_t host) { (void)host; return nil; }
void shell_wake(void) {}
void shell_bar(const uint8_t *text, size_t len), shell_links_start(void);
int64_t shell_menu_picked(uint64_t tray);
uint64_t shell_link_next(uint8_t *text, size_t cap);

static NSMenu *add(NSMenu *main, NSString *title) {
    NSMenuItem *item = [main addItemWithTitle:title action:nil keyEquivalent:@""];
    return item.submenu = [[NSMenu alloc] initWithTitle:title];
}
static NSString *titles(NSMenu *menu) { return [[menu.itemArray valueForKey:@"title"] componentsJoinedByString:@","]; }

int main(void) {
    // What Blood has made by then.
    NSMenu *main = NSApplication.sharedApplication.mainMenu = [NSMenu new], *app = add(main, @"App");
    [app addItemWithTitle:@"Quit" action:nil keyEquivalent:@""];
    NSApp.windowsMenu = add(main, @"Window");
    // An app's menus one after the other, what the bar has then, and what the app's own menu has. A line has no title.
    NSString *cases[][3] = {
        { @"0\te\t\tMine\n1\te\t\tSettings\n0\te\t\tScene\n1\te\t\tBoard\n", @"App,Scene,Window", @"Settings,,Quit" },
        { @"0\te\t\tMine\n0\te\t\tScene\n1\te\t\tBoard\n", @"App,Scene,Window", @"Quit" },
    };
    for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
        NSData *text = [cases[i][0] dataUsingEncoding:NSUTF8StringEncoding];
        shell_bar(text.bytes, text.length);
        if ([titles(main) isEqual:cases[i][1]] && [titles(app) isEqual:cases[i][2]]) continue;
        printf("case %zu: the bar has %s, the app's menu %s\n", i + 1, titles(main).UTF8String, titles(app).UTF8String);
        return 1;
    }
    puts("the first menu goes into the app's own, also when it is empty");

    // A pick in the bar and one in the menu of the app's item there, which is made here but not put up.
    static const char tray[] = "0\te\t\tShow\n0\te\t\tQuit\n";
    [main.itemArray[1].submenu performActionForItemAtIndex:0];
    [shell_make_menu((const uint8_t *)tray, sizeof tray - 1, shell_menus(1)) performActionForItemAtIndex:1];
    int64_t bar = shell_menu_picked(0), item = shell_menu_picked(1);
    if (bar != 2 || item != 1 || shell_menu_picked(0) != -1 || shell_menu_picked(1) != -1) return printf("picked %lld in the bar and %lld in the item's menu, or one twice\n", bar, item), 1;
    puts("a pick is told once, with its line, and the bar's isn't the item's");

    // The event is only given to this process's own handler: nothing is sent.
    static const char link[] = "clawban://board/G\u00e4rten";
    shell_links_start();
    NSAppleEventDescriptor *event = [NSAppleEventDescriptor appleEventWithEventClass:kInternetEventClass eventID:kAEGetURL targetDescriptor:nil returnID:kAutoGenerateReturnID transactionID:kAnyTransactionID];
    [event setParamDescriptor:[NSAppleEventDescriptor descriptorWithString:@(link)] forKeyword:keyDirectObject];
    AppleEvent reply = { typeNull, NULL };
    OSErr went = [NSAppleEventManager.sharedAppleEventManager dispatchRawAppleEvent:event.aeDesc withRawReply:&reply handlerRefCon:&reply];
    uint8_t text[64] = { 0 };
    uint64_t small = shell_link_next(text, 4), whole = shell_link_next(text, sizeof text), after = shell_link_next(text, sizeof text);
    if (went || small != sizeof link - 1 || whole != small || after || strcmp((char *)text, link)) return printf("the link: %d, %llu, %llu, %llu, %s\n", went, small, whole, after, text), 1;
    puts("a link is told once and whole, and stays until there is room for it");
}
END
build/bar_test
