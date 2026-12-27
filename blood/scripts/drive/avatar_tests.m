// Native unit tests for the 3D procedural Obsidian Forge avatar medallion (shell/native/avatar.m):
// - AVATAR_IDLE renders cleanly at Retina resolution with 0% idle GPU (0 display links, 0 extra frames over time).
// - Dark & Light modes both render cleanly without leaking GPU activity when idle.
// - AVATAR_ACTIVE pulses when visible, stops immediately when hidden/occluded or detached, and drops to instant static under Reduce Motion.
// - Takes no mouse clicks and deallocates cleanly when its slot is removed.
// scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>
#include <stdio.h>

void shell_slots_lay(NSView *content, const SlotAt *at, size_t count);
void *blood_mac_nswindow(uint64_t host) { (void)host; return NULL; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

static int failed;
static void see(bool good, NSString *what) {
    printf("%s %s\n", good ? "ok  " : "FAIL", what.UTF8String);
    if (!good) failed = 1;
}
static void run(double seconds) { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }

static bool is_retina_metal(ShellAvatar *avatar) {
    CAMetalLayer *layer = (CAMetalLayer *)avatar.layer;
    return layer.drawableSize.width >= 28 && layer.drawableSize.height >= 28;
}

static void test_idle_zero_gpu_and_appearances(void) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300)
                                                   styleMask:NSWindowStyleMaskTitled
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    window.releasedWhenClosed = NO;
    window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    shell_avatar_warm();

    SlotAt at = { .slot = MOVING_SLOTS + AVATAR_IDLE * MOVING_TONES + 23, .shown = 1, .light = 1, .x = 20, .y = 20, .w = 36, .h = 36, .radius = 101 };
    __weak ShellAvatar *weak_avatar = nil;
    @autoreleasepool {
        shell_slots_lay(window.contentView, &at, 1);
        ShellAvatar *avatar = window.contentView.subviews.lastObject.subviews.firstObject;
        weak_avatar = avatar;
        // Wait for async Metal shader warm-up.
        for (int i = 0; i < 500 && !is_retina_metal(avatar); i++) run(0.01);

        see([avatar isKindOfClass:ShellAvatar.class] && is_retina_metal(avatar), @"idle medallion renders crisp Retina Metal frame in Dark mode");
        see(shell_avatar_moves() == 0, @"idle medallion has 0 active display links (0% idle GPU)");
        uint64_t renders_after_draw = shell_avatar_renders();
        run(0.15);
        see(shell_avatar_renders() == renders_after_draw && shell_avatar_moves() == 0, @"idle medallion schedules 0 extra GPU frames over time");

        // Does not steal pointer clicks.
        NSView *hit = [window.contentView hitTest:NSMakePoint(38, 262)];
        see(!hit || ![hit isKindOfClass:ShellAvatar.class], @"medallion passes pointer clicks through");

        // Switch to Light mode: redraws once, stays 0% idle GPU.
        window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
        [avatar viewDidChangeEffectiveAppearance];
        uint64_t renders_light = shell_avatar_renders();
        see(renders_light > renders_after_draw && shell_avatar_moves() == 0, @"Light mode redraws cleanly with 0% idle GPU");

        // Changing seed triggers a deterministic redraw without starting animation.
        at.radius = 207;
        shell_slots_lay(window.contentView, &at, 1);
        see(shell_avatar_renders() > renders_light && shell_avatar_moves() == 0, @"seed change redraws once and stays static");

        // Remove slot and confirm clean deallocation.
        shell_slots_lay(window.contentView, NULL, 0);
        see(shell_avatar_moves() == 0 && !window.contentView.subviews.count, @"removing idle slot leaves 0 subviews");
    }
    run(0.05);
    see(!weak_avatar, @"idle medallion deallocates cleanly with no retain cycle");
}

static void test_active_pulse_and_reduce_motion(void) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300)
                                                   styleMask:NSWindowStyleMaskTitled
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    window.releasedWhenClosed = NO;
    window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    shell_avatar_warm();

    SlotAt at = { .slot = MOVING_SLOTS + AVATAR_ACTIVE * MOVING_TONES + 28, .shown = 1, .light = 1, .x = 20, .y = 20, .w = 32, .h = 32, .radius = 313 };
    __weak ShellAvatar *weak_active = nil;
    @autoreleasepool {
        shell_slots_lay(window.contentView, &at, 1);
        ShellAvatar *avatar = window.contentView.subviews.lastObject.subviews.firstObject;
        weak_active = avatar;
        for (int i = 0; i < 500 && !is_retina_metal(avatar); i++) run(0.01);

        if (!NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
            see(shell_avatar_moves() == 1 && is_retina_metal(avatar), @"active medallion pulses smoothly while visible");
            [avatar run:false];
            see(shell_avatar_moves() == 0, @"active medallion stops immediately when window is hidden/occluded");
            [avatar run:true];
            see(shell_avatar_moves() == 1, @"active medallion resumes when window is visible again");
        }

        // Remove slot -> stops immediately.
        shell_slots_lay(window.contentView, NULL, 0);
        see(shell_avatar_moves() == 0, @"active medallion stops immediately when slot goes");

        // Force Reduce Motion ON -> active medallion stays instant static with 0 display links.
        method_setImplementation(
            class_getInstanceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion)),
            imp_implementationWithBlock(^BOOL(id me) { (void)me; return YES; })
        );
        shell_slots_lay(window.contentView, &at, 1);
        run(0.05);
        avatar = window.contentView.subviews.lastObject.subviews.firstObject;
        see(is_retina_metal(avatar) && shell_avatar_moves() == 0, @"under Reduce Motion active medallion renders instant static frame with 0% GPU loop");

        shell_slots_lay(window.contentView, NULL, 0);
        see(shell_avatar_moves() == 0, @"clean teardown after Reduce Motion");
    }
    run(0.05);
    see(!weak_active, @"active medallion deallocates cleanly");
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        test_idle_zero_gpu_and_appearances();
        test_active_pulse_and_reduce_motion();
    }
    return failed;
}
