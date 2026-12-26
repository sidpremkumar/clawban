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

static void fn(bool down) {
    holds = down ? NSEventModifierFlagFunction : 0;
    shell_voice_event([NSEvent keyEventWithType:NSEventTypeFlagsChanged location:NSZeroPoint modifierFlags:holds timestamp:0 windowNumber:0 context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:FN_KEY]);
}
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
static NSString *held(void) { fn(true), run(HOLD + 0.03); return heard(); }
static void speaks_into_it(void) {
    AVAudioPCMBuffer *piece = [[AVAudioPCMBuffer alloc] initWithPCMFormat:[[Microphone new] outputFormatForBus:0] frameCapacity:48000];
    piece.frameLength = 48000;
    if (gives) gives(piece, nil);
}
static NSArray *files(void) { return [NSFileManager.defaultManager contentsOfDirectoryAtPath:g_folder error:nil]; }

static void hears(void) {
    may_record = 3, may_write_down = 3, has_model = true;
    fn(true), run(HOLD / 2), fn(false), run(HOLD);
    see(heard().length == 0 && !starts, @"a tap on fn is macOS's own");
    see([held() isEqual:@"1"] && runs && requests == 1 && only_here, @"a hold turns the microphone on, and requiresOnDeviceRecognition is YES");
    speaks_into_it(), fn(false), run(0.02);
    see([heard() isEqual:@"2"] && !runs, @"the microphone is off once the key is up");
    answers(nil, [NSError errorWithDomain:@"kAFAssistantErrorDomain" code:1110 userInfo:nil]), run(0.02);
    see([heard() isEqual:@"5"] && files().count == 0, @"the words end it, and no sound was written to disk");
    held();
    see(escape() && !g_open && [heard() isEqual:@"3"] && !runs, @"Esc ends it, and the microphone is off");
    fn(false), run(0.02), heard();
    held(), holds = 0, run(0.15);
    see([heard() isEqual:@"2"] && !runs, @"a key whose end macOS never told of doesn't keep the microphone on");
    shell_voice_drop(), g_down = false;
    int before = starts, asked = requests;
    has_model = false;
    see([held() isEqual:@"1 9"], @"without the model on this Mac: said so");
    fn(false), heard(), has_model = true, may_write_down = 1;
    see([held() isEqual:@"1 8"], @"speech recognition denied: said so");
    fn(false), heard(), may_write_down = 3, may_record = 2;
    see([held() isEqual:@"1 7"], @"microphone denied: said so");
    fn(false), heard(), may_record = 3;
    see(starts == before && requests == asked, @"and none of these three turned the microphone on or asked for recognition");
    shell_voice_rules(HEARS_PROGRAM, 1), held(), speaks_into_it(), fn(false), run(0.1);
    struct stat is;
    NSData *sound = [NSData dataWithContentsOfFile:in_folder(@"heard.wav")];
    see([heard() isEqual:@"2 6"] && stat(in_folder(@"heard.wav").fileSystemRepresentation, &is) == 0 && (is.st_mode & 0777) == 0600 && sound.length > 30000 && sound.length < 32100 && requests == asked, @"only the user's own program gets a file, which nobody else can read");
    shell_voice_rules(HEARS_NOTHING, 1);
    see(held().length == 0, @"with voice off the key does nothing");
    fn(false);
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
    fn(true), run(0.1), fn(false);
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
        shell_voice_rules(HEARS_APPLE, 1), run(1.5);
        see(!g_speaker.isSpeaking, @"the voice is ready");
        if (NSWorkspace.sharedWorkspace.voiceOverEnabled) printf("      VoiceOver is on, so Clawban says nothing: not measured\n"); else speaks();
        hears();
    }
    return failed;
}
