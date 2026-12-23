// Test only: plays a script of keys and mouse events into the app from inside it, so a check doesn't take the user's
// pointer. They are real NSEvents in the app's queue and take the path a hand's would from there on. Adapted from the
// board trial's driver.
//
// SCREEN_DRIVE names the script, one command a line, points from the content's top left:
//   type TEXT · key CODE [cmd,shift,opt,ctrl] · click X Y [COUNT] · drag X0 Y0 X1 Y1 · wheel X Y DY [TIMES] [MS APART]
//   mark TEXT · commit TEXT (what an input method calls) · size W H · wait MS · say WORDS
//   draft (prints the composer's text and selection) · clip WORDS / clip? (the pasteboard; the user's is put back at quit)
//   contrast on|off (pretends) · frames FILE (once to start, again to write) · shot NAME · ax NAME · press LABEL · hide (⌘H) · quit
#import "screen.h"
#include <pthread.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <time.h>

static NSWindow *g_win;
static uint64_t g_host;
static NSPoint g_at;
static NSArray<NSPasteboardItem *> *g_clip;

uint64_t screen_cpu_ns(void) { return clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID); }

enum { MAX_FRAMES = 40000, OURS = 74205 };
static struct { uint64_t at_ns, cpu_ns; } g_frames[MAX_FRAMES];
static uint32_t g_frame_count;
static bool g_counting;

// Blood calls this once for each frame it encodes, on the thread that does.
static void on_frame(void *ctx, void *d, void *b, void *t, uint32_t w, uint32_t h, float s) {
    (void)ctx, (void)d, (void)b, (void)t, (void)w, (void)h, (void)s;
    if (g_frame_count >= MAX_FRAMES) return;
    g_frames[g_frame_count].at_ns = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    g_frames[g_frame_count++].cpu_ns = screen_cpu_ns();
}

static void on_main(dispatch_block_t work) { dispatch_sync(dispatch_get_main_queue(), work); }

// Says so when an event came from the user, as a run with one in it proves nothing.
static void watch_for_others(void) {
    NSEventMask mask = NSEventMaskKeyDown | NSEventMaskLeftMouseDown | NSEventMaskLeftMouseDragged | NSEventMaskMouseMoved | NSEventMaskScrollWheel;
    [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^(NSEvent *e) {
        bool mouse = e.type != NSEventTypeKeyDown && e.type != NSEventTypeScrollWheel;
        // Blood sends a click on a native view on as a new event, so one at the place last clicked here is ours too.
        bool ours = mouse ? e.eventNumber == OURS || hypot(e.locationInWindow.x - g_at.x, e.locationInWindow.y - g_at.y) < 1 : CGEventGetIntegerValueField(e.CGEvent, kCGEventSourceUserData) == OURS;
        if (!ours) fprintf(stderr, "drive: SPOILED by a real event (type %ld)\n", (long)e.type);
        return e;
    }];
    [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidResignKeyNotification object:nil queue:nil usingBlock:^(NSNotification *n) {
        (void)n;
        fprintf(stderr, "drive: SPOILED, the window lost the keyboard\n");
    }];
}

// Private, test only: AppKit takes an event's place in its window from here, not from CGEventSetLocation.
extern void CGEventSetWindowLocation(CGEventRef e, CGPoint p);
enum { WINDOW_NUMBER = 51 };

static void post(CGEventRef e) {
    CGEventSetIntegerValueField(e, kCGEventSourceUserData, OURS);
    CGEventSetIntegerValueField(e, WINDOW_NUMBER, g_win.windowNumber);
    CGEventSetTimestamp(e, clock_gettime_nsec_np(CLOCK_UPTIME_RAW));
    [NSApp postEvent:[NSEvent eventWithCGEvent:e] atStart:NO];
    CFRelease(e);
}

static void key(CGKeyCode code, CGEventFlags flags, NSString *text) {
    for (int down = 1; down >= 0; down--) {
        CGEventRef e = CGEventCreateKeyboardEvent(NULL, code, down);
        CGEventSetFlags(e, flags);
        if (text) {
            unichar units[32];
            NSUInteger n = MIN(text.length, 32u);
            [text getCharacters:units range:NSMakeRange(0, n)];
            CGEventKeyboardSetUnicodeString(e, n, units);
        }
        post(e);
    }
}

static void mouse(NSEventType type, double x, double y, NSInteger clicks) {
    g_at = NSMakePoint(x, NSHeight(g_win.contentView.bounds) - y);
    [NSApp postEvent:[NSEvent mouseEventWithType:type location:g_at
        modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:g_win.windowNumber context:nil
        eventNumber:OURS clickCount:clicks pressure:type == NSEventTypeLeftMouseUp ? 0 : 1] atStart:NO];
}

static void wheel(double x, double y, double dy) {
    CGEventRef e = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 1, (int32_t)dy);
    CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointer, g_win.windowNumber);
    CGEventSetIntegerValueField(e, kCGMouseEventWindowUnderMousePointerThatCanHandleThisEvent, g_win.windowNumber);
    CGEventSetWindowLocation(e, CGPointMake(x, y));
    post(e);
}

static const char *out_dir(void) { return getenv("SCREEN_OUT") ?: "."; }

static void frames(const char *name) {
    g_counting = !g_counting;
    if (g_counting) return blood_mac_set_post_pass(g_host, on_frame, NULL);
    blood_mac_set_post_pass(g_host, NULL, NULL);
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", out_dir(), name);
    FILE *f = fopen(path, "w");
    if (!f) return;
    fprintf(f, "at_ns,cpu_ns\n");
    for (uint32_t i = 0; i < g_frame_count; i++) fprintf(f, "%llu,%llu\n", g_frames[i].at_ns, g_frames[i].cpu_ns);
    fclose(f);
    fprintf(stderr, "drive: %u frames\n", g_frame_count);
    g_frame_count = 0;
}

static void keep_clip(void) {
    if (g_clip) return;
    NSMutableArray *kept = [NSMutableArray new];
    for (NSPasteboardItem *item in NSPasteboard.generalPasteboard.pasteboardItems) {
        NSPasteboardItem *copy = [NSPasteboardItem new];
        for (NSPasteboardType type in item.types) {
            NSData *data = [item dataForType:type];
            if (data) [copy setData:data forType:type];
        }
        [kept addObject:copy];
    }
    g_clip = kept;
}

static void quit(void) {
    if (g_clip) {
        [NSPasteboard.generalPasteboard clearContents];
        if (g_clip.count) [NSPasteboard.generalPasteboard writeObjects:g_clip];
    }
    exit(0);
}

static void beside(const char *name, const char *text) {
    // Runs beside the app, so its window goes on drawing meanwhile.
    char command[2048];
    if (name[0] == 's') snprintf(command, sizeof command, "'%s/shot' %d 'Chat trial' '%s/%s.png' >/dev/null", out_dir(), getpid(), out_dir(), text);
    else if (name[0] == 'p') snprintf(command, sizeof command, "'%s/ax' %d press '%s' >&2", out_dir(), getpid(), text);
    else snprintf(command, sizeof command, "'%s/ax' %d > '%s/%s.ax'", out_dir(), getpid(), out_dir(), text);
    if (system(command) != 0) fprintf(stderr, "drive: %s %s failed\n", name, text);
}

static CGEventFlags flags_in(const char *s) {
    return (strstr(s, "cmd") ? kCGEventFlagMaskCommand : 0) | (strstr(s, "shift") ? kCGEventFlagMaskShift : 0)
        | (strstr(s, "opt") ? kCGEventFlagMaskAlternate : 0) | (strstr(s, "ctrl") ? kCGEventFlagMaskControl : 0);
}

static void run_line(char *line) {
    line[strcspn(line, "\n")] = 0;
    char *text = line + strcspn(line, " ");
    if (*text) *text++ = 0;
    const char *name = line, *words = text;
    double n[5] = { 0 };
    sscanf(text, "%lf %lf %lf %lf %lf", &n[0], &n[1], &n[2], &n[3], &n[4]);
    double a = n[0], b = n[1], c = n[2], d = n[3];
#define IS(what) (!strcmp(name, what))
    if (!*name || *name == '#') return;
    if IS("wait") { usleep((useconds_t)(a * 1000)); return; }
    if IS("say") { fprintf(stderr, "drive: %s\n", words); return; }
    if (IS("shot") || IS("ax") || IS("press")) return beside(name, words);
    if IS("type") {
        NSString *all = @(words);
        [all enumerateSubstringsInRange:NSMakeRange(0, all.length) options:NSStringEnumerationByComposedCharacterSequences
            usingBlock:^(NSString *one, NSRange r, NSRange e, BOOL *stop) {
            (void)r, (void)e, (void)stop;
            on_main(^{ key(0, 0, one); });
            usleep(8000);
        }];
        return;
    }
    if IS("wheel") {
        // On an absolute clock, so late events don't add up.
        uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        double apart = n[4] ? n[4] : 1000.0 / 120;
        for (int i = 0; i < (d ? d : 1); i++) {
            on_main(^{ wheel(a, b, c); });
            uint64_t due = start + (uint64_t)((i + 1) * apart * 1e6), now = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
            if (due > now) usleep((useconds_t)((due - now) / 1000));
        }
        return;
    }
    if IS("drag") {
        on_main(^{ mouse(NSEventTypeLeftMouseDown, a, b, 1); });
        for (int i = 1; i <= 12; i++) {
            usleep(10000);
            on_main(^{ mouse(NSEventTypeLeftMouseDragged, a + (c - a) * i / 12, b + (d - b) * i / 12, 1); });
        }
        on_main(^{ mouse(NSEventTypeLeftMouseUp, c, d, 1); });
        return;
    }
    on_main(^{
        NSTextView *draft = screen_draft();
        NSPasteboard *clip = NSPasteboard.generalPasteboard;
        if IS("key") key((CGKeyCode)a, flags_in(words), nil);
        else if IS("click") for (NSInteger i = 1; i <= (c ? c : 1); i++) {
            mouse(NSEventTypeMouseMoved, a, b, 0);
            mouse(NSEventTypeLeftMouseDown, a, b, i);
            mouse(NSEventTypeLeftMouseUp, a, b, i);
        } else if IS("mark") [draft setMarkedText:@(words) selectedRange:NSMakeRange(@(words).length, 0) replacementRange:NSMakeRange(NSNotFound, 0)];
        else if IS("commit") [draft insertText:@(words) replacementRange:NSMakeRange(NSNotFound, 0)];
        else if IS("draft") {
            NSString *shown = [draft.string stringByReplacingOccurrencesOfString:@"\n" withString:@"⏎"];
            NSRange s = draft.selectedRange;
            fprintf(stderr, "draft: \"%s\" selected \"%s\"%s\n", shown.UTF8String, [draft.string substringWithRange:s].UTF8String,
                draft.hasMarkedText ? " (being composed)" : "");
        } else if IS("clip") {
            keep_clip();
            [clip clearContents];
            [clip setString:@(words) forType:NSPasteboardTypeString];
        } else if IS("clip?") {
            fprintf(stderr, "clip: \"%s\"\n", [clip stringForType:NSPasteboardTypeString].UTF8String);
        } else if IS("size") {
            [g_win setContentSize:NSMakeSize(a, b)];
            [g_win center];
        } else if IS("contrast") screen_look_pretend(!strcmp(words, "on"));
        else if IS("frames") frames(words);
        else if IS("hide") [NSApp hide:nil];
        else if IS("quit") quit();
        else fprintf(stderr, "drive: no command %s\n", name);
    });
}

// Since the system started this program. The main loop calls the driver right after it hands over the first frame.
static double ms_since_launch(void) {
    struct kinfo_proc me;
    size_t size = sizeof me;
    int which[] = { CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid() };
    struct timeval now;
    if (sysctl(which, 4, &me, &size, NULL, 0) != 0 || gettimeofday(&now, NULL) != 0) return -1;
    struct timeval then = me.kp_proc.p_starttime;
    return (now.tv_sec - then.tv_sec) * 1e3 + (now.tv_usec - then.tv_usec) / 1e3;
}

void screen_drive(uint64_t host) {
    const char *path = getenv("SCREEN_DRIVE");
    if (!path) return;
    fprintf(stderr, "drive: first frame handed to macOS %.0f ms after launch\n", ms_since_launch());
    g_host = host;
    g_win = (__bridge NSWindow *)blood_mac_nswindow(host);
    // The window server stops sending it the real pointer. Events posted here still arrive.
    g_win.ignoresMouseEvents = YES;
    [NSApp activateIgnoringOtherApps:YES];
    [g_win makeKeyAndOrderFront:nil];
    watch_for_others();
    char *file = strdup(path);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
        FILE *f = fopen(file, "r");
        char line[1024];
        while (f && fgets(line, sizeof line, f)) run_line(line);
        if (f) fclose(f);
        free(file);
    });
}
