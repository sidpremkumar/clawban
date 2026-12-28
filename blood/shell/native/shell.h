// What native code in this package can build on. Everything here is for the main thread, except shell_wake and most of watch.m.
#pragma once
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <WebKit/WebKit.h>
#include <stdint.h>

// Exported by Blood 0.0.24 (pkg/ui/mac/ui_abi.h).
void *blood_mac_nswindow(uint64_t host);
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);
// 0 once the GPU is done with a window's last frame (token 0).
uint64_t blood_ui_gpu_fence(uint64_t host, uint64_t token);

// The window behind Blood's handle, and the handle behind a window; nil and 0 for none (app.m).
NSWindow *shell_window(uint64_t host);
uint64_t shell_host(NSWindow *window);
// Pointer cursor override for `host`: 0 default, 1 open hand (grab), 2 closed hand (grabbing), 3 I-beam (app.m).
void shell_cursor(uint64_t host, uint64_t kind);

// Whether someone can see one of the windows (app.m).
bool shell_any_seen(void);

// Ends the loop's wait, so that it looks around again. Works from any thread (app.m).
void shell_wake(void);
// Brings the app before all others (tray.m).
void shell_to_front(void);

// Each event of the app, for the key that is held to speak. True for one that nothing else is to have (voice.m).
bool shell_voice_event(NSEvent *event);
// How loud what is heard or said is right now, all of it and by pitch from low to high, each from 0 to 1. False when this run has no
// voice, as in an app that a script plays (voice.m).
enum { SHELL_BANDS = 12 };
typedef struct { float level, bands[SHELL_BANDS]; } ShellLevel;
bool shell_voice_level(ShellLevel *out);

// Text from the app, empty when it is none.
static inline NSString *shell_text(const uint8_t *text, size_t n) { return [[NSString alloc] initWithBytes:text length:n encoding:NSUTF8StringEncoding] ?: @""; }
// Copies `d` for the app when it fits, and answers how long it is.
static inline uint64_t shell_copy(NSData *d, uint8_t *out, size_t cap) {
    if (d.length && d.length <= cap) memcpy(out, d.bytes, d.length);
    return d.length;
}

// The paths of files, with a NUL behind each.
static inline NSData *shell_paths(NSArray<NSURL *> *files) {
    NSMutableData *all = [NSMutableData new];
    for (NSURL *file in files) {
        // One from the Finder may name the file by its number.
        const char *path = file.fileURL ? file.filePathURL.fileSystemRepresentation : NULL;
        if (path) [all appendBytes:path length:strlen(path) + 1];
    }
    return all;
}

// Leaves the events that come next in the queue until the loop has answered what it was told so far (app.m).
void shell_hold(void);

// The host of pages that are in no window (shot.m), and the page in a slot, nil for none (page.m).
enum { SHELL_APART = 0 };
NSView *shell_page_view(uint64_t host, uint32_t slot);

// Puts `view` in the slot that the app draws with `v.surface(key, slot, w, h)`. From then on the loop moves and clips it in
// the same frame as everything around it, and hides it while no frame has the slot. nil empties the slot (slots.m).
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view);
// The next frame has the slot elsewhere because the user made it larger, or 0 for smaller: it flies there and doesn't jump (slots.m).
void shell_slot_fly(uint64_t host, uint32_t slot, uint64_t grows);
// The page in the slot comes out from beneath what lies left (1) or right (2) of it, or is simply there with 0 (slots.m).
void shell_slot_uncover(uint64_t host, uint32_t slot, uint64_t edge);
// The Time Strip's tab is in that slot, says this and is held up or not (playhead.m). `face`, `edge` and `words` are tones for shell_tint.
void shell_playhead(uint64_t host, uint32_t slot, const uint8_t *text, size_t len, uint64_t up, uint32_t face, uint32_t edge, uint32_t words);
// All of a line on Home, and a piece of it that nothing lies on, as `RecessAt` in shell/stage.blood says it: points from the content's top left.
typedef struct { float x, y, w, h, part_x, part_y, part_w, part_h, radius; } RecessAt;
// The backings of these lines sink into the page, or with `lifts` come up out of it. What still moves ends first. `face` is a tone for shell_tint (recess.m).
void shell_recess(uint64_t host, uint64_t lifts, const RecessAt *rows, size_t count, uint32_t face);
// Departing pane/card/region piece for Home's transition into "Nothing needs you" or "Caught up" sweep (`ClearPart` in shell/stage.blood).
// role: 0 = left queue, 1 = vertical divider, 2 = right inspector desk, 3 = narrow card, 4 = caught-up sweep region.
typedef struct { float x, y, w, h, radius; uint32_t role; } ClearPart;
// Plays Home's clearing dissolution or caught-up horizon sweep over `host` (recess.m). kind: 0 = cancel, 1 = cleared Needs-You, 2 = caught-up sweep.
void shell_home_clear(uint64_t host, uint32_t kind, const ClearPart *parts, size_t count, float focus_x, float focus_y, uint32_t card, uint32_t column, uint32_t border, uint32_t accent, uint32_t spark);
// Whether a dialog or the like lies over what fills a slot.
bool shell_slot_covered(NSView *view);
// Whether a view in a slot can get what is dragged to `at` in its window: not once it is hidden or gone, nor under what is drawn over it.
bool shell_slot_takes(NSView *view, NSPoint at);

// Where a slot is in the frame about to be shown, as `SlotAt` in shell/native.blood says it. An empty clip is no clip.
typedef struct { uint32_t slot, shown : 1, over : 1, under : 1; float x, y, w, h, clip_x, clip_y, clip_w, clip_h, radius, cut_x, cut_y, cut_w, cut_h, light; } SlotAt;
void shell_slots_place(uint64_t host, const SlotAt *at, size_t count);

// A highlight band for scene-wide text selection (`SelectBand` in shell/native.blood): points from the window's top left.
typedef struct { float x, y, w, h, clip_x, clip_y, clip_w, clip_h; } SelectBand;
uint64_t shell_text_hit(const uint8_t *text, size_t len, float size_pt, uint32_t face, uint32_t align, float width, float height, float x, float y, uint64_t *out_on, size_t out_on_cap);
uint64_t shell_text_bands(const uint8_t *text, size_t len, float size_pt, uint32_t face, uint32_t align, float width, float height, uint64_t from, uint64_t to, SelectBand *out, size_t cap);
void shell_select_draw(uint64_t host, const SelectBand *bands, size_t count, uint32_t tone, uint64_t dark, uint64_t over);
void shell_select_clear(uint64_t host);
void shell_select_focus(uint64_t host);

// Has every page outline and take what the user points at with ⌘ held: a script for our own world (pick.m).
extern NSString *const SHELL_PICK;

// Calls a JavaScript function in the page with `values`, which JSON must have a way to write, and gives `then` what it returns. Never as
// the user's press: a page may copy only after a real one (page.m).
void shell_page_run(WKWebView *page, WKContentWorld *world, NSString *function, NSArray *values, void (^then)(id found));

// Keeps the folder that the user picked over that window until the loop takes it (opening.m).
void shell_folder_keep(uint64_t host, const uint8_t *path, size_t n);

// Keeps which lines of a menu were picked. With `bar` it also ends the loop's wait (menu.m).
@interface ShellMenus : NSObject
@property NSMutableArray<NSNumber *> *picks;
@property bool bar;
- (void)pick:(NSMenuItem *)item;
@end
NSMenu *shell_make_menu(const uint8_t *text, size_t len, ShellMenus *target);
// What keeps the picks of the menu bar, or with 1 of the app's item in it.
ShellMenus *shell_menus(uint64_t tray);

// Has the slots in dialogs asked first for the clicks (slots.m).
void shell_slots_raise(NSWindow *window);

// Whether a view in one of the window's slots has its keyboard (slots.m).
bool shell_slot_typed(NSWindow *window);

// Gives the keyboard to Blood's own view (composer.m).
bool shell_keys_to_blood(NSWindow *window);

// Slots from DROP_SLOTS are a composer's drop zone, a ShellZone; from MOVING_SLOTS are for what moves (kit/moving.blood), which slots.m fills by itself (moving.m).
enum : uint32_t { DROP_SLOTS = 0x40000000, MOVING_SLOTS = 0x80000000 };
_Static_assert(DROP_SLOTS < MOVING_SLOTS, "drop zones collide with moving slots");
@protocol ShellZone
// Whether text that is dropped on it goes to its box: in a dialog, where AppKit finds the zone and not the box.
- (void)takesText:(bool)is;
@end
// The numbers of kit.Motion (kit/moving.blood) after those that moving.m draws: first the voice's wave (voice_wave.m), and from FLAIR_MOTIONS on
// those of a theme's own (flair.m), and after those the captain's avatar (avatar.m), its crew (crew.m), a persona's medallion (medallion.m) and the Forge mark (forge.m).
enum { WAVE_LISTENS = 6, WAVE_THINKS, WAVE_SPEAKS, WAVE_SETTLES, WAVE_LANDS, FLAIR_MOTIONS, AVATAR = 22, CREW, MEDALLION, MEDALLION_WORKS, FORGE, FORGE_LIVE, MOVING_TONES = 256 };
// Whether one lies under everything Blood draws, on the window's ground.
bool shell_flair_under(uint32_t motion);
@interface ShellFlair : NSObject
- (instancetype)initWithMotion:(uint32_t)motion tone:(uint32_t)tone in:(NSView *)view;
@property (readonly) CGFloat reach;
- (void)draw:(NSSize)size number:(CGFloat)number fresh:(bool)fresh;
// `calm`: nothing is to move, though someone sees it.
- (void)run:(bool)run calm:(bool)calm;
@end
@interface ShellMoving : NSView
// One for that slot: a ShellWave if it is the voice's, a ShellAvatar if it is the captain's, a ShellCrew if it is the crew's and a ShellMedallion if it is a persona's.
+ (ShellMoving *)forSlot:(uint32_t)slot;
- (instancetype)initWithSlot:(uint32_t)slot;
// How far it draws past its slot's edge.
@property (readonly) CGFloat reach;
- (void)drawWithRadius:(CGFloat)radius;
- (void)run:(bool)run;
@end
// The wave of the voice, which Metal draws (voice_wave.m).
@interface ShellWave : ShellMoving
@end
// Something alive, which Metal draws too, and only while it moves: in its rests, behind another app and with Reduce Motion it is the last picture (avatar.m).
@interface ShellActor : ShellMoving {
@protected
    uint32_t _tone;
    NSSize _size;
    bool _drawn, _stale; // What it is to show was said, and it is another than the picture there is.
}
// Its shader is made.
- (bool)isMade;
// Takes up the pose in which it stands still. True when that is another than it had.
- (bool)stand;
- (void)moveTo:(double)now;
// In how many seconds it moves again: 0 while it does, at `rate` pictures a second, and never before something else is said.
- (double)restsAt:(double)now rate:(float *)rate;
- (NSSize)drawnSize;
- (void)encode:(id<MTLCommandBuffer>)work onto:(id<MTLTexture>)onto dark:(bool)dark scale:(CGFloat)scale;
// Starts and stops it, as things are now.
- (void)go;
@end
// The captain's avatar (avatar.m).
@interface ShellAvatar : ShellActor
@end
// The captain's crew, side by side in one picture (crew.m).
@interface ShellCrew : ShellActor
@end
// A persona's medallion (medallion.m).
@interface ShellMedallion : ShellActor
@end
// The Obsidian Forge emblem (forge.m).
@interface ShellForge : ShellActor
@end
// Makes the shaders, once. `SHELL_SOLIDS` stands before each: the shapes they are built from.
void shell_actors_warm(void);
extern NSString *const SHELL_SOLIDS, *const SHELL_CREW, *const SHELL_MEDALLION, *const SHELL_FORGE;
// Begins a clear picture that the crew's, medallion's, or Forge mark's shader draws, once that is ready.
bool shell_crew_ready(void);
id<MTLRenderCommandEncoder> shell_crew_begun(id<MTLCommandBuffer> work, id<MTLTexture> onto);
bool shell_medallion_ready(void);
id<MTLRenderCommandEncoder> shell_medallion_begun(id<MTLCommandBuffer> work, id<MTLTexture> onto);
bool shell_forge_ready(void);
id<MTLRenderCommandEncoder> shell_forge_begun(id<MTLCommandBuffer> work, id<MTLTexture> onto);
// Linear red, green, blue and alpha of a kit.Tone, clear for one that isn't there (moving.m).
void shell_tint(uint32_t tone, CGFloat part[4]);
// The same as a colour for a layer, with this much of its alpha.
CGColorRef shell_tint_color(uint32_t tone, CGFloat alpha) CF_RETURNS_RETAINED;
extern NSString *const SHELL_TINTED;
