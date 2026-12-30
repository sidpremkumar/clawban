// The box to write in, with keys that wait in the queue together, as on a busy Mac. Nothing comes on the screen or takes the
// focus: the window is never shown, and the pasteboard is a private one. scripts/drive/box_tests.sh builds and runs it.
// It has the real composer.m and app.m. The loop and Blood's answers are played here, in the order of `Loop.turn`: the orders,
// then every event that the queue gives, then what the boxes heard. A plain key goes in by insertText:, as in drive.m.
#import "../../shell/native/shell.h"
#include <execinfo.h>
#import <objc/runtime.h>
#include <signal.h>

enum { TEXT = 1, RETURN, STEER, LINE, PASTE, UP, DOWN, TAB, ESCAPE, FOCUS, BLUR, COMING, PICTURE, SUBMIT, FILES, PROMISED, OVER, AWAY };
void shell_start(void), shell_watch(uint64_t), shell_lights(uint64_t, float, float), shell_listen(void);
void shell_composer_open(uint64_t, uint32_t), shell_composer_close(uint64_t, uint32_t), shell_composer_focus(uint64_t, uint32_t), shell_composer_select_all(uint64_t, uint32_t), shell_composer_list(uint64_t, uint32_t, uint64_t);
void shell_composer_edit(uint64_t, uint32_t, uint64_t, uint64_t, uint64_t, const uint8_t *, size_t, uint64_t, uint64_t);
void shell_composer_look(uint64_t, uint32_t, float, const float *, size_t), shell_composer_looks(uint64_t, uint32_t, const uint32_t *, size_t);
uint64_t shell_composer_heard(uint64_t, uint32_t), shell_composer_selected(uint64_t, uint32_t);
uint64_t shell_composer_text(uint64_t, uint32_t, uint8_t *, size_t), shell_composer_pasted(uint64_t, uint32_t, uint8_t *, size_t), shell_composer_picture(uint64_t, uint32_t, uint8_t *, size_t), shell_composer_files(uint64_t, uint32_t, uint8_t *, size_t);
uint64_t shell_side_next(void);
float shell_composer_height(uint64_t, uint32_t);

static NSWindow *g_win;
static NSTextView *g_box;
static NSPasteboard *g_board;
static NSView *g_zone;
static bool g_covered;
static int g_failed, g_late;

// What Blood and slots.m do for these two files.
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) { (void)host, (void)slot; if (slot & DROP_SLOTS) g_zone = g_zone ?: view, g_zone.frame = NSMakeRect(0, 0, 9, 9); else if (view) [g_win.contentView addSubview:view]; }

void shell_slots_raise(NSWindow *window) { (void)window; }
bool shell_slot_takes(NSView *view, NSPoint at) { (void)view, (void)at; return !g_covered; }
bool shell_slot_typed(NSWindow *window) { (void)window; return false; }

static NSString *told(uint64_t (*ask)(uint64_t, uint32_t, uint8_t *, size_t)) {
    uint8_t out[4096];
    return [[NSString alloc] initWithBytes:out length:ask(1, 1, out, sizeof out) encoding:NSUTF8StringEncoding];
}

static NSData *picture(void) {
    NSMutableData *out = [NSMutableData dataWithLength:shell_composer_picture(1, 1, NULL, 0)];
    shell_composer_picture(1, 1, out.mutableBytes, out.length);
    return out;
}

static void check(const char *name, NSString *have, NSString *want) {
    bool ok = [have isEqual:want];
    g_failed += !ok;
    printf("%s %s%s\n", ok ? "ok  " : "FAIL", name, ok ? "" : [NSString stringWithFormat:@": %@, wanted %@", have.debugDescription, want.debugDescription].UTF8String);
}

// A picture has 2 seconds, which are 500 turns. It is waited for longer, as one that comes after them is only late, and one that never does is not.
enum { SOON = 500, AT_LAST = 2500 };
static void in_time(const char *name, int turns) {
    if (turns > SOON && turns < AT_LAST) g_late++, printf("FAIL %s took longer than 2 s\n", name);
}

// `text` without the paths of the Mac this runs on.
static NSString *without_paths(NSString *text) {
    return [text stringByReplacingOccurrencesOfString:@"(file:)?/[^\\s'\",)]+" withString:@"(a path)" options:NSRegularExpressionSearch range:NSMakeRange(0, text.length)] ?: @"nothing";
}

// Where the program is, by the names of libraries and functions.
static void say_where(void) {
    void *at[40];
    int count = backtrace(at, 40);
    char **names = backtrace_symbols(at, count);
    for (int i = 1; names && i < count; i++) {
        char library[64], function[160];
        if (sscanf(names[i], "%*d %63s %*s %159[^\n]", library, function) == 2) printf("       %s: %s\n", library, function);
    }
    fflush(stdout);
}
static void uncaught(NSException *why) { printf("FAIL nobody caught %s: %s\n", why.name.UTF8String, without_paths(why.reason).UTF8String), say_where(), _exit(1); }
static void aborted(int signal) { printf("FAIL it ends with signal %d, in\n", signal), say_where(), _exit(1); }

// macOS's own call for a promised file, which may refuse here, where nobody drags. The app catches that, so this says it, and why.
static void hear_refusals(void) {
    SEL name = @selector(receivePromisedFilesAtDestination:options:operationQueue:reader:);
    Method method = class_getInstanceMethod(NSFilePromiseReceiver.class, name);
    typedef void (*Receive)(id, SEL, NSURL *, NSDictionary *, NSOperationQueue *, id);
    Receive receive = (Receive)method_getImplementation(method);
    method_setImplementation(method, imp_implementationWithBlock(^(id it, NSURL *folder, NSDictionary *options, NSOperationQueue *queue, id reader) {
        @try { receive(it, name, folder, options, queue, reader); }
        @catch (NSException *why) {
            printf("SAID macOS refuses a promised file: %s: %s\n", why.name.UTF8String, without_paths(why.reason).UTF8String), say_where();
            @throw;
        }
    }));
}

// What AppKit says of something that is dragged over the box, from the private pasteboard. The box asks for nothing else.
@interface Dragged : NSObject
@property id draggingSource; // where it began, if that is in this program
@end
@implementation Dragged
- (NSPasteboard *)draggingPasteboard { return g_board; }
- (NSPoint)draggingLocation { return NSZeroPoint; }
// And what macOS wants of an app that only promises a file.
- (NSString *)filePromiseProvider:(NSFilePromiseProvider *)one fileNameForType:(NSString *)type { (void)one, (void)type; return @"pier.jpg"; }
- (void)filePromiseProvider:(NSFilePromiseProvider *)one writePromiseToURL:(NSURL *)to completionHandler:(void (^)(NSError *))done { (void)one, (void)to, done(nil); }
@end

// All that the box in slot 1 heard, by its numbers, and the paths of files with a "|" behind each.
static NSString *heard_all(void) {
    NSMutableString *all = [NSMutableString new];
    for (uint64_t what; (what = shell_composer_heard(1, 1));) {
        if (what != TEXT) [all appendFormat:@"%llu ", what];
        if (what == FILES) [all appendString:[told(shell_composer_files) stringByReplacingOccurrencesOfString:@"\0" withString:@"|"]];
    }
    return all;
}

// MARK: Keys

// A view of Blood's: Space on it moves the keyboard to the box, which the loop does in the next turn.
@interface Button : NSView
@end
static bool g_to_box;
@implementation Button
- (BOOL)acceptsFirstResponder { return YES; }
- (void)keyDown:(NSEvent *)e { g_to_box |= [e.characters isEqual:@" "]; }
@end

static void post(NSString *key, unsigned short code, NSEventModifierFlags held, NSWindow *to, bool repeats) {
    [NSApp postEvent:[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:held timestamp:0
        windowNumber:to.windowNumber context:nil characters:key charactersIgnoringModifiers:key isARepeat:repeats keyCode:code] atStart:NO];
}

// "⏎" Return, "⇧" Shift-Return, "⌘" Command-Shift-Return, "↩" Command-Return, "↻" the same still held, "⇥" Tab, "V" Command-V, "C" other text on the pasteboard; anything else is that letter.
static void press(NSString *key) {
    NSDictionary<NSString *, NSArray<NSNumber *> *> *codes = @{ @"⏎": @[@36, @0], @"⇧": @[@36, @(NSEventModifierFlagShift)],
        @"⌘": @[@36, @(NSEventModifierFlagShift | NSEventModifierFlagCommand)], @"↩": @[@36, @(NSEventModifierFlagCommand)], @"↻": @[@36, @(NSEventModifierFlagCommand)], @"⇥": @[@48, @0], @"V": @[@9, @(NSEventModifierFlagCommand)] };
    NSArray<NSNumber *> *is = codes[key] ?: @[@0, @0];
    post(key, is[0].unsignedShortValue, is[1].unsignedIntegerValue, g_win, [key isEqual:@"↻"]);
}

static void deliver(NSEvent *e) {
    if (e.type != NSEventTypeKeyDown) return;
    NSResponder *to = g_win.firstResponder;
    if (to == g_box && [e.characters isEqual:@"V"]) [g_box paste:nil];
    else if ([e.characters isEqual:@"C"]) [g_board clearContents], [g_board setString:@"Other" forType:NSPasteboardTypeString];
    else if ((e.modifierFlags & NSEventModifierFlagCommand) && [g_win performKeyEquivalent:e]) return;
    else if (to == g_box && e.keyCode == 0) [g_box insertText:e.characters replacementRange:NSMakeRange(NSNotFound, 0)];
    else [to keyDown:e];
}

// MARK: The loop

static uint64_t g_edits;
// What was sent, and what a turn left to do to the box.
static NSMutableString *g_sent;
static NSMutableArray<dispatch_block_t> *g_orders;
static NSData *g_picture;

static void order(NSString *text, uint64_t from, uint64_t to) {
    uint64_t edit = ++g_edits;
    NSData *part = [[text stringByAppendingString:@"\x1f" "0\x1f\x1e"] dataUsingEncoding:NSUTF8StringEncoding];
    [g_orders addObject:^{ shell_composer_edit(1, 1, edit, from, to, part.bytes, part.length, from + [text lengthOfBytesUsingEncoding:NSUTF8StringEncoding], 0); }];
}

// Answers as `Draft.hear` does, from the text that was told last. Without `sendable` Return does nothing.
static void turn(bool sendable) {
    if (g_to_box) shell_composer_focus(1, 1);
    g_to_box = false;
    for (dispatch_block_t work in g_orders) work();
    [g_orders removeAllObjects];
    shell_listen();
    for (NSEvent *e; (e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:nil inMode:NSDefaultRunLoopMode dequeue:YES]);) deliver(e);
    static NSString *text;
    static uint64_t from, to;
    static int coming;
    static bool waits;
    for (uint64_t what; (what = shell_composer_heard(1, 1));) {
        uint64_t end = [text lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
        if (what == TEXT) text = told(shell_composer_text), from = shell_composer_selected(1, 1) >> 32, to = (uint32_t)shell_composer_selected(1, 1);
        if (what == COMING) coming++;
        if (what == PICTURE) coming--, g_picture = picture(), [g_sent appendString:@"picture "];
        if (what == RETURN && coming) waits = true;
        else if (what == RETURN && sendable) [g_sent appendFormat:@"[%@]", text], order(@"", 0, end);
        if (what == STEER) [g_sent appendFormat:@"<%@>", text], order(@"", 0, end);
        if (what == SUBMIT) [g_sent appendFormat:@"{%@}", text], order(@"", 0, end);
        if (what == LINE) order(@"\n", from, to);
        if (what == PASTE) order(told(shell_composer_pasted), from, to);
        if (what == PICTURE && waits && !coming) waits = false, [g_sent appendFormat:@"[%@]", text], order(@"", 0, [text lengthOfBytesUsingEncoding:NSUTF8StringEncoding]);
        // The list's card in the place of "@p".
        if (what == TAB) order(@"card ", to - 2, to);
    }
}

static void look(float points, float ink) {
    float colors[20];
    for (int i = 0; i < 20; i++) colors[i] = i % 4 == 3 ? 1 : ink;
    shell_composer_look(1, 1, points, colors, 20);
}

static CGFloat ink(void) { return [[g_box.textStorage attribute:NSForegroundColorAttributeName atIndex:0 effectiveRange:NULL] redComponent]; }

int main(void) {
    @autoreleasepool {
        // Else the lines before an end that nobody expected come in another order than what macOS says of it.
        setvbuf(stdout, NULL, _IOLBF, 0);
        signal(SIGABRT, aborted), hear_refusals();
        shell_start();
        // The app sets its own as it starts.
        NSSetUncaughtExceptionHandler(uncaught);
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        g_board = [NSPasteboard pasteboardWithUniqueName];
        method_setImplementation(class_getClassMethod(NSPasteboard.class, @selector(generalPasteboard)), imp_implementationWithBlock(^(id c) { (void)c; return g_board; }));
        // Not deferred: an event finds its window by a number that a deferred one has only once it is shown.
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        g_win.releasedWhenClosed = NO;
        shell_watch(1);
        g_sent = [NSMutableString new], g_orders = [NSMutableArray new];
        shell_composer_open(1, 1);
        g_box = ((NSScrollView *)g_win.contentView.subviews.lastObject).documentView;
        NSScrollView *around = g_box.enclosingScrollView;
        around.scrollerStyle = NSScrollerStyleLegacy;
        around.frame = NSMakeRect(0, 0, 200, 17), [g_box sizeToFit], [around tile];
        check("an empty box of one line has no scroll bar", around.verticalScroller.hidden || !around.verticalScroller.superview ? @"none" : @"one", @"none");
        Button *button = [Button new];
        [g_win.contentView addSubview:button];
        look(12.5, 0);

        // `keys` all wait when the first is read. `sent` is what went out by then, and `text` what is left in the box.
        struct { const char *name; NSString *keys, *sent, *text; bool from_button, list, nobody; } cases[] = {
            { "Return sends what was typed before it, and not what came after", @"a⏎b", @"[a]", @"b", 0, 0, 0 },
            { "so does steering", @"a⌘b⏎c", @"<a>[b]", @"c", 0, 0, 0 },
            { "Command-Return is told apart from Return, and holding it says it once", @"a↩↻↻b⏎c", @"{a}[b]", @"c", 0, 0, 0 },
            { "with nobody to send to, Return holds nothing up", @"a⏎b⏎c", @"", @"abc", 0, 0, 1 },
            { "Shift-Return, a letter and a paste stay in their order", @"⇧xV", @"", @"\nxPaste", 0, 0, 0 },
            { "two pastes and what is between them", @"VxVy", @"", @"PastexPastey", 0, 0, 0 },
            { "two pastes of different texts, each once", @"VCV", @"", @"PasteOther", 0, 0, 0 },
            { "Tab takes the list's card for what was typed before it", @"see @p⇥x", @"", @"see card x", 0, 1, 0 },
            { "a press that moves the keyboard to the box, with letters behind it", @" xyz", @"", @"xyz", 1, 0, 0 },
        };
        for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
            [g_win makeFirstResponder:cases[i].from_button ? (NSView *)button : g_box];
            g_box.string = @"", [g_box didChangeText];
            [g_board clearContents], [g_board setString:@"Paste" forType:NSPasteboardTypeString];
            [g_sent setString:@""];
            shell_composer_list(1, 1, cases[i].list);
            turn(true);
            NSString *keys = cases[i].keys;
            for (NSUInteger k = 0; k < keys.length; k++) press([keys substringWithRange:NSMakeRange(k, 1)]);
            for (int n = 0; n < 12; n++) turn(!cases[i].nobody);
            check(cases[i].name, [NSString stringWithFormat:@"%@ %@", g_sent, g_box.string], [NSString stringWithFormat:@"%@ %@", cases[i].sent, cases[i].text]);
        }

        // The word of an input method isn't finished yet, so the key is the method's.
        [g_win makeFirstResponder:g_box];
        g_box.string = @"", [g_box didChangeText], [g_sent setString:@""], turn(true);
        [g_box setMarkedText:@"ni" selectedRange:NSMakeRange(2, 0) replacementRange:NSMakeRange(NSNotFound, 0)];
        press(@"↩"), turn(true), turn(true);
        check("Command-Return in the midst of an input method's word sends nothing", g_sent, @"");
        [g_box unmarkText], turn(true);

        // Keys that wait when the window loses the keyboard still go into the box they were typed in.
        [g_win makeFirstResponder:g_box];
        g_box.string = @"", [g_box didChangeText];
        press(@"⏎"), press(@"x"), turn(false);
        [g_win resignKeyWindow], [NSNotificationCenter.defaultCenter postNotificationName:NSApplicationDidResignActiveNotification object:NSApp];
        turn(false), turn(false);
        check("a letter that waited while the app lost the focus", g_box.string, @"x");
        // Another window closes while a letter for it waits. `deliver` gives any key it gets to the box here.
        g_box.string = @"", [g_box didChangeText];
        @autoreleasepool {
            NSWindow *other = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 90, 90) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
            other.releasedWhenClosed = NO;
            press(@"⏎"), post(@"x", 0, 0, other, false), press(@"y"), turn(false);
            [other close];
        }
        turn(false), turn(false);
        check("a letter whose window closed goes nowhere, and the next one isn't stuck", g_box.string, @"y");

        // Only a picture on the pasteboard, as PNG and as the TIFF that some apps put there, which takes longer to turn into a file.
        NSBitmapImageRep *dots = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:900 pixelsHigh:700 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES
            isPlanar:NO colorSpaceName:NSCalibratedRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
        for (NSPasteboardType type in @[NSPasteboardTypePNG, NSPasteboardTypeTIFF]) {
            [g_board clearContents], [g_board setData:type == NSPasteboardTypePNG ? [dots representationUsingType:NSBitmapImageFileTypePNG properties:@{}] : dots.TIFFRepresentation forType:type];
            g_box.string = @"", [g_box didChangeText], [g_sent setString:@""], g_picture = nil;
            NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
            press(@"a"), press(@"V"), press(@"⏎");
            int n = 0;
            for (; n < AT_LAST && ![g_sent hasSuffix:@"]"]; n++) turn(true), usleep(4000);
            in_time(type.UTF8String, n);
            bool png = g_picture.length > 8 && !memcmp(g_picture.bytes, "\x89PNG", 4) && [NSBitmapImageRep imageRepWithData:g_picture].pixelsWide == 900;
            check(type.UTF8String, [NSString stringWithFormat:@"%@ paste %d png %d left %lu", g_sent, [g_box validateUserInterfaceItem:item], png, picture().length], @"picture [a] paste 1 png 1 left 0");
        }

        // Two boxes in one window, and one that takes the slot of a box that closed. A TIFF pasted before comes only to its own.
        for (int closes = 0; closes < 2; closes++) {
            [g_board clearContents], [g_board setData:dots.TIFFRepresentation forType:NSPasteboardTypeTIFF];
            shell_composer_open(1, 2);
            [((NSScrollView *)g_win.contentView.subviews.lastObject).documentView paste:nil];
            if (closes) shell_composer_close(1, 2), shell_composer_open(1, 2);
            int own = 0, other = 0, n = 0;
            for (; n < (closes ? 60 : AT_LAST) && !own; n++, usleep(4000)) {
                for (uint64_t what; (what = shell_composer_heard(1, 2));) own += what == PICTURE;
                for (uint64_t what; (what = shell_composer_heard(1, 1));) other += what == PICTURE;
            }
            shell_composer_close(1, 2);
            in_time("a picture that comes to its box", n);
            check(closes ? "a box that takes the slot of a closed one doesn't get its picture" : "a picture comes to the box it was pasted into", [NSString stringWithFormat:@"%d %d", own, other], closes ? @"0 0" : @"1 0");
        }

        // Files as the Finder has them on a pasteboard: with their names as text. None of it may get into the message as text.
        NSArray<NSURL *> *files = @[[NSURL fileURLWithPath:@"/tmp/The plan.pdf" isDirectory:NO], [NSURL fileURLWithPath:@"/tmp/pier\n2.txt" isDirectory:NO]];
        id<NSDraggingInfo> drag = (id)[Dragged new];
        NSMenuItem *paste = [[NSMenuItem alloc] initWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
        g_box.string = @"", heard_all();
        [g_board clearContents], [g_board writeObjects:files], [g_board addTypes:@[NSPasteboardTypeString] owner:nil], [g_board setString:@"The plan.pdf" forType:NSPasteboardTypeString];
        bool may = [g_box validateUserInterfaceItem:paste];
        [g_box paste:nil];
        NSString *want = [NSString stringWithFormat:@"%d /tmp/The plan.pdf|/tmp/pier\n2.txt|", FILES];
        check("files that are pasted come as paths, and not as text", [NSString stringWithFormat:@"%d %@%@", may, heard_all(), g_box.string], [@"1 " stringByAppendingString:want]);
        NSDragOperation over = [g_box draggingEntered:drag];
        [g_box draggingUpdated:drag], [g_box draggingExited:drag];
        check("files over the box are told once, and that they left", [NSString stringWithFormat:@"%lu %@", over, heard_all()], [NSString stringWithFormat:@"%lu %d %d ", NSDragOperationCopy, OVER, AWAY]);
        bool took = [g_box draggingEntered:drag] && [g_box prepareForDragOperation:drag] && [g_box performDragOperation:drag];
        [g_box concludeDragOperation:drag];
        check("files that are dropped come as paths, and not as text", [NSString stringWithFormat:@"%d %@%@", took, heard_all(), g_box.string], [NSString stringWithFormat:@"1 %d %d %@", OVER, AWAY, want]);
        check("the box lists files among what can be dropped on it", [g_box.acceptableDragTypes containsObject:NSPasteboardTypeFileURL] ? @"yes" : @"no", @"yes");
        // The same files from a page inside the app, which an agent may have written, and one that such a page only promises.
        ((Dragged *)drag).draggingSource = g_win;
        for (int promised = 0; promised < 2; promised++) {
            if (promised) [g_board clearContents], [g_board writeObjects:@[[[NSFilePromiseProvider alloc] initWithFileType:@"public.jpeg" delegate:(id)drag]]];
            over = [g_box draggingEntered:drag] | [g_box draggingUpdated:drag];
            took = [g_box prepareForDragOperation:drag] || [g_box performDragOperation:drag];
            check("a file that is dragged from inside the app isn't taken, nor told", [NSString stringWithFormat:@"%lu %d %@%@", over, took, heard_all(), g_box.string], @"0 0 ");
        }
        ((Dragged *)drag).draggingSource = nil;
        // On the rest of the chat, as AppKit finds what a drag is over. The mouse finds nothing there.
        for (int kind = 0; kind < 4; kind++) {
            [g_board clearContents];
            if (kind == 1) [g_board setString:@"words" forType:NSPasteboardTypeString]; else [g_board writeObjects:files];
            ((Dragged *)drag).draggingSource = kind == 2 ? g_win : nil, g_covered = kind == 3;
            over = [g_zone draggingEntered:drag], [g_zone draggingUpdated:drag], [g_zone draggingExited:drag];
            took = [g_zone draggingEntered:drag] && [g_zone prepareForDragOperation:drag] && [g_zone performDragOperation:drag];
            const char *names[] = { "files dropped anywhere on a chat go to its box", "words dropped beside the box do nothing", "nor does a file from inside the app", "nor do files while a dialog lies over the chat" };
            NSString *all = [NSString stringWithFormat:@"%lu %d %d %d %d %@", NSDragOperationCopy, OVER, AWAY, OVER, AWAY, want];
            check(names[kind], [NSString stringWithFormat:@"%lu %@%@", over, heard_all(), took || kind == 0 ? @"" : @"no"], kind ? @"0 no" : all);
        }
        ((Dragged *)drag).draggingSource = nil, g_covered = false;
        // Crossing from the drop zone into the box before AppKit reports exit on the zone keeps the drag alive.
        [g_board clearContents], [g_board writeObjects:files];
        took = [g_zone draggingEntered:drag] && [g_box draggingEntered:drag] && ([g_zone draggingExited:drag], [g_box prepareForDragOperation:drag]) && [g_box performDragOperation:drag];
        check("moving a drag from the drop zone onto the box keeps it alive", [NSString stringWithFormat:@"%d %@", took, heard_all()], [NSString stringWithFormat:@"1 %d %d %@", OVER, AWAY, want]);
        // A dialog comes over the box during a drag and goes again. AppKit asks the same view all along.
        [g_box draggingEntered:drag], g_covered = true, over = [g_box draggingUpdated:drag];
        NSString *behind = heard_all();
        g_covered = false, took = [g_box draggingUpdated:drag] && [g_box prepareForDragOperation:drag] && [g_box performDragOperation:drag];
        check("a dialog over the box puts out its light", [NSString stringWithFormat:@"%lu %@", over, behind], [NSString stringWithFormat:@"0 %d %d ", OVER, AWAY]);
        check("and once it is gone a file still comes as a path", [NSString stringWithFormat:@"%d %@%@", took, heard_all(), g_box.string], [NSString stringWithFormat:@"1 %d %d %@", OVER, AWAY, want]);
        // The mouse's own buttons: 3 is back and 4 forward. Their release says nothing, and the middle button stays the app's.
        for (int button = 2; button <= 4; button++) for (int up = 0; up < 2; up++) {
            CGEventRef made = CGEventCreateMouseEvent(NULL, up ? kCGEventOtherMouseUp : kCGEventOtherMouseDown, CGPointZero, (CGMouseButton)button);
            [NSApp postEvent:[NSEvent eventWithCGEvent:made] atStart:NO];
            CFRelease(made);
        }
        shell_listen();
        int passed = 0;
        for (NSEvent *e; (e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:nil inMode:NSDefaultRunLoopMode dequeue:YES]);) passed += e.type == NSEventTypeOtherMouseDown || e.type == NSEventTypeOtherMouseUp;
        uint64_t sides[] = { shell_side_next(), shell_side_next(), shell_side_next() };
        check("the mouse's back and forward buttons are told once each, and go nowhere else", [NSString stringWithFormat:@"%d %llu %llu %llu", passed, sides[0], sides[1], sides[2]], @"2 1 2 0");
        check("the mouse passes through to the chat", [g_zone hitTest:NSMakePoint(5, 5)] ? @"no" : @"yes", @"yes");
        // A mail or a photo, which its app writes once it is told where. The first drop's number is above the lowest byte. What comes of it is in
        // scripts/drop_test.sh.
        [g_board clearContents], [g_board writeObjects:@[[[NSFilePromiseProvider alloc] initWithFileType:@"public.jpeg" delegate:(id)drag]]];
        took = [g_box draggingEntered:drag] && [g_box performDragOperation:drag];
        check("a file that is only promised is taken, and told at once", [NSString stringWithFormat:@"%d %@%@", took, heard_all(), g_box.string], [NSString stringWithFormat:@"1 %d %d %d ", OVER, AWAY, PROMISED | 1 << 8]);
        // A link to a page is text, as before.
        [g_board clearContents], [g_board writeObjects:@[[NSURL URLWithString:@"https://example.com/a"]]];
        check("a web address isn't a file", [NSString stringWithFormat:@"%d", [g_box validateUserInterfaceItem:paste]], @"0");

        // A name that is about to be changed.
        g_box.string = @"Paint the pier", shell_composer_select_all(1, 1);
        check("all of a name is selected", [NSString stringWithFormat:@"%llu", shell_composer_selected(1, 1)], @"14");
        [g_board clearContents], [g_board setString:@"one\x1etwo\x1fthree\ufffc" forType:NSPasteboardTypeString];
        g_box.string = @"";
        bool dropped = [g_box readSelectionFromPasteboard:g_board type:NSPasteboardTypeString];
        check("dropped text comes without the signs that mean something to Blood", dropped ? g_box.string : @"nothing", @"onetwothree");
        while (shell_composer_heard(1, 1)) {}
        float low = shell_composer_height(1, 1);
        look(20, 1), shell_composer_looks(1, 1, NULL, 0);
        bool heard = shell_composer_heard(1, 1) == TEXT;
        check("another theme and zoom reach a half-written draft, and its height is told",
            [NSString stringWithFormat:@"ink %.0f, higher %d, told %d", ink(), shell_composer_height(1, 1) > low, heard], @"ink 1, higher 1, told 1");
        // `NSTextView.font` is the first letter's, so a draft that begins with code must not take its size from there.
        g_box.string = @"`a` b";
        uint32_t code[] = { 0, 3, 1 };
        for (int i = 0; i < 5; i++) {
            shell_composer_looks(1, 1, code, 3);
            [g_box setSelectedRange:NSMakeRange(g_box.string.length, 0)];
            [g_box insertText:@"c" replacementRange:NSMakeRange(NSNotFound, 0)];
        }
        NSFont *(^font)(NSUInteger) = ^(NSUInteger i) { return (NSFont *)[g_box.textStorage attribute:NSFontAttributeName atIndex:i effectiveRange:NULL]; };
        check("text behind code that begins a draft keeps its size and isn't code",
            [NSString stringWithFormat:@"code %.1f, text %.1f %.1f, fixed %d %d", font(0).pointSize, font(4).pointSize, font(g_box.string.length - 1).pointSize, font(0).fixedPitch, font(4).fixedPitch], @"code 18.8, text 20.0 20.0, fixed 1 0");
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 400, 300) styleMask:15 backing:NSBackingStoreBuffered defer:NO];
        NSView *red = [g_win standardWindowButton:NSWindowCloseButton], *green = [g_win standardWindowButton:NSWindowZoomButton];
        NSString *(^lights)(void) = ^{ return [NSString stringWithFormat:@"%.0f %.0f %.0f", NSMinX(red.frame), NSHeight(g_win.frame) - NSMaxY([red convertRect:red.bounds toView:nil]), NSMinX(green.frame) - NSMinX(red.frame)]; };
        NSString *own = lights(), *app = [@"14 15 " stringByAppendingString:[own componentsSeparatedByString:@" "][2]];
        shell_watch(2), shell_lights(2, 14, 15), [g_win setContentSize:NSMakeSize(700, 500)], check("the window's buttons stay where the app has them as its size changes", lights(), app);
        shell_lights(2, 0, 0), check("and go back to where macOS has them", lights(), own);
        [g_board releaseGlobally];
    }
    if (g_failed) printf("%d failed\n", g_failed);
    return g_failed ? 1 : g_late ? 75 : 0;
}
