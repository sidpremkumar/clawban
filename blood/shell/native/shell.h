// What native code in this package can build on. Everything here is for the main thread, except shell_wake.
#pragma once
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#include <stdint.h>

// Exported by Blood 0.0.19 (pkg/ui/mac/ui_abi.h).
void *blood_mac_nswindow(uint64_t host);
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

// The window behind Blood's handle, and the handle behind a window; nil and 0 for none (app.m).
NSWindow *shell_window(uint64_t host);
uint64_t shell_host(NSWindow *window);

// Ends the loop's wait, so that it looks around again. Works from any thread (app.m).
void shell_wake(void);

// Leaves the events that come next in the queue until the loop has answered what it was told so far (app.m).
void shell_hold(void);

// Puts `view` in the slot that the app draws with `v.surface(key, slot, w, h)`. From then on the loop moves and clips it in
// the same frame as everything around it, and hides it while no frame has the slot. nil empties the slot (slots.m).
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view);

// A pasted picture on its way to a file, which another thread writes; without a path once that is done, it failed (picture.m).
@interface ShellPasted : NSObject
@property (atomic) NSString *path;
@property (atomic) bool done;
@end
ShellPasted *shell_picture_keep(NSData *png, NSData *tiff);

// Slots from here on are for what moves (kit/moving.blood), which slots.m fills by itself with one of these (moving.m).
enum : uint32_t { MOVING_SLOTS = 0x80000000 };
@interface ShellMoving : NSView
- (instancetype)initWithSlot:(uint32_t)slot;
// How far it draws past its slot's edge.
@property (readonly) CGFloat reach;
- (void)drawWithRadius:(CGFloat)radius;
- (void)run:(bool)run;
@end
