// AppKit's turns for an app without a window, a Dock icon or the keyboard.
#import <AppKit/AppKit.h>
#import <objc/message.h>
#import <objc/runtime.h>
#include <signal.h>
#include <stdint.h>
#include <unistd.h>

// A user who stays: the app says no each time it is asked to quit, and counts it.
@interface Stays : NSObject <NSApplicationDelegate>
@property uint64_t asked;
@end
@implementation Stays
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)app { (void)app; self.asked++; return NSTerminateCancel; }
@end
static Stays *g_stays;
void trial_stay(void) { NSApp.delegate = g_stays = [Stays new]; }
uint64_t trial_asked(void) { return g_stays.asked; }

// Into the log beside the bundle.
static void note(NSString *line) {
    NSString *log = [NSBundle.mainBundle.bundlePath.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"log"];
    [[([NSString stringWithContentsOfFile:log encoding:NSUTF8StringEncoding error:nil] ?: @"") stringByAppendingString:line] writeToFile:log atomically:YES encoding:NSUTF8StringEncoding error:nil];
}
static void die_now(NSString *when) { note(when), kill(getpid(), SIGKILL); }
// Stands in for the look after unpacking: the app ends there.
static void die(id driver, SEL ready, id reply) { (void)driver, (void)ready, (void)reply; die_now(@"killed before our look\n"); }
// The app ends during the look before unpacking, as soon as our own copy is there. The main thread is in that look then.
void trial_midway(void) {
    NSURL *caches = [NSFileManager.defaultManager URLForDirectory:NSCachesDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:NO error:nil];
    NSString *copy = [caches URLByAppendingPathComponent:[NSBundle.mainBundle.bundleIdentifier stringByAppendingString:@"/org.sparkle-project.Sparkle/Look/It.app"]].path;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
        while (access(copy.fileSystemRepresentation, F_OK) != 0) usleep(500);
        die_now(@"killed while we look\n");
    });
}
// Stands in for the notice, so that a trial shows none. The script takes this line for a failure.
static void unsaid(id driver, SEL says) { (void)driver, (void)says; note(@"a notice would have come\n"); }
// Every updater that ever looked and is still there. And one that Sparkle has started by itself before the user's look gets to it.
static NSHashTable *g_looked;
static BOOL (*g_may)(id, SEL, id, NSInteger, NSError **), (*g_start)(id, SEL, NSError **);
static BOOL noted(id driver, SEL may, id updater, NSInteger check, NSError **error) { [g_looked addObject:updater]; return g_may(driver, may, updater, check, error); }
static BOOL busy(id updater, SEL start, NSError **error) {
    BOOL well = g_start(updater, start, error);
    ((void (*)(id, SEL))objc_msgSend)(updater, NSSelectorFromString(@"checkForUpdatesInBackground"));
    return well;
}
uint64_t trial_updaters(void) { @autoreleasepool { return g_looked.allObjects.count; } }
uint64_t trial_note(void) {
    Method may = class_getInstanceMethod(NSClassFromString(@"ClawbanDriver"), NSSelectorFromString(@"updater:mayPerformUpdateCheck:error:"));
    g_looked = [NSHashTable weakObjectsHashTable];
    return may && (g_may = (void *)method_setImplementation(may, (IMP)noted));
}
uint64_t trial_busy(void) {
    Method start = class_getInstanceMethod(NSClassFromString(@"SPUUpdater"), NSSelectorFromString(@"startUpdater:"));
    return start && (g_start = (void *)method_setImplementation(start, (IMP)busy));
}
static void blind(id driver, SEL extracts, id updater, id item) { (void)driver, (void)extracts, (void)updater, (void)item; }
// 0: there is no such look to stand in for, so nothing would be shown.
static uint64_t stands_in(NSString *name, IMP with) {
    Method look = class_getInstanceMethod(NSClassFromString(@"ClawbanDriver"), NSSelectorFromString(name));
    return look && method_setImplementation(look, with) != NULL;
}
uint64_t trial_hush(void) { return stands_in(@"itMayStillGoIn", (IMP)unsaid); }
uint64_t trial_die(void) { return stands_in(@"showReadyToInstallAndRelaunch:", (IMP)die); }
uint64_t trial_blind(void) { return stands_in(@"updater:willExtractUpdate:", (IMP)blind); }

void trial_begin(void) {
    [NSApplication sharedApplication];
    NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
    [NSApp finishLaunching];
}
void trial_turn(uint64_t ms) {
    @autoreleasepool {
        NSEvent *e = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:[NSDate dateWithTimeIntervalSinceNow:ms / 1000.0] inMode:NSDefaultRunLoopMode dequeue:YES];
        if (e) [NSApp sendEvent:e];
    }
}
