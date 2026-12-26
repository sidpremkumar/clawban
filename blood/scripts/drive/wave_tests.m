// The wave of the voice (shell/native/voice_wave.m) and what it hears of the microphone (voice.m): the bands of a made-up sound, that
// measuring asks for no memory, and that nothing is drawn once nobody can see it. No window is shown, and nothing is heard or said.
// scripts/drive/box_tests.sh builds and runs it.
#include "../../shell/native/voice.m"
#import <objc/runtime.h>
#import <pthread.h>

void shell_moving_run(uint64_t, uint64_t), shell_wave_warm(void);
uint64_t shell_wave_moves(void);
void shell_slots_lay(NSView *content, const SlotAt *at, size_t count);
void *blood_mac_nswindow(uint64_t host) { (void)host; return NULL; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

static int failed;
static void see(bool good, NSString *what) {
    printf("%s %s\n", good ? "ok  " : "FAIL", what.UTF8String);
    if (!good) failed = 1;
}
static void run(double seconds) { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }

// libmalloc calls this for all that any thread asks for or gives back.
extern void (*malloc_logger)(uint32_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uint32_t);
// The thread that is counted. A `_Thread_local` would ask for memory itself.
static _Atomic(pthread_t) counted;
static _Atomic int asked;
static void count(uint32_t kind, uintptr_t a, uintptr_t b, uintptr_t c, uintptr_t d, uint32_t skip) { (void)kind, (void)a, (void)b, (void)c, (void)d, (void)skip; if (atomic_load(&counted) == pthread_self()) atomic_fetch_add(&asked, 1); }

static AVAudioPCMBuffer *tone(double hertz, float loud, AVAudioFrameCount n) {
    AVAudioPCMBuffer *piece = [[AVAudioPCMBuffer alloc] initWithPCMFormat:[[AVAudioFormat alloc] initStandardFormatWithSampleRate:48000 channels:1] frameCapacity:n];
    piece.frameLength = n;
    for (AVAudioFrameCount i = 0; i < n; i++) piece.floatChannelData[0][i] = loud * (float)sin(2 * M_PI * hertz * i / 48000);
    return piece;
}
// What the wave gets of it once all of it counts.
static ShellLevel after(AVAudioPCMBuffer *piece) {
    ShellLevel is;
    ready_to_measure(48000), measure_all(piece), usleep(100000);
    shell_voice_level(&is);
    return is;
}
static int highest(ShellLevel is) {
    int at = 0;
    for (int i = 1; i < SHELL_BANDS; i++) if (is.bands[i] > is.bands[at]) at = i;
    return at;
}

static void measures(void) {
    ShellLevel low = after(tone(150, 0.1f, 4800)), high = after(tone(3000, 0.1f, 4800)), quiet = after(tone(150, 0.0005f, 4800)), none = after(tone(150, 0, 4800));
    see(highest(low) <= 1 && highest(high) >= 8 && highest(high) <= 10, [NSString stringWithFormat:@"a low voice is in band %d of 12, and a high one in band %d", highest(low) + 1, highest(high) + 1]);
    see(low.level > 0.6 && low.level <= 1 && quiet.level < 0.1 && none.level == 0 && none.bands[highest(none)] == 0, @"it is as high as the sound is loud, and flat in a quiet room");
    AVAudioPCMBuffer *all[] = { tone(200, 0.2f, 1024), tone(700, 0.2f, 4800), tone(1500, 0.2f, 300), tone(400, 0.2f, 48000) };
    __block int during = 0;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    AVAudioPCMBuffer *const *pieces = all;
    malloc_logger = count;
    [NSThread detachNewThreadWithBlock:^{
        atomic_store(&counted, pthread_self());
        free(malloc(16));
        bool counts = atomic_exchange(&asked, 0) > 0;
        for (int i = 0; i < 400; i++) measure_all(pieces[i % 4]);
        during = atomic_load(&asked);
        atomic_store(&counted, NULL);
        if (!counts) during = -1;
        dispatch_semaphore_signal(done);
    }];
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    malloc_logger = NULL;
    see(during == 0, [NSString stringWithFormat:@"the thread that brings the sound asks for memory %d times in 400 pieces", during]);
    ShellLevel is;
    usleep(400000), shell_voice_level(&is);
    see(is.level == 0, @"nothing is left of the sound once the microphone is off");
}

static bool frame_drawn(ShellWave *wave) { return ((CAMetalLayer *)wave.layer).drawableSize.width > 1; }

// macOS sends no frames to a window that isn't shown, so these come from here until it wants no more. Each says that it is 1/120 s after the
// last one, whatever the Mac took for it: how long the wave moves is then the same on a busy Mac.
@interface Frames : NSObject
@property double targetTimestamp;
@end
@implementation Frames
@end
@interface ShellWave (Tests)
- (void)tick:(id)link;
@end
static double frames(ShellWave *wave) {
    Frames *link = [Frames new];
    // When it drew its first one, by itself.
    double began = [[wave valueForKey:@"since"] doubleValue], took = 0;
    while (shell_wave_moves() && took < 2) took += 1.0 / 120, link.targetTimestamp = began + took, [wave tick:link], run(1.0 / 120);
    return took;
}
static ShellWave *shown(NSWindow *window) { return window.contentView.subviews.lastObject.subviews.firstObject; }

static void moves(void) {
    if (NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) return (void)printf("      Reduce Motion is on, so the wave stands still: not tried\n");
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 600, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    window.releasedWhenClosed = NO;
    SlotAt at = { .slot = MOVING_SLOTS + WAVE_LISTENS * MOVING_TONES, .shown = 1, .light = 1, .x = 20, .y = 20, .w = 500, .h = 72 };
    shell_wave_warm();
    __weak ShellWave *was;
    @autoreleasepool {
        shell_slots_lay(window.contentView, &at, 1);
        ShellWave *wave = window.contentView.subviews.lastObject.subviews.firstObject;
        was = wave;
        // The first frame may come before the shader does, and then it is the line.
        for (int i = 0; i < 1000 && !shell_wave_moves(); i++) run(0.01);
        see([wave isKindOfClass:ShellWave.class] && shell_wave_moves() == 1 && frame_drawn(wave) && !wave.layer.sublayers.count, @"it moves in its slot");
        see(![window.contentView hitTest:NSMakePoint(100, 250)] || ![[window.contentView hitTest:NSMakePoint(100, 250)] isKindOfClass:ShellWave.class], @"and takes no click");
        [wave run:false];
        see(shell_wave_moves() == 0, @"it stops when nobody can see the window");
        [wave run:true];
        for (int kind = WAVE_THINKS; kind <= WAVE_SPEAKS; kind++) at.slot = MOVING_SLOTS + (uint32_t)kind * MOVING_TONES, shell_slots_lay(window.contentView, &at, 1), run(0.05);
        see(shell_wave_moves() == 1, @"from listening over thinking to speaking there is one of it");
        // The key is up, and then the words are there.
        at.slot = MOVING_SLOTS + WAVE_LISTENS * MOVING_TONES, shell_slots_lay(window.contentView, &at, 1), run(0.2);
        at.radius = 28, at.slot = MOVING_SLOTS + WAVE_SETTLES * MOVING_TONES;
        shell_slots_lay(window.contentView, &at, 1);
        bool falls = shell_wave_moves() == 1;
        double fell = frames(shown(window));
        see(falls && fell > 0.09 && fell < 0.2, [NSString stringWithFormat:@"once the key is up it falls flat, and draws no more after %.0f ms", fell * 1000]);
        run(0.7), wave = shown(window);
        [wave run:false], [wave run:true], [wave viewDidChangeEffectiveAppearance];
        see(shell_wave_moves() == 0, @"the flat line lies there without another frame, also in another theme");
        at.radius = 0, at.slot = MOVING_SLOTS + WAVE_LANDS * MOVING_TONES;
        shell_slots_lay(window.contentView, &at, 1);
        bool runs_in = shell_wave_moves() == 1;
        double ran = frames(shown(window));
        see(runs_in && ran > 0.06 && ran < 0.17, [NSString stringWithFormat:@"with the words there it runs into the caret, and is gone after %.0f ms", ran * 1000]);
        at.slot = MOVING_SLOTS + WAVE_SPEAKS * MOVING_TONES, shell_slots_lay(window.contentView, &at, 1), run(0.05);
        see(shell_wave_moves() == 1, @"and the next one moves again");
        shell_slots_lay(window.contentView, NULL, 0);
        see(shell_wave_moves() == 0 && !window.contentView.subviews.count, @"it stops at once when its slot goes");
        // Less motion, as macOS's settings have it.
        method_setImplementation(class_getInstanceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion)), imp_implementationWithBlock(^BOOL(id me) { (void)me; return YES; }));
        shell_slots_lay(window.contentView, &at, 1), run(0.05);
        wave = window.contentView.subviews.lastObject.subviews.firstObject;
        see(shell_wave_moves() == 0 && [wave.layer.sublayers.firstObject isKindOfClass:CAShapeLayer.class], @"with less motion it is one line that stands still");
        at.slot = MOVING_SLOTS + WAVE_LANDS * MOVING_TONES, shell_slots_lay(window.contentView, &at, 1), run(0.05);
        wave = window.contentView.subviews.lastObject.subviews.firstObject;
        see(shell_wave_moves() == 0 && !wave.layer.sublayers.count, @"and nothing runs into the caret: it is just gone");
        shell_slots_lay(window.contentView, NULL, 0);
    }
    run(0.1);
    see(!was, @"and nothing of it is left");
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        // No rules follow, so it neither hears nor speaks, and touches no file.
        shell_voice_begin((const uint8_t *)"/nowhere", 8);
        measures(), moves();
    }
    return failed;
}
