// The captain's crew (shell/native/crew.m): that the four are told apart small and without their colours, that the claw brings and takes each calmly,
// that the strip rests, and that nothing is drawn with nobody there, with less motion or behind another app. No window is shown.
// scripts/drive/box_tests.sh builds and runs it.
#include "../../shell/native/crew.m"
#import <objc/runtime.h>

void shell_tints(const float *parts, size_t count), shell_slots_lay(NSView *content, const SlotAt *at, size_t count);
uint64_t shell_avatar_moves(void), shell_avatar_frames(void);
void *blood_mac_nswindow(uint64_t host) { (void)host; return NULL; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

static int failed;
static void see(bool good, NSString *what) {
    printf("%s %s\n", good ? "ok  " : "FAIL", what.UTF8String);
    if (!good) failed = 1;
}
static void run(double seconds) { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }
static bool g_front = true, g_less;
static void answer(Class class, SEL name, bool *is) { method_setImplementation(class_getInstanceMethod(class, name), imp_implementationWithBlock(^BOOL(id me) { (void)me; return *is; })); }

// One place as it is beside the captain's name, on a display of two pixels a point.
enum { W = 56, H = 88 };
typedef struct { uint8_t b, g, r, a; } Pixel;
static id<MTLCommandQueue> g_queue;
static NSData *drawn(const Hand *h) {
    MTLTextureDescriptor *how = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:W height:H mipmapped:NO];
    how.usage = MTLTextureUsageRenderTarget, how.storageMode = MTLStorageModeShared;
    id<MTLTexture> onto = [g_queue.device newTextureWithDescriptor:how];
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    id<MTLRenderCommandEncoder> draw = shell_crew_begun(work, onto);
    if (h) draw_hand(draw, *h, 0, 1, CGSizeMake(W, H), true, (simd_float4){ 0.03f, 0.15f, 0.88f, 1 });
    [draw endEncoding], [work commit], [work waitUntilCompleted];
    NSMutableData *out = [NSMutableData dataWithLength:W * H * sizeof(Pixel)];
    [onto getBytes:out.mutableBytes bytesPerRow:W * sizeof(Pixel) fromRegion:MTLRegionMake2D(0, 0, W, H) mipmapLevel:0];
    return out;
}
static NSData *picture(Hand h) { return drawn(&h); }
static const Pixel *of(NSData *a) { return a.bytes; }
static int covers(NSData *a) { int n = 0; for (int i = 0; i < W * H; i++) n += of(a)[i].a > 200; return n; }

static void looks(void) {
    NSData *all[KINDS];
    for (int k = 0; k < KINDS; k++) all[k] = picture(hand(k, 0, ROUND, 1));
    int outline = W * H, grey = W * H;
    for (int a = 0; a < KINDS; a++) for (int b = 0; b < a; b++) {
        int out = 0, tone = 0;
        for (int i = 0; i < W * H; i++) {
            Pixel p = of(all[a])[i], q = of(all[b])[i];
            out += (p.a > 128) != (q.a > 128), tone += abs((p.r * 2 + p.g * 7 + p.b) - (q.r * 2 + q.g * 7 + q.b)) > 400;
        }
        outline = MIN(outline, out), grey = MIN(grey, tone);
    }
    see(outline > 150 && grey > 250, [NSString stringWithFormat:@"at 28 points any two differ in %d points of their outline, and in %d without their colours", outline, grey]);
    int seen = 0;
    NSData *nobody = drawn(NULL);
    for (int i = 0; i < W * H; i++) seen += of(nobody)[i].a > 0;
    see(!seen, @"a place with nobody at it is clear");
    // Hanging out of sight there is nothing, and it comes down and the claw goes without a jump.
    int gone = 0, step = 0;
    bool one_way = true;
    for (int k = 0; k < KINDS; k++) {
        gone = MAX(gone, covers(picture(hand(k, 0, ROUND, 0))));
        float was = AWAY;
        for (double t = 0; t <= 1; t += 1 / (30 * SETS)) {
            Hand h = hand(k, 0, ROUND, t);
            one_way &= h.lift <= was + 1e-4f, step = MAX(step, (int)(100 * (was - h.lift))), was = h.lift;
            one_way &= h.claw >= h.lift && (h.lift == 0 || h.grip == 1);
        }
        Hand stands = hand(k, 0, ROUND, 1);
        one_way &= stands.lift == 0 && stands.claw >= AWAY - 0.001f;
    }
    see(!gone && one_way && step < 30, [NSString stringWithFormat:@"the claw sets each down before it lets go, and moves it by %.2f at most in a thirtieth of a second", step / 100.0]);
    bool whole = true, rests = true, moves = true;
    int cut = 0;
    for (int k = 0; k < KINDS; k++) for (int place = 0; place < PLACES; place++) {
        double over = WORK + AFTER * (PLACES - 1);
        Hand first = hand(k, place, 0, 1), last = hand(k, place, ROUND, 1), rest = hand(k, place, over, 1), busy = hand(k, place, WORK / 2 + AFTER * place, 1);
        whole &= fabsf(first.t - last.t) < 1e-4f, rests &= !memcmp(&rest, &last, sizeof rest), moves &= fabsf(busy.t - last.t) > 0.2f;
        for (double t = 0; !place && t < over; t += 0.1) {
            NSData *now = picture(hand(k, place, t, 1));
            for (int y = 0; y < H; y++) cut = MAX(cut, MAX(of(now)[y * W].a, of(now)[y * W + W - 1].a));
        }
    }
    see(whole && rests && moves, @"each goes round without a jump, works for the first part of it and stands still in the rest");
    see(cut < 40, [NSString stringWithFormat:@"none reaches into the next one's place: %d of 255 is the most at its edge", cut]);
}

@interface Frames : NSObject
@property double targetTimestamp;
@property (getter=isPaused) BOOL paused;
@property CAFrameRateRange preferredFrameRateRange;
@end
@implementation Frames
@end
@interface ShellActor (Tests)
- (void)tick:(id)link;
@end
static double g_now;
static double until_rest(ShellCrew *one, double most) {
    Frames *link = [Frames new];
    double took = 0;
    while (!link.paused && took < most) took += 1.0 / 30, link.targetTimestamp = g_now += 1.0 / 30, [one tick:link];
    return took;
}
static ShellCrew *shown(NSWindow *window) { return window.contentView.subviews.lastObject.subviews.firstObject; }
// As kit.crew_number has it: 1 is a Shipwright, 5 the next one, 2 a Lookout.
static float number(int a, int b, int c, int d) { return a + 9 * (b + 9 * (c + 9 * d)); }

static void moves(void) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed = NO;
    SlotAt at = { .slot = MOVING_SLOTS + CREW * MOVING_TONES + 18, .shown = 1, .light = 1, .x = 20, .y = 20, .w = 112, .h = 44, .radius = number(0, 0, 0, 0) };
    __weak ShellCrew *was;
    @autoreleasepool {
        shell_slots_lay(window.contentView, &at, 1);
        ShellCrew *one = shown(window);
        was = one;
        see([one isKindOfClass:ShellCrew.class] && shell_avatar_moves() == 0 && shell_avatar_frames() == 1, @"with nobody at work it is one clear picture and moves nothing");
        see(![[window.contentView hitTest:NSMakePoint(40, 260)] isKindOfClass:ShellCrew.class] && !one.accessibilityElement, @"it takes no click, and VoiceOver doesn't stop at it");
        g_now = CACurrentMediaTime();
        at.radius = number(1, 0, 0, 0), shell_slots_lay(window.contentView, &at, 1);
        see(shown(window) == one && shell_avatar_moves() == 1 && one->_at[0].there < 0.1, @"when work begins its block is not simply there");
        double took = 0;
        while (one->_at[0].there < 1 && took < 5) took += until_rest(one, 1.0 / 30);
        see(took > 0.9 && took < 1.4 && one->_at[0].is == 1, [NSString stringWithFormat:@"the claw brings it within %.1f s", took]);
        see(until_rest(one, 9) < ROUND, @"then it works for a while, and nothing is drawn until the next round");
        at.radius = number(5, 2, 0, 0), shell_slots_lay(window.contentView, &at, 1), until_rest(one, 0.5);
        see(one->_at[0].is == 1 && one->_at[0].there < 1 && one->_at[1].is == 2, @"the next of the same kind is somebody else: the one goes first");
        // The first is back before it was gone.
        double there = one->_at[0].there;
        at.radius = number(1, 2, 0, 0), shell_slots_lay(window.contentView, &at, 1), until_rest(one, 1.0 / 30);
        see(fabs(one->_at[0].there - there) < 0.1, @"whoever is back meanwhile is set down from where they hang");
        until_rest(one, 9);
        at.radius = number(0, 0, 0, 0), shell_slots_lay(window.contentView, &at, 1);
        took = until_rest(one, 9);
        see(took > 0.9 && took < 1.4 && !one->_at[0].is && !one->_at[1].is, [NSString stringWithFormat:@"when the work is over the claw takes them within %.1f s, and then nothing is drawn at all", took]);
        at.radius = 6561 + number(1, 2, 3, 4), shell_slots_lay(window.contentView, &at, 1);
        see(one->_at[0].there == 1 && one->_at[3].there == 1, @"another board's crew is there at once");
        [one run:false];
        uint64_t before = shell_avatar_frames();
        [NSNotificationCenter.defaultCenter postNotificationName:SHELL_TINTED object:nil], run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before, @"with the window covered or hidden nothing is drawn");
        [one run:true];
        see(shell_avatar_moves() == 1, @"it moves again once it is seen");
        g_front = false, [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidResignActiveNotification object:NSApp];
        before = shell_avatar_frames(), run(0.2);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before, @"behind another app it stands still");
        g_front = g_less = true, at.radius = 6561 + number(1, 2, 3, 0);
        shell_slots_lay(window.contentView, &at, 1), run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before + 1 && !one->_at[3].is, @"with less motion whoever is done is gone, in one picture");
        shell_slots_lay(window.contentView, NULL, 0);
        see(shell_avatar_moves() == 0 && !window.contentView.subviews.count, @"it stops at once when the panel closes");
    }
    run(0.1);
    see(!was, @"and nothing of it is left");
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        answer(NSApplication.class, @selector(isActive), &g_front), answer(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion), &g_less);
        float tints[36][4] = { [18] = { 0.03f, 0.15f, 0.88f, 1 } };
        shell_tints(&tints[0][0], 36 * 4);
        shell_actors_warm();
        for (int i = 0; i < 200 && !shell_crew_ready(); i++) run(0.1);
        see(shell_crew_ready(), @"its shader is made");
        g_queue = [MTLCreateSystemDefaultDevice() newCommandQueue];
        if (shell_crew_ready()) looks(), moves();
    }
    return failed;
}
