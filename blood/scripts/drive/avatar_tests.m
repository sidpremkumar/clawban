// The captain's avatar (shell/native/avatar.m): that each mood is a picture of its own and is lit, that it rests between its movements, and that
// nothing is drawn with less motion, behind another app, or once nobody can see it. No window is shown. scripts/drive/box_tests.sh builds and runs it.
#include "../../shell/native/avatar.m"
#import <objc/runtime.h>

void shell_tints(const float *parts, size_t count), shell_slots_lay(NSView *content, const SlotAt *at, size_t count);
void *blood_mac_nswindow(uint64_t host) { (void)host; return NULL; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

static int failed;
static void see(bool good, NSString *what) {
    printf("%s %s\n", good ? "ok  " : "FAIL", what.UTF8String);
    if (!good) failed = 1;
}
static void run(double seconds) { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }

// What the app and macOS say of themselves here.
static bool g_front = true, g_less;
static void answer(Class class, SEL name, bool *is) { method_setImplementation(class_getInstanceMethod(class, name), imp_implementationWithBlock(^BOOL(id me) { (void)me; return *is; })); }

enum { WIDE = 104 };
typedef struct { uint8_t b, g, r, a; } Pixel;
static NSData *picture(Pose is, uint32_t tone) {
    Look look = look_of(is, tone, true, WIDE / 2, 6, 2);
    MTLTextureDescriptor *how = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:WIDE height:WIDE mipmapped:NO];
    how.usage = MTLTextureUsageRenderTarget, how.storageMode = MTLStorageModeShared;
    id<MTLTexture> onto = [g_queue.device newTextureWithDescriptor:how];
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    encode(work, onto, &look), [work commit], [work waitUntilCompleted];
    NSMutableData *out = [NSMutableData dataWithLength:WIDE * WIDE * sizeof(Pixel)];
    [onto getBytes:out.mutableBytes bytesPerRow:WIDE * sizeof(Pixel) fromRegion:MTLRegionMake2D(0, 0, WIDE, WIDE) mipmapLevel:0];
    return out;
}
static Pixel at(NSData *of, int x, int y) { return ((const Pixel *)of.bytes)[y * WIDE + x]; }
// How many of them differ so that one sees it.
static int apart(NSData *a, NSData *b) {
    int n = 0;
    for (int i = 0; i < WIDE * WIDE; i++) {
        Pixel p = at(a, i % WIDE, i / WIDE), q = at(b, i % WIDE, i / WIDE);
        n += abs(p.r - q.r) + abs(p.g - q.g) + abs(p.b - q.b) + abs(p.a - q.a) > 60;
    }
    return n;
}

// How many points it covers beside its head: left and right of it, and from there up. Only arms with something in them reach there.
static int arms(NSData *of) {
    int left = 0, right = 0;
    for (int y = 0; y < WIDE / 2; y++) for (int x = 0; x < WIDE; x++) if (at(of, x, y).a > 200) { if (x < WIDE / 4) left++; else if (x >= WIDE * 3 / 4) right++; }
    return MIN(left, right);
}
static void muscles(NSData *const all[MOODS]) {
    int out = arms(all[WORKS]), others = MAX(MAX(arms(all[READY]), arms(all[ASKS])), MAX(arms(all[DOWN]), arms(all[ASLEEP])));
    bool alone = true;
    for (Mood m = 0; m < MOODS; m++) for (double t = 0; t < BEATS[m].round; t += 0.1) alone &= m == WORKS ? pose(m, t).buff >= 1 : pose(m, t).buff == 0;
    see(out > 150 && others < out / 2 && alone, [NSString stringWithFormat:@"at work, and only then, it is ripped: %d points of its arms stand up beside its head, and %d at most otherwise", out, others]);
    // From one to the other and back.
    Pose lean = pose(READY, 0), works = pose(WORKS, 0);
    float most = 0, least = 1;
    for (double t = 0; t <= PUMPS; t += 0.01) {
        most = MAX(most, over(lean, pose(WORKS, t), t).buff);
        float now = over(works, pose(READY, t), t).buff;
        least = MIN(least, now);
    }
    see(most > 1.05f && most < 1.2f && least >= 0 && over(lean, works, PUMPS).buff == works.buff && over(works, lean, PUMPS).buff == 0, [NSString stringWithFormat:@"it pumps up to %.2f and comes back to 1, and has none left again without a step below that", most]);
    // The captain changes every 0.1 s: no picture is far from the one before, which a flicker would be.
    Pose was = lean, is = lean;
    float jump = 0;
    for (int i = 0; i < 90; i++) {
        double t = (i % 3 + 1) / 30.0;
        Mood mood = i / 3 % 2 ? READY : WORKS;
        if (i % 3 == 0) was = is;
        Pose now = over(was, pose(mood, t), t);
        jump = MAX(jump, fabsf(now.buff - is.buff)), is = now;
    }
    see(jump < 0.3f, [NSString stringWithFormat:@"as the captain changes ten times a second nothing jumps: %.2f of its muscles is the most from one picture to the next", jump]);
}

static void looks(void) {
    NSData *all[MOODS];
    int least = WIDE * WIDE;
    for (Mood m = 0; m < MOODS; m++) all[m] = picture(pose(m, BEATS[m].still), 18);
    for (int a = 0; a < MOODS; a++) for (int b = 0; b < a; b++) least = MIN(least, apart(all[a], all[b]));
    see(least > 300, [NSString stringWithFormat:@"standing still, any two of its five moods differ in %d of %d points at least", least, WIDE * WIDE]);
    // Its lilac goes from the light at its upper left to the dark, over many shades: a flat claw has one.
    bool shades[256] = { 0 };
    int many = 0, lamp = 0;
    for (int i = 0; i < WIDE * WIDE; i++) {
        Pixel p = at(all[READY], i % WIDE, i / WIDE);
        if (p.a == 255 && !shades[p.r]) shades[p.r] = true, many++;
    }
    see(many > 100, [NSString stringWithFormat:@"it is lit, in %d shades", many]);
    // The visor, and nothing else, is in the colour of the theme.
    NSData *other = picture(pose(READY, 0), 17);
    int below = 0;
    for (int y = 0; y < WIDE; y++) for (int x = 0; x < WIDE; x++) {
        Pixel p = at(all[READY], x, y), q = at(other, x, y);
        if (abs(p.r - q.r) + abs(p.b - q.b) > 60) { if (y < WIDE / 2) lamp++; else below++; }
    }
    see(lamp > 60 && !below, [NSString stringWithFormat:@"its visor glows in the accent, over %d points, and its prongs keep their lilac", lamp]);
    int cut = 0;
    for (Mood m = 0; m < MOODS; m++) for (double t = 0; t < BEATS[m].round; t += 0.11) {
        NSData *now = picture(pose(m, t), 18);
        for (int i = 0; i < WIDE; i++) cut = MAX(cut, MAX(MAX(at(now, i, 0).a, at(now, i, WIDE - 1).a), MAX(at(now, 0, i).a, at(now, WIDE - 1, i).a)));
    }
    see(cut < 24, [NSString stringWithFormat:@"it never leaves its place: %d of 255 is the most at its edge", cut]);
    muscles(all);
    // Where a round ends the next one begins, and it moves nowhere in its rest.
    bool whole = true, rests = true;
    for (Mood m = 0; m < MOODS; m++) {
        Pose first = pose(m, 0), last = pose(m, BEATS[m].round - 1e-6), rest = pose(m, BEATS[m].moves), later = pose(m, (BEATS[m].moves + BEATS[m].round) / 2);
        for (size_t i = 0; i < sizeof(Pose) / sizeof(float); i++) {
            whole &= fabsf(((float *)&first)[i] - ((float *)&last)[i]) < (m == WORKS ? 0.6f : 0.01f);
            if (BEATS[m].moves < BEATS[m].round) rests &= fabsf(((float *)&rest)[i] - ((float *)&later)[i]) < 0.001f;
        }
    }
    see(whole && rests, @"each mood goes round without a jump, and stands still in its rest");
}

static ShellAvatar *shown(NSWindow *window) { return window.contentView.subviews.lastObject.subviews.firstObject; }

// macOS sends no frames to a window that isn't shown, so these come from here, each 1/30 s after the last one, until it rests or `most` is over.
@interface Frames : NSObject
@property double targetTimestamp;
@property (getter=isPaused) BOOL paused;
@property CAFrameRateRange preferredFrameRateRange;
@end
@implementation Frames
@end
@interface ShellAvatar (Tests)
- (void)tick:(id)link;
@end
static double until_rest(ShellAvatar *one, double most) {
    Frames *link = [Frames new];
    double began = [[one valueForKey:@"since"] doubleValue], took = 0;
    while (!link.paused && took < most) took += 1.0 / 30, link.targetTimestamp = began + took, [one tick:link];
    return took;
}

static void moves(void) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed = NO;
    SlotAt at = { .slot = MOVING_SLOTS + AVATAR * MOVING_TONES + 18, .shown = 1, .light = 1, .x = 20, .y = 20, .w = 40, .h = 40, .radius = READY };
    __weak ShellAvatar *was;
    @autoreleasepool {
        shell_slots_lay(window.contentView, &at, 1);
        ShellAvatar *one = shown(window);
        was = one;
        CGFloat scale = window.backingScaleFactor ?: 2;
        see([one isKindOfClass:ShellAvatar.class] && shell_avatar_moves() == 1 && shell_avatar_frames() == 1 && ((CAMetalLayer *)one.layer).drawableSize.width == ceil(52 * scale), @"it moves in its slot, and is there with the first frame");
        see(![[window.contentView hitTest:NSMakePoint(40, 260)] isKindOfClass:ShellAvatar.class] && !one.accessibilityElement, @"it takes no click, and VoiceOver doesn't stop at it");
        double took = until_rest(one, 8);
        see(took > 3 && took < 3.4, [NSString stringWithFormat:@"when ready it sways for %.1f s, and then draws nothing until the next time", took]);
        at.radius = WORKS, shell_slots_lay(window.contentView, &at, 1);
        see(shown(window) == one && until_rest(one, 8) >= 8, @"at work it is the same one, and doesn't rest");
        [one run:false];
        uint64_t before = shell_avatar_frames();
        at.radius = ASKS, shell_slots_lay(window.contentView, &at, 1), [NSNotificationCenter.defaultCenter postNotificationName:SHELL_TINTED object:nil], run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before, @"with the window covered or hidden nothing is drawn, also when the captain or the theme changes");
        [one run:true];
        see(shell_avatar_moves() == 1 && shell_avatar_frames() > before, @"and what changed is there once it is seen again");
        g_front = false, [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidResignActiveNotification object:NSApp];
        before = shell_avatar_frames();
        Pose is = one->_is, still = pose(ASKS, BEATS[ASKS].still);
        run(0.2);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before && !memcmp(&is, &still, sizeof is), @"behind another app it stands still");
        at.radius = DOWN, shell_slots_lay(window.contentView, &at, 1), shell_slots_lay(window.contentView, &at, 1), run(0.1);
        see(shell_avatar_frames() == before + 1 && shell_avatar_moves() == 0, @"there another mood is one picture");
        g_front = g_less = true, [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidBecomeActiveNotification object:NSApp], run(0.1);
        see(shell_avatar_frames() == before + 1 && shell_avatar_moves() == 0, @"with less motion too, also in front");
        g_less = false, [one redraw];
        see(shell_avatar_moves() == 1, @"it moves again with that switched off");
        shell_slots_lay(window.contentView, NULL, 0);
        before = shell_avatar_frames(), run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before && !window.contentView.subviews.count, @"it stops at once when the panel closes");
    }
    run(0.1);
    see(!was, @"and nothing of it is left");
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        answer(NSApplication.class, @selector(isActive), &g_front), answer(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion), &g_less);
        float tints[36][4] = { [17] = { 0.03f, 0.15f, 0.88f, 1 }, [18] = { 1, 0.017f, 0.038f, 1 }, [AMBER] = { 0.95f, 0.47f, 0.04f, 1 } };
        shell_tints(&tints[0][0], 36 * 4);
        shell_actors_warm(), dispatch_sync(g_maker, ^{}), run(0.05);
        see(g_drawn_by, @"its shader is made");
        if (g_drawn_by) looks(), moves();
    }
    return failed;
}
