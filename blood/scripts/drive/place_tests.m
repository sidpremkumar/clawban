// Where the user left the window is where it opens the next time, whichever way the app ended, including native full screen. Its window has two pictures. Each start is
// this program itself, started again, with an id of its own, and its window is never shown. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"

void shell_watch(uint64_t), shell_place_keep(uint64_t, const double *, size_t, uint64_t);
uint64_t shell_place_kept(double *, size_t);
NSRect shell_fits(NSRect, NSArray<NSValue *> *);

static NSWindow *g_win;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
bool shell_slot_typed(NSWindow *window) { (void)window; return false; }
void shell_slots_raise(NSWindow *window) { (void)window; }
void shell_to_front(void) {}

static NSUserDefaults *own(void) { return NSUserDefaults.standardUserDefaults; }
static void post(NSNotificationName name) { [NSNotificationCenter.defaultCenter postNotificationName:name object:g_win]; }

// One start: the window opens as the loop opens it, says where (and whether full screen), and is left as `is` says. Then the app ends in the way `end`.
static int start(NSString *is, NSString *end) {
    [NSApplication sharedApplication];
    double at[] = {300, 200, 640, 400};
    uint64_t was = shell_place_kept(at, 4);
    // With "shrunk", start the window smaller than `at` (as when AppKit constrains a window to a smaller primary screen) to check that shell_place_keep restores size too.
    double init_w = [end isEqual:@"shrunk"] ? 320 : at[2], init_h = [end isEqual:@"shrunk"] ? 220 : at[3];
    g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, init_w, init_h) styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskResizable | NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:YES];
    g_win.releasedWhenClosed = NO;
    [g_win center];
    shell_watch(7);
    shell_place_keep(7, at, 4, was);
    NSString *said = was == 3 ? [@"full " stringByAppendingString:NSStringFromRect(g_win.frame)]
        : was == 2 ? @"full"
        : was == 1 ? NSStringFromRect(g_win.frame) : @"nothing";
    printf("%s\n", said.UTF8String);
    fflush(stdout);
    if (is.length) [g_win setFrame:NSRectFromString(is) display:NO];
    if ([end isEqual:@"full screen"] || [end isEqual:@"full screen killed"] || [end isEqual:@"full screen at once"]) {
        post(NSWindowWillEnterFullScreenNotification);
        [g_win setFrame:NSMakeRect(0, 0, 700, 500) display:NO];
        post(NSWindowDidEnterFullScreenNotification);
    }
    if ([end isEqual:@"mid full screen"]) {
        // Transition started, never completed: windowed size stays, full screen is not yet recorded.
        post(NSWindowWillEnterFullScreenNotification);
        [g_win setFrame:NSMakeRect(0, 0, 700, 500) display:NO];
    }
    if ([end isEqual:@"failed full screen"]) {
        post(NSWindowWillEnterFullScreenNotification);
        post(@"BloodUiWindowDidFailToEnterFullScreenNotification");
        // A later resize after a failed transition must still be saved.
        [g_win setFrame:NSRectFromString(is) display:NO];
    }
    if ([end isEqual:@"back from it"]) {
        post(NSWindowWillEnterFullScreenNotification);
        [g_win setFrame:NSMakeRect(0, 0, 700, 500) display:NO];
        post(NSWindowDidEnterFullScreenNotification);
        post(NSWindowWillExitFullScreenNotification);
        [g_win setFrame:NSMakeRect(0, 0, 680, 480) display:NO];
        [g_win setFrame:NSRectFromString(is) display:NO];
        post(NSWindowDidExitFullScreenNotification);
    }
    if ([end isEqual:@"killed"] || [end isEqual:@"full screen killed"]) kill(getpid(), SIGKILL);
    if ([end isEqual:@"at once"] || [end isEqual:@"full screen at once"]) _exit(0);
    // How macOS, and Sparkle for an update, have it quit.
    if ([end isEqual:@"told to quit"]) [NSApp terminate:nil];
    return 0;
}

static NSString *starts(NSString *is, NSString *end) {
    NSTask *one = [NSTask new];
    NSPipe *says = [NSPipe pipe];
    one.executableURL = NSBundle.mainBundle.executableURL, one.arguments = @[is, end], one.standardOutput = says;
    if (![one launchAndReturnError:nil]) return @"it didn't start";
    NSData *all = [says.fileHandleForReading readDataToEndOfFile];
    [one waitUntilExit];
    return [[[NSString alloc] initWithData:all encoding:NSUTF8StringEncoding] stringByTrimmingCharactersInSet:NSCharacterSet.newlineCharacterSet];
}

static int g_failed;
static void is(const char *what, NSString *found, NSString *wanted) {
    bool ok = [found isEqual:wanted];
    printf("%s  %s\n", ok ? "ok  " : "FAIL", what);
    if (!ok) printf("        %s instead of %s\n", found.UTF8String, wanted.UTF8String), g_failed = 1;
}
static void fits(const char *what, NSRect at, NSArray *rooms, NSRect wanted) { is(what, NSStringFromRect(shell_fits(at, rooms)), NSStringFromRect(wanted)); }

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc == 3) return start(@(argv[1]), @(argv[2]));
        NSString *id = NSBundle.mainBundle.bundleIdentifier;
        if (![id hasPrefix:@"dev.clawban.blood."]) return printf("FAIL  this program has the id %s\n", id.UTF8String ?: "of none"), 1;
        [own() removePersistentDomainForName:id];
        is("the first start knows no place", starts(@"", @"by itself"), @"nothing");
        is("  and opening alone keeps none", starts(@"", @"by itself"), @"nothing");
        NSRect room = NSScreen.screens.firstObject.visibleFrame;
        if (NSWidth(room) < 720 || NSHeight(room) < 520) return printf("FAIL  there is no screen to try it on\n"), 1;
        // Entered full screen right after first launch, with no saved windowed rect yet.
        starts(@"", @"full screen");
        is("full screen without a saved windowed rect restores full screen", starts(@"", @"by itself"), @"full");
        [own() removePersistentDomainForName:id], [own() synchronize];
        int n = 0;
        for (NSString *end in @[@"by itself", @"told to quit", @"at once", @"killed", @"mid full screen", @"back from it"]) {
            NSString *left = NSStringFromRect(NSMakeRect(NSMinX(room) + 10 + n, NSMinY(room) + 10, 500 + n, 300 + n));
            n += 7;
            starts(left, end);
            is([@"left like this, it opens like this. The app ended: " stringByAppendingString:end].UTF8String, starts(@"", @"by itself"), left);
        }
        for (NSString *end in @[@"full screen", @"full screen at once", @"full screen killed"]) {
            NSString *left = NSStringFromRect(NSMakeRect(NSMinX(room) + 10 + n, NSMinY(room) + 10, 500 + n, 300 + n));
            n += 7;
            starts(left, end);
            is([@"left in full screen, it restores both windowed rect and full screen: " stringByAppendingString:end].UTF8String,
                starts(@"", @"by itself"), [@"full " stringByAppendingString:left]);
        }
        // Failed full-screen enter clears full-screen state and does not block subsequent saves.
        NSString *after_fail = NSStringFromRect(NSMakeRect(NSMinX(room) + 25, NSMinY(room) + 25, 555, 355));
        starts(after_fail, @"failed full screen");
        is("a failed full-screen transition does not block later resizes", starts(@"", @"by itself"), after_fail);
        // If AppKit shrunk the initial window on a smaller primary screen, shell_place_keep still restores its saved size.
        is("shell_place_keep restores size as well as origin", starts(@"", @"shrunk"), after_fail);
        starts(NSStringFromRect(room), @"told to quit");
        is("as large as the screen, it is so again", starts(@"", @"by itself"), NSStringFromRect(room));
        starts(@"{{90000, 90000}, {500, 300}}", @"by itself");
        is("left on a screen that is gone, it is on one that is there", starts(@"", @"by itself"), NSStringFromRect(NSMakeRect(NSMaxX(room) - 500, NSMaxY(room) - 300, 500, 300)));
        for (NSString *bad in @[@"", @"not a place", @"{{0, 0}, {299, 300}}", @"{{0, 0}, {nan, nan}}"]) {
            [own() setObject:bad forKey:@"ClawbanWindow"], [own() synchronize];
            is([NSString stringWithFormat:@"\"%@\" is no place", bad].UTF8String, starts(@"", @"by itself"), @"nothing");
        }
        [own() setObject:@7 forKey:@"ClawbanWindow"], [own() synchronize];
        is("nor is a number", starts(@"", @"by itself"), @"nothing");
        for (NSObject *bad in @[@7, @"YES", @NO]) {
            [own() setObject:bad forKey:@"ClawbanWindowFullScreen"], [own() synchronize];
            is([NSString stringWithFormat:@"full screen \"%@\" is ignored", bad].UTF8String, starts(@"", @"by itself"), @"nothing");
        }
        [own() removePersistentDomainForName:id], [own() synchronize];

        NSArray *two = @[@(NSMakeRect(0, 0, 1000, 700)), @(NSMakeRect(1000, -200, 2000, 1300))];
        fits("what fits stays where it is", NSMakeRect(100, 50, 600, 400), two, NSMakeRect(100, 50, 600, 400));
        fits("  on the second screen too", NSMakeRect(1100, -100, 1500, 900), two, NSMakeRect(1100, -100, 1500, 900));
        fits("on two, it goes to the one with more of it", NSMakeRect(900, 0, 600, 400), two, NSMakeRect(1000, 0, 600, 400));
        fits("too large for the screen that is left, it fills that", NSMakeRect(1000, -200, 2000, 1300), @[two[0]], NSMakeRect(0, 0, 1000, 700));
        fits("without a screen it stays as it is", NSMakeRect(5, 6, 700, 500), @[], NSMakeRect(5, 6, 700, 500));

        // As Blood opens a window: its view draws with Metal and has three pictures.
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 640, 400) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:YES];
        g_win.releasedWhenClosed = NO;
        CAMetalLayer *outer = [CAMetalLayer layer], *inner = [CAMetalLayer layer];
        NSView *view = [NSView new];
        g_win.contentView.layer = outer, view.layer = inner;
        [g_win.contentView addSubview:view];
        is("Blood's window has three pictures", @(outer.maximumDrawableCount).stringValue, @"3");
        shell_watch(8);
        is("  and two once the shell has it", @(outer.maximumDrawableCount).stringValue, @"2");
        is("  also in a view inside", @(inner.maximumDrawableCount).stringValue, @"2");
    }
    return g_failed;
}
