#!/bin/bash
# Where shell/native/menu.m puts an app's menus in the menu bar. It is built by itself, with no window, no Dock icon and no Blood.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -Ishell/native -framework AppKit -x objective-c - shell/native/menu.m -o build/bar_test <<'END'
#import "shell.h"
NSWindow *shell_window(uint64_t host) { (void)host; return nil; }
void shell_wake(void) {}
void shell_bar(const uint8_t *text, size_t len);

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
}
END
build/bar_test
