// What the app calls in a page is no press of the user's, so the page may copy only after a real one: the steps of that test in
// shell/page_tests.blood, each with its time. When one takes longer than MOST_SECONDS, it says which, and where the main thread is, by the names of functions. The page
// tries to copy each time, and says whether it could. A private pasteboard stands in for the Mac's own, which is neither read nor written, and must stay as it was until the click. No window comes on the
// screen. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#include <execinfo.h>
#include <objc/runtime.h>
#include <pthread.h>
#include <signal.h>

uint64_t shell_page_show(uint64_t, uint32_t, const uint8_t *, size_t, uint64_t), shell_page_next(uint64_t *, size_t);
void shell_page_take(uint8_t *, size_t), shell_page_keep(uint64_t, const uint32_t *, size_t), shell_page_tell(uint64_t, uint32_t, const uint8_t *, size_t, const uint8_t *, size_t), shell_pages_command(uint64_t);

void shell_wake(void) {}
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) { (void)host, (void)slot, (void)view; }
bool shell_slot_takes(NSView *view, NSPoint at) { (void)view, (void)at; return true; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }

enum { MOST_SECONDS = 15, FRAMES = 40 };
static const char *_Atomic g_step = "begin";
static _Atomic double g_since;
static NSDate *g_began;

// On the main thread, wherever it is.
static void where(int signal) {
    (void)signal;
    void *at[FRAMES];
    int count = backtrace(at, FRAMES);
    char **names = backtrace_symbols(at, count);
    printf("FAIL copying: \"%s\" takes longer than %d s, in", g_step, MOST_SECONDS);
    // "3   WebKit   0x… function + 12": the library and the function.
    for (int i = 2; names && i < count; i++) {
        char library[64], function[160];
        if (sscanf(names[i], "%*d %63s %*s %159[^\n]", library, function) != 2) continue;
        char *plus = strstr(function, " + ");
        if (plus) *plus = 0;
        printf("%s %s: %s", i > 2 ? "," : "", library, function);
    }
    printf("\n"), fflush(stdout);
    _exit(1);
}

static void step(const char *name) { g_since = CACurrentMediaTime(), g_step = name; }

// The next thing that the page says, or "loaded". Only the three answers and our own word are ever printed.
static NSString *next(void) {
    for (NSDate *end = [NSDate dateWithTimeIntervalSinceNow:8]; end.timeIntervalSinceNow > 0; CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, true)) {
        uint64_t head[4] = {0};
        if (!shell_page_next(head, 4)) continue;
        NSMutableData *out = [NSMutableData dataWithLength:head[3]];
        shell_page_take(out.mutableBytes, out.length);
        NSString *said = [[NSString alloc] initWithData:out encoding:NSUTF8StringEncoding] ?: @"";
        if (head[0] == 1) return @"loaded";
        if (head[0] != 3) return [NSString stringWithFormat:@"event %llu", head[0]];
        return [said rangeOfString:@"^((true|false),(true|false),(true|false)|copies)$" options:NSRegularExpressionSearch].length ? said : @"something else";
    }
    return @"nothing";
}

static int g_failed;
static void expect(const char *name, NSString *want) {
    step(name);
    NSString *have = next();
    // That it is there may be told between two answers.
    if ([have isEqual:@"loaded"] && ![want isEqual:@"loaded"]) have = next();
    bool ok = [have isEqual:want];
    g_failed += !ok;
    printf("%s copying: %s%s, after %.1f s\n", ok ? "ok  " : "FAIL", name, ok ? "" : [NSString stringWithFormat:@": %@, wanted %@", have, want].UTF8String, -g_began.timeIntervalSinceNow);
}

// What is on the private pasteboard, a moment later at most.
static void holds(const char *name, NSPasteboard *board, NSString *want) {
    NSString *have = [board stringForType:NSPasteboardTypeString];
    for (NSDate *end = [NSDate dateWithTimeIntervalSinceNow:8]; want && ![have isEqual:want] && end.timeIntervalSinceNow > 0; have = [board stringForType:NSPasteboardTypeString]) CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, true);
    bool ok = want ? [have isEqual:want] : !board.types.count;
    g_failed += !ok;
    printf("%s copying: %s\n", ok ? "ok  " : "FAIL", name);
}

static void tell(const char *json) { shell_page_tell(1, 1, (const uint8_t *)"board", 5, (const uint8_t *)json, strlen(json)); }

int main(void) {
    @autoreleasepool {
        g_began = [NSDate date];
        signal(SIGUSR1, where);
        pthread_t main_thread = pthread_self();
        g_since = CACurrentMediaTime();
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            while (CACurrentMediaTime() < g_since + MOST_SECONDS) usleep(100000);
            pthread_kill(main_thread, SIGUSR1);
        });
        NSPasteboard *board = [NSPasteboard pasteboardWithUniqueName];
        for (NSString *name in @[@"generalPasteboard", @"pasteboardWithName:"])
            method_setImplementation(class_getClassMethod(NSPasteboard.class, NSSelectorFromString(name)), imp_implementationWithBlock(^(id c) { (void)c; return board; }));
        step("a window that nobody sees");
        NSWindow *window = [NSWindow new];
        step("the page is made");
        NSString *html = @"<style>p { position: fixed; inset: 0 }</style><p>x</p><script>let tries = false, copied = false; const copy = () => { tries = true; copied = false; document.execCommand('copy'); tries = false; return copied }; const may = () => webkit.messageHandlers.clawban.postMessage([navigator.userActivation.isActive, "
            "navigator.userActivation.hasBeenActive, copy()].join()); window.board = () => { may(); setTimeout(may) }; addEventListener('click', may); "
            "addEventListener('copy', e => { e.preventDefault(); e.clipboardData.setData('text/plain', tries ? 'by the page' : 'by the user'); copied = true; if (!tries) webkit.messageHandlers.clawban.postMessage('copies') })</script>";
        NSData *data = [html dataUsingEncoding:NSUTF8StringEncoding];
        WKWebView *page = (__bridge WKWebView *)(void *)shell_page_show(1, 1, data.bytes, data.length, 0);
        step("the page goes into the window");
        [window.contentView addSubview:page];
        tell("{\"cards\":7}");
        expect("what was told before it was there", @"false,false,false");
        expect("the same a moment later", @"false,false,false");
        step("\u2318 goes down and up");
        for (uint64_t down = 2; down-- > 0;) shell_pages_command(down);
        tell("{\"cards\":8}");
        expect("what is told once it is there", @"false,false,false");
        expect("the same a moment later, again", @"false,false,false");
        step("a real click");
        holds("nothing was copied without a click", board, nil);
        for (int up = 0; up < 2; up++) {
            NSEvent *event = [NSEvent mouseEventWithType:up ? NSEventTypeLeftMouseUp : NSEventTypeLeftMouseDown location:NSMakePoint(200, 200) modifierFlags:0 timestamp:0 windowNumber:0 context:nil eventNumber:1 clickCount:1 pressure:1];
            if (up) [page mouseUp:event]; else [page mouseDown:event];
        }
        expect("after a real click it may", @"true,true,true");
        holds("what the page copies then", board, @"by the page");
        // The user's own, from the menu or the keyboard.
        step("the user copies");
        [NSApp sendAction:@selector(copy:) to:page from:nil];
        expect("the user copies from it", @"copies");
        holds("and that is there", board, @"by the user");
        step("the page goes");
        shell_page_keep(1, NULL, 0);
    }
    if (g_failed) printf("%d failed\n", g_failed);
    return g_failed > 0;
}
