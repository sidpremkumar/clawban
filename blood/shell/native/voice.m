// Hold a key and speak: the key, the microphone, macOS's own speech recognition on this Mac, and its voice. What follows from what is heard
// is decided in shell/voice.blood and in the app. Nothing here does a thing before shell_voice_begin, which only a real run of the app calls.
// Sound is never sent anywhere, and it is written to disk only for a program that the user picked and allowed: that program takes it away.
#import "shell.h"
#import <AVFoundation/AVFoundation.h>
#import <Accelerate/Accelerate.h>
#import <Speech/Speech.h>
#include <fcntl.h>
#include <os/lock.h>
#include <simd/simd.h>
#include <stdatomic.h>
#include <sys/stat.h>
#include <unistd.h>

// As `Heard` in shell/voice.blood reads them.
enum { HELD = 1, LET_GO, LEFT, WORDS, ALL_WORDS, RECORDED, NO_MICROPHONE, NO_SPEECH, NO_MODEL, ASKED, BROKE, SOUNDS, QUIET };
// As `VoiceHears` there. With the last one the app only wants to know of the key.
enum { HEARS_NOTHING, HEARS_APPLE, HEARS_PROGRAM, HEARS_ITSELF };
// As `Take` there. What is told of a recording for a box to write in has OF_BOX added to its number, and BEGAN is only of those.
enum { TAKE_BEGIN = 1, TAKE_END, TAKE_DROP, TAKE_HEAR };
enum { BEGAN = QUIET + 1, OF_BOX = 32 };
// As `VoiceKey` there. The first is either Option key, and KEY_CONTROL is either Control key.
enum { KEY_OPTION, KEY_RIGHT_OPTION, KEY_FN, KEY_RIGHT_COMMAND, KEY_CONTROL, KEY_CONTROL_OPTION };
enum { RIGHT_COMMAND = 54, LEFT_COMMAND = 55, LEFT_OPTION = 58, LEFT_CONTROL = 59, RIGHT_OPTION = 61, RIGHT_CONTROL = 62, FN_KEY = 63, ESCAPE = 53, RATE = 16000 };
// Device-dependent side bits in NSEvent.modifierFlags (IOKit/hidsystem/IOLLEvent.h):
// NX_DEVICELCTLKEYMASK, NX_DEVICERCTLKEYMASK, NX_DEVICELCMDKEYMASK, NX_DEVICERCMDKEYMASK, NX_DEVICELALTKEYMASK, NX_DEVICERALTKEYMASK.
enum {
    LEFT_CTL_DOWN = 0x0001, RIGHT_CTL_DOWN = 0x2000,
    LEFT_CMD_DOWN = 0x0008, RIGHT_CMD_DOWN = 0x0010,
    LEFT_IS_DOWN = 0x0020, RIGHT_IS_DOWN = 0x0040,
};
// A tap on the key is macOS's own. After this long it is meant for Clawban; capture starts on key-down into a bounded pre-roll buffer
// (only when permissions are already granted) and is flushed on commit or discarded immediately on release/shortcut.
static const double HOLD = 0.16;
static const double PREROLL_MAX = 1.5;
// Nobody dictates for longer into one line, and a key that macOS never says was let go doesn't keep the microphone on.
static const double LONGEST = 60;
// A press on the microphone beside a box begins a recording, and another ends it, so there is time for more than one line.
static const double LONGEST_FOR_BOX = 600;
// How long the last words may take once the key is up.
static const double LAST_WORDS = 5;

void shell_voice_close(void);
void shell_voice_drop(void);
void shell_voice_hush(void);

@interface ShellHeard : NSObject
@property uint64_t kind;
@property NSData *text;
@end
@implementation ShellHeard
@end

// All on the main thread but for the objects of a hold, which belong to g_audio's queue, and the tap state guarded by g_tap_lock.
static bool g_on, g_down, g_open, g_writes, g_speaks;
// The hold is none of the key's: the microphone beside a box was pressed.
static bool g_box;
// Who hears the next hold of the key, and who has this one.
static uint64_t g_hears, g_has, g_key = KEY_OPTION;
// The key code that began the hold, and which press of any key it is: a later one ends a hold before it began.
static unsigned short g_held;
static uint64_t g_press;
// Pre-roll state on main thread (whether a pre-roll was started for `g_preroll_press`), and atomic handoff to g_audio.
static bool g_preroll_active;
static uint64_t g_preroll_press;
static _Atomic uint64_t g_preroll_wanted;
// Which hold it is: whatever macOS says about an earlier one is dropped.
static uint64_t g_hold;
static _Atomic uint64_t g_hold_atomic;
static NSString *g_folder;
static NSMutableArray<ShellHeard *> *g_heard;
static NSString *g_so_far;
static dispatch_queue_t g_audio;
// Pre-allocated non-mic objects (reused across holds so key-down and chat mic click do zero heavy setup).
static AVAudioFormat *g_pcm16_format;
static SFSpeechRecognizer *g_recognizer;
static bool g_warming_recognizer;
// These are the objects of a hold (owned by g_audio's serial queue).
static AVAudioEngine *g_engine;
static uint64_t g_engine_preroll_press;
static SFSpeechAudioBufferRecognitionRequest *g_request;
static SFSpeechRecognitionTask *g_task;
static SFSpeechRecognizer *g_by;
static NSMutableData *g_sound;
// Shared between g_audio and CoreAudio's tap thread under g_tap_lock.
enum { TAP_OFF = 0, TAP_PREROLL, TAP_APPLE, TAP_PROGRAM };
static os_unfair_lock g_tap_lock = OS_UNFAIR_LOCK_INIT;
static int g_tap_mode;
static uint64_t g_tap_gen;
static _Atomic uint64_t g_tap_gen_atomic;
static NSMutableArray<AVAudioPCMBuffer *> *g_preroll;
static AVAudioFrameCount g_preroll_frames, g_preroll_max_frames;
static SFSpeechAudioBufferRecognitionRequest *g_tap_request;
static NSMutableData *g_tap_sound;
static AVAudioConverter *g_tap_converter;
static AVAudioFormat *g_tap_converter_format;

static void tell(uint64_t kind, NSString *text) {
    // Only the newest of what was understood so far.
    if (kind == WORDS && g_heard.lastObject.kind == WORDS) [g_heard removeLastObject];
    ShellHeard *one = [ShellHeard new];
    one.kind = kind, one.text = [text dataUsingEncoding:NSUTF8StringEncoding] ?: [NSData new];
    [g_heard addObject:one];
    shell_wake();
}
// To the key or to the box, whichever has the hold.
static void tell_it(uint64_t kind, NSString *text) { tell(g_box ? kind + OF_BOX : kind, text); }
// Says it if the hold is still the one it is about.
static void tell_of(uint64_t hold, uint64_t kind, NSString *text) {
    dispatch_async(dispatch_get_main_queue(), ^{ if (hold == g_hold) tell_it(kind, text); });
}

uint64_t shell_voice_next(uint64_t *length, size_t n) {
    ShellHeard *first = g_heard.firstObject;
    if (!first || !n) return 0;
    length[0] = first.text.length;
    return first.kind;
}
// The app takes one in each turn, so it is woken for those that are left.
void shell_voice_take(uint8_t *text, size_t n) {
    [g_heard.firstObject.text getBytes:text length:n];
    if (g_heard.count) [g_heard removeObjectAtIndex:0];
    if (g_heard.count) shell_wake();
}

// MARK: How loud it is, for the wave

// The thread that brings the sound measures it, so nothing here waits, locks or asks for memory: all of it is there before the first sound.
enum { WINDOW = 1024, WINDOW_LOG2 = 10, MOMENTS = 64, MOST_AT_ONCE = 8, VALUES = SHELL_BANDS + 1 };
// The lowest and the highest that tell voices apart, in Hz.
static const double LOWEST = 90, HIGHEST = 7000;
// Each is written whole before `g_measured` counts it, and written over only 64 later. So the main thread reads without waiting, too.
typedef struct { _Atomic double at; _Atomic float is[VALUES]; } Moment;
static Moment g_moments[MOMENTS];
static _Atomic uint64_t g_measured;
static FFTSetup g_fft;
static float g_hann[WINDOW], g_piece[WINDOW], g_real[WINDOW / 2], g_imag[WINDOW / 2], g_power[WINDOW / 2], g_smooth[VALUES], g_norm;
static vDSP_Length g_edges[SHELL_BANDS + 1];

// Pre-allocates the FFT setup and Hann window once (touches no audio hardware).
static void warm_dsp(void) {
    if (g_fft) return;
    g_fft = vDSP_create_fftsetup(WINDOW_LOG2, FFT_RADIX2);
    vDSP_hann_window(g_hann, WINDOW, vDSP_HANN_NORM);
    vDSP_svesq(g_hann, 1, &g_norm, WINDOW);
}

// Before the microphone is on.
static void ready_to_measure(double rate) {
    warm_dsp();
    memset(g_smooth, 0, sizeof g_smooth);
    for (int i = 0; i <= SHELL_BANDS; i++) {
        vDSP_Length bin = (vDSP_Length)lround(LOWEST * pow(HIGHEST / LOWEST, (double)i / SHELL_BANDS) * WINDOW / rate);
        // The low ones are narrower than what 1024 samples tell apart, so each has one at least.
        g_edges[i] = MIN(MAX(bin, i ? g_edges[i - 1] + 1 : 1), (vDSP_Length)WINDOW / 2 - SHELL_BANDS + i);
    }
}

static float from_decibels(float ratio, float silent, float full) { return simd_clamp((10 * log10f(ratio + 1e-12f) - silent) / (full - silent), 0.f, 1.f); }

// One window of sound, which counts from `at` on.
static void measure(const float *sound, vDSP_Stride step, vDSP_Length n, double at) {
    float now[VALUES], rms = 0;
    vDSP_rmsqv(sound, step, &rms, n);
    now[0] = from_decibels(rms * rms, -52, -16);
    vDSP_vclr(g_piece, 1, WINDOW);
    vDSP_vmul(sound, step, g_hann, 1, g_piece, 1, n);
    DSPSplitComplex parts = { g_real, g_imag };
    vDSP_ctoz((const DSPComplex *)g_piece, 2, &parts, 1, WINDOW / 2);
    vDSP_fft_zrip(g_fft, &parts, 1, WINDOW_LOG2, FFT_FORWARD);
    // The highest frequency lies here beside the constant part, and neither is of a voice.
    g_imag[0] = g_real[0] = 0;
    vDSP_zvmags(&parts, 1, g_power, 1, WINDOW / 2);
    for (int i = 0; i < SHELL_BANDS; i++) {
        float power = 0;
        vDSP_sve(g_power + g_edges[i], 1, &power, g_edges[i + 1] - g_edges[i]);
        // A voice has less of the high ones, which count for more here.
        now[i + 1] = from_decibels(power / (2 * WINDOW * g_norm), -58 - 1.4f * i, -22 - 1.4f * i);
    }
    uint64_t count = atomic_load_explicit(&g_measured, memory_order_relaxed);
    Moment *next = &g_moments[count % MOMENTS];
    for (int i = 0; i < VALUES; i++) {
        // Up at once and down slowly, as a needle does.
        g_smooth[i] += (now[i] - g_smooth[i]) * (now[i] > g_smooth[i] ? 0.7f : 0.25f);
        atomic_store_explicit(&next->is[i], g_smooth[i], memory_order_relaxed);
    }
    atomic_store_explicit(&next->at, at, memory_order_relaxed);
    atomic_store_explicit(&g_measured, count + 1, memory_order_release);
}

// macOS brings up to a tenth of a second at once. Its parts then count one after another, so the wave doesn't move in jerks.
static void measure_all(AVAudioPCMBuffer *piece) {
    float *const *sound = piece.floatChannelData;
    vDSP_Length n = piece.frameLength, step = piece.stride;
    if (!sound || !n) return;
    double now = CACurrentMediaTime(), rate = piece.format.sampleRate;
    if (n < WINDOW) return measure(sound[0], (vDSP_Stride)step, n, now);
    vDSP_Length parts = MIN(n / WINDOW, (vDSP_Length)MOST_AT_ONCE), first = n - parts * WINDOW;
    for (vDSP_Length i = 0; i < parts; i++) measure(sound[0] + (first + i * WINDOW) * step, (vDSP_Stride)step, WINDOW, now + i * WINDOW / rate);
}

// The newest that counts by now. False without any from the last quarter of a second.
static bool measured(ShellLevel *out) {
    static const double OLD = 0.25;
    double now = CACurrentMediaTime();
    uint64_t count = atomic_load_explicit(&g_measured, memory_order_acquire);
    for (uint64_t i = count; i > 0 && count - i < MOMENTS / 2; i--) {
        Moment *one = &g_moments[(i - 1) % MOMENTS];
        double at = atomic_load_explicit(&one->at, memory_order_relaxed);
        if (at > now) continue;
        if (now - at > OLD) return false;
        out->level = atomic_load_explicit(&one->is[0], memory_order_relaxed);
        for (int k = 0; k < SHELL_BANDS; k++) out->bands[k] = atomic_load_explicit(&one->is[k + 1], memory_order_relaxed);
        return true;
    }
    return false;
}

// MARK: The microphone

static AVAudioFormat *pcm16_format(void) {
    if (!g_pcm16_format) g_pcm16_format = [[AVAudioFormat alloc] initWithCommonFormat:AVAudioPCMFormatInt16 sampleRate:RATE channels:1 interleaved:YES];
    return g_pcm16_format;
}

// Deep-copies a CoreAudio tap buffer because AVAudioEngine may reuse its backing memory once the tap block returns.
static AVAudioPCMBuffer *copy_pcm_buffer(AVAudioPCMBuffer *src) {
    AVAudioFrameCount n = src.frameLength;
    if (!n || !src.format) return nil;
    AVAudioPCMBuffer *dst = [[AVAudioPCMBuffer alloc] initWithPCMFormat:src.format frameCapacity:n];
    if (!dst) return nil;
    dst.frameLength = n;
    const AudioBufferList *in_abl = src.audioBufferList;
    AudioBufferList *out_abl = dst.mutableAudioBufferList;
    if (!in_abl || !out_abl || in_abl->mNumberBuffers != out_abl->mNumberBuffers) return nil;
    for (UInt32 i = 0; i < in_abl->mNumberBuffers; i++) {
        UInt32 bytes = MIN(in_abl->mBuffers[i].mDataByteSize, out_abl->mBuffers[i].mDataByteSize);
        if (bytes && in_abl->mBuffers[i].mData && out_abl->mBuffers[i].mData) memcpy(out_abl->mBuffers[i].mData, in_abl->mBuffers[i].mData, bytes);
        out_abl->mBuffers[i].mDataByteSize = bytes;
    }
    return dst;
}

// Called with g_tap_lock held in TAP_PROGRAM mode. Reuses g_tap_converter across holds.
static void append_pcm16_locked(AVAudioPCMBuffer *piece) {
    if (!g_tap_sound || !piece.frameLength || piece.format.sampleRate <= 0) return;
    AVAudioFormat *wanted = pcm16_format();
    if (!g_tap_converter || ![g_tap_converter_format isEqual:piece.format]) {
        g_tap_converter = [[AVAudioConverter alloc] initFromFormat:piece.format toFormat:wanted];
        g_tap_converter_format = piece.format;
    }
    if (!g_tap_converter) return;
    AVAudioFrameCount cap = (AVAudioFrameCount)(piece.frameLength * RATE / piece.format.sampleRate) + 32;
    AVAudioPCMBuffer *out = [[AVAudioPCMBuffer alloc] initWithPCMFormat:wanted frameCapacity:cap];
    if (!out) return;
    __block bool given = false;
    [g_tap_converter convertToBuffer:out error:nil withInputFromBlock:^AVAudioBuffer *(AVAudioPacketCount n, AVAudioConverterInputStatus *how) {
        (void)n;
        *how = given ? AVAudioConverterInputStatus_NoDataNow : AVAudioConverterInputStatus_HaveData;
        AVAudioPCMBuffer *next = given ? nil : piece;
        given = true;
        return next;
    }];
    if (out.frameLength && out.int16ChannelData) [g_tap_sound appendBytes:out.int16ChannelData[0] length:out.frameLength * sizeof(int16_t)];
}

// Runs on CoreAudio's tap thread: buffers into g_preroll until commit, then streams live in exact order.
static void on_tap_buffer(uint64_t gen, AVAudioPCMBuffer *piece) {
    if (gen != atomic_load_explicit(&g_tap_gen_atomic, memory_order_acquire)) return;
    measure_all(piece);
    os_unfair_lock_lock(&g_tap_lock);
    if (gen != g_tap_gen) {
        os_unfair_lock_unlock(&g_tap_lock);
        return;
    }
    if (g_tap_mode == TAP_PREROLL) {
        AVAudioPCMBuffer *copy = copy_pcm_buffer(piece);
        if (copy) {
            if (!g_preroll) g_preroll = [NSMutableArray new];
            [g_preroll addObject:copy];
            g_preroll_frames += copy.frameLength;
            while (g_preroll.count > 1 && g_preroll_frames > g_preroll_max_frames) {
                g_preroll_frames -= g_preroll.firstObject.frameLength;
                [g_preroll removeObjectAtIndex:0];
            }
        }
    } else if (g_tap_mode == TAP_APPLE) {
        if (g_tap_request) [g_tap_request appendAudioPCMBuffer:piece];
    } else if (g_tap_mode == TAP_PROGRAM) {
        append_pcm16_locked(piece);
    }
    os_unfair_lock_unlock(&g_tap_lock);
}

// On g_audio's queue: the microphone is off and any pre-roll audio is discarded after this.
static void stop_engine(void) {
    os_unfair_lock_lock(&g_tap_lock);
    g_tap_mode = TAP_OFF;
    uint64_t next_gen = ++g_tap_gen;
    atomic_store_explicit(&g_tap_gen_atomic, next_gen, memory_order_release);
    g_tap_request = nil;
    g_tap_sound = nil;
    [g_preroll removeAllObjects];
    g_preroll = nil;
    g_preroll_frames = 0;
    os_unfair_lock_unlock(&g_tap_lock);
    g_engine_preroll_press = 0;
    if (!g_engine) return;
    [g_engine.inputNode removeTapOnBus:0];
    [g_engine stop];
    g_engine = nil;
}

// On g_audio's queue: starts AVAudioEngine into `mode` (`TAP_PREROLL` or `TAP_PROGRAM`).
static bool start_engine_mode(int mode, uint64_t preroll_press, NSMutableData *sound) {
    if (g_engine) stop_engine();
    AVAudioEngine *engine = [AVAudioEngine new];
    AVAudioFormat *is = [engine.inputNode outputFormatForBus:0];
    // No microphone at all: a tap on that would raise an exception.
    if (is.sampleRate <= 0 || is.channelCount == 0) return false;
    ready_to_measure(is.sampleRate);
    os_unfair_lock_lock(&g_tap_lock);
    uint64_t gen = ++g_tap_gen;
    atomic_store_explicit(&g_tap_gen_atomic, gen, memory_order_release);
    g_tap_mode = mode;
    g_tap_request = nil;
    g_tap_sound = sound;
    [g_preroll removeAllObjects];
    g_preroll = nil;
    g_preroll_frames = 0;
    g_preroll_max_frames = (AVAudioFrameCount)(is.sampleRate * PREROLL_MAX);
    if (mode == TAP_PROGRAM && g_tap_converter) [g_tap_converter reset];
    os_unfair_lock_unlock(&g_tap_lock);
    // macOS 27 has a call with an error beside this one. That says it takes no less than 100 ms at a time, which this one makes of 1024 by itself.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    [engine.inputNode installTapOnBus:0 bufferSize:1024 format:is block:^(AVAudioPCMBuffer *piece, AVAudioTime *when) { (void)when, on_tap_buffer(gen, piece); }];
#pragma clang diagnostic pop
    [engine prepare];
    g_engine = engine;
    g_engine_preroll_press = preroll_press;
    if ([engine startAndReturnError:nil]) return true;
    stop_engine();
    return false;
}

// On g_audio's queue: begins pre-roll capture for `press` unless it was already cancelled.
static void start_preroll(uint64_t press) {
    if (atomic_load_explicit(&g_preroll_wanted, memory_order_acquire) != press) return;
    // Never disturb an active committed hold or box recording.
    if (g_engine && !g_engine_preroll_press) return;
    start_engine_mode(TAP_PREROLL, press, nil);
    // If the key was released or a shortcut fired while the engine was starting, stop immediately.
    if (g_engine && g_engine_preroll_press == press && atomic_load_explicit(&g_preroll_wanted, memory_order_acquire) != press) stop_engine();
}

// Main thread: immediately cancels any pending pre-roll without touching a committed hold or box recording.
static void cancel_preroll(void) {
    atomic_store_explicit(&g_preroll_wanted, 0, memory_order_release);
    if (!g_preroll_active) return;
    uint64_t press = g_preroll_press;
    g_preroll_active = false, g_preroll_press = 0;
    if (g_on && press) dispatch_async(g_audio, ^{ if (g_engine_preroll_press == press) stop_engine(); });
}

// macOS's own words for "nobody said anything", which are written down nowhere.
static bool is_silence(NSError *why) { return [why.domain isEqual:@"kAFAssistantErrorDomain"] && (why.code == 1110 || why.code == 203); }

// Whether the microphone is on now.
static void began(uint64_t hold, bool runs) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (hold != g_hold) return;
        if (!runs) tell_it(NO_MICROPHONE, nil);
        // No key goes up that would end this one.
        if (g_box && runs) tell_it(BEGAN, nil); else if (g_box) shell_voice_drop();
    });
}

static void hear_apple(uint64_t hold, SFSpeechRecognizer *by, uint64_t preroll_press) {
    if (hold != atomic_load_explicit(&g_hold_atomic, memory_order_acquire)) {
        if (preroll_press && g_engine_preroll_press == preroll_press) stop_engine();
        return;
    }
    if (g_task) [g_task cancel], g_task = nil, g_request = nil, g_by = nil;
    bool runs = false;
    if (preroll_press && g_engine && g_engine_preroll_press == preroll_press) {
        g_engine_preroll_press = 0;
        runs = true;
    } else {
        // Start audio capture in TAP_PREROLL before recognitionTaskWithRequest so chat mic clicks capture frames during task startup too.
        runs = start_engine_mode(TAP_PREROLL, 0, nil);
    }
    if (!runs) return began(hold, false);
    SFSpeechAudioBufferRecognitionRequest *request = [SFSpeechAudioBufferRecognitionRequest new];
    // Never without these: otherwise macOS sends the sound to Apple. `may_hear` has looked that the model is on this Mac.
    request.requiresOnDeviceRecognition = YES;
    request.shouldReportPartialResults = YES;
    request.addsPunctuation = NO;
    g_request = request, g_by = by;
    g_task = [by recognitionTaskWithRequest:request resultHandler:^(SFSpeechRecognitionResult *came, NSError *why) {
        NSString *text = came.bestTranscription.formattedString;
        bool all = came.isFinal;
        dispatch_async(dispatch_get_main_queue(), ^{
            if (hold != g_hold) return;
            if (text.length) g_so_far = text;
            if (all || why) {
                // Also after an error what was understood until then counts: the user sees it before anything is done.
                if (!g_so_far.length && why && !is_silence(why)) tell_it(NO_MODEL, nil);
                else tell_it(ALL_WORDS, g_so_far);
                shell_voice_drop();
            } else if (text.length && !g_box) tell(WORDS, text); // A box shows none until it has all.
        });
    }];
    os_unfair_lock_lock(&g_tap_lock);
    NSArray<AVAudioPCMBuffer *> *buffered = g_preroll;
    g_preroll = nil;
    g_preroll_frames = 0;
    for (AVAudioPCMBuffer *chunk in buffered) [request appendAudioPCMBuffer:chunk];
    g_tap_request = request;
    g_tap_mode = TAP_APPLE;
    os_unfair_lock_unlock(&g_tap_lock);
    began(hold, true);
}

// Keeps it in memory, as whisper.cpp wants it: one channel, 16 bits.
static void hear_for_program(uint64_t hold, uint64_t preroll_press) {
    if (hold != atomic_load_explicit(&g_hold_atomic, memory_order_acquire)) {
        if (preroll_press && g_engine_preroll_press == preroll_press) stop_engine();
        return;
    }
    if (g_task) [g_task cancel], g_task = nil, g_request = nil, g_by = nil;
    NSMutableData *sound = g_sound = [NSMutableData new];
    bool runs = false;
    if (preroll_press && g_engine && g_engine_preroll_press == preroll_press) {
        g_engine_preroll_press = 0;
        os_unfair_lock_lock(&g_tap_lock);
        NSArray<AVAudioPCMBuffer *> *buffered = g_preroll;
        g_preroll = nil;
        g_preroll_frames = 0;
        if (g_tap_converter) [g_tap_converter reset];
        g_tap_sound = sound;
        g_tap_mode = TAP_PROGRAM;
        for (AVAudioPCMBuffer *chunk in buffered) append_pcm16_locked(chunk);
        os_unfair_lock_unlock(&g_tap_lock);
        runs = true;
    } else {
        runs = start_engine_mode(TAP_PROGRAM, 0, sound);
    }
    if (!runs) g_sound = nil;
    began(hold, runs);
}

// `heard.wav` in the data folder's `voice`, for this one command. Never through a link, and nobody else can read it.
static NSString *in_folder(NSString *name) { return [g_folder stringByAppendingPathComponent:name]; }
static bool write_sound(NSData *sound, NSString *path) {
    struct __attribute__((packed)) { char riff[4]; uint32_t rest; char wave[8]; uint32_t part; uint16_t plain, channels; uint32_t rate, bytes; uint16_t block, bits; char data[4]; uint32_t length; } head = {
        { 'R', 'I', 'F', 'F' }, (uint32_t)sound.length + 36, { 'W', 'A', 'V', 'E', 'f', 'm', 't', ' ' }, 16, 1, 1, RATE, RATE * 2, 2, 16, { 'd', 'a', 't', 'a' }, (uint32_t)sound.length };
    const char *at = path.fileSystemRepresentation;
    unlink(at);
    int file = open(at, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (file < 0) return false;
    bool good = write(file, &head, sizeof head) == sizeof head && write(file, sound.bytes, sound.length) == (ssize_t)sound.length;
    close(file);
    if (!good) unlink(at);
    return good;
}

// MARK: What macOS allows

static bool says_why(NSString *key) { return [[NSBundle.mainBundle objectForInfoDictionaryKey:key] length] > 0; }

static SFSpeechRecognizer *speech_recognizer(void) {
    if (!g_recognizer) g_recognizer = [SFSpeechRecognizer new];
    return g_recognizer;
}

// Pre-allocates SFSpeechRecognizer and probes on-device readiness off the main thread, ONLY when already authorized (zero TCC prompts, zero mic).
static void warm_recognizer(void) {
    if (!g_on || g_recognizer || g_warming_recognizer) return;
    if (!says_why(@"NSSpeechRecognitionUsageDescription")) return;
    if (SFSpeechRecognizer.authorizationStatus != SFSpeechRecognizerAuthorizationStatusAuthorized) return;
    g_warming_recognizer = true;
    dispatch_async(g_audio, ^{
        SFSpeechRecognizer *rec = [SFSpeechRecognizer new];
        (void)rec.supportsOnDeviceRecognition;
        dispatch_async(dispatch_get_main_queue(), ^{
            g_warming_recognizer = false;
            if (!g_recognizer) g_recognizer = rec;
        });
    });
}

// Read-only check for pre-roll on key-down: true only when every required permission (and on-device model for Apple STT) is already granted.
// Never triggers TCC prompts and never emits errors on a tap.
static bool can_preroll(uint64_t hears) {
    if (hears != HEARS_APPLE && hears != HEARS_PROGRAM) return false;
    if (!says_why(@"NSMicrophoneUsageDescription") || !says_why(@"NSSpeechRecognitionUsageDescription")) return false;
    if ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] != AVAuthorizationStatusAuthorized) return false;
    if (hears == HEARS_APPLE) {
        if (SFSpeechRecognizer.authorizationStatus != SFSpeechRecognizerAuthorizationStatusAuthorized) return false;
        SFSpeechRecognizer *rec = speech_recognizer();
        if (!rec || !rec.supportsOnDeviceRecognition) return false;
    }
    return true;
}

// Whether it may hear now. If not, it was said why. macOS asks the user at the first time, and then this hold is over: nobody holds a key
// and answers a question at once.
static bool may_hear(uint64_t hears, SFSpeechRecognizer **by) {
    // macOS ends a program that asks without these.
    if (!says_why(@"NSMicrophoneUsageDescription") || !says_why(@"NSSpeechRecognitionUsageDescription")) return tell_it(BROKE, nil), false;
    bool apple = hears == HEARS_APPLE;
    AVAuthorizationStatus sound = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    SFSpeechRecognizerAuthorizationStatus words = apple ? SFSpeechRecognizer.authorizationStatus : SFSpeechRecognizerAuthorizationStatusAuthorized;
    if (sound == AVAuthorizationStatusDenied || sound == AVAuthorizationStatusRestricted) return tell_it(NO_MICROPHONE, nil), false;
    if (words == SFSpeechRecognizerAuthorizationStatusDenied || words == SFSpeechRecognizerAuthorizationStatusRestricted) return tell_it(NO_SPEECH, nil), false;
    if (apple) {
        *by = speech_recognizer();
        // Before anybody is asked for anything: without the model there is nothing to allow.
        if (!*by || !(*by).supportsOnDeviceRecognition) return tell_it(NO_MODEL, nil), false;
    }
    if (sound == AVAuthorizationStatusNotDetermined) {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL yes) { if (!yes || !apple) return shell_wake(); [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus is) { (void)is, shell_wake(); }]; }];
        return tell_it(ASKED, nil), false;
    }
    if (words == SFSpeechRecognizerAuthorizationStatusNotDetermined) {
        [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus is) { (void)is, shell_wake(); }];
        return tell_it(ASKED, nil), false;
    }
    return true;
}

static NSEventModifierFlags key_flag(void) {
    switch (g_key) {
        case KEY_FN: return NSEventModifierFlagFunction;
        case KEY_RIGHT_COMMAND: return NSEventModifierFlagCommand;
        case KEY_CONTROL: return NSEventModifierFlagControl;
        case KEY_CONTROL_OPTION: return NSEventModifierFlagControl | NSEventModifierFlagOption;
        default: return NSEventModifierFlagOption;
    }
}

// macOS keeps the events of an open menu to itself, and those of another app. So it is asked, too, while the microphone is on.
static void look_at_key(uint64_t hold) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 10), dispatch_get_main_queue(), ^{
        if (hold != g_hold || !g_open) return;
        NSEventModifierFlags need = key_flag();
        if ((NSEvent.modifierFlags & need) == need) return look_at_key(hold);
        g_down = false;
        shell_voice_close(), tell(LET_GO, nil);
    });
}

// The app heard of the hold and wants to listen.
void shell_voice_open(void) {
    if (!g_on || g_open) return;
    // What was said to a box is still being written down.
    if (g_box && g_writes) { cancel_preroll(); return tell(LEFT, nil); }
    // The key is up by now.
    if (!g_down || g_hears == HEARS_NOTHING) { cancel_preroll(); return tell(LEFT, nil); }
    SFSpeechRecognizer *by = nil;
    g_box = false;
    if (g_hears != HEARS_ITSELF && !may_hear(g_hears, &by)) { cancel_preroll(); return; }
    uint64_t preroll_press = g_preroll_active ? g_preroll_press : 0;
    g_preroll_active = false, g_preroll_press = 0;
    if (g_hears == HEARS_ITSELF && preroll_press) {
        atomic_store_explicit(&g_preroll_wanted, 0, memory_order_release);
        dispatch_async(g_audio, ^{ if (g_engine_preroll_press == preroll_press) stop_engine(); });
    }
    g_open = true, g_so_far = nil;
    uint64_t hold = ++g_hold, hears = g_has = g_hears;
    atomic_store_explicit(&g_hold_atomic, hold, memory_order_release);
    if (hears == HEARS_APPLE) dispatch_async(g_audio, ^{ hear_apple(hold, by, preroll_press); });
    if (hears == HEARS_PROGRAM) dispatch_async(g_audio, ^{ hear_for_program(hold, preroll_press); });
    look_at_key(hold);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(LONGEST * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{ if (hold == g_hold && g_open) shell_voice_close(), tell(LET_GO, nil); });
}

// The microphone beside a box was pressed, once to begin and once to end, or what is recorded for it is thrown away. With
// TAKE_HEAR macOS writes it down, and else the sound is for a program: the app says which, whoever hears the key.
void shell_voice_record(uint64_t what) {
    if (!g_on) return;
    if (what != TAKE_BEGIN && what != TAKE_HEAR) {
        if (!g_box) return;
        if (what == TAKE_END) shell_voice_close(); else shell_voice_drop();
        return;
    }
    // A key that is still down has no say in it, and neither has what the last hold waits for.
    g_press++, g_down = false;
    cancel_preroll();
    if (g_open || g_writes) shell_voice_drop();
    shell_voice_hush();
    g_box = true;
    SFSpeechRecognizer *by = nil;
    uint64_t hears = what == TAKE_HEAR ? HEARS_APPLE : HEARS_PROGRAM;
    if (!may_hear(hears, &by)) return;
    g_open = true, g_so_far = nil, g_has = hears;
    uint64_t hold = ++g_hold;
    atomic_store_explicit(&g_hold_atomic, hold, memory_order_release);
    dispatch_async(g_audio, ^{ if (hears == HEARS_APPLE) hear_apple(hold, by, 0); else hear_for_program(hold, 0); });
    // Then it ends as if the user had pressed.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(LONGEST_FOR_BOX * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{ if (hold == g_hold && g_open) shell_voice_close(); });
}

// The key is up, or the box has all. The microphone goes off, and what was said until now is written down.
void shell_voice_close(void) {
    if (!g_open) return;
    g_open = false, g_writes = true;
    uint64_t hold = g_hold, hears = g_has;
    NSString *path = in_folder(@"heard.wav");
    dispatch_async(g_audio, ^{
        stop_engine();
        [g_request endAudio];
        NSMutableData *sound = g_sound;
        g_sound = nil;
        if (!sound) return;
        // Under a tenth of a second nobody said anything.
        if (sound.length < RATE / 5) tell_of(hold, ALL_WORDS, nil);
        else tell_of(hold, write_sound(sound, path) ? RECORDED : BROKE, nil);
        dispatch_async(dispatch_get_main_queue(), ^{ if (hold == g_hold) g_writes = false; });
    });
    if (hears != HEARS_APPLE) return;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(LAST_WORDS * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        if (hold != g_hold) return;
        tell_it(ALL_WORDS, g_so_far);
        shell_voice_drop();
    });
}

// Whatever is being heard is thrown away.
void shell_voice_drop(void) {
    g_open = g_writes = false, g_so_far = nil, g_hold++;
    atomic_store_explicit(&g_hold_atomic, g_hold, memory_order_release);
    g_preroll_active = false, g_preroll_press = 0;
    atomic_store_explicit(&g_preroll_wanted, 0, memory_order_release);
    if (g_on) dispatch_async(g_audio, ^{
        stop_engine();
        [g_task cancel];
        g_task = nil, g_request = nil, g_by = nil, g_sound = nil;
    });
}

// The window gives a hold of the key up. What is recorded for a box goes on: the user began that on its own.
void shell_voice_cancel(void) {
    if (g_box || !(g_open || g_writes)) return;
    shell_voice_drop(), tell(LEFT, nil);
}

// MARK: The key

static void leaves(void) {
    cancel_preroll();
    if (!g_down) return;
    g_down = false;
    if (g_open) shell_voice_drop();
    tell(LEFT, nil);
}

static bool is_talk_key(unsigned short code) {
    switch (g_key) {
        case KEY_FN: return code == FN_KEY;
        case KEY_RIGHT_COMMAND: return code == RIGHT_COMMAND;
        case KEY_CONTROL: return code == LEFT_CONTROL || code == RIGHT_CONTROL;
        case KEY_CONTROL_OPTION: return code == LEFT_CONTROL || code == RIGHT_CONTROL || code == LEFT_OPTION || code == RIGHT_OPTION;
        case KEY_RIGHT_OPTION: return code == RIGHT_OPTION;
        default: return code == LEFT_OPTION || code == RIGHT_OPTION;
    }
}

// True when either no device side bit is reported, or only the side for this key is down (never both sides at once).
static bool only_side(NSEventModifierFlags is, NSEventModifierFlags left, NSEventModifierFlags right, bool is_left) {
    NSEventModifierFlags sides = is & (left | right);
    return !sides || sides == (is_left ? left : right);
}

// Whether the key (or chord) of this event went down, and no other standard modifier beside it is down.
static bool goes_down(NSEvent *e) {
    NSEventModifierFlags is = e.modifierFlags, need = key_flag();
    unsigned short code = e.keyCode;
    if (!is_talk_key(code) || (is & need) != need) return false;
    NSEventModifierFlags all = NSEventModifierFlagCommand | NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagShift;
    if (is & (all & ~need)) return false;
    if (g_key == KEY_FN) return true;
    if (g_key == KEY_CONTROL_OPTION) {
        NSEventModifierFlags ctl = is & (LEFT_CTL_DOWN | RIGHT_CTL_DOWN), alt = is & (LEFT_IS_DOWN | RIGHT_IS_DOWN);
        if (ctl == (LEFT_CTL_DOWN | RIGHT_CTL_DOWN) || alt == (LEFT_IS_DOWN | RIGHT_IS_DOWN)) return false;
        if (code == LEFT_CONTROL || code == RIGHT_CONTROL) return only_side(is, LEFT_CTL_DOWN, RIGHT_CTL_DOWN, code == LEFT_CONTROL);
        return only_side(is, LEFT_IS_DOWN, RIGHT_IS_DOWN, code == LEFT_OPTION);
    }
    NSEventModifierFlags left = LEFT_IS_DOWN, right = RIGHT_IS_DOWN;
    bool is_left = code == LEFT_OPTION;
    if (g_key == KEY_RIGHT_COMMAND) left = LEFT_CMD_DOWN, right = RIGHT_CMD_DOWN, is_left = false;
    else if (g_key == KEY_CONTROL) left = LEFT_CTL_DOWN, right = RIGHT_CTL_DOWN, is_left = code == LEFT_CONTROL;
    NSEventModifierFlags sides = is & (left | right);
    // What makes up its keys may say only the flag. Then the key that is held can only have come up.
    if (!sides && g_down && code == g_held) return false;
    return !sides || sides == (is_left ? left : right);
}

// Each event of the app, before anything else has it. True for one that was for the voice alone: Esc while it hears.
bool shell_voice_event(NSEvent *e) {
    if (!g_on) return false;
    bool is_key = e.type == NSEventTypeKeyDown;
    if (is_key || e.type == NSEventTypeLeftMouseDown || e.type == NSEventTypeRightMouseDown) {
        bool stops = is_key && e.keyCode == ESCAPE && (g_open || g_writes) && !g_box;
        shell_voice_hush();
        // The key with another one, or with a click, is something of macOS's, or of this app's: Option and Delete take a word away.
        g_press++, leaves();
        if (stops && g_writes) shell_voice_drop(), tell(LEFT, nil);
        return stops;
    }
    if (e.type != NSEventTypeFlagsChanged) return false;
    unsigned short code = e.keyCode;
    uint64_t now = ++g_press;
    // Another modifier while held begins nothing: it cancels. A chord ends cleanly when either of its keys comes up.
    // A box that is spoken to has the microphone, also until all of it is written down.
    if (!g_down && goes_down(e) && g_hears != HEARS_NOTHING && !(g_box && (g_open || g_writes))) {
        shell_voice_hush();
        cancel_preroll();
        if (can_preroll(g_hears)) {
            g_preroll_active = true, g_preroll_press = now;
            atomic_store_explicit(&g_preroll_wanted, now, memory_order_release);
            dispatch_async(g_audio, ^{ start_preroll(now); });
        }
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(HOLD * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            if (now != g_press) return;
            NSEventModifierFlags need = key_flag();
            if (!NSApp.isActive || (NSEvent.modifierFlags & need) != need) return cancel_preroll();
            g_down = true, g_held = code;
            tell(HELD, nil);
        });
    } else if (g_down && (g_key == KEY_CONTROL_OPTION ? (is_talk_key(code) && (e.modifierFlags & key_flag()) != key_flag()) : code == g_held)) {
        g_down = false;
        if (g_open) shell_voice_close(); else cancel_preroll();
        tell(LET_GO, nil);
    } else leaves();
    return false;
}

// MARK: The voice

@interface ShellSpeaker : NSObject <AVSpeechSynthesizerDelegate, AVAudioPlayerDelegate>
@end
static ShellSpeaker *g_told;
static AVSpeechSynthesizer *g_speaker;
static AVAudioPlayer *g_player;
// The quick word uses the voice that is loaded already, and an answer the best one on this Mac.
static AVSpeechSynthesisVoice *g_quick, *g_best;
static double g_asked_at, g_took;
// What is still to be said or being said, without the word that nobody hears, and whether the app knows that something sounds.
static NSMutableArray<AVSpeechUtterance *> *g_lines;
static bool g_sounds;
// The word that is being said: since when, and its letters.
static double g_word_at;
static NSUInteger g_word;

static void sounds(bool is) {
    if (g_sounds == is) return;
    g_sounds = is, g_word_at = 0;
    tell(is ? SOUNDS : QUIET, nil);
}
static bool is_line(AVSpeechUtterance *what) { return [g_lines indexOfObjectIdenticalTo:what] != NSNotFound; }
static void ends(AVSpeechUtterance *what) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!is_line(what)) return;
        [g_lines removeObjectIdenticalTo:what];
        if (!g_lines.count) sounds(false);
    });
}

@implementation ShellSpeaker
- (void)speechSynthesizer:(AVSpeechSynthesizer *)by didStartSpeechUtterance:(AVSpeechUtterance *)what {
    (void)by;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (g_asked_at) g_took = (CACurrentMediaTime() - g_asked_at) * 1000, g_asked_at = 0;
        if (is_line(what)) sounds(true);
    });
}
- (void)speechSynthesizer:(AVSpeechSynthesizer *)by willSpeakRangeOfSpeechString:(NSRange)part utterance:(AVSpeechUtterance *)what {
    (void)by;
    dispatch_async(dispatch_get_main_queue(), ^{ if (is_line(what)) g_word_at = CACurrentMediaTime(), g_word = part.length; });
}
- (void)speechSynthesizer:(AVSpeechSynthesizer *)by didFinishSpeechUtterance:(AVSpeechUtterance *)what { (void)by, ends(what); }
- (void)speechSynthesizer:(AVSpeechSynthesizer *)by didCancelSpeechUtterance:(AVSpeechUtterance *)what { (void)by, ends(what); }
- (void)audioPlayerDidFinishPlaying:(AVAudioPlayer *)by successfully:(BOOL)good {
    (void)good;
    dispatch_async(dispatch_get_main_queue(), ^{ if (by == g_player) g_player = nil, sounds(false); });
}
@end

// macOS tells which word its voice is at and not how loud it is. So a word rises at once, has a beat for each syllable, and falls after
// about as long as its letters take.
static float word_level(double since, NSUInteger letters) {
    double lasts = MIN(0.1 + 0.055 * letters, 0.7), rises = MIN(since / 0.04, 1), falls = since > lasts ? exp((lasts - since) / 0.09) : 1;
    return (float)(rises * falls * (0.64 + 0.2 * cos(since * 2 * M_PI / 0.19)));
}

// How loud it is right now, for voice_wave.m on the main thread. False when there is no voice at all, as in an app that a script plays.
bool shell_voice_level(ShellLevel *out) {
    *out = (ShellLevel){ 0 };
    if (!g_on) return false;
    if (!g_sounds) return measured(out), true;
    double now = CACurrentMediaTime();
    if (g_player) {
        [g_player updateMeters];
        out->level = simd_clamp(([g_player averagePowerForChannel:0] + 42) / 32, 0.f, 1.f);
    } else if (g_word_at) out->level = word_level(now - g_word_at, g_word);
    for (int i = 0; i < SHELL_BANDS; i++) out->bands[i] = out->level * expf(-0.12f * i) * (0.75f + 0.25f * (float)cos(i * 0.9 - now * 7));
    return true;
}

static NSString *g_apple_info;
static _Atomic uint64_t g_voice_active_seq;

static NSString *norm_lang(NSString *lang) {
    return [[lang ?: @"" stringByReplacingOccurrencesOfString:@"_" withString:@"-"] lowercaseString];
}

static NSString *base_lang(NSString *norm) {
    NSRange dash = [norm rangeOfString:@"-"];
    return dash.location == NSNotFound ? norm : [norm substringToIndex:dash.location];
}

// Scores an installed Apple TTS voice for naturalness: Premium > Enhanced > Default, exact locale > en-US > same language,
// preferring natural en-US voices (Zoe, Ava, Evan, Samantha, Allison, Nathan, Noelle, Serena, Jamie, Tom, Susan) over robotic defaults.
static NSInteger apple_voice_rank(AVSpeechSynthesisVoice *one, NSString *mine_norm, NSString *mine_base) {
    if (!one) return -1;
    if (one.voiceTraits & AVSpeechSynthesisVoiceTraitIsNoveltyVoice) return -1;
    NSString *lang = norm_lang(one.language);
    NSString *base = base_lang(lang);
    NSInteger lang_score = 0;
    if ([lang isEqualToString:mine_norm]) lang_score = 300;
    else if ([mine_base isEqualToString:@"en"] && [lang isEqualToString:@"en-us"]) lang_score = 200;
    else if ([base isEqualToString:mine_base]) lang_score = 100;
    else return -1;

    NSInteger quality_score = 0;
    if (@available(macOS 13.0, *)) {
        if (one.quality == AVSpeechSynthesisVoiceQualityPremium) quality_score = 20000;
        else if (one.quality == AVSpeechSynthesisVoiceQualityEnhanced) quality_score = 10000;
    } else if (one.quality == AVSpeechSynthesisVoiceQualityEnhanced) {
        quality_score = 10000;
    }

    NSString *lower_id = [one.identifier ?: @"" lowercaseString];
    if ([lower_id containsString:@"eloquence"]) quality_score -= 500;

    static NSArray<NSString *> *preferred;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        preferred = @[@"Zoe", @"Ava", @"Evan", @"Samantha", @"Allison", @"Nathan", @"Noelle", @"Serena", @"Jamie", @"Tom", @"Susan"];
    });
    NSInteger name_score = 0;
    NSString *name = one.name ?: @"";
    for (NSUInteger i = 0; i < preferred.count; i++) {
        NSString *want = preferred[i];
        if ([name caseInsensitiveCompare:want] == NSOrderedSame || [name.lowercaseString hasPrefix:[want.lowercaseString stringByAppendingString:@" "]]) {
            name_score = 90 - (NSInteger)i * 5;
            break;
        }
    }
    return quality_score + lang_score + name_score;
}

static NSString *format_apple_info(AVSpeechSynthesisVoice *voice) {
    if (!voice) return @"0|System Default (Compact)";
    bool is_premium = false;
    if (@available(macOS 13.0, *)) is_premium = (voice.quality == AVSpeechSynthesisVoiceQualityPremium);
    bool is_enhanced = is_premium || voice.quality == AVSpeechSynthesisVoiceQualityEnhanced;
    NSString *tier = is_premium ? @"Premium" : (is_enhanced ? @"Enhanced" : @"Compact");
    NSString *name = voice.name.length ? voice.name : @"System Default";
    NSString *label = ([name rangeOfString:tier options:NSCaseInsensitiveSearch].location != NSNotFound)
        ? name
        : [NSString stringWithFormat:@"%@ (%@)", name, tier];
    return [NSString stringWithFormat:@"%d|%@", is_enhanced ? 1 : 0, label];
}

static void find_voices(void) {
    NSString *mine = AVSpeechSynthesisVoice.currentLanguageCode ?: @"en-US";
    NSString *mine_norm = norm_lang(mine);
    NSString *mine_base = base_lang(mine_norm);
    g_quick = [AVSpeechSynthesisVoice voiceWithLanguage:mine];
    AVSpeechSynthesisVoice *best = g_quick;
    NSInteger best_score = best ? apple_voice_rank(best, mine_norm, mine_base) : -1;
    for (AVSpeechSynthesisVoice *one in AVSpeechSynthesisVoice.speechVoices) {
        NSInteger score = apple_voice_rank(one, mine_norm, mine_base);
        if (score > best_score) {
            best = one;
            best_score = score;
        }
    }
    g_best = best ?: g_quick;
    g_apple_info = format_apple_info(g_best);
}

uint64_t shell_voice_apple_info(uint8_t *out, size_t cap) {
    if (!g_apple_info) find_voices();
    NSData *data = [g_apple_info dataUsingEncoding:NSUTF8StringEncoding];
    return shell_copy(data, out, cap);
}

uint64_t shell_voice_active_seq(void) {
    return atomic_load_explicit(&g_voice_active_seq, memory_order_acquire);
}

static void speak(NSString *text, AVSpeechSynthesisVoice *with, float volume) {
    AVSpeechUtterance *one = [AVSpeechUtterance speechUtteranceWithString:text];
    one.voice = with, one.volume = volume;
    if (volume > 0) [g_lines addObject:one];
    [g_speaker speakUtterance:one];
}

// `quick` is the word that says that it heard. VoiceOver speaks for itself, and two voices at once are none.
void shell_voice_say(const uint8_t *text, size_t n, uint64_t quick) {
    if (!g_on || !g_speaks || NSWorkspace.sharedWorkspace.voiceOverEnabled || g_open) return;
    NSString *is = [[NSString alloc] initWithBytes:text length:n encoding:NSUTF8StringEncoding];
    if (!is.length) return;
    // An answer waits for the quick word before it, and that ends whatever was said until then.
    if (quick) shell_voice_hush(), g_asked_at = CACurrentMediaTime();
    speak(is, quick ? g_quick : g_best, 1);
}
// What a program made of the words. The file goes at once.
void shell_voice_play(void) {
    NSString *path = in_folder(@"says.wav");
    NSData *sound = g_on ? [NSData dataWithContentsOfFile:path] : nil;
    if (!g_on) return;
    unlink(path.fileSystemRepresentation);
    if (!sound || g_open || g_down || NSWorkspace.sharedWorkspace.voiceOverEnabled) return;
    shell_voice_hush();
    g_player = [[AVAudioPlayer alloc] initWithData:sound error:nil];
    g_player.delegate = g_told, g_player.meteringEnabled = YES;
    if ([g_player play]) sounds(true);
}
void shell_voice_hush(void) {
    g_asked_at = 0;
    [g_lines removeAllObjects];
    if (g_speaker.isSpeaking) [g_speaker stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
    [g_player stop];
    g_player = nil;
    sounds(false);
}
// How many milliseconds the last words took from being asked for to their first sound. 0 before any.
double shell_voice_took(void) { return g_took; }

// MARK: The app's side

// `key` is the one that is held to speak.
void shell_voice_rules(uint64_t hears, uint64_t speaks, uint64_t key) {
    if (!g_on) return;
    if (hears != g_hears || key != g_key) g_press++, leaves();
    g_hears = hears, g_speaks = speaks != 0, g_key = key;
    if (g_hears != HEARS_NOTHING) warm_recognizer();
    static bool is_clean;
    if (!is_clean) {
        // What a run that ended in the middle left behind.
        for (NSString *name in @[@"heard.wav", @"says.wav"]) unlink(in_folder(name).fileSystemRepresentation);
        is_clean = mkdir(g_folder.fileSystemRepresentation, 0700) == 0 || errno == EEXIST;
    }
    if (!g_speaks) return shell_voice_hush();
    if (g_speaker) return;
    g_speaker = [AVSpeechSynthesizer new], g_speaker.delegate = g_told;
    find_voices();
    // The first words take several times as long as those after them, so these are the first, and nobody hears them.
    speak(@"a", g_quick, 0);
}

// MARK: Hex hotkey conflict detection (read-only, zero TCC permissions)

static bool g_hex_option;

static bool is_hex_bundle(NSString *bid) {
    return [bid isEqualToString:@"anomaly.hex"] || [bid isEqualToString:@"com.kitlangton.Hex"];
}

static bool hex_is_running(void) {
    for (NSString *bid in @[@"anomaly.hex", @"com.kitlangton.Hex"]) {
        if ([NSRunningApplication runningApplicationsWithBundleIdentifier:bid].count > 0) return true;
    }
    return false;
}

// Whether one Hex hotkey entry `{"keys": [...]}` is a lone Option hold.
static bool hex_entry_is_option(id entry) {
    if (![entry isKindOfClass:NSDictionary.class]) return false;
    id keys = ((NSDictionary *)entry)[@"keys"];
    if (![keys isKindOfClass:NSArray.class] || ((NSArray *)keys).count != 1) return false;
    id first = ((NSArray *)keys)[0];
    if (![first isKindOfClass:NSDictionary.class]) return false;
    id mod = ((NSDictionary *)first)[@"modifier"];
    return [mod isKindOfClass:NSString.class] && [((NSString *)mod).lowercaseString isEqualToString:@"option"];
}

// Parses Hex's settings.json (read-only) to check whether any dictation hotkey uses lone Option.
// Defaults to true when the file is missing, unreadable, or lacks a dictation_hotkey entry (Hex defaults to Option).
static bool hex_settings_uses_option(NSData *data) {
    if (!data.length) return true;
    id parsed = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![parsed isKindOfClass:NSDictionary.class]) return true;
    NSDictionary *dict = (NSDictionary *)parsed;
    id primary = dict[@"dictation_hotkey"];
    if (![primary isKindOfClass:NSDictionary.class]) return true;
    if (hex_entry_is_option(primary)) return true;
    if (hex_entry_is_option(dict[@"second_dictation_hotkey"])) return true;
    id extras = dict[@"extra_dictation_hotkeys"];
    if ([extras isKindOfClass:NSArray.class]) {
        for (id one in (NSArray *)extras) if (hex_entry_is_option(one)) return true;
    }
    return false;
}

static NSData *read_hex_settings(void) {
    enum { MAX_HEX_SETTINGS = 65536 };
    NSString *path = [NSHomeDirectory() stringByAppendingPathComponent:@"Library/Application Support/Hex/settings.json"];
    int fd = open(path.fileSystemRepresentation, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW);
    if (fd < 0) return nil;
    struct stat st;
    NSData *out = nil;
    if (fstat(fd, &st) == 0 && S_ISREG(st.st_mode) && st.st_size > 0 && st.st_size <= MAX_HEX_SETTINGS) {
        NSMutableData *buf = [NSMutableData dataWithLength:(NSUInteger)st.st_size];
        ssize_t got = read(fd, buf.mutableBytes, buf.length);
        if (got == st.st_size) out = buf;
    }
    close(fd);
    return out;
}

static void refresh_hex_option(void) {
    bool now = hex_is_running() && hex_settings_uses_option(read_hex_settings());
    if (now != g_hex_option) g_hex_option = now, shell_wake();
}

uint64_t shell_voice_hex_option(void) { return g_hex_option ? 1 : 0; }

// `folder` is the data folder's `voice`, which may be another Clawban's: until `shell_voice_rules`, which needs an engine, nothing there is touched, and nothing is heard or said.
void shell_voice_begin(const uint8_t *folder, size_t n) {
    if (g_on) return;
    g_folder = [[NSString alloc] initWithBytes:folder length:n encoding:NSUTF8StringEncoding] ?: @"";
    g_heard = [NSMutableArray new], g_lines = [NSMutableArray new], g_told = [ShellSpeaker new];
    g_audio = dispatch_queue_create("clawban.voice", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
    warm_dsp();
    (void)pcm16_format();
    g_on = true;
    refresh_hex_option();
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidResignActiveNotification object:nil queue:nil usingBlock:^(NSNotification *it) { (void)it, g_press++, shell_voice_hush(), leaves(); }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification object:nil queue:nil usingBlock:^(NSNotification *it) {
        (void)it, refresh_hex_option();
        if (g_speaker || g_apple_info) find_voices();
        atomic_fetch_add_explicit(&g_voice_active_seq, 1, memory_order_release);
        shell_wake();
        if (g_hears != HEARS_NOTHING) warm_recognizer();
    }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSCurrentLocaleDidChangeNotification object:nil queue:nil usingBlock:^(NSNotification *it) {
        (void)it, g_recognizer = nil;
        if (g_speaker || g_apple_info) find_voices();
        atomic_fetch_add_explicit(&g_voice_active_seq, 1, memory_order_release);
        shell_wake();
        if (g_hears != HEARS_NOTHING) warm_recognizer();
    }];
    NSNotificationCenter *ws = NSWorkspace.sharedWorkspace.notificationCenter;
    for (NSNotificationName name in @[NSWorkspaceDidLaunchApplicationNotification, NSWorkspaceDidTerminateApplicationNotification]) {
        [ws addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *it) {
            NSRunningApplication *app = it.userInfo[NSWorkspaceApplicationKey];
            if (is_hex_bundle(app.bundleIdentifier)) refresh_hex_option();
        }];
    }
}
