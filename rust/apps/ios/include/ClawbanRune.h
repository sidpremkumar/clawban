#ifndef CLAWBAN_RUNE_H
#define CLAWBAN_RUNE_H

#include <stdint.h>

// Exported by rust/apps/ios/src/ffi.rs. Main thread only.

// Loads a page into a web view in `container`, a UIView *, and answers with clawban_ios_canvas_ended.
// Both pointers are only good during the call.
typedef void (*ClawbanShowCanvas)(void *_Nonnull container, const char *_Nonnull html, uint32_t attempt);

// A new UIView *, +1 retained. `shot` and `board` say which screen and board to open.
void *_Nullable clawban_ios_create_view(const char *_Nullable shot, const char *_Nullable board,
                                        ClawbanShowCanvas _Nonnull show);

// `error` is null when the page is there, or else why it isn't.
void clawban_ios_canvas_ended(uint32_t attempt, const char *_Nullable error);

#endif
