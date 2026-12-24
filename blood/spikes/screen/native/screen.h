// What this package calls in Blood's Mac shell: all three are exported by Blood 0.0.19 (pkg/ui/mac/ui_abi.h).
#pragma once
#import <AppKit/AppKit.h>
#include <stdint.h>

typedef void (*PostPass)(void *, void *, void *, void *, uint32_t, uint32_t, float);
void *blood_mac_nswindow(uint64_t host);
void blood_mac_set_post_pass(uint64_t host, PostPass fn, void *ctx);

// Ends Blood's wait for an event, so the main loop in main.blood looks at what changed here.
static inline void screen_wake(void) {
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0
        timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
}

// The composer's text view, for the test driver (composer.m).
NSTextView *screen_draft(void);

// Pretends that Increase Contrast changed, for the test driver (look.m).
void screen_look_pretend(bool on);
