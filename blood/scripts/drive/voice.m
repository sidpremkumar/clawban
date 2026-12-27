// The real shell/native/voice.m with a microphone, a recognizer and permissions that are made up here, and with macOS's own voice, muted.
// It opens no window, takes no focus, asks macOS for nothing and hears nothing. scripts/drive/voice.sh builds and runs it.
#include "../../shell/native/voice.m"
#import <objc/runtime.h>

static int failed;
static void see(bool good, NSString *what) {
    printf("%s %s\n", good ? "ok   " : "FAIL ", what.UTF8String);
    if (!good) failed = 1;
}
void shell_wake(void) {}

static void run(double seconds) { [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:seconds]]; }
static void put(Class in, SEL name, id with) { method_setImplementation(class_getInstanceMethod(in, name), imp_implementationWithBlock(with)); }

// What the made-up Mac allows and has, and what became of its microphone.
static NSInteger may_record, may_write_down;
static bool has_model, runs;
static NSEventModifierFlags holds;
static int starts, requests;
static bool only_here;
static void (^gives)(AVAudioPCMBuffer *, AVAudioTime *);
static void (^answers)(SFSpeechRecognitionResult *, NSError *);

@interface Microphone : NSObject
@end
@implementation Microphone
- (AVAudioFormat *)outputFormatForBus:(NSUInteger)bus { (void)bus; return [[AVAudioFormat alloc] initStandardFormatWithSampleRate:48000 channels:1]; }
- (void)installTapOnBus:(NSUInteger)bus bufferSize:(uint32_t)size format:(AVAudioFormat *)is block:(void (^)(AVAudioPCMBuffer *, AVAudioTime *))take { (void)bus, (void)size, (void)is, gives = take; }
- (void)removeTapOnBus:(NSUInteger)bus { (void)bus, gives = nil; }
@end

static void make_up(void) {
    static Microphone *one;
    one = [Microphone new];
    put(AVAudioEngine.class, @selector(inputNode), ^(id me) { (void)me; return one; });
    put(AVAudioEngine.class, @selector(prepare), ^(id me) { (void)me; });
    put(AVAudioEngine.class, @selector(startAndReturnError:), ^BOOL(id me, NSError **why) { (void)me, (void)why, starts++; return runs = true; });
    put(AVAudioEngine.class, @selector(stop), ^(id me) { (void)me, runs = false; });
    put(object_getClass(AVCaptureDevice.class), @selector(authorizationStatusForMediaType:), ^NSInteger(id me, id type) { (void)me, (void)type; return may_record; });
    put(object_getClass(SFSpeechRecognizer.class), @selector(authorizationStatus), ^NSInteger(id me) { (void)me; return may_write_down; });
    put(SFSpeechRecognizer.class, @selector(supportsOnDeviceRecognition), ^BOOL(id me) { (void)me; return has_model; });
    put(SFSpeechRecognizer.class, @selector(recognitionTaskWithRequest:resultHandler:), ^id(id me, SFSpeechRecognitionRequest *what, void (^then)(SFSpeechRecognitionResult *, NSError *)) {
        (void)me, requests++, only_here = what.requiresOnDeviceRecognition, answers = then;
        return nil;
    });
    put(NSApplication.class, @selector(isActive), ^BOOL(id me) { (void)me; return YES; });
    put(object_getClass(NSEvent.class), @selector(modifierFlags), ^NSEventModifierFlags(id me) { (void)me; return holds; });
}

// Another flag that is down meanwhile, such as Command's, and whether the two Option keys say which of them it is, as a real keyboard does.
static NSEventModifierFlags beside;
static bool has_sides = true;
// A key such as fn or Option goes down or up. The flags stay for those that are still down, as macOS has them.
static void moves(unsigned short code, bool down) {
    static bool left, right, function;
    *(code == LEFT_OPTION ? &left : code == RIGHT_OPTION ? &right : &function) = down;
    holds = beside | (left || right ? NSEventModifierFlagOption : 0) | (function ? NSEventModifierFlagFunction : 0);
    if (has_sides) holds |= (left ? LEFT_IS_DOWN : 0) | (right ? RIGHT_IS_DOWN : 0);
    shell_voice_event([NSEvent keyEventWithType:NSEventTypeFlagsChanged location:NSZeroPoint modifierFlags:holds timestamp:0 windowNumber:0 context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:code]);
}
static unsigned short by = LEFT_OPTION;
static void key(bool down) { moves(by, down); }
enum { BACKSPACE = 51, LEFT_ARROW = 123 };
static bool types(unsigned short code) { return shell_voice_event([NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:holds timestamp:0 windowNumber:0 context:nil characters:@"x" charactersIgnoringModifiers:@"x" isARepeat:NO keyCode:code]); }
static void clicks(NSEventType type) { shell_voice_event([NSEvent mouseEventWithType:type location:NSZeroPoint modifierFlags:holds timestamp:0 windowNumber:0 context:nil eventNumber:0 clickCount:1 pressure:1]); }
static bool escape(void) { return shell_voice_event([NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:0 context:nil characters:@"\e" charactersIgnoringModifiers:@"\e" isARepeat:NO keyCode:ESCAPE]); }
// All that was heard since the last time, as its numbers. A hold opens the microphone, as shell/voice.blood does.
static NSString *heard(void) {
    NSMutableArray *all = [NSMutableArray new];
    uint64_t length, kind;
    while ((kind = shell_voice_next(&length, 1))) {
        [all addObject:@(kind).stringValue];
        shell_voice_take(NULL, 0);
        if (kind == HELD) shell_voice_open();
    }
    run(0.02);
    return [all componentsJoinedByString:@" "];
}
static NSString *held(void) { key(true), run(HOLD + 0.03); return heard(); }
// A whole hold of this key, from the microphone on to the microphone off. The recognizer is given up, so that the next one begins from nothing.
static bool holds_with(unsigned short code) {
    by = code;
    int before = starts;
    bool on = [held() isEqual:@"1"] && runs && starts == before + 1;
    key(false), run(0.02);
    bool off = [heard() isEqual:@"2"] && !runs && !g_down;
    shell_voice_drop(), run(0.02);
    return on && off;
}
// The key does nothing at all.
static bool ignores(unsigned short code) {
    by = code;
    int before = starts;
    bool quiet = held().length == 0 && starts == before;
    key(false), run(0.02);
    return quiet && heard().length == 0;
}
static void speaks_into_it(void) {
    AVAudioPCMBuffer *piece = [[AVAudioPCMBuffer alloc] initWithPCMFormat:[[Microphone new] outputFormatForBus:0] frameCapacity:48000];
    piece.frameLength = 48000;
    if (gives) gives(piece, nil);
}
static NSArray *files(void) { return [NSFileManager.defaultManager contentsOfDirectoryAtPath:g_folder error:nil]; }

// Which key it is, and that the key with anything else is no hold.
static void knows_the_key(void) {
    may_record = 3, may_write_down = 3, has_model = true;
    see(holds_with(LEFT_OPTION) && holds_with(RIGHT_OPTION), @"at first either Option key turns the microphone on, and off once it is up");
    see(ignores(FN_KEY), @"and fn does nothing");

    int before = starts;
    for (int i = 0; i < 2; i++) for (int k = 0; k < 4; k++) {
        by = i ? RIGHT_OPTION : LEFT_OPTION, key(true), run(HOLD / 4);
        if (k == 0) types(BACKSPACE); else if (k == 1) types(LEFT_ARROW); else clicks(k == 2 ? NSEventTypeLeftMouseDown : NSEventTypeRightMouseDown);
        run(HOLD * 1.5), key(false), run(0.02);
    }
    see(heard().length == 0 && starts == before && !g_down, @"Option with Delete, an arrow or a click never turned the microphone on, however long it stayed down");
    by = LEFT_OPTION;
    bool began = [held() isEqual:@"1"] && runs;
    see(began && !types(BACKSPACE) && !g_open && [heard() isEqual:@"3"] && !runs, @"a key during a hold gives it up, and goes on to where the user types");
    key(false), run(HOLD * 1.5);
    see(heard().length == 0, @"and nothing begins or ends after that");

    before = starts;
    for (int i = 0; i < 3; i++) {
        beside = (NSEventModifierFlags[]){ NSEventModifierFlagCommand, NSEventModifierFlagControl, NSEventModifierFlagShift }[i];
        key(true), run(HOLD * 1.5), key(false);
    }
    beside = 0;
    see(heard().length == 0 && starts == before, @"nor does Option with Command, Control or Shift");

    // The flag that both share stays up while one of them does.
    held(), moves(RIGHT_OPTION, true), run(HOLD * 1.5);
    see([heard() isEqual:@"3"] && !runs, @"the other Option key gives a hold up, and begins none");
    key(false), run(HOLD * 1.5), moves(RIGHT_OPTION, false), run(HOLD * 1.5);
    see(heard().length == 0 && !runs, @"and neither of them coming up begins one");
    has_sides = false;
    see(holds_with(LEFT_OPTION) && holds_with(RIGHT_OPTION), @"keys that don't say which side they are on work as well");
    held(), moves(LEFT_OPTION, true), run(0.02), heard(), moves(LEFT_OPTION, false), key(false), run(0.02);
    see(!runs && !g_down, @"and leave no microphone on when both are down");
    has_sides = true, heard();

    shell_voice_rules(HEARS_APPLE, 1, KEY_RIGHT_OPTION);
    see(holds_with(RIGHT_OPTION) && ignores(LEFT_OPTION) && ignores(FN_KEY), @"with Right Option picked, only that one does it");
    shell_voice_rules(HEARS_APPLE, 1, KEY_FN);
    see(holds_with(FN_KEY) && ignores(LEFT_OPTION) && ignores(RIGHT_OPTION), @"with fn picked, only fn does it");
    beside = NSEventModifierFlagOption;
    see(ignores(FN_KEY), @"and not together with Option");
    beside = 0;

    // Another key is picked while this one is on its way down, and while it is held.
    before = starts, by = FN_KEY, key(true), run(HOLD / 2), shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), run(HOLD * 1.5), key(false);
    see(heard().length == 0 && starts == before, @"a press of the old key begins nothing once another one is picked");
    by = LEFT_OPTION, held(), shell_voice_rules(HEARS_APPLE, 1, KEY_FN), run(0.02);
    see([heard() isEqual:@"3"] && !runs, @"and a hold of it is given up");
    key(false), run(0.02), shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), heard();
}

static void hears(void) {
    may_record = 3, may_write_down = 3, has_model = true, by = LEFT_OPTION, starts = requests = 0;
    key(true), run(HOLD / 2), key(false), run(HOLD);
    see(heard().length == 0 && !starts, @"a tap on the key is nothing");
    see([held() isEqual:@"1"] && runs && requests == 1 && only_here, @"a hold turns the microphone on, and requiresOnDeviceRecognition is YES");
    speaks_into_it(), key(false), run(0.02);
    see([heard() isEqual:@"2"] && !runs, @"the microphone is off once the key is up");
    answers(nil, [NSError errorWithDomain:@"kAFAssistantErrorDomain" code:1110 userInfo:nil]), run(0.02);
    see([heard() isEqual:@"5"] && files().count == 0, @"the words end it, and no sound was written to disk");
    held();
    see(escape() && !g_open && [heard() isEqual:@"3"] && !runs, @"Esc ends it, and the microphone is off");
    key(false), run(0.02), heard();
    held(), holds = 0, run(0.15);
    see([heard() isEqual:@"2"] && !runs, @"a key whose end macOS never told of doesn't keep the microphone on");
    shell_voice_drop(), g_down = false;
    int before = starts, asked = requests;
    has_model = false;
    see([held() isEqual:@"1 9"], @"without the model on this Mac: said so");
    key(false), heard(), has_model = true, may_write_down = 1;
    see([held() isEqual:@"1 8"], @"speech recognition denied: said so");
    key(false), heard(), may_write_down = 3, may_record = 2;
    see([held() isEqual:@"1 7"], @"microphone denied: said so");
    key(false), heard(), may_record = 3;
    see(starts == before && requests == asked, @"and none of these three turned the microphone on or asked for recognition");
    shell_voice_rules(HEARS_PROGRAM, 1, KEY_OPTION), held(), speaks_into_it(), key(false), run(0.1);
    struct stat is;
    NSData *sound = [NSData dataWithContentsOfFile:in_folder(@"heard.wav")];
    see([heard() isEqual:@"2 6"] && stat(in_folder(@"heard.wav").fileSystemRepresentation, &is) == 0 && (is.st_mode & 0777) == 0600 && sound.length > 30000 && sound.length < 32100 && requests == asked, @"only the user's own program gets a file, which nobody else can read");
    shell_voice_rules(HEARS_NOTHING, 1, KEY_OPTION);
    see(held().length == 0, @"with voice off the key does nothing");
    key(false);
}

@interface FakeWords : NSObject
@property NSString *formattedString;
@end
@implementation FakeWords
@end
@interface FakeResult : NSObject
@property FakeWords *bestTranscription;
@property BOOL isFinal;
@end
@implementation FakeResult
@end
static id fake_result(NSString *text, BOOL is_final) {
    FakeWords *words = [FakeWords new];
    words.formattedString = text;
    FakeResult *one = [FakeResult new];
    one.bestTranscription = words, one.isFinal = is_final;
    return one;
}

static void speaks_tone(void) {
    AVAudioPCMBuffer *piece = [[AVAudioPCMBuffer alloc] initWithPCMFormat:[[Microphone new] outputFormatForBus:0] frameCapacity:48000];
    piece.frameLength = 48000;
    float *samples = piece.floatChannelData[0];
    for (AVAudioFrameCount i = 0; i < piece.frameLength; i++) samples[i] = 0.25f * sinf(2.f * (float)M_PI * 440.f * i / 48000.f);
    if (gives) gives(piece, nil);
}

static NSString *heard_with(NSMutableArray<NSString *> *texts) {
    NSMutableArray *all = [NSMutableArray new];
    uint64_t length, kind;
    while ((kind = shell_voice_next(&length, 1))) {
        [all addObject:@(kind).stringValue];
        NSMutableData *buf = [NSMutableData dataWithLength:(NSUInteger)length];
        shell_voice_take(buf.mutableBytes, (size_t)length);
        if (texts) [texts addObject:[[NSString alloc] initWithData:buf encoding:NSUTF8StringEncoding] ?: @""];
        if (kind == HELD) shell_voice_open();
    }
    run(0.02);
    return [all componentsJoinedByString:@" "];
}

static void button_dictation(void) {
    may_record = 3, may_write_down = 3, has_model = true, holds = 0, by = LEFT_OPTION;
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), heard();
    int before = starts, asked = requests;
    shell_voice_start(), run(0.15);
    see([heard() isEqual:@"14"] && runs && g_open && g_button && !g_down && starts == before + 1 && requests == asked + 1 && only_here,
        @"button start opens Apple recognition without a held key and does not stop without modifier flags");
    speaks_tone();
    ShellLevel lvl;
    see(shell_voice_level(&lvl) && lvl.level > 0.1f, @"button dictation feeds live audio level metering");
    clicks(NSEventTypeLeftMouseDown), run(0.02);
    see(runs && g_open && g_button && heard().length == 0, @"clicking the UI while button-dictating does not cancel it");
    key(true), run(HOLD + 0.03), key(false), run(0.02);
    see(runs && g_open && g_button && !g_down && heard().length == 0, @"holding the talk key while button-dictating is ignored");
    shell_voice_stop(), run(0.02);
    see([heard() isEqual:@"2"] && !runs && !g_open && g_writes, @"button stop turns the microphone off and emits LET_GO");
    answers(fake_result(@"ship it", YES), nil), run(0.02);
    NSMutableArray<NSString *> *texts = [NSMutableArray new];
    see([heard_with(texts) isEqual:@"5"] && [texts.firstObject isEqual:@"ship it"] && !g_button && !g_writes,
        @"Apple final words arrive and button state resets cleanly");

    // Cancel and Esc discard without writing.
    shell_voice_start(), run(0.02), heard();
    shell_voice_cancel(), run(0.02);
    see([heard() isEqual:@"3"] && !runs && !g_open && !g_button && !g_writes, @"button cancel discards recording cleanly");
    shell_voice_start(), run(0.02), heard();
    see(escape() && (run(0.02), [heard() isEqual:@"3"] && !runs && !g_open && !g_button), @"Esc cancels active button dictation");
    shell_voice_start(), run(0.02), heard(), shell_voice_stop(), run(0.02), heard();
    see(escape() && (run(0.02), [heard() isEqual:@"3"] && !g_writes && !g_button), @"Esc cancels button dictation while finalizing");

    // Program backend (whisper.cpp / MLX Audio): writes heard.wav on stop, nothing on cancel/Esc.
    unlink(in_folder(@"heard.wav").fileSystemRepresentation);
    shell_voice_rules(HEARS_PROGRAM, 1, KEY_OPTION), heard();
    asked = requests;
    shell_voice_start(), run(0.02), heard(), speaks_tone(), shell_voice_stop(), run(0.1);
    struct stat is;
    NSData *sound = [NSData dataWithContentsOfFile:in_folder(@"heard.wav")];
    see([heard() isEqual:@"2 6"] && stat(in_folder(@"heard.wav").fileSystemRepresentation, &is) == 0 && (is.st_mode & 0777) == 0600 && sound.length > 30000 && requests == asked && !g_button && !g_writes,
        @"button dictation with a local program writes 0600 heard.wav and never calls Apple speech recognition");
    unlink(in_folder(@"heard.wav").fileSystemRepresentation);
    shell_voice_start(), run(0.02), heard(), speaks_tone(), shell_voice_cancel(), run(0.05);
    see([heard() isEqual:@"3"] && stat(in_folder(@"heard.wav").fileSystemRepresentation, &is) != 0, @"cancelling program button dictation writes no file");

    // Missing model and voice-off paths.
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), heard();
    has_model = false;
    shell_voice_start(), run(0.02);
    see([heard() isEqual:@"14 9"] && !runs && !g_button, @"button start without an on-device model reports NO_MODEL");
    has_model = true;
    shell_voice_rules(HEARS_NOTHING, 1, KEY_OPTION), heard();
    shell_voice_start(), run(0.02);
    see([heard() isEqual:@"14 3"] && !runs && !g_button, @"button start with voice off reports LEFT and does not open the mic");

    // Mutual exclusion: button start cleanly takes over from an active key hold.
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), heard();
    see([held() isEqual:@"1"] && g_down && g_open && !g_button, @"key hold is active before button takeover");
    shell_voice_start(), run(0.02);
    see([heard() isEqual:@"14"] && !g_down && g_open && g_button && runs, @"button start cleanly takes over from a key hold");
    key(false), shell_voice_cancel(), run(0.02), heard();
}

static void speaks(void) {
    // `g_word_at` is when macOS comes to the first word, which is later than when it says that it began.
    double all[20], most = 0, began = 0;
    int n = sizeof all / sizeof *all;
    for (int i = 0; i < n; i++) {
        shell_voice_hush(), g_took = 0;
        double from = CACurrentMediaTime();
        shell_voice_say((const uint8_t *)"Got it.", 7, 1);
        for (int k = 0; k < 1000 && !(g_took && g_word_at); k++) run(0.002);
        all[i] = g_word_at ? (g_word_at - from) * 1000 : 9999, most = MAX(most, all[i]), began = MAX(began, g_took ?: 9999);
        run(0.1);
    }
    qsort_b(all, n, sizeof *all, ^(const void *a, const void *b) { return *(const double *)a < *(const double *)b ? -1 : 1; });
    see(most < 150, [NSString stringWithFormat:@"macOS comes to the first word of \"Got it.\" after %.0f ms, at most %.0f ms, in %d times (limit 150), and says that it began after at most %.0f ms", all[n / 2], most, n, began]);
    const char *answer = "The bell rings at six, and at nine on Sundays, unless the ferry is late.";
    shell_voice_say((const uint8_t *)answer, strlen(answer), 0), run(0.8);
    bool spoke = g_speaker.isSpeaking;
    see(!escape() && (run(0.1), spoke && !g_speaker.isSpeaking), @"Esc ends an answer that is being read, and still closes the bar");
    shell_voice_say((const uint8_t *)answer, strlen(answer), 0), run(0.8), spoke = g_speaker.isSpeaking;
    key(true), run(0.1), key(false);
    see(spoke && !g_speaker.isSpeaking, @"so does the key");
    heard(), shell_voice_say((const uint8_t *)"Got it.", 7, 1), shell_voice_say((const uint8_t *)"Six.", 4, 0);
    ShellLevel is;
    float loudest = 0;
    for (int k = 0; k < 400 && !g_sounds; k++) run(0.01);
    bool began_once = [heard() isEqual:@"12"];
    for (int k = 0; k < 800 && g_sounds; k++) run(0.01), shell_voice_level(&is), loudest = MAX(loudest, is.level);
    see(began_once && [heard() isEqual:@"13"] && loudest > 0.5, @"the wave hears of the voice once for two lines, moves with its words, and ends with the last");
    shell_voice_level(&is);
    see(is.level == 0, @"and then nothing moves it");
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return 2;
        setvbuf(stdout, NULL, _IOLBF, 0);
        [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyProhibited;
        SFSpeechRecognizer *real = [SFSpeechRecognizer new];
        printf("      this Mac: %s has %s on it\n", real.locale.localeIdentifier.UTF8String ?: "its language", real.supportsOnDeviceRecognition ? "a speech model" : "no speech model");
        // Whoever sits here hears nothing.
        Method volume = class_getInstanceMethod(AVSpeechUtterance.class, @selector(setVolume:));
        void (*sets)(id, SEL, float) = (void (*)(id, SEL, float))method_getImplementation(volume);
        put(AVSpeechUtterance.class, @selector(setVolume:), ^(id me, float is) { (void)is, sets(me, @selector(setVolume:), 0); });
        make_up();
        shell_voice_begin((const uint8_t *)argv[1], strlen(argv[1]));
        shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), run(1.5);
        see(!g_speaker.isSpeaking, @"the voice is ready");
        if (NSWorkspace.sharedWorkspace.voiceOverEnabled) printf("      VoiceOver is on, so Clawban says nothing: not measured\n"); else speaks();
        knows_the_key();
        hears();
        button_dictation();
    }
    return failed;
}
