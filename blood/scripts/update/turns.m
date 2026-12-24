// AppKit's turns for an app without a window, a Dock icon or the keyboard.
#import <AppKit/AppKit.h>
#include <stdint.h>

// A user who stays: the app says no each time it is asked to quit, and counts it.
@interface Stays : NSObject <NSApplicationDelegate>
@property uint64_t asked;
@end
@implementation Stays
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)app { (void)app; self.asked++; return NSTerminateCancel; }
@end
static Stays *g_stays;
void trial_stay(void) { NSApp.delegate = g_stays = [Stays new]; }
uint64_t trial_asked(void) { return g_stays.asked; }

void trial_begin(void) {
    [NSApplication sharedApplication];
    NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
    [NSApp finishLaunching];
}
void trial_turn(uint64_t ms) {
    @autoreleasepool {
        NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:[NSDate dateWithTimeIntervalSinceNow:ms / 1000.0] inMode:NSDefaultRunLoopMode dequeue:YES];
        if (e) [NSApp sendEvent:e];
    }
}
