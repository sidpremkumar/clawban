// Where the user left the window is where it opens the next time, whichever way the app ended. Each start is this program itself, started again, with an
// id of its own, and its window is never shown. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"

void shell_watch(uint64_t), shell_place_keep(uint64_t, double, double, uint64_t);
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

// One start: the window opens as the loop opens it, says where, and is left as `is` says. Then the app ends in the way `end`.
static int start(NSString *is, NSString *end) {
    [NSApplication sharedApplication];
    double at[] = {300, 200, 640, 400};
    uint64_t was = shell_place_kept(at, 4);
    g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, at[2], at[3]) styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskResizable | NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:YES];
    g_win.releasedWhenClosed = NO;
    [g_win center];
    shell_watch(7);
    shell_place_keep(7, at[0], at[1], was);
    printf("%s\n", was ? NSStringFromRect(g_win.frame).UTF8String : "nothing");
    fflush(stdout);
    if (is.length) [g_win setFrame:NSRectFromString(is) display:NO];
    if ([end isEqual:@"full screen"]) {
        post(NSWindowWillEnterFullScreenNotification);
        [g_win setFrame:NSMakeRect(0, 0, 700, 500) display:NO];
    }
    if ([end isEqual:@"back from it"]) {
        post(NSWindowWillEnterFullScreenNotification);
        [g_win setFrame:NSMakeRect(0, 0, 700, 500) display:NO];
        [g_win setFrame:NSRectFromString(is) display:NO];
        post(NSWindowDidExitFullScreenNotification);
    }
    if ([end isEqual:@"killed"]) kill(getpid(), SIGKILL);
    if ([end isEqual:@"at once"]) _exit(0);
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
        int n = 0;
        for (NSString *end in @[@"by itself", @"told to quit", @"at once", @"killed", @"full screen", @"back from it"]) {
            NSString *left = NSStringFromRect(NSMakeRect(NSMinX(room) + 10 + n, NSMinY(room) + 10, 500 + n, 300 + n));
            n += 7;
            starts(left, end);
            is([@"left like this, it opens like this. The app ended: " stringByAppendingString:end].UTF8String, starts(@"", @"by itself"), left);
        }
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
        [own() removePersistentDomainForName:id], [own() synchronize];

        NSArray *two = @[@(NSMakeRect(0, 0, 1000, 700)), @(NSMakeRect(1000, -200, 2000, 1300))];
        fits("what fits stays where it is", NSMakeRect(100, 50, 600, 400), two, NSMakeRect(100, 50, 600, 400));
        fits("  on the second screen too", NSMakeRect(1100, -100, 1500, 900), two, NSMakeRect(1100, -100, 1500, 900));
        fits("on two, it goes to the one with more of it", NSMakeRect(900, 0, 600, 400), two, NSMakeRect(1000, 0, 600, 400));
        fits("too large for the screen that is left, it fills that", NSMakeRect(1000, -200, 2000, 1300), @[two[0]], NSMakeRect(0, 0, 1000, 700));
        fits("without a screen it stays as it is", NSMakeRect(5, 6, 700, 500), @[], NSMakeRect(5, 6, 700, 500));
    }
    return g_failed;
}
