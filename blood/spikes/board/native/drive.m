// Test only: plays a script of mouse and key events into the app from inside it, so a check doesn't take the user's
// pointer. The events are real NSEvents in the app's queue: they take the path a hand's would from there on.
//
// BOARD_DRIVE names the script, one command a line, points from the content's top left:
//   win TITLE · move X Y · down X Y · drag X Y MS · up · click X Y · ctrlclick X Y · right X Y · key CODE [CHARS]
//   wheel X Y DY [TIMES] · size W H · wait MS · say TEXT · sweep X Y0 Y1 SECONDS · frames FILE · shot NAME · ax NAME
//   press LABEL (through accessibility) · quit
#import "board.h"
#import <mach/mach.h>
#include <pthread.h>
#include <time.h>
#import <CoreGraphics/CoreGraphics.h>

typedef void (*PostPass)(void *, void *, void *, void *, uint32_t, uint32_t, float);
void blood_mac_set_post_pass(uint64_t host, PostPass fn, void *ctx);

static NSWindow *g_win;
static char g_title[64];
static double g_x, g_y;
static thread_t g_main;

enum { MAX_FRAMES = 20000 };
typedef struct { uint64_t at_ns, main_cpu_us, draw_cpu_ns; uint32_t on_main; } Frame;
static Frame g_frames[MAX_FRAMES];
static _Atomic uint32_t g_frame_count;

uint64_t board_cpu_ns(void);

static uint64_t main_cpu_us(void) {
    thread_basic_info_data_t info;
    mach_msg_type_number_t n = THREAD_BASIC_INFO_COUNT;
    if (thread_info(g_main, THREAD_BASIC_INFO, (thread_info_t)&info, &n) != KERN_SUCCESS) return 0;
    return (uint64_t)(info.user_time.seconds + info.system_time.seconds) * 1000000u
        + (uint64_t)(info.user_time.microseconds + info.system_time.microseconds);
}

// Blood calls this once for each frame it encodes, on the thread that does.
static void on_frame(void *ctx, void *d, void *b, void *t, uint32_t w, uint32_t h, float s) {
    (void)ctx, (void)d, (void)b, (void)t, (void)w, (void)h, (void)s;
    uint32_t i = g_frame_count;
    if (i >= MAX_FRAMES) return;
    g_frames[i] = (Frame){ clock_gettime_nsec_np(CLOCK_UPTIME_RAW), main_cpu_us(), board_cpu_ns(), pthread_main_np() };
    g_frame_count = i + 1;
}

static void on_main(dispatch_block_t work) { dispatch_sync(dispatch_get_main_queue(), work); }

// The user's own pointer sends events too, and AppKit doesn't count a press from here as a button held down. So a real
// move or exit between a press and its release is taken for part of the drag: say so, as that run proves nothing.
static bool g_held;
static void watch_real_pointer(void) {
    [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskMouseMoved | NSEventMaskMouseEntered | NSEventMaskMouseExited handler:^(NSEvent *e) {
        if (g_held) fprintf(stderr, "drive: SPOILED by the real pointer (event type %ld)\n", (long)e.type);
        return e;
    }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidResignKeyNotification object:nil queue:nil usingBlock:^(NSNotification *n) {
        (void)n;
        if (g_held) fprintf(stderr, "drive: SPOILED, the window lost the keyboard\n");
    }];
}

static NSPoint in_window(double x, double y) { return NSMakePoint(x, NSHeight(g_win.contentView.bounds) - y); }

static void mouse(NSEventType type, double x, double y, NSEventModifierFlags flags) {
    g_x = x;
    g_y = y;
    bool pressed = type == NSEventTypeLeftMouseDown || type == NSEventTypeLeftMouseDragged || type == NSEventTypeRightMouseDown;
    if (type == NSEventTypeLeftMouseDown || type == NSEventTypeLeftMouseUp) g_held = type == NSEventTypeLeftMouseDown;
    [NSApp postEvent:[NSEvent mouseEventWithType:type location:in_window(x, y) modifierFlags:flags
        timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil eventNumber:0
        clickCount:type == NSEventTypeMouseMoved ? 0 : 1 pressure:pressed ? 1 : 0] atStart:NO];
}

static void key(unsigned short code, NSString *chars) {
    for (int up = 0; up < 2; up++) {
        [NSApp postEvent:[NSEvent keyEventWithType:up ? NSEventTypeKeyUp : NSEventTypeKeyDown location:NSZeroPoint
            modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil
            characters:chars charactersIgnoringModifiers:chars isARepeat:NO keyCode:code] atStart:NO];
    }
}

// Test only, and private: AppKit takes a wheel event's place in its window from here, not from CGEventSetLocation.
extern void CGEventSetWindowLocation(CGEventRef e, CGPoint p);

static void wheel(double x, double y, double dy) {
    CGEventRef e = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 1, (int32_t)dy);
    enum { WINDOW_NUMBER = 51 };
    CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointer, g_win.windowNumber);
    CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointerThatCanHandleThisEvent, g_win.windowNumber);
    CGEventSetIntegerValueField(e, WINDOW_NUMBER, g_win.windowNumber);
    CGEventSetWindowLocation(e, CGPointMake(x, y));
    NSEvent *event = [NSEvent eventWithCGEvent:e];
    NSPoint at = event.locationInWindow, want = in_window(x, y);
    if (hypot(at.x - want.x, at.y - want.y) > 2) fprintf(stderr, "drive: the wheel went to %g %g, not %g %g\n", at.x, at.y, want.x, want.y);
    [NSApp postEvent:event atStart:NO];
    CFRelease(e);
}

static void write_frames(const char *path) {
    char full[1024];
    snprintf(full, sizeof full, "%s/%s", getenv("BOARD_OUT") ?: ".", path);
    FILE *f = fopen(full, "w");
    if (!f) return;
    fprintf(f, "at_ns,main_cpu_us,draw_cpu_ns,on_main\n");
    for (uint32_t i = 0; i < g_frame_count; i++) {
        fprintf(f, "%llu,%llu,%llu,%u\n", g_frames[i].at_ns, g_frames[i].main_cpu_us, g_frames[i].draw_cpu_ns, g_frames[i].on_main);
    }
    fclose(f);
}

static void run_line(const char *line) {
    char name_buf[32] = { 0 }, text_buf[256] = { 0 }, *name = name_buf, *text = text_buf;
    double a = 0, b = 0, c = 0, d = 0;
    if (sscanf(line, "%31s", name) != 1 || name[0] == '#') return;
    const char *rest = line + strspn(line, " ") + strlen(name);
    rest += strspn(rest, " ");
    snprintf(text, sizeof text_buf, "%s", rest);
    text[strcspn(text, "\n")] = 0;
    sscanf(rest, "%lf %lf %lf %lf", &a, &b, &c, &d);
    if (!strcmp(name, "wait")) { usleep((useconds_t)(a * 1000)); return; }
    if (!strcmp(name, "say")) { fprintf(stderr, "drive: %s\n", text); return; }
    if (!strcmp(name, "shot") || !strcmp(name, "ax") || !strcmp(name, "press")) {
        // Runs beside the app, so its window goes on drawing meanwhile.
        char command[1024];
        const char *out = getenv("BOARD_OUT") ?: ".";
        if (name[0] == 's') snprintf(command, sizeof command, "'%s/shot' %d '%s' '%s/%s.png' >/dev/null", out, getpid(), g_title, out, text);
        else if (name[0] == 'p') snprintf(command, sizeof command, "'%s/ax' %d press '%s' >&2 &", out, getpid(), text);
        else snprintf(command, sizeof command, "'%s/ax' %d > '%s/%s.ax'", out, getpid(), out, text);
        if (system(command) != 0) fprintf(stderr, "drive: %s %s failed\n", name, text);
        return;
    }
    if (!strcmp(name, "drag") || !strcmp(name, "sweep")) {
        // One pointer event every 120th of a second, on an absolute clock so late ones don't add up.
        bool sweep = name[0] == 's';
        double x0 = g_x, y0 = g_y, seconds = sweep ? d : c / 1000;
        int steps = (int)(seconds * 120);
        uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        for (int i = 1; i <= steps; i++) {
            double t = (double)i / steps;
            // A sweep goes there and back every two seconds, sideways a little too.
            double phase = fmod(t * seconds / 2, 1), wave = phase < 0.5 ? phase * 2 : 2 - phase * 2;
            double x = sweep ? a + 20 * sin(t * seconds * 3) : x0 + (a - x0) * t, y = sweep ? b + (c - b) * wave : y0 + (b - y0) * t;
            on_main(^{ mouse(NSEventTypeLeftMouseDragged, x, y, 0); });
            uint64_t due = start + (uint64_t)i * 8333333u, now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            if (due > now) usleep((useconds_t)((due - now) / 1000));
        }
        return;
    }
    on_main(^{
        if (!strcmp(name, "win")) {
            for (NSWindow *w in NSApp.windows) if ([w.title isEqual:@(text)]) g_win = w;
            snprintf(g_title, sizeof g_title, "%s", text);
            // The window server stops sending it the real pointer. Events posted here still arrive.
            g_win.ignoresMouseEvents = YES;
            [g_win makeKeyAndOrderFront:nil];
        } else if (!strcmp(name, "move")) mouse(NSEventTypeMouseMoved, a, b, 0);
        else if (!strcmp(name, "down")) mouse(NSEventTypeLeftMouseDown, a, b, 0);
        else if (!strcmp(name, "up")) mouse(NSEventTypeLeftMouseUp, g_x, g_y, 0);
        else if (!strcmp(name, "click") || !strcmp(name, "ctrlclick")) {
            NSEventModifierFlags flags = name[1] == 't' ? NSEventModifierFlagControl : 0;
            mouse(NSEventTypeMouseMoved, a, b, flags);
            mouse(NSEventTypeLeftMouseDown, a, b, flags);
            mouse(NSEventTypeLeftMouseUp, a, b, flags);
        } else if (!strcmp(name, "right")) {
            mouse(NSEventTypeRightMouseDown, a, b, 0);
            mouse(NSEventTypeRightMouseUp, a, b, 0);
        } else if (!strcmp(name, "key")) {
            const char *space = strchr(text, ' ');
            key((unsigned short)a, space ? @(space + 1) : @"");
        } else if (!strcmp(name, "wheel")) for (int i = 0; i < (d ? d : 1); i++) wheel(a, b, c);
        else if (!strcmp(name, "size")) [g_win setContentSize:NSMakeSize(a, b)];
        else if (!strcmp(name, "frames")) {
            if (g_frame_count) { blood_mac_set_post_pass(board_host_of(g_win), NULL, NULL); write_frames(text); g_frame_count = 0; }
            else blood_mac_set_post_pass(board_host_of(g_win), on_frame, NULL);
        } else if (!strcmp(name, "quit")) exit(0);
        else fprintf(stderr, "drive: no command %s\n", name);
    });
}

// The calling thread's own CPU time, for bench.blood.
uint64_t board_cpu_ns(void) { return clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID); }

void board_drive(void) {
    const char *path = getenv("BOARD_DRIVE");
    if (!path) return;
    g_main = mach_thread_self();
    watch_real_pointer();
    char *file = strdup(path);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
        FILE *f = fopen(file, "r");
        char line[512];
        while (f && fgets(line, sizeof line, f)) run_line(line);
        if (f) fclose(f);
        free(file);
    });
}
