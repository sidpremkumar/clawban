// A persona's medallion (shell/native/medallion.m): that two are told apart small and without their colours, that it draws one picture and then
// nothing while its agent doesn't work, and that it rests, and stands still with less motion or behind another app. No window is shown.
// scripts/drive/box_tests.sh builds and runs it. With MEDALLIONS set to a file it writes a sheet of them there, to look at.
#include "../../shell/native/medallion.m"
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

typedef struct { uint8_t b, g, r, a; } Pixel;
static id<MTLCommandQueue> g_queue;
static NSData *drawn(Gem g, int side) {
    MTLTextureDescriptor *how = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:side height:side mipmapped:NO];
    how.usage = MTLTextureUsageRenderTarget, how.storageMode = MTLStorageModeShared;
    id<MTLTexture> onto = [g_queue.device newTextureWithDescriptor:how];
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    id<MTLRenderCommandEncoder> draw = shell_medallion_begun(work, onto);
    g.pixel = 2 * g.zoom / side;
    [draw setVertexBytes:&g length:sizeof g atIndex:0];
    [draw setFragmentBytes:&g length:sizeof g atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [draw endEncoding], [work commit], [work waitUntilCompleted];
    NSMutableData *all = [NSMutableData dataWithLength:side * side * 4];
    [onto getBytes:all.mutableBytes bytesPerRow:side * 4 fromRegion:MTLRegionMake2D(0, 0, side, side) mipmapLevel:0];
    return all;
}
static Gem of_seed(uint32_t seed, double at, simd_float4 glow, bool dark) { Gem g = gem(seed, at); g.glow = glow, g.dark = dark; return g; }
static int differ(NSData *a, NSData *b) {
    const Pixel *p = a.bytes, *q = b.bytes;
    int n = 0;
    for (NSUInteger i = 0; i < a.length / 4; i++) n += abs((p[i].r * 2 + p[i].g * 7 + p[i].b) - (q[i].r * 2 + q[i].g * 7 + q[i].b)) > 250;
    return n;
}

static const simd_float4 INDIGO = { 0.125f, 0.133f, 0.879f, 1 };
static void looks(void) {
    // 20 points, the smallest there is, on a display of two pixels a point; the three that Clawban begins with, and two of a user's next to each other.
    enum { SIDE = 40, MANY = 5 };
    const uint32_t seeds[MANY] = { 102, 208, 314, 42, 43 };
    NSData *all[MANY];
    for (int i = 0; i < MANY; i++) all[i] = drawn(of_seed(seeds[i], 0, INDIGO, true), SIDE);
    int least = SIDE * SIDE;
    for (int i = 0; i < MANY; i++) for (int j = 0; j < i; j++) least = MIN(least, differ(all[i], all[j]));
    see(least > 60, [NSString stringWithFormat:@"at 20 points any two differ in %d of 1600 points without their colours", least]);
    see(!differ(all[0], drawn(of_seed(seeds[0], 0, INDIGO, true), SIDE)), @"the same seed is always the same one");
    int cut = 0, middle = SIDE * SIDE;
    bool whole = true;
    for (uint32_t seed = 1; seed < 200; seed++) {
        NSData *one = drawn(of_seed(seed, seed % 2 ? MOVES / 3 : 0, INDIGO, seed % 3), SIDE);
        const Pixel *p = one.bytes;
        for (int i = 0; i < SIDE; i++) cut = MAX(cut, MAX(MAX(p[i].a, p[SIDE * (SIDE - 1) + i].a), MAX(p[i * SIDE].a, p[i * SIDE + SIDE - 1].a)));
        middle = MIN(middle, p[SIDE * SIDE / 2 + SIDE / 2].b);
        Gem a = gem(seed, 0), b = gem(seed, MOVES), c = gem(seed, MOVES / 3);
        whole &= fabsf(a.sway - b.sway) < 1e-4f && fabsf(a.lit - b.lit) < 1e-4f && fabsf(c.sway) > 0.3f;
    }
    see(cut < 60 && middle > 40, [NSString stringWithFormat:@"every one is whole in its place (%d of 255 at its edge) and has a stone in its middle (%d)", cut, middle]);
    see(whole, @"its turn begins and ends where it stands still");
}

static void sheet(NSString *file) {
    enum { SIDE = 96, ACROSS = 10, DOWN = 8 };
    const simd_float4 inks[5] = { INDIGO, { 0.002f, 0.468f, 0.658f, 1 }, { 0.392f, 0.09f, 0.93f, 1 }, { 0.913f, 0.342f, 0.003f, 1 }, { 0.863f, 0.058f, 0.058f, 1 } };
    NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:SIDE * ACROSS pixelsHigh:SIDE * DOWN bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    for (int y = 0; y < DOWN; y++) for (int x = 0; x < ACROSS; x++) {
        bool dark = y < DOWN / 2, small = y % 4 == 3;
        int side = small ? 40 : SIDE, n = (y % 4) * ACROSS + x;
        uint32_t seed = n < 3 ? (uint32_t[]){ 102, 208, 314 }[n] : (uint32_t)n + 1;
        NSData *one = drawn(of_seed(small ? x + 1 : seed, y % 4 == 2 ? MOVES / 3 : 0, inks[n % 5], dark), side);
        const Pixel *p = one.bytes;
        int back = dark ? 24 : 250;
        for (int j = 0; j < SIDE; j++) for (int i = 0; i < SIDE; i++) {
            Pixel q = i < side && j < side ? p[j * side + i] : (Pixel){ 0 };
            uint8_t *to = rep.bitmapData + (y * SIDE + j) * rep.bytesPerRow + (x * SIDE + i) * 4;
            int left = back * (255 - q.a) / 255;
            to[0] = MIN(q.r + left, 255), to[1] = MIN(q.g + left, 255), to[2] = MIN(q.b + left, 255), to[3] = 255;
        }
    }
    [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:file atomically:YES];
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
static ShellMedallion *shown(NSWindow *window) { return window.contentView.subviews.lastObject.subviews.firstObject; }
static SlotAt slot_of(uint32_t motion, float seed) { return (SlotAt){ .slot = MOVING_SLOTS + motion * MOVING_TONES + 18, .shown = 1, .light = 1, .x = 20, .y = 20, .w = 28, .h = 28, .radius = seed }; }

static void moves(void) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed = NO;
    __weak ShellMedallion *was;
    @autoreleasepool {
        SlotAt at = slot_of(MEDALLION, 102);
        shell_slots_lay(window.contentView, &at, 1);
        ShellMedallion *one = shown(window);
        was = one;
        see([one isKindOfClass:ShellMedallion.class] && shell_avatar_moves() == 0 && shell_avatar_frames() == 1, @"while its agent doesn't work it is one picture and moves nothing");
        see(!one.accessibilityElement, @"VoiceOver doesn't stop at it: its name stands beside it");
        run(0.3);
        see(shell_avatar_frames() == 1, @"and no other picture follows");
        at.radius = 208, shell_slots_lay(window.contentView, &at, 1);
        see(shown(window) == one && shell_avatar_frames() == 2 && shell_avatar_moves() == 0, @"another seed is another picture, and one only");
        at = slot_of(MEDALLION_WORKS, 208), shell_slots_lay(window.contentView, &at, 1);
        one = shown(window);
        see([one isKindOfClass:ShellMedallion.class] && shell_avatar_moves() == 1, @"while its agent works it moves");
        Frames *link = [Frames new];
        double now = CACurrentMediaTime(), took = 0;
        while (!link.paused && took < 9) took += 1.0 / 30, link.targetTimestamp = now += 1.0 / 30, [one tick:link];
        see(took > 2 && took < 3.3 && one->_at == 0, [NSString stringWithFormat:@"after %.1f s it stands still, and nothing is drawn until the next round", took]);
        [one run:false];
        uint64_t before = shell_avatar_frames();
        run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before, @"with the window covered or hidden nothing is drawn");
        [one run:true];
        see(shell_avatar_moves() == 1, @"it moves again once it is seen");
        g_front = false, [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidResignActiveNotification object:NSApp];
        before = shell_avatar_frames(), run(0.2);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before && one->_at == 0, @"behind another app it stands still");
        g_front = g_less = true, at.radius = 314, shell_slots_lay(window.contentView, &at, 1), run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before + 1, @"with less motion it is one picture");
        shell_slots_lay(window.contentView, NULL, 0);
        see(!window.contentView.subviews.count, @"it goes with its place");
        one = nil;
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
        for (int i = 0; i < 200 && !shell_medallion_ready(); i++) run(0.1);
        see(shell_medallion_ready(), @"its shader is made");
        g_queue = [MTLCreateSystemDefaultDevice() newCommandQueue];
        const char *file = getenv("MEDALLIONS");
        if (shell_medallion_ready() && file) sheet(@(file));
        else if (shell_medallion_ready()) looks(), moves();
    }
    return failed;
}
