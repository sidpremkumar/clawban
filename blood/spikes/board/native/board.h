// What this package calls in Blood's Mac shell: both functions are exported by Blood 0.0.19 (pkg/ui/mac/ui_abi.h).
#pragma once
#import <AppKit/AppKit.h>
#include <stdint.h>

void *blood_mac_nswindow(uint64_t host);
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);
// The Blood window behind a watched NSWindow, 0 for none (menu.m).
uint64_t board_host_of(NSWindow *window);

// Event kinds, and the mouse button's place in `mods` and a trackpad's mark there, as pkg/ui/host/abi.blood has them.
enum { BLOOD_MOVE = 3, BLOOD_DOWN = 4, BLOOD_UP = 5, BLOOD_SCROLL = 6, BLOOD_RIGHT = 1 << 16, BLOOD_PRECISE = 1 << 22 };

// A window's point as Blood counts it: sixteenths, from the content's top left.
static inline NSPoint board_point(NSWindow *window, NSPoint inWindow) {
    return NSMakePoint(round(inWindow.x * 16), round((NSHeight(window.contentView.bounds) - inWindow.y) * 16));
}
