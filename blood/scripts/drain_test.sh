#!/bin/bash
# What a turn of the loop leaves behind is gone after shell_drain (shell/native/app.m): windows, menus, boxes to write in, and the
# native views that drawing puts in a window's slots and takes out again. The calls are those of `Loop.turn`, in its order. No
# window is ever put on the screen, and Blood isn't in it.
set -euo pipefail
cd "$(dirname "$0")/.."
# Once a turn, after it has drawn and before it waits. The rest can't be told without a window.
awk '/^pub fn Loop.turn</ { on = 1 } on && /\.frame\(/ { drew = 1 } on && /Native.drain\(\)/ { n++; between = drew && !waits } on && /l.poll\(/ { waits = 1 } on && /^}/ { on = 0 }
    END { exit !(n == 1 && between) }' shell/loop.blood || { echo "Loop.turn doesn't call Native.drain once, between drawing and its wait"; exit 1; }
mkdir -p build
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -Ishell/native -framework AppKit -framework QuartzCore -x objective-c - \
    shell/native/{app,composer,menu,moving,slots}.m -o build/drain_test <<'END'
#import "shell.h"
#import <objc/runtime.h>
#include <pthread.h>
void shell_start(void), shell_watch(uint64_t), shell_bar(const uint8_t *, size_t), shell_drain(void);
typedef struct { uint32_t slot, shown; float x, y, w, h, clip_x, clip_y, clip_w, clip_h, radius, cut[4], light; } SlotAt;
void shell_slots_place(uint64_t, const SlotAt *, size_t), shell_moving_run(uint64_t, uint64_t);
void shell_composer_open(uint64_t, uint32_t), shell_composer_close(uint64_t, uint32_t);
void shell_composer_edit(uint64_t, uint32_t, uint64_t, uint64_t, uint64_t, const uint8_t *, size_t, uint64_t, uint64_t);
uint64_t shell_composer_text(uint64_t, uint32_t, uint8_t *, size_t);

static NSWindow *g_open;
// As Blood's own does.
void *blood_mac_nswindow(uint64_t host) { (void)host; return (void *)CFAutorelease(CFBridgingRetain(g_open)); }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
uint64_t blood_ui_gpu_fence(uint64_t host, uint64_t token) { (void)host, (void)token; return 0; }

static NSHashTable *g_made;
// The text views themselves: AppKit's checking of what was typed holds a closed one for some seconds more.
static NSHashTable *g_texts;
static bool g_watched = true;

static void turn(uint64_t host) {
    // Blood opens and closes a window in a pool of its own.
    @autoreleasepool {
        g_open = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 300, 200) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:YES];
        g_open.releasedWhenClosed = NO;
        [g_made addObject:g_open];
    }
    shell_watch(host);
    g_watched &= shell_window(host) == g_open;
    static const char bar[] = "0\te\t\tMine\n1\te\t\tSettings\n0\te\t\tScene\n1\te\t\tBoard\n";
    shell_bar((const uint8_t *)bar, sizeof bar - 1);
    shell_composer_open(host, 1);
    shell_composer_edit(host, 1, 1, 0, 0, (const uint8_t *)"some text\x1f" "0\x1f\x1e", 13, 9, 0);
    uint8_t out[64];
    shell_composer_text(host, 1, out, sizeof out);
    @autoreleasepool {
        NSScrollView *box = nil;
        for (NSView *slot in g_open.contentView.subviews) if ([slot.subviews.firstObject isKindOfClass:NSScrollView.class]) box = slot.subviews.firstObject;
        if (box) [g_made addObject:box], [g_texts addObject:box.documentView];
        [g_made addObject:NSApp.mainMenu.itemArray[1].submenu];
    }
    shell_composer_close(host, 1);
    @autoreleasepool { [g_open close], g_open = nil; }
}

// Draws one frame with something that moves in it and an app's own view, and the next without either. The window stays open.
static void draw_twice(uint64_t host) {
    @autoreleasepool {
        NSView *view = [NSView new];
        [g_made addObject:view];
        shell_slot_put(host, 2, view);
    }
    SlotAt at[] = { { .slot = 2, .shown = 1, .w = 50, .h = 50 }, { .slot = MOVING_SLOTS, .shown = 1, .x = 60, .w = 9, .h = 9 } };
    shell_slots_place(host, at, 2);
    shell_moving_run(host, 1);
    @autoreleasepool { for (NSView *slot in g_open.contentView.subviews) if ([slot.subviews.firstObject isKindOfClass:ShellMoving.class]) [g_made addObject:slot], [g_made addObject:slot.subviews.firstObject]; }
    shell_slot_put(host, 2, nil);
    shell_slots_place(host, at, 0);
}

static NSUInteger alive(NSHashTable *of) { @autoreleasepool { return of.allObjects.count; } }
static NSUInteger left(void) { return alive(g_made); }

// Another thread wakes the loop and lives on: shell_drain is for the main one only.
static dispatch_semaphore_t g_woke, g_done;
static void *wake(void *none) {
    for (int i = 0; i < 100; i++) shell_wake();
    dispatch_semaphore_signal(g_woke);
    dispatch_semaphore_wait(g_done, DISPATCH_TIME_FOREVER);
    return none;
}
static NSUInteger left_by_a_thread(void) {
    NSHashTable *events = [NSHashTable weakObjectsHashTable];
    Method post = class_getInstanceMethod(NSApplication.class, @selector(postEvent:atStart:));
    IMP real = method_setImplementation(post, imp_implementationWithBlock(^(id app, NSEvent *e, BOOL first) { (void)app, (void)first; [events addObject:e]; }));
    g_woke = dispatch_semaphore_create(0), g_done = dispatch_semaphore_create(0);
    pthread_t thread;
    pthread_create(&thread, NULL, wake, NULL);
    dispatch_semaphore_wait(g_woke, DISPATCH_TIME_FOREVER);
    NSUInteger count;
    @autoreleasepool { count = events.allObjects.count; }
    dispatch_semaphore_signal(g_done);
    pthread_join(thread, NULL);
    method_setImplementation(post, real);
    return count;
}

int main(void) {
    shell_start();
    NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
    @autoreleasepool {
        NSMenu *main = NSApp.mainMenu = [NSMenu new];
        for (NSString *title in @[@"App", @"Window"]) [main addItemWithTitle:title action:nil keyEquivalent:@""].submenu = [[NSMenu alloc] initWithTitle:title];
        NSApp.windowsMenu = main.itemArray[1].submenu;
        g_made = [NSHashTable weakObjectsHashTable], g_texts = [NSHashTable weakObjectsHashTable];
    }
    turn(1);
    NSUInteger before = left();
    shell_drain();
    // The menu bar keeps the menu it has.
    NSUInteger after = left();
    // More than app.m has places for at a time.
    for (uint64_t host = 2; host <= 40; host++) turn(host), shell_drain();
    NSUInteger closed = left();
    @autoreleasepool {
        g_open = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 300, 200) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:YES];
        g_open.releasedWhenClosed = NO;
    }
    shell_watch(41);
    draw_twice(41);
    NSUInteger drawn = left() - closed;
    shell_drain();
    NSUInteger undrawn = left() - closed;
    NSUInteger texts = alive(g_texts);
    for (int i = 0; i < 300 && alive(g_texts); i++) {
        @autoreleasepool { [NSRunLoop.currentRunLoop runMode:NSDefaultRunLoopMode beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.1]]; }
        shell_drain();
    }
    NSUInteger held = alive(g_texts);
    printf("drawing leaves %lu of its 3 views, %lu after the pool\n", drawn, undrawn);
    printf("a turn leaves %lu of its 3 things, %lu after the pool, %lu after 40 turns; %lu text views, %lu once AppKit has checked them; every window was known: %s\n", before, after, closed, texts, held, g_watched ? "yes" : "no");
    NSUInteger woken = left_by_a_thread();
    printf("another thread that woke the loop 100 times keeps %lu events\n", woken);
    return !(!woken && before > 1 && after <= 1 && closed <= 1 && texts && !held && g_watched && drawn && !undrawn);
}
END
build/drain_test
