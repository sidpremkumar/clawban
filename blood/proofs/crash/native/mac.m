// What Blood 0.0.19 can't do on a Mac: a text view of several lines, and a second process that notices when the app ends.
#import <AppKit/AppKit.h>
#include <fcntl.h>
#include <mach-o/dyld.h>
#include <spawn.h>
#include <sys/event.h>

void *blood_mac_nswindow(uint64_t host); // Blood's Mac shell, pkg/ui/mac/ui_abi.h
extern char **environ;

// The guard. The app's standard error goes to it through a pipe, so what a fault prints is never on the disk as it is.

void crash_guard_start(const uint8_t *path, size_t length) {
    int ends[2];
    char program[4096], folder[4096], pid[16];
    uint32_t size = sizeof program;
    if (_NSGetExecutablePath(program, &size) != 0 || pipe(ends) != 0) return;
    snprintf(folder, sizeof folder, "%.*s", (int)length, (const char *)path);
    snprintf(pid, sizeof pid, "%d", getpid());
    fcntl(ends[0], F_SETFD, FD_CLOEXEC);
    fcntl(ends[1], F_SETFD, FD_CLOEXEC);
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
    posix_spawn_file_actions_adddup2(&files, ends[0], 0);
    char *const args[] = { program, "guard", folder, pid, NULL };
    if (posix_spawn(NULL, program, &files, NULL, args, environ) == 0) dup2(ends[1], 2);
    posix_spawn_file_actions_destroy(&files);
    close(ends[0]);
    close(ends[1]);
}

// The next bytes that `pid` printed, or -1 once it has ended. It waits for the process and not only for the pipe to close:
// programs the app started may still hold that.
int64_t crash_guard_next(uint64_t pid, uint8_t *out, size_t room) {
    static int queue = -1;
    static bool over;
    if (queue < 0) {
        struct kevent watch[2];
        EV_SET(&watch[0], 0, EVFILT_READ, EV_ADD, 0, 0, NULL);
        EV_SET(&watch[1], pid, EVFILT_PROC, EV_ADD, NOTE_EXIT, 0, NULL);
        fcntl(0, F_SETFL, O_NONBLOCK);
        queue = kqueue();
        over = kevent(queue, &watch[0], 1, NULL, 0, NULL) != 0 || kevent(queue, &watch[1], 1, NULL, 0, NULL) != 0;
    }
    for (;;) {
        ssize_t n = read(0, out, room);
        if (n > 0) return n;
        if (n == 0 || over) return -1;
        struct kevent came;
        if (kevent(queue, NULL, 0, &came, 1, NULL) == 1) over = came.filter == EVFILT_PROC;
    }
}

// The text view.

@interface CrashText : NSTextView
@property bool changed;
@end

@implementation CrashText
- (void)didChangeText {
    [super didChangeText];
    self.changed = true;
    // Ends Blood's wait, so that the main loop saves it.
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0
        timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
}
@end

static CrashText *g_text;

void crash_text_open(uint64_t host, const uint8_t *text, size_t length) {
    NSWindow *window = (__bridge NSWindow *)blood_mac_nswindow(host);
    if (g_text || !window) return;
    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, 100, 24)];
    scroll.drawsBackground = NO;
    scroll.hasVerticalScroller = YES;
    g_text = [[CrashText alloc] initWithFrame:scroll.bounds];
    g_text.autoresizingMask = NSViewWidthSizable;
    g_text.drawsBackground = NO;
    g_text.richText = NO;
    g_text.allowsUndo = YES;
    g_text.font = [NSFont systemFontOfSize:14];
    g_text.accessibilityLabel = @"Message";
    g_text.string = [[NSString alloc] initWithBytes:text length:length encoding:NSUTF8StringEncoding] ?: @"";
    scroll.documentView = g_text;
    [window.contentView addSubview:scroll];
    [window makeFirstResponder:g_text];
}

void crash_text_place(float x, float y, float w, float h) {
    NSScrollView *scroll = g_text.enclosingScrollView;
    NSView *content = scroll.superview;
    if (content) scroll.frame = NSMakeRect(x, content.isFlipped ? y : NSHeight(content.bounds) - y - h, w, h);
}

void crash_text_focus(void) { [g_text.window makeFirstResponder:g_text]; }

int64_t crash_text_changed(void) {
    return g_text.changed ? (int64_t)[g_text.string lengthOfBytesUsingEncoding:NSUTF8StringEncoding] : -1;
}

uint64_t crash_text_take(uint8_t *out, size_t room) {
    NSData *text = [g_text.string dataUsingEncoding:NSUTF8StringEncoding];
    if (text.length > room) return 0;
    memcpy(out, text.bytes, text.length);
    g_text.changed = false;
    return text.length;
}
