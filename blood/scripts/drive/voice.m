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
static int starts, requests, tcc_prompts;
static bool only_here;
static void (^gives)(AVAudioPCMBuffer *, AVAudioTime *);
static void (^answers)(SFSpeechRecognitionResult *, NSError *);
static NSMutableArray<NSNumber *> *appended_markers;
static NSMutableArray<NSNumber *> *appended_frames;

static NSUInteger preroll_count(void) {
    os_unfair_lock_lock(&g_tap_lock);
    NSUInteger n = g_preroll.count;
    os_unfair_lock_unlock(&g_tap_lock);
    return n;
}
static bool is_idle_audio(void) {
    os_unfair_lock_lock(&g_tap_lock);
    bool off = g_tap_mode == TAP_OFF && g_preroll.count == 0 && g_preroll_frames == 0;
    os_unfair_lock_unlock(&g_tap_lock);
    return !runs && !g_engine && off && !g_preroll_active;
}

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
    appended_markers = [NSMutableArray new];
    appended_frames = [NSMutableArray new];
    put(AVAudioEngine.class, @selector(inputNode), ^(id me) { (void)me; return one; });
    put(AVAudioEngine.class, @selector(prepare), ^(id me) { (void)me; });
    put(AVAudioEngine.class, @selector(startAndReturnError:), ^BOOL(id me, NSError **why) { (void)me, (void)why, starts++; return runs = true; });
    put(AVAudioEngine.class, @selector(stop), ^(id me) { (void)me, runs = false; });
    put(object_getClass(AVCaptureDevice.class), @selector(authorizationStatusForMediaType:), ^NSInteger(id me, id type) { (void)me, (void)type; return may_record; });
    put(object_getClass(AVCaptureDevice.class), @selector(requestAccessForMediaType:completionHandler:), ^(id me, id type, void (^then)(BOOL)) { (void)me, (void)type, (void)then, tcc_prompts++; });
    put(object_getClass(SFSpeechRecognizer.class), @selector(authorizationStatus), ^NSInteger(id me) { (void)me; return may_write_down; });
    put(object_getClass(SFSpeechRecognizer.class), @selector(requestAuthorization:), ^(id me, void (^then)(SFSpeechRecognizerAuthorizationStatus)) { (void)me, (void)then, tcc_prompts++; });
    put(SFSpeechRecognizer.class, @selector(supportsOnDeviceRecognition), ^BOOL(id me) { (void)me; return has_model; });
    put(SFSpeechRecognizer.class, @selector(recognitionTaskWithRequest:resultHandler:), ^id(id me, SFSpeechRecognitionRequest *what, void (^then)(SFSpeechRecognitionResult *, NSError *)) {
        (void)me, requests++, only_here = what.requiresOnDeviceRecognition, answers = then;
        return nil;
    });
    put(SFSpeechAudioBufferRecognitionRequest.class, @selector(appendAudioPCMBuffer:), ^(id me, AVAudioPCMBuffer *piece) {
        (void)me;
        float first = (piece.frameLength && piece.floatChannelData) ? piece.floatChannelData[0][0] : 0.f;
        [appended_markers addObject:@(first)];
        [appended_frames addObject:@(piece.frameLength)];
    });
    put(NSApplication.class, @selector(isActive), ^BOOL(id me) { (void)me; return YES; });
    put(object_getClass(NSEvent.class), @selector(modifierFlags), ^NSEventModifierFlags(id me) { (void)me; return holds; });
}

// Another flag that is down meanwhile, such as Command's, and whether left/right modifier keys say which side they are on, as a real keyboard does.
static NSEventModifierFlags beside;
static bool has_sides = true;
// A modifier key goes down or up. The flags stay for those that are still down, as macOS has them.
static void moves(unsigned short code, bool down) {
    static bool left_opt, right_opt, left_ctl, right_ctl, left_cmd, right_cmd, function;
    if (code == LEFT_OPTION) left_opt = down;
    else if (code == RIGHT_OPTION) right_opt = down;
    else if (code == LEFT_CONTROL) left_ctl = down;
    else if (code == RIGHT_CONTROL) right_ctl = down;
    else if (code == LEFT_COMMAND) left_cmd = down;
    else if (code == RIGHT_COMMAND) right_cmd = down;
    else if (code == FN_KEY) function = down;
    holds = beside
        | (left_opt || right_opt ? NSEventModifierFlagOption : 0)
        | (left_ctl || right_ctl ? NSEventModifierFlagControl : 0)
        | (left_cmd || right_cmd ? NSEventModifierFlagCommand : 0)
        | (function ? NSEventModifierFlagFunction : 0);
    if (has_sides) {
        holds |= (left_opt ? LEFT_IS_DOWN : 0) | (right_opt ? RIGHT_IS_DOWN : 0)
            | (left_ctl ? LEFT_CTL_DOWN : 0) | (right_ctl ? RIGHT_CTL_DOWN : 0)
            | (left_cmd ? LEFT_CMD_DOWN : 0) | (right_cmd ? RIGHT_CMD_DOWN : 0);
    }
    shell_voice_event([NSEvent keyEventWithType:NSEventTypeFlagsChanged location:NSZeroPoint modifierFlags:holds timestamp:0 windowNumber:0 context:nil characters:@"" charactersIgnoringModifiers:@"" isARepeat:NO keyCode:code]);
}
static unsigned short by = LEFT_OPTION;
static void key(bool down) { moves(by, down); }
enum { KEY_A = 0, KEY_C = 8, KEY_V = 9, KEY_TAB = 48, BACKSPACE = 51, LEFT_ARROW = 123 };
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
static AVAudioPCMBuffer *marked_audio(float marker, AVAudioFrameCount frames) {
    AVAudioPCMBuffer *piece = [[AVAudioPCMBuffer alloc] initWithPCMFormat:[[Microphone new] outputFormatForBus:0] frameCapacity:frames];
    piece.frameLength = frames;
    float *samples = piece.floatChannelData[0];
    for (AVAudioFrameCount i = 0; i < frames; i++) samples[i] = i == 0 ? marker : 0.25f * (float)sin(2 * M_PI * 440.0 * i / 48000.0);
    return piece;
}
static void feed_marked(float marker, AVAudioFrameCount frames, bool clobber_after) {
    AVAudioPCMBuffer *piece = marked_audio(marker, frames);
    if (gives) gives(piece, nil);
    // Simulate CoreAudio reusing the tap buffer immediately after the callback returns.
    if (clobber_after) memset(piece.floatChannelData[0], 0, frames * sizeof(float));
}
static NSArray *files(void) { return [NSFileManager.defaultManager contentsOfDirectoryAtPath:g_folder error:nil]; }

// Which key it is, and that the key with anything else is no hold.
static void knows_the_key(void) {
    may_record = 3, may_write_down = 3, has_model = true;
    see(holds_with(LEFT_OPTION) && holds_with(RIGHT_OPTION), @"at first either Option key turns the microphone on, and off once it is up");
    see(ignores(FN_KEY), @"and fn does nothing");

    int before = starts, asked = requests;
    for (int i = 0; i < 2; i++) for (int k = 0; k < 4; k++) {
        by = i ? RIGHT_OPTION : LEFT_OPTION, key(true), run(HOLD / 4);
        if (k == 0) types(BACKSPACE); else if (k == 1) types(LEFT_ARROW); else clicks(k == 2 ? NSEventTypeLeftMouseDown : NSEventTypeRightMouseDown);
        run(HOLD * 1.5), key(false), run(0.02);
    }
    see(heard().length == 0 && requests == asked && !g_down && is_idle_audio(), @"Option with Delete, an arrow or a click cancels pre-roll silently, never emits HELD and leaves the microphone off");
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
    asked = requests, by = FN_KEY, key(true), run(HOLD / 2), shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), run(HOLD * 1.5), key(false), run(0.02);
    see(heard().length == 0 && requests == asked && is_idle_audio(), @"a press of the old key begins nothing once another one is picked, and stops pre-roll");
    by = LEFT_OPTION, held(), shell_voice_rules(HEARS_APPLE, 1, KEY_FN), run(0.02);
    see([heard() isEqual:@"3"] && !runs, @"and a hold of it is given up");
    key(false), run(0.02), shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), heard();

    // Control (⌃): either Control key triggers after HOLD; shortcuts (⌃C, ⌃A, ⌃+click) and other modifiers cancel silently and leave mic off.
    shell_voice_rules(HEARS_APPLE, 1, KEY_CONTROL);
    see(holds_with(LEFT_CONTROL) && holds_with(RIGHT_CONTROL), @"with Control picked, either Control key turns the microphone on and off");
    see(ignores(LEFT_OPTION) && ignores(RIGHT_OPTION) && ignores(RIGHT_COMMAND) && ignores(FN_KEY), @"and Option, Command or fn do nothing");
    asked = requests;
    for (int k = 0; k < 3; k++) {
        by = k == 1 ? RIGHT_CONTROL : LEFT_CONTROL, key(true), run(HOLD / 4);
        if (k == 0) types(KEY_C); else if (k == 1) types(KEY_A); else clicks(NSEventTypeLeftMouseDown);
        run(HOLD * 1.5), key(false), run(0.02);
    }
    see(heard().length == 0 && requests == asked && !g_down && is_idle_audio(), @"Control with C, A or a click (context menu) cancels pre-roll silently and leaves the microphone off");
    by = LEFT_CONTROL;
    began = [held() isEqual:@"1"] && runs;
    see(began && !types(KEY_C) && !g_open && [heard() isEqual:@"3"] && !runs, @"⌃C during a Control hold cancels cleanly and lets the key pass");
    key(false), run(0.02), heard();
    before = starts;
    for (int i = 0; i < 3; i++) {
        beside = (NSEventModifierFlags[]){ NSEventModifierFlagCommand, NSEventModifierFlagOption, NSEventModifierFlagShift }[i];
        by = LEFT_CONTROL, key(true), run(HOLD * 1.5), key(false);
    }
    beside = 0;
    see(heard().length == 0 && starts == before, @"nor does Control with Command, Option or Shift");
    has_sides = false;
    see(holds_with(LEFT_CONTROL) && holds_with(RIGHT_CONTROL), @"Control keys without side bits work as well");
    has_sides = true, heard();

    // Right Command (Right ⌘): only Right Command triggers; Left Command and shortcuts (Right ⌘+V/C/Tab) cancel silently and leave mic off.
    shell_voice_rules(HEARS_APPLE, 1, KEY_RIGHT_COMMAND);
    see(holds_with(RIGHT_COMMAND), @"with Right Command picked, Right ⌘ turns the microphone on and off");
    see(ignores(LEFT_COMMAND) && ignores(LEFT_OPTION) && ignores(RIGHT_OPTION) && ignores(LEFT_CONTROL) && ignores(FN_KEY), @"and Left ⌘, Option, Control or fn do nothing");
    asked = requests;
    for (int k = 0; k < 4; k++) {
        by = RIGHT_COMMAND, key(true), run(HOLD / 4);
        if (k == 0) types(KEY_V); else if (k == 1) types(KEY_C); else if (k == 2) types(KEY_TAB); else clicks(NSEventTypeLeftMouseDown);
        run(HOLD * 1.5), key(false), run(0.02);
    }
    see(heard().length == 0 && requests == asked && !g_down && is_idle_audio(), @"Right ⌘ with V, C, Tab or a click cancels pre-roll silently and leaves the microphone off");
    by = RIGHT_COMMAND;
    began = [held() isEqual:@"1"] && runs;
    see(began && !types(KEY_V) && !g_open && [heard() isEqual:@"3"] && !runs, @"Right ⌘+V during a hold cancels cleanly");
    key(false), run(0.02), heard();
    by = RIGHT_COMMAND, held(), moves(LEFT_COMMAND, true), run(HOLD * 1.5);
    see([heard() isEqual:@"3"] && !runs, @"adding Left ⌘ cancels a Right ⌘ hold");
    moves(LEFT_COMMAND, false), key(false), run(0.02), heard();
    has_sides = false;
    see(holds_with(RIGHT_COMMAND) && ignores(LEFT_COMMAND), @"Right ⌘ without side bits still ignores Left ⌘");
    has_sides = true, heard();

    // Control + Option (⌃⌥): lone ⌥ or lone ⌃ never fire; holding both opens the mic after HOLD; lifting either key ends cleanly.
    shell_voice_rules(HEARS_APPLE, 1, KEY_CONTROL_OPTION);
    see(ignores(LEFT_OPTION) && ignores(RIGHT_OPTION) && ignores(LEFT_CONTROL) && ignores(RIGHT_CONTROL) && ignores(RIGHT_COMMAND) && ignores(FN_KEY), @"with Control+Option picked, lone Option, lone Control, Command or fn never open the microphone");
    // Press Control then Option -> hold HOLD -> lift Control first (not g_held!) -> LET_GO cleanly.
    before = starts;
    moves(LEFT_CONTROL, true), run(0.02), moves(LEFT_OPTION, true), run(HOLD + 0.03);
    bool chord_on = [heard() isEqual:@"1"] && runs && starts == before + 1;
    moves(LEFT_CONTROL, false), run(0.02);
    bool chord_off = [heard() isEqual:@"2"] && !runs && !g_down;
    moves(LEFT_OPTION, false), run(0.02);
    shell_voice_drop(), run(0.02);
    see(chord_on && chord_off && heard().length == 0, @"⌃ then ⌥ holds after HOLD and lifting ⌃ first ends cleanly with LET_GO");
    // Reverse order: Option then Control -> hold HOLD -> lift Option first -> LET_GO cleanly.
    before = starts;
    moves(RIGHT_OPTION, true), run(0.02), moves(LEFT_CONTROL, true), run(HOLD + 0.03);
    chord_on = [heard() isEqual:@"1"] && runs && starts == before + 1;
    moves(RIGHT_OPTION, false), run(0.02);
    chord_off = [heard() isEqual:@"2"] && !runs && !g_down;
    moves(LEFT_CONTROL, false), run(0.02);
    shell_voice_drop(), run(0.02);
    see(chord_on && chord_off && heard().length == 0, @"Right ⌥ then ⌃ holds after HOLD and lifting Right ⌥ first ends cleanly with LET_GO");
    // Quick tap of ⌃⌥ (< HOLD) and shortcut ⌃⌥C cancel pre-roll silently and leave the mic off.
    asked = requests;
    moves(LEFT_CONTROL, true), moves(LEFT_OPTION, true), run(HOLD / 2), moves(LEFT_OPTION, false), moves(LEFT_CONTROL, false), run(HOLD);
    moves(LEFT_CONTROL, true), moves(LEFT_OPTION, true), run(HOLD / 4), types(KEY_C), run(HOLD * 1.5), moves(LEFT_OPTION, false), moves(LEFT_CONTROL, false), run(0.02);
    see(heard().length == 0 && requests == asked && !g_down && is_idle_audio(), @"quick ⌃⌥ tap and ⌃⌥C shortcut cancel pre-roll silently and leave the microphone off");
    // Adding Shift or Command during ⌃⌥ cancels cleanly.
    moves(LEFT_CONTROL, true), moves(LEFT_OPTION, true), run(HOLD + 0.03), heard();
    beside = NSEventModifierFlagShift, moves(RIGHT_COMMAND, true), run(0.02);
    see([heard() isEqual:@"3"] && !runs, @"another modifier during ⌃⌥ cancels cleanly");
    beside = 0, moves(RIGHT_COMMAND, false), moves(LEFT_OPTION, false), moves(LEFT_CONTROL, false), run(0.02), heard();
    // look_at_key detects when one half of the ⌃⌥ chord is dropped without an event.
    moves(LEFT_CONTROL, true), moves(LEFT_OPTION, true), run(HOLD + 0.03), heard();
    holds = NSEventModifierFlagControl, run(0.15);
    see([heard() isEqual:@"2"] && !runs, @"dropping Option while Control stays held ends the ⌃⌥ hold via modifier polling");
    shell_voice_drop(), g_down = false, moves(LEFT_OPTION, false), moves(LEFT_CONTROL, false), run(0.02), heard();

    // Hex settings.json hotkey parser (read-only).
    see(hex_settings_uses_option(nil), @"missing Hex settings defaults to Option collision");
    see(hex_settings_uses_option([@"{not json" dataUsingEncoding:NSUTF8StringEncoding]), @"unreadable Hex settings defaults to Option collision");
    see(hex_settings_uses_option([@"{\"dictation_hotkey\":{\"keys\":[{\"modifier\":\"option\",\"side\":\"any\"}]}}" dataUsingEncoding:NSUTF8StringEncoding]), @"Hex default Option hotkey is detected as colliding");
    see(!hex_settings_uses_option([@"{\"dictation_hotkey\":{\"keys\":[{\"modifier\":\"control\",\"side\":\"any\"}]}}" dataUsingEncoding:NSUTF8StringEncoding]), @"Hex rebound to Control does not collide with Option");
    see(!hex_settings_uses_option([@"{\"dictation_hotkey\":{\"keys\":[{\"modifier\":\"control\",\"side\":\"any\"},{\"modifier\":\"option\",\"side\":\"any\"}]}}" dataUsingEncoding:NSUTF8StringEncoding]), @"Hex bound to Control+Option chord does not collide with lone Option");
    see(hex_settings_uses_option([@"{\"dictation_hotkey\":{\"keys\":[{\"modifier\":\"control\",\"side\":\"any\"}]},\"second_dictation_hotkey\":{\"keys\":[{\"modifier\":\"option\",\"side\":\"right\"}]}}" dataUsingEncoding:NSUTF8StringEncoding]), @"Hex second dictation hotkey on Option is still detected");

    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), by = LEFT_OPTION, heard();
}

static void hears(void) {
    may_record = 3, may_write_down = 3, has_model = true, by = LEFT_OPTION, starts = requests = 0;
    key(true), run(HOLD / 2), key(false), run(HOLD);
    see(heard().length == 0 && !requests && is_idle_audio(), @"a tap on the key emits nothing, starts no recognition, and leaves the microphone off");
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
    unlink(in_folder(@"heard.wav").fileSystemRepresentation);
    // The microphone beside a box, with macOS hearing the key.
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), asked = requests;
    shell_voice_record(TAKE_BEGIN), run(0.05);
    see([heard() isEqual:@"46"] && runs && requests == asked, @"a press on the microphone beside a box records, and asks macOS to write nothing down");
    speaks_into_it(), key(true), run(HOLD + 0.03), key(false), run(0.02);
    see(heard().length == 0 && runs && !escape() && runs, @"neither the key nor Esc takes the microphone from the box");
    shell_voice_record(TAKE_END), run(0.1);
    see([heard() isEqual:@"38"] && !runs && [NSData dataWithContentsOfFile:in_folder(@"heard.wav")].length > 30000, @"the second press turns it off and leaves the file");
    unlink(in_folder(@"heard.wav").fileSystemRepresentation);
    shell_voice_record(TAKE_BEGIN), run(0.05), heard(), speaks_into_it(), shell_voice_record(TAKE_DROP), run(0.1);
    see(heard().length == 0 && !runs && files().count == 0, @"what is given up is written nowhere");
    shell_voice_record(TAKE_BEGIN), shell_voice_record(TAKE_DROP), run(0.1);
    see(heard().length == 0 && !runs, @"also right after the press");
    may_record = 2, shell_voice_record(TAKE_BEGIN), run(0.05);
    see([heard() isEqual:@"39"] && !runs && !g_open, @"microphone denied to a box: said so");
    may_record = 3;
    see([held() isEqual:@"1"] && runs && requests == asked + 1, @"and the key works as before");
    key(false), run(0.02), shell_voice_drop(), run(0.05), heard();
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

// The words that came with the last thing that was heard.
static NSString *last_words(void) {
    uint64_t length;
    if (!shell_voice_next(&length, 1)) return @"";
    NSMutableData *text = [NSMutableData dataWithLength:(NSUInteger)length];
    shell_voice_take(text.mutableBytes, (size_t)length);
    return [[NSString alloc] initWithData:text encoding:NSUTF8StringEncoding];
}

// macOS writes down what is said to a box, whoever hears the key.
static void hears_a_box(void) {
    may_record = 3, may_write_down = 3, has_model = true, holds = 0, by = LEFT_OPTION;
    shell_voice_rules(HEARS_PROGRAM, 1, KEY_OPTION), heard();
    int before = starts, asked = requests;
    shell_voice_record(TAKE_HEAR), run(0.15);
    see([heard() isEqual:@"46"] && runs && starts == before + 1 && requests == asked + 1 && only_here, @"macOS hears a box without a key that is held, and only on this Mac");
    answers(fake_result(@"ship", NO), nil), clicks(NSEventTypeLeftMouseDown), key(true), run(HOLD + 0.03), key(false), run(0.02);
    see(heard().length == 0 && runs && g_open, @"what it understood so far is told to nobody, and neither a click nor the key ends it");
    shell_voice_cancel(), run(0.02);
    see(heard().length == 0 && runs && g_open, @"nor does the end of a hold");
    shell_voice_record(TAKE_END), run(0.02);
    see(!runs && !g_open && heard().length == 0, @"the second press turns the microphone off");
    before = starts, key(true), run(HOLD + 0.03), key(false), run(0.02);
    see(heard().length == 0 && starts == before, @"and until all of it is there the key begins nothing that would drop it");
    answers(fake_result(@"ship it", YES), nil), run(0.02);
    see([last_words() isEqual:@"ship it"] && !g_writes && files().count == 0, @"then all of it is there, and no sound was written to disk");
    shell_voice_record(TAKE_HEAR), run(0.05), heard(), shell_voice_record(TAKE_DROP), run(0.05);
    see(heard().length == 0 && !runs && !g_open, @"what is given up is told to nobody");
    // Without an answer of macOS's it ends by itself.
    shell_voice_record(TAKE_HEAR), run(0.05), heard(), answers(fake_result(@"so far", NO), nil), run(0.02), shell_voice_record(TAKE_END), run(LAST_WORDS + 0.1);
    see([last_words() isEqual:@"so far"] && !g_writes && !runs, @"when macOS never says that it has all, what it had counts");
    has_model = false, shell_voice_record(TAKE_HEAR), run(0.05);
    see([heard() isEqual:@"41"] && !runs && !g_open, @"without the model on this Mac: said so to the box");
    has_model = true, may_write_down = 1, shell_voice_record(TAKE_HEAR), run(0.05);
    see([heard() isEqual:@"40"] && !runs && !g_open, @"speech recognition denied to a box: said so");
    may_write_down = 3;
    // The key is down when the microphone beside a box is pressed.
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), held(), shell_voice_cancel(), shell_voice_record(TAKE_HEAR), run(0.15);
    see([heard() isEqual:@"3 46"] && runs && g_box, @"a hold gives the microphone to the box");
    key(false), run(0.02);
    see(runs && g_open && heard().length == 0, @"and the key coming up doesn't end it there");
    shell_voice_record(TAKE_DROP), run(0.05), heard();
    see([held() isEqual:@"1"] && runs, @"a hold after that is heard");
    shell_voice_cancel(), run(0.02);
    see([heard() isEqual:@"3"] && !runs && !g_open, @"and the window can give it up");
    key(false), run(0.02), heard();
}

// Pre-allocation, pre-roll ring buffer capture/flush, immediate cancel on taps/shortcuts, TCC safety and idle mic release.
static void preroll_and_latency(void) {
    may_record = 3, may_write_down = 3, has_model = true, holds = 0, by = LEFT_OPTION, tcc_prompts = 0;
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), run(0.05), heard();

    // Pre-allocated non-mic objects exist once and are reused across holds and box recordings.
    SFSpeechRecognizer *initial_rec = g_recognizer;
    AVAudioFormat *initial_fmt = g_pcm16_format;
    see(g_fft != NULL && initial_fmt != nil && initial_rec != nil && is_idle_audio(), @"FFT setup, 16kHz format and authorized SFSpeechRecognizer are pre-allocated once while idle with zero open engines");

    // 1. Apple STT pre-roll: captures on key-down (t = 0ms), deep-copies frames, flushes in exact order on commit, then streams live.
    [appended_markers removeAllObjects], [appended_frames removeAllObjects];
    int before = starts, asked = requests;
    key(true), run(0.02);
    see(runs && g_engine != nil && heard().length == 0 && requests == asked && appended_markers.count == 0, @"hold-key down starts pre-roll capture immediately before HOLD without emitting HELD or starting recognition");
    feed_marked(0.25f, 4800, true);
    feed_marked(0.50f, 4800, true);
    see(preroll_count() == 2 && appended_markers.count == 0, @"pre-roll deep-copies opening PCM chunks into the ring buffer");
    run(HOLD);
    NSString *committed = heard();
    bool flushed = [committed isEqual:@"1"] && starts == before + 1 && requests == asked + 1 && preroll_count() == 0
        && appended_markers.count == 2 && fabsf(appended_markers[0].floatValue - 0.25f) < 1e-5f && fabsf(appended_markers[1].floatValue - 0.50f) < 1e-5f;
    see(flushed, @"crossing HOLD reuses the running engine without restart and flushes every pre-roll frame in exact order into SFSpeechAudioBufferRecognitionRequest");
    feed_marked(0.75f, 4800, true);
    see(appended_markers.count == 3 && fabsf(appended_markers[2].floatValue - 0.75f) < 1e-5f && g_recognizer == initial_rec, @"live frames stream seamlessly after flushed pre-roll and reuse the pre-allocated recognizer");
    key(false), run(0.02);
    see([heard() isEqual:@"2"] && !runs && !g_engine, @"key-up stops and releases AVAudioEngine immediately");
    shell_voice_drop(), run(0.02), heard();
    see(is_idle_audio(), @"idle state holds zero open audio engines after Apple STT hold");

    // 2. Program STT (Whisper/MLX/Hex) pre-roll: audio spoken ONLY during the initial HOLD window is preserved in heard.wav.
    shell_voice_rules(HEARS_PROGRAM, 1, KEY_OPTION), run(0.02), heard();
    before = starts, asked = requests;
    key(true), run(0.02);
    see(runs && heard().length == 0, @"HEARS_PROGRAM also captures pre-roll immediately on key-down");
    feed_marked(0.35f, 24000, true);
    run(HOLD);
    see([heard() isEqual:@"1"] && starts == before + 1 && preroll_count() == 0, @"HEARS_PROGRAM commit flushes pre-roll into g_sound without restarting the engine");
    // Release immediately with ZERO live audio after HOLD.
    key(false), run(0.1);
    NSData *wav = [NSData dataWithContentsOfFile:in_folder(@"heard.wav")];
    bool has_nonzero = false;
    if (wav.length > 44) {
        const int16_t *pcm = (const int16_t *)((const uint8_t *)wav.bytes + 44);
        size_t samples = (wav.length - 44) / sizeof(int16_t);
        for (size_t i = 0; i < samples; i++) if (pcm[i] != 0) { has_nonzero = true; break; }
    }
    AVAudioConverter *first_conv = g_tap_converter;
    see([heard() isEqual:@"2 6"] && wav.length > 15000 && wav.length < 17000 && has_nonzero && first_conv != nil && requests == asked && is_idle_audio(), @"pre-roll-only speech is preserved whole in heard.wav with cached converter and mic closed at rest");
    unlink(in_folder(@"heard.wav").fileSystemRepresentation);

    // 3. Pre-roll ring buffer stays bounded when more than PREROLL_MAX audio arrives before commit.
    shell_voice_rules(HEARS_APPLE, 1, KEY_OPTION), run(0.02), heard();
    key(true), run(0.02);
    for (int i = 1; i <= 10; i++) feed_marked((float)i / 16.f, 16000, true);
    os_unfair_lock_lock(&g_tap_lock);
    AVAudioFrameCount buffered_frames = g_preroll_frames, max_frames = g_preroll_max_frames;
    float newest_first = g_preroll.lastObject.floatChannelData[0][0];
    os_unfair_lock_unlock(&g_tap_lock);
    see(buffered_frames <= max_frames && fabsf(newest_first - 10.f / 16.f) < 1e-5f, @"pre-roll ring buffer evicts oldest chunks past PREROLL_MAX and keeps newest audio");
    key(false), run(0.05);
    see(heard().length == 0 && is_idle_audio(), @"cancelling a full pre-roll ring drops all buffered frames and closes the mic");

    // 4. Quick tap and shortcuts drop pre-roll audio cleanly and NEVER leak into the next hold.
    [appended_markers removeAllObjects], [appended_frames removeAllObjects];
    asked = requests;
    // Quick tap with audio
    key(true), run(0.02), feed_marked(0.99f, 4800, true), key(false), run(HOLD + 0.03);
    bool tap_clean = heard().length == 0 && requests == asked && is_idle_audio() && files().count == 0;
    // Option + Backspace with audio
    key(true), run(0.02), feed_marked(0.98f, 4800, true), types(BACKSPACE), run(HOLD + 0.03), key(false), run(0.02);
    bool shortcut_clean = heard().length == 0 && requests == asked && is_idle_audio() && files().count == 0;
    // App resigns active during pre-roll
    key(true), run(0.02), feed_marked(0.97f, 4800, true);
    [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidResignActiveNotification object:NSApp];
    run(HOLD + 0.03), key(false), run(0.02);
    bool resign_clean = heard().length == 0 && requests == asked && is_idle_audio();
    // Swallowed key-up (flags cleared without FlagsChanged event) during pre-roll
    key(true), run(0.02), feed_marked(0.96f, 4800, true), holds = 0, run(HOLD + 0.05);
    bool swallowed_clean = heard().length == 0 && requests == asked && is_idle_audio() && !g_down;
    moves(LEFT_OPTION, false), run(0.02);
    see(tap_clean && shortcut_clean && resign_clean && swallowed_clean, @"taps, shortcuts, focus loss and swallowed key-up all drop pre-roll audio, emit nothing and close the mic");
    // Now a real hold must contain ONLY its own audio (zero bleed from 0.99/0.98/0.97/0.96).
    key(true), run(0.02), feed_marked(0.125f, 4800, true), run(HOLD);
    see([heard() isEqual:@"1"] && appended_markers.count == 1 && fabsf(appended_markers[0].floatValue - 0.125f) < 1e-5f, @"cancelled pre-roll audio never bleeds into the next real hold");
    key(false), run(0.02), shell_voice_drop(), run(0.02), heard();

    // 5. Permissions NotDetermined: quick taps NEVER start AVAudioEngine and NEVER trigger TCC prompts.
    before = starts;
    may_record = 0, may_write_down = 3;
    key(true), run(HOLD / 2), key(false), run(HOLD);
    may_record = 3, may_write_down = 0;
    key(true), run(HOLD / 2), key(false), run(HOLD);
    see(starts == before && tcc_prompts == 0 && heard().length == 0 && is_idle_audio(), @"taps without granted permissions never open the microphone or trigger TCC prompts");
    may_record = 3, may_write_down = 3;

    // 6. Key released in the race window AFTER HELD is queued and BEFORE shell_voice_open() runs.
    key(true), run(HOLD + 0.03);
    // Lift key BEFORE calling heard() (which calls shell_voice_open()).
    key(false), run(0.02);
    (void)heard(), run(0.05);
    see(!g_open && !g_down && is_idle_audio(), @"releasing the key between HELD and shell_voice_open() never leaks the pre-roll microphone");

    // 7. Chat composer mic button (g_box == true): zero HOLD delay, captures immediately with pre-allocated objects.
    [appended_markers removeAllObjects], [appended_frames removeAllObjects];
    before = starts, asked = requests;
    shell_voice_record(TAKE_HEAR), run(0.03);
    see([heard() isEqual:@"46"] && runs && starts == before + 1 && requests == asked + 1 && g_recognizer == initial_rec, @"chat mic TAKE_HEAR starts immediately without HOLD delay using pre-allocated recognizer");
    feed_marked(0.625f, 4800, true);
    see(appended_markers.count == 1 && fabsf(appended_markers[0].floatValue - 0.625f) < 1e-5f, @"chat mic TAKE_HEAR streams audio immediately");
    shell_voice_record(TAKE_END), run(0.03), shell_voice_record(TAKE_DROP), run(0.03), heard();
    see(is_idle_audio(), @"chat mic TAKE_HEAR releases the microphone completely when stopped");

    before = starts;
    shell_voice_record(TAKE_BEGIN), run(0.03);
    see([heard() isEqual:@"46"] && runs && starts == before + 1 && g_pcm16_format == initial_fmt, @"chat mic TAKE_BEGIN starts immediately without HOLD delay using pre-allocated format");
    feed_marked(0.45f, 24000, true);
    shell_voice_record(TAKE_END), run(0.1);
    NSData *box_wav = [NSData dataWithContentsOfFile:in_folder(@"heard.wav")];
    see([heard() isEqual:@"38"] && box_wav.length > 15000 && g_tap_converter == first_conv && is_idle_audio(), @"chat mic TAKE_BEGIN reuses cached converter, writes heard.wav and releases mic completely");
    unlink(in_folder(@"heard.wav").fileSystemRepresentation);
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
    uint8_t info_buf[256] = {0};
    uint64_t info_len = shell_voice_apple_info(info_buf, sizeof info_buf);
    NSString *info = [[NSString alloc] initWithBytes:info_buf length:(NSUInteger)MIN(info_len, (uint64_t)sizeof info_buf) encoding:NSUTF8StringEncoding];
    see(info_len > 2 && ([info hasPrefix:@"1|"] || [info hasPrefix:@"0|"]), [NSString stringWithFormat:@"shell_voice_apple_info reports active voice: %@", info]);
    see(g_best != nil && !(g_best.voiceTraits & AVSpeechSynthesisVoiceTraitIsNoveltyVoice), @"find_voices selects a non-novelty voice");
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
        hears_a_box();
        preroll_and_latency();
    }
    return failed;
}
