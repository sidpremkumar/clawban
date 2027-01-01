// Sparkle 2, loaded from Contents/Frameworks when the app starts. The few names used are declared here rather than taken from Sparkle's
// headers, so that the package builds without a copy of Sparkle. All of it is for the main thread, which Sparkle calls back on, too.
//
// Sparkle looks at the feed's and the archive's signature, but installs an app that anyone signed. So before each install this looks at the
// unpacked app itself, by macOS, against the requirement in the running app's own Info.plist. Sparkle's silent way skips its user driver, and
// with that this check, so it stays off: nothing here turns it on, and a copy whose Info.plist doesn't forbid it has no updates at all.
// An update is looked at before it is unpacked, too, in a copy of our own.
#import <AppKit/AppKit.h>
#import <Security/Security.h>
#import <ServiceManagement/ServiceManagement.h>
#include <stdint.h>

typedef NS_ENUM(NSInteger, Choice) { ChoiceSkip, ChoiceInstall, ChoiceDismiss }; // SPUUserUpdateChoice
typedef NS_ENUM(NSInteger, Stage) { StageFound, StageDownloaded, StageInstalling }; // SPUUserUpdateStage
enum { NO_UPDATE = 1001 }; // SUNoUpdateError

@protocol Updater // SPUUpdater
- (instancetype)initWithHostBundle:(NSBundle *)host applicationBundle:(NSBundle *)app userDriver:(id)driver delegate:(id)delegate;
- (BOOL)startUpdater:(NSError **)error;
- (void)checkForUpdates;
- (void)checkForUpdatesInBackground;
- (void)resetUpdateCycle;
@property(readonly) BOOL sessionInProgress;
@property BOOL automaticallyChecksForUpdates;
@end
@protocol Item // SUAppcastItem
@property(readonly) NSString *displayVersionString, *versionString;
@end
@protocol State // SPUUserUpdateState
@property(readonly) Stage stage;
@end

// What happened, a line each, until the loop takes it.
static NSMutableArray<NSData *> *g_news;
static void tell(NSString *what, NSString *more) {
    // A line of its own each: what a server says could hold more of them.
    NSString *line = [[more componentsSeparatedByCharactersInSet:NSCharacterSet.newlineCharacterSet] componentsJoinedByString:@" "];
    [g_news addObject:[[NSString stringWithFormat:@"%@ %@", what, line] dataUsingEncoding:NSUTF8StringEncoding]];
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0] atStart:NO];
}
// The outer words are Sparkle's for everybody, and what lies below them says what was wrong.
static NSString *reason(NSError *error) {
    NSMutableArray *parts = [NSMutableArray array];
    for (NSError *at = error; at && parts.count < 6; at = at.userInfo[NSUnderlyingErrorKey]) if (at.localizedDescription) [parts addObject:at.localizedDescription];
    return [parts componentsJoinedByString:@" / "];
}

// Sparkle's folder of that name for this app. Where it keeps things isn't documented: with nothing there, or more than one, nothing is installed.
static NSURL *kept(NSString *folder) {
    NSURL *caches = [NSFileManager.defaultManager URLForDirectory:NSCachesDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:NO error:nil];
    return [caches URLByAppendingPathComponent:[NSString stringWithFormat:@"%@/org.sparkle-project.Sparkle/%@", NSBundle.mainBundle.bundleIdentifier, folder]];
}
// The one app below `root`, so many folders deep, in a folder that holds nothing else, hidden or not.
static NSURL *only_app(NSURL *root, NSUInteger depth) {
    NSFileManager *files = NSFileManager.defaultManager;
    NSURL *app = nil;
    NSUInteger found = 0, deep = 0;
    NSDirectoryEnumerator<NSURL *> *all = [files enumeratorAtURL:root includingPropertiesForKeys:nil options:NSDirectoryEnumerationSkipsPackageDescendants errorHandler:nil];
    for (NSURL *url in all) if ([url.pathExtension isEqual:@"app"]) app = url, found++, deep = all.level;
    NSNumber *is_folder = nil; // A link to one isn't.
    [app getResourceValue:&is_folder forKey:NSURLIsDirectoryKey error:nil];
    bool is_alone = found == 1 && [files contentsOfDirectoryAtPath:app.URLByDeletingLastPathComponent.path error:nil].count == 1;
    return is_alone && deep == depth && is_folder.boolValue ? app : nil;
}

// Why the app at `app` may not take the place of one that has this requirement and id, or nil.
static NSString *wrong_app(NSURL *app, NSString *wanted, NSString *id, NSString *build) {
    if (!wanted.length || !id.length) return @"this copy doesn't say who may sign its updates";
    if (!app) return @"it isn't one app and nothing else";
    SecStaticCodeRef code = NULL;
    SecRequirementRef requirement = NULL;
    OSStatus status = SecStaticCodeCreateWithPath((__bridge CFURLRef)app, kSecCSDefaultFlags, &code);
    if (status == errSecSuccess) status = SecRequirementCreateWithString((__bridge CFStringRef)wanted, kSecCSDefaultFlags, &requirement);
    SecCSFlags flags = kSecCSCheckAllArchitectures | kSecCSCheckNestedCode | kSecCSStrictValidate | kSecCSRestrictSymlinks;
    if (status == errSecSuccess) status = SecStaticCodeCheckValidity(code, flags, requirement);
    if (code) CFRelease(code);
    if (requirement) CFRelease(requirement);
    if (status != errSecSuccess) return [NSString stringWithFormat:@"it isn't signed by the maker of this app (%@)", CFBridgingRelease(SecCopyErrorMessageString(status, NULL)) ?: @(status)];
    // Read only now: before, they could have been anyone's words. Not through NSBundle, which keeps what it read of a place.
    NSDictionary *info = [NSDictionary dictionaryWithContentsOfURL:[app URLByAppendingPathComponent:@"Contents/Info.plist"] error:nil];
    if (![info[@"CFBundleIdentifier"] isEqual:id]) return @"it is another app";
    if (![info[@"CFBundleVersion"] isEqual:build]) return @"it isn't the build that was offered";
    return nil;
}

// How an archive is unpacked for our look. The window stands still for so long, at most: ten seconds are thirty times what an app like ours takes. Ours has
// 30 MB. A test has others.
static NSString *g_box = @"/usr/bin/sandbox-exec";
static uint64_t g_most = 500 << 20;
static double g_seconds = 10;
static uint64_t size_of(NSURL *folder) {
    uint64_t sum = 0;
    NSNumber *size = nil;
    for (NSURL *url in [NSFileManager.defaultManager enumeratorAtURL:folder includingPropertiesForKeys:@[NSURLTotalFileAllocatedSizeKey] options:0 errorHandler:nil])
        if ([url getResourceValue:&size forKey:NSURLTotalFileAllocatedSizeKey error:nil]) sum += size.unsignedLongLongValue;
    return sum;
}
// Why the one archive in `downloads` may not be unpacked, or nil. A copy of ours is unpacked in `at` for that, the way Sparkle does it, by a program that
// can write nowhere else.
static NSString *wrong_archive(NSURL *downloads, NSURL *at, NSString *wanted, NSString *id, NSString *build) {
    NSFileManager *files = NSFileManager.defaultManager;
    NSMutableArray<NSURL *> *found = [NSMutableArray array];
    for (NSURL *url in [files enumeratorAtURL:downloads includingPropertiesForKeys:nil options:0 errorHandler:nil]) if (!url.hasDirectoryPath) [found addObject:url];
    // Only a zip, which is what ours is. Sparkle goes by the name's end, too.
    NSFileHandle *archive = found.count == 1 && [found[0].pathExtension isEqual:@"zip"] ? [NSFileHandle fileHandleForReadingAtPath:found[0].path] : nil;
    char given[PATH_MAX], real[PATH_MAX];
    [files removeItemAtURL:at error:nil];
    if (!archive || ![files createDirectoryAtURL:at withIntermediateDirectories:YES attributes:@{ NSFilePosixPermissions: @0700 } error:nil] || ![at getFileSystemRepresentation:given maxLength:sizeof given] || !realpath(given, real)) return @"the download isn't where it can be looked at";
    NSTask *unpack = [NSTask new];
    dispatch_semaphore_t over = dispatch_semaphore_create(0);
    unpack.executableURL = [NSURL fileURLWithPath:g_box];
    unpack.arguments = @[@"-D", [NSString stringWithFormat:@"AT=%s", real], @"-p", @"(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (subpath (param \"AT\")))", @"/usr/bin/ditto", @"-x", @"-k", @"-", @(real)];
    unpack.standardInput = archive, unpack.standardOutput = unpack.standardError = NSFileHandle.fileHandleWithNullDevice;
    unpack.terminationHandler = ^(NSTask *it) { (void)it; dispatch_semaphore_signal(over); };
    // Not `waitUntilExit`: that lets the window go on in the middle of Sparkle's call.
    bool ran = [unpack launchAndReturnError:nil], ended = !ran, fits = true;
    for (NSDate *until = [NSDate dateWithTimeIntervalSinceNow:g_seconds]; !ended && fits && until.timeIntervalSinceNow > 0; fits = size_of(at) <= g_most) ended = !dispatch_semaphore_wait(over, dispatch_time(DISPATCH_TIME_NOW, 50 * NSEC_PER_MSEC));
    bool well = ran && ended && fits && unpack.terminationStatus == 0;
    // It is gone before its folder goes. One that can't even be killed keeps that, and the next look or start removes it.
    if (!ended) kill(unpack.processIdentifier, SIGKILL), ended = !dispatch_semaphore_wait(over, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC));
    NSString *why = well ? wrong_app(only_app(at, 1), wanted, id, build) : @"the download can't be unpacked to be looked at";
    if (ended) [files removeItemAtURL:at error:nil];
    return why;
}

// Whether Sparkle's installer for this app runs: for the user, or for the whole Mac where only an administrator may write.
static bool installer_runs(void) {
    NSString *name = [NSBundle.mainBundle.bundleIdentifier stringByAppendingString:@"-sparkle-updater"];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    NSDictionary *one = CFBridgingRelease(SMJobCopyDictionary(kSMDomainUserLaunchd, (__bridge CFStringRef)name)), *all = CFBridgingRelease(SMJobCopyDictionary(kSMDomainSystemLaunchd, (__bridge CFStringRef)name));
#pragma clang diagnostic pop
    return one[@"PID"] || all[@"PID"];
}

@interface ClawbanDriver : NSObject // SPUUserDriver, and SPUUpdaterDelegate
@property NSString *feed;
// The build that is on its way, and what waits for a word: to fetch it, and to install it. The word to install can be taken back until the app quits.
@property NSString *build, *name;
@property (copy) void (^fetch)(Choice), (^install)(Choice);
@property uint64_t expects, has;
// The feed is another one since the last look began: what that finds is of the old one. And somebody asked while Sparkle was busy: one look follows.
@property bool moved, wanted;
// The archive was refused, so what Sparkle says of it after that is no news. And the installer was told to let go of what it has unpacked.
@property bool refused, let_go;
// While this looks once more: what found one before, with its updater. They hold that one until this look has an answer.
@property ClawbanDriver *before;
@property id<Updater> holds;
@end
static ClawbanDriver *g_driver;
static id<Updater> g_updater;
static void look(id<Updater> updater);
@implementation ClawbanDriver
// Of macOS's, so it stays when the app is gone.
- (void)itMayStillGoIn {
    CFUserNotificationDisplayNotice(0, kCFUserNotificationCautionAlertLevel, NULL, NULL, NULL, CFSTR("Look at Clawban's version"), CFSTR("Clawban let go of an update, but that may still go in. Open Clawban again and look at Settings, Updates. If the version isn't the one you had, download Clawban anew from github.com/sidpremkumar/clawban/releases."), NULL);
}
- (NSString *)feedURLStringForUpdater:(id)updater { (void)updater; return self.feed; }
- (void)showUpdatePermissionRequest:(id)request reply:(void (^)(id))reply {
    (void)request;
    id no = [NSClassFromString(@"SUUpdatePermissionResponse") alloc];
    SEL with = NSSelectorFromString(@"initWithAutomaticUpdateChecks:sendSystemProfile:");
    reply(((id (*)(id, SEL, BOOL, BOOL))[no methodForSelector:with])(no, with, NO, NO));
}
- (void)showUserInitiatedUpdateCheckWithCancellation:(void (^)(void))cancel { (void)cancel; tell(@"checking", @""); }
- (void)showUpdateFoundWithAppcastItem:(id<Item>)item state:(id<State>)state reply:(void (^)(Choice))reply {
    [self forget];
    // One that waits already goes in when the app quits, also after a dismiss.
    if (self.moved && state.stage == StageInstalling) return self.let_go = true, reply(ChoiceSkip);
    if (self.moved) return reply(ChoiceDismiss);
    self.wanted = false;
    self.build = item.versionString, self.name = item.displayVersionString;
    // One that waits already, from before this app was started: it is looked at like any other.
    if (state.stage == StageInstalling) return [self showReadyToInstallAndRelaunch:reply];
    self.fetch = reply;
    tell(@"found", self.name);
}
// The feed was read, so what it had before counts no more. A look that nobody answers keeps its updater, so that one is told. Then it goes.
- (void)forget {
    void (^found)(Choice) = self.before.fetch;
    self.before = nil, self.holds = nil;
    if (found) found(ChoiceDismiss);
}
- (void)showUpdateReleaseNotesWithDownloadData:(id)data { (void)data; }
- (void)showUpdateReleaseNotesFailedToDownloadWithError:(NSError *)error { (void)error; }
- (void)showUpdateNotFoundWithError:(NSError *)error acknowledgement:(void (^)(void))done { (void)error; [self forget], tell(@"none", @""), done(); }
- (void)showUpdaterError:(NSError *)error acknowledgement:(void (^)(void))done { if (!self.refused && !self.before) tell(@"refused", reason(error)); done(); }
- (void)showDownloadInitiatedWithCancellation:(void (^)(void))cancel { (void)cancel; self.expects = self.has = 0, tell(@"downloading", @"0"); }
- (void)showDownloadDidReceiveExpectedContentLength:(uint64_t)length { self.expects = length; }
- (void)showDownloadDidReceiveDataOfLength:(uint64_t)length {
    uint64_t before = self.expects ? MIN(self.has * 100 / self.expects, 100) : 0, now = self.expects ? MIN((self.has += length) * 100 / self.expects, 100) : 0;
    if (now != before) tell(@"downloading", @(now).stringValue);
}
// An earlier download that never came to its end would make this one more than one.
- (void)updater:(id)updater willDownloadUpdate:(id<Item>)item withRequest:(id)request { (void)updater, (void)item, (void)request; [NSFileManager.defaultManager removeItemAtURL:kept(@"PersistentDownloads") error:nil]; }
// An update is looked at before it is unpacked. Without its archive Sparkle gives up.
- (void)updater:(id)updater willExtractUpdate:(id<Item>)item {
    (void)updater;
    NSBundle *own = NSBundle.mainBundle;
    NSURL *downloads = kept(@"PersistentDownloads");
    NSString *why = wrong_archive(downloads, kept(@"Look"), [own objectForInfoDictionaryKey:@"ClawbanUpdateRequirement"], own.bundleIdentifier, item.versionString);
    self.refused = why != nil;
    if (why) [NSFileManager.defaultManager removeItemAtURL:downloads error:nil], tell(@"refused", why);
}
- (void)showDownloadDidStartExtractingUpdate { if (!self.refused) tell(@"unpacking", @""); }
- (void)showExtractionReceivedProgress:(double)progress { (void)progress; }
- (void)showReadyToInstallAndRelaunch:(void (^)(Choice))reply {
    NSBundle *own = NSBundle.mainBundle;
    NSString *why = wrong_app(only_app(kept(@"Installation"), 3), [own objectForInfoDictionaryKey:@"ClawbanUpdateRequirement"], own.bundleIdentifier, self.build);
    self.let_go = why != nil;
    if (!why) return self.install = reply, tell(@"ready", self.build);
    // Skip, not dismiss: Sparkle still installs a dismissed update when the app quits.
    tell(@"refused", why), reply(ChoiceSkip);
}
- (void)showInstallingUpdateWithApplicationTerminated:(BOOL)ended retryTerminatingApplication:(void (^)(void))again { (void)ended, (void)again; }
- (void)showUpdateInstalledAndRelaunched:(BOOL)relaunched acknowledgement:(void (^)(void))done { (void)relaunched; done(); }
- (void)dismissUpdateInstallation { self.fetch = self.install = nil; }
- (BOOL)updater:(id)updater mayPerformUpdateCheck:(NSInteger)check error:(NSError **)error { (void)updater, (void)check, (void)error; self.moved = false; return YES; }
// Every look ends here, also one of Sparkle's own that found nothing or failed: only this delegate hears of those.
- (void)updater:(id<Updater>)updater didFinishUpdateCycleForUpdateCheck:(NSInteger)check error:(NSError *)error {
    (void)check;
    if (self != g_driver) return; // Another has taken its place.
    self.refused = false;
    self.fetch = self.install = nil;
    // Sparkle writes down a leftover that is let go as skipped by the user, and never names it by itself again. Nobody can skip one here.
    for (NSString *key in @[@"SUSkippedVersion", @"SUSkippedMajorVersion", @"SUSkippedMajorSubreleaseVersion"]) [NSUserDefaults.standardUserDefaults removeObjectForKey:key];
    if (self.wanted) return look(updater);
    if (error.code == NO_UPDATE) [self forget];
    if (!self.before) return tell(@"ended", @"");
    // The feed couldn't be read: the one that was found before is there as it was. This updater goes, and its timer with it, so both are held to the end.
    ClawbanDriver *before = self.before;
    id<Updater> holds = self.holds;
    self.before = nil, self.holds = nil;
    g_driver = before, g_updater = holds;
    tell(@"found", before.name);
}
// Sparkle is busy, too, while it only finds out when to look the next time. No look ends then, but this comes.
- (void)updater:(id<Updater>)updater willScheduleUpdateCheckAfterDelay:(NSTimeInterval)delay {
    (void)delay;
    if (self.wanted) return look(updater);
    if (!self.moved) return;
    self.moved = false; // Once: this comes again after it.
    dispatch_async(dispatch_get_main_queue(), ^{ [updater resetUpdateCycle]; });
}
@end

static NSString *text_of(const uint8_t *text, size_t n) { return [[NSString alloc] initWithBytes:text length:n encoding:NSUTF8StringEncoding] ?: @""; }

// The feeds are in the app itself, under the names that they have in every Clawban.
static NSString *feed_key(bool beta) { return beta ? @"ClawbanBetaFeedURL" : @"SUFeedURL"; }

// What the user chose. A stored wish that updates go in by themselves is neither read nor changed, and Sparkle doesn't heed its own key for that
// (SUAutomaticallyUpdate) where the Info.plist says no.
static NSString *const BETA = @"ClawbanBetaUpdates";
enum { RUNS = 1, LOOKS = 2, IS_BETA = 4 };

static id<Updater> started(ClawbanDriver *driver, NSError **error) {
    NSBundle *app = NSBundle.mainBundle;
    id<Updater> updater = [(id<Updater>)[NSClassFromString(@"SPUUpdater") alloc] initWithHostBundle:app applicationBundle:app userDriver:driver delegate:driver];
    return [updater startUpdater:error] ? updater : nil;
}
// What of these is so. Without RUNS this copy can't update itself: one without Sparkle in it, without its feeds, without what it trusts, or
// one whose Info.plist doesn't forbid Sparkle's silent way.
uint64_t update_start(void) {
    NSBundle *app = NSBundle.mainBundle;
    NSUserDefaults *chosen = NSUserDefaults.standardUserDefaults;
    if (g_updater) return 0;
    for (NSString *key in @[@"SUPublicEDKey", @"ClawbanUpdateRequirement", feed_key(false), feed_key(true)]) if (![app objectForInfoDictionaryKey:key]) return 0;
    if (![[app objectForInfoDictionaryKey:@"SUAllowsAutomaticUpdates"] isEqual:@NO] || ![[app objectForInfoDictionaryKey:@"SURequireSignedFeed"] isEqual:@YES]) return 0;
    g_news = [NSMutableArray array];
    // Of a look that was cut off.
    [NSFileManager.defaultManager removeItemAtURL:kept(@"Look") error:nil];
    NSError *error = nil;
    if (![[NSBundle bundleWithURL:[app.privateFrameworksURL URLByAppendingPathComponent:@"Sparkle.framework"]] loadAndReturnError:&error]) return tell(@"refused", reason(error)), 0;
    [chosen registerDefaults:@{ @"SUEnableAutomaticChecks": @YES }];
    bool beta = [chosen boolForKey:BETA];
    g_driver = [ClawbanDriver new], g_driver.feed = [app objectForInfoDictionaryKey:feed_key(beta)];
    g_updater = started(g_driver, &error);
    if (!g_updater) return tell(@"refused", error ? reason(error) : @"Sparkle has another shape than this app knows."), 0;
    return RUNS | (g_updater.automaticallyChecksForUpdates ? LOOKS : 0) | (beta ? IS_BETA : 0);
}
// While Sparkle is busy by itself, it starts no other look, and says nothing of it.
static void look(id<Updater> updater) {
    g_driver.wanted = updater.sessionInProgress;
    if (g_driver.wanted) tell(@"busy", @""); else [updater checkForUpdates];
}
// An updater that has found one starts no other look before it has an answer, and that would let go of what it found. So another one looks at the same
// feed. It takes the place of the first when it could read that, whatever the feed says, and else the first goes on.
void update_look(void) {
    if (!g_driver.fetch) return look(g_updater);
    ClawbanDriver *next = [ClawbanDriver new];
    next.feed = g_driver.feed, next.before = g_driver, next.holds = g_updater;
    id<Updater> updater = started(next, nil);
    if (!updater) return tell(@"found", g_driver.name);
    g_driver = next, g_updater = updater;
    look(updater);
}
void update_by_itself(uint64_t on) { g_updater.automaticallyChecksForUpdates = on != 0; }
void update_fetch(void) { void (^go)(Choice) = g_driver.fetch; g_driver.fetch = nil; if (go) go(ChoiceInstall); else tell(@"gone", @""); }
// Ends the app, puts the new one in its place and opens that.
void update_install(void) { if (g_driver.install) g_driver.install(ChoiceInstall); }
// Not that one after all: also when it only waits for the app to quit.
void update_skip(void) { void (^go)(Choice) = g_driver.install; g_driver.install = nil; if (go) g_driver.let_go = true, go(ChoiceSkip); }
// Another track. What was found on the one before is let go, whether it is unpacked already or not.
void update_follow(uint64_t beta) {
    [NSUserDefaults.standardUserDefaults setBool:beta != 0 forKey:BETA];
    g_driver.feed = [NSBundle.mainBundle objectForInfoDictionaryKey:feed_key(beta)];
    g_driver.moved = true;
    update_skip();
    void (^fetch)(Choice) = g_driver.fetch;
    g_driver.fetch = nil;
    if (fetch) fetch(ChoiceDismiss);
    [g_updater resetUpdateCycle];
}

// Before the app ends: waits for the installer of what was let go, for five seconds at most. 0: it still runs, and the user is told.
uint64_t update_leave(void) {
    if (!g_driver.let_go) return 1;
    for (NSDate *until = [NSDate dateWithTimeIntervalSinceNow:5]; installer_runs();) {
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, false);
        if (until.timeIntervalSinceNow > 0) continue;
        [g_driver itMayStillGoIn];
        return 0;
    }
    return 1;
}

uint64_t update_next(void) { return g_news.firstObject.length; }
void update_take(uint8_t *text, size_t n) { [g_news.firstObject getBytes:text length:n]; if (g_news.count) [g_news removeObjectAtIndex:0]; }

// For tests: 1 when the app at this path, or the one archive in this folder, may take the place of one with that requirement, id and build, and else 0
// with the reason in `out`. A fifth part is where the archive is unpacked for that, and three more are by what, up to how many bytes and for how many seconds.
uint64_t update_accepts(const uint8_t *parts, size_t n, uint8_t *out, size_t room) {
    @autoreleasepool {
        NSArray<NSString *> *all = [text_of(parts, n) componentsSeparatedByString:@"\0"];
        NSURL *at = [NSURL fileURLWithPath:all[0]];
        if (all.count == 8) g_box = all[5], g_most = (uint64_t)all[6].longLongValue, g_seconds = all[7].doubleValue;
        NSString *why = all.count == 5 || all.count == 8 ? wrong_archive(at, [NSURL fileURLWithPath:all[4]], all[1], all[2], all[3]) : all.count == 4 ? wrong_app(at, all[1], all[2], all[3]) : @"four parts are needed";
        NSData *text = [why dataUsingEncoding:NSUTF8StringEncoding];
        [text getBytes:out length:MIN(room, text.length)];
        return why == nil;
    }
}
