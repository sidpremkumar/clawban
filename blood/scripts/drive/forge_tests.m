// The Obsidian Forge optical Metal emblem (shell/native/forge.m): verifies dark & light rendering,
// ceremony animation frames (shockwave + sparks + sheen) settling cleanly to rest with 0 CPU when idle,
// per-window sequence deduplication, live breathing cycle, Reduce Motion, and background pause.
// No window is shown. scripts/drive/box_tests.sh builds and runs it.
// With FORGE_SHEET set to a PNG file path it renders a visual contact sheet of the ceremony + rest states.
#include "../../shell/native/forge.m"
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

static NSData *drawn(ForgeLook f, int side) {
    MTLTextureDescriptor *how = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatBGRA8Unorm width:side height:side mipmapped:NO];
    how.usage = MTLTextureUsageRenderTarget, how.storageMode = MTLStorageModeShared;
    id<MTLTexture> onto = [g_queue.device newTextureWithDescriptor:how];
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    id<MTLRenderCommandEncoder> draw = shell_forge_begun(work, onto);
    f.pixel = 2.0f * f.zoom / side;
    [draw setVertexBytes:&f length:sizeof f atIndex:0];
    [draw setFragmentBytes:&f length:sizeof f atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [draw endEncoding], [work commit], [work waitUntilCompleted];
    NSMutableData *all = [NSMutableData dataWithLength:(NSUInteger)(side * side * 4)];
    [onto getBytes:all.mutableBytes bytesPerRow:(NSUInteger)(side * 4) fromRegion:MTLRegionMake2D(0, 0, (NSUInteger)side, (NSUInteger)side) mipmapLevel:0];
    return all;
}

static int differ(NSData *a, NSData *b) {
    const Pixel *p = a.bytes, *q = b.bytes;
    int n = 0;
    for (NSUInteger i = 0; i < a.length / 4; i++) {
        n += abs((int)p[i].r - (int)q[i].r) + abs((int)p[i].g - (int)q[i].g) + abs((int)p[i].b - (int)q[i].b) + abs((int)p[i].a - (int)q[i].a) > 36;
    }
    return n;
}

static void looks(void) {
    enum { SIDE = 160 };
    // Tone.Spark = 34, Tone.Live = 35.
    ForgeLook rest_dark = forge_pose(CEREMONY, 0, false, 34, true, 120, FORGE_REACH, 2);
    ForgeLook start_dark = forge_pose(0.01, 0, false, 34, true, 120, FORGE_REACH, 2);
    ForgeLook clamp_dark = forge_pose(0.24, 0, false, 34, true, 120, FORGE_REACH, 2);
    ForgeLook mid_dark  = forge_pose(0.32, 0, false, 34, true, 120, FORGE_REACH, 2);
    ForgeLook rest_live = forge_pose(CEREMONY, 1.2, true, 35, true, 120, FORGE_REACH, 2);
    ForgeLook rest_light = forge_pose(CEREMONY, 0, false, 34, false, 120, FORGE_REACH, 2);

    see(start_dark.disc_scale < 0.95f && fabsf(rest_dark.disc_scale - 1.0f) < 0.001f, @"ceremony scales the glass disc inside Metal and settles at 1.0");
    see(start_dark.claw_y > 0.05f && start_dark.claw_spread > 0.2f && clamp_dark.claw_spread < 0.0f && fabsf(rest_dark.claw_y) < 0.001f && fabsf(rest_dark.claw_spread) < 0.001f, @"claw drops with open prongs, clamps the kanban core, and settles cleanly to rest");
    see(clamp_dark.visor_bloom > rest_dark.visor_bloom + 0.5f && fabsf(rest_dark.block_scale - 1.0f) < 0.001f, @"claw visor flashes on clamp ignition and kanban tile settles to scale 1.0");

    NSData *a = drawn(rest_dark, SIDE);
    NSData *b = drawn(mid_dark, SIDE);
    NSData *c = drawn(rest_live, SIDE);
    NSData *d = drawn(rest_light, SIDE);

    const Pixel *pa = a.bytes;
    int center = (SIDE / 2) * SIDE + (SIDE / 2);
    see(pa[center].a > 200, @"resting Forge Mark draws a solid disc in the middle");
    see(pa[0].a == 0 && pa[SIDE - 1].a == 0, @"corners outside the reach margin stay clean and unclipped");
    see(differ(a, b) > 500, @"mid-ceremony frame differs visibly from rest (claw clamp, shockwave, sparks, sheen)");
    see(differ(a, c) > 80, @"live Forge Mark glows differently from idle rest");
    see(differ(a, d) > 1000, @"light and dark optical plates render distinct palettes");
}

static void sheet(NSString *file) {
    enum { SIDE = 240, COLS = 6, ROWS = 3 };
    const double times[COLS] = { 0.08, 0.24, 0.42, 0.65, 0.95, CEREMONY };
    NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:SIDE * COLS pixelsHigh:SIDE * ROWS bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    for (int row = 0; row < ROWS; row++) {
        bool dark = row != 2;
        bool live = row == 1;
        uint32_t tone = live ? 35 : 34;
        int bg_r = dark ? 10 : 248, bg_g = dark ? 10 : 248, bg_b = dark ? 13 : 250;
        for (int col = 0; col < COLS; col++) {
            double ct = times[col];
            double lt = (ct >= CEREMONY && live) ? 1.2 : 0;
            ForgeLook f = forge_pose(ct, lt, live, tone, dark, 120, FORGE_REACH, 2);
            NSData *one = drawn(f, SIDE);
            const Pixel *p = one.bytes;
            for (int j = 0; j < SIDE; j++) for (int i = 0; i < SIDE; i++) {
                Pixel q = p[j * SIDE + i];
                uint8_t *to = rep.bitmapData + (row * SIDE + j) * rep.bytesPerRow + (col * SIDE + i) * 4;
                int inv = 255 - q.a;
                to[0] = (uint8_t)MIN(q.r + bg_r * inv / 255, 255);
                to[1] = (uint8_t)MIN(q.g + bg_g * inv / 255, 255);
                to[2] = (uint8_t)MIN(q.b + bg_b * inv / 255, 255);
                to[3] = 255;
            }
        }
    }
    [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:file atomically:YES];
}

@interface ForgeFrames : NSObject
@property double targetTimestamp;
@property (getter=isPaused) BOOL paused;
@property CAFrameRateRange preferredFrameRateRange;
@end
@implementation ForgeFrames
@end
@interface ShellActor (ForgeTests)
- (void)tick:(id)link;
@end

static ShellForge *shown(NSWindow *window) { return window.contentView.subviews.lastObject.subviews.firstObject; }
static SlotAt slot_of(uint32_t motion, uint32_t tone, float seq) {
    return (SlotAt){ .slot = MOVING_SLOTS + motion * MOVING_TONES + tone, .shown = 1, .light = 1, .x = 40, .y = 40, .w = 76, .h = 76, .radius = seq };
}

static void moves(void) {
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed = NO;
    __weak ShellForge *was;
    @autoreleasepool {
        // 1. Cold open with seq = 0 draws once and rests with 0 CPU.
        SlotAt at = slot_of(FORGE, 34, 0);
        shell_slots_lay(window.contentView, &at, 1);
        ShellForge *one = shown(window);
        was = one;
        see([one isKindOfClass:ShellForge.class] && shell_avatar_moves() == 0 && shell_avatar_frames() == 1, @"cold open (seq 0) draws one picture and moves nothing");
        see(!one.accessibilityElement, @"VoiceOver skips the decorative Forge Mark");

        // 2. Advancing to seq = 1 starts the 60fps ceremony immediately (not capped at 30fps) and stops cleanly after CEREMONY seconds.
        at.radius = 1;
        shell_slots_lay(window.contentView, &at, 1);
        CADisplayLink *initial_link = [one valueForKey:@"_link"];
        see(shell_avatar_moves() == 1 && one->_ceremonyAt < CEREMONY && initial_link.preferredFrameRateRange.preferred == CEREMONY_RATE, @"advancing ceremony seq starts the optical transition at 60fps");
        // Repeated fixed-size layout passes during the ceremony do zero redundant synchronous draws and keep the same display link.
        uint64_t before_relayout = shell_avatar_frames();
        for (int i = 0; i < 10; i++) shell_slots_lay(window.contentView, &at, 1);
        see(shell_avatar_frames() == before_relayout && [one valueForKey:@"_link"] == initial_link, @"steady-size relayouts during ceremony do not stall or recreate CADisplayLink");
        initial_link.paused = YES;
        ForgeFrames *link = [ForgeFrames new];
        double now = [[one valueForKey:@"_ceremonyBegan"] doubleValue], took = 0;
        while (!link.paused && took < 3.0) {
            took += 1.0 / 60.0;
            link.targetTimestamp = now += 1.0 / 60.0;
            [one tick:link];
        }
        see(link.paused && took >= CEREMONY - 0.05 && took < 1.8 && one->_ceremonyAt >= CEREMONY, [NSString stringWithFormat:@"idle ceremony finishes in %.2f s and stops drawing", took]);

        // 3. Re-mounting with the same seq = 1 (e.g. tab switch back to Home) does NOT replay the ceremony.
        shell_slots_lay(window.contentView, NULL, 0);
        shell_slots_lay(window.contentView, &at, 1);
        one = shown(window);
        see(shell_avatar_moves() == 0, @"returning to Home with the same seq does not replay the ceremony");

        // 4. Advancing to seq = 2 replays it once.
        at.radius = 2;
        shell_slots_lay(window.contentView, &at, 1);
        see(shell_avatar_moves() == 1, @"a new clear seq replays the ceremony");

        // 5. Reduce Motion stops it immediately and draws one settled frame.
        g_less = true;
        uint64_t before = shell_avatar_frames();
        [NSNotificationCenter.defaultCenter postNotificationName:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil];
        [one go];
        run(0.05);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() >= before, @"Reduce Motion settles immediately to a still frame");
        g_less = false;

        // 6. ForgeLive breathes periodically while agents work and pauses behind another app.
        at = slot_of(FORGE_LIVE, 35, 2);
        shell_slots_lay(window.contentView, &at, 1);
        one = shown(window);
        see([one isKindOfClass:ShellForge.class] && shell_avatar_moves() == 1, @"live Forge Mark breathes while agents work");
        g_front = false;
        [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidResignActiveNotification object:NSApp];
        before = shell_avatar_frames();
        run(0.1);
        see(shell_avatar_moves() == 0 && shell_avatar_frames() == before, @"behind another app it stands still");
        g_front = true;

        shell_slots_lay(window.contentView, NULL, 0);
        see(!window.contentView.subviews.count, @"it goes with its slot");
        one = nil;
    }
    run(0.1);
    see(!was, @"and leaks nothing");
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        answer(NSApplication.class, @selector(isActive), &g_front);
        answer(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion), &g_less);
        float tints[36][4] = {
            [16] = { 0.42f, 0.43f, 0.48f, 1.0f }, // TextDim
            [34] = { 1.0f, 0.72f, 0.22f, 1.0f },  // Spark
            [35] = { 0.92f, 0.16f, 0.08f, 1.0f }, // Live
        };
        shell_tints(&tints[0][0], 36 * 4);
        shell_actors_warm();
        for (int i = 0; i < 200 && !shell_forge_ready(); i++) run(0.1);
        see(shell_forge_ready(), @"its shader is made");
        g_queue = [MTLCreateSystemDefaultDevice() newCommandQueue];
        const char *file = getenv("FORGE_SHEET");
        if (shell_forge_ready() && file) sheet(@(file));
        else if (shell_forge_ready()) looks(), moves();
    }
    return failed;
}
