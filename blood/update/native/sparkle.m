// Sparkle 2, loaded from Contents/Frameworks when the app starts. The few names used are declared here rather than taken from Sparkle's
// headers, so that the package builds without a copy of Sparkle. All of it is for the main thread, which Sparkle calls back on, too.
//
// Sparkle looks at the feed's and the archive's signature, but installs an app that anyone signed. So before each install this looks at the
// unpacked app itself, by macOS, against the requirement in the running app's own Info.plist. Sparkle's silent way skips its user driver, and
// with that this check, so it stays off: nothing here turns it on, and a copy whose Info.plist doesn't forbid it has no updates at all.
#import <AppKit/AppKit.h>
#import <Security/Security.h>
#include <stdint.h>

typedef NS_ENUM(NSInteger, Choice) { ChoiceSkip, ChoiceInstall, ChoiceDismiss }; // SPUUserUpdateChoice
typedef NS_ENUM(NSInteger, Stage) { StageFound, StageDownloaded, StageInstalling }; // SPUUserUpdateStage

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

// The app that Sparkle has unpacked, which waits in its cache. Its place isn't documented: with none there, or more than one, nobody can say
// which is meant, and nothing is installed.
static NSURL *unpacked_app(void) {
    NSFileManager *files = NSFileManager.defaultManager;
    NSURL *caches = [files URLForDirectory:NSCachesDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:NO error:nil];
    NSURL *root = [caches URLByAppendingPathComponent:[NSBundle.mainBundle.bundleIdentifier stringByAppendingString:@"/org.sparkle-project.Sparkle/Installation"]];
    NSMutableArray<NSURL *> *found = [NSMutableArray array];
    for (NSURL *url in [files enumeratorAtURL:root includingPropertiesForKeys:nil options:NSDirectoryEnumerationSkipsPackageDescendants errorHandler:nil])
        if ([url.pathExtension isEqual:@"app"]) [found addObject:url];
    return found.count == 1 ? found.firstObject : nil;
}

// Why the app at `app` may not take the place of one that has this requirement and id, or nil.
static NSString *wrong_app(NSURL *app, NSString *wanted, NSString *id, NSString *build) {
    if (!wanted.length || !id.length) return @"this copy doesn't say who may sign its updates";
    if (!app) return @"the unpacked app isn't where it can be looked at";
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

@interface ClawbanDriver : NSObject // SPUUserDriver, and SPUUpdaterDelegate
@property NSString *feed;
// The build that is on its way, and what waits for a word: to fetch it, and to install it. The word to install can be taken back until the app quits.
@property NSString *build;
@property (copy) void (^fetch)(Choice), (^install)(Choice);
@property uint64_t expects, has;
// The feed is another one since the last look began: what that finds is of the old one. And somebody asked while Sparkle was busy: one look follows.
@property bool moved, wanted;
@end
static void look(id<Updater> updater);
@implementation ClawbanDriver
- (NSString *)feedURLStringForUpdater:(id)updater { (void)updater; return self.feed; }
- (void)showUpdatePermissionRequest:(id)request reply:(void (^)(id))reply {
    (void)request;
    id no = [NSClassFromString(@"SUUpdatePermissionResponse") alloc];
    SEL with = NSSelectorFromString(@"initWithAutomaticUpdateChecks:sendSystemProfile:");
    reply(((id (*)(id, SEL, BOOL, BOOL))[no methodForSelector:with])(no, with, NO, NO));
}
- (void)showUserInitiatedUpdateCheckWithCancellation:(void (^)(void))cancel { (void)cancel; tell(@"checking", @""); }
- (void)showUpdateFoundWithAppcastItem:(id<Item>)item state:(id<State>)state reply:(void (^)(Choice))reply {
    if (self.moved) return reply(ChoiceDismiss);
    self.wanted = false;
    self.build = item.versionString;
    // One that waits already, from before this app was started: it is looked at like any other.
    if (state.stage == StageInstalling) return [self showReadyToInstallAndRelaunch:reply];
    self.fetch = reply;
    tell(@"found", item.displayVersionString);
}
- (void)showUpdateReleaseNotesWithDownloadData:(id)data { (void)data; }
- (void)showUpdateReleaseNotesFailedToDownloadWithError:(NSError *)error { (void)error; }
- (void)showUpdateNotFoundWithError:(NSError *)error acknowledgement:(void (^)(void))done { (void)error; tell(@"none", @""), done(); }
- (void)showUpdaterError:(NSError *)error acknowledgement:(void (^)(void))done { tell(@"refused", reason(error)), done(); }
- (void)showDownloadInitiatedWithCancellation:(void (^)(void))cancel { (void)cancel; self.expects = self.has = 0, tell(@"downloading", @"0"); }
- (void)showDownloadDidReceiveExpectedContentLength:(uint64_t)length { self.expects = length; }
- (void)showDownloadDidReceiveDataOfLength:(uint64_t)length {
    uint64_t before = self.expects ? MIN(self.has * 100 / self.expects, 100) : 0, now = self.expects ? MIN((self.has += length) * 100 / self.expects, 100) : 0;
    if (now != before) tell(@"downloading", @(now).stringValue);
}
- (void)showDownloadDidStartExtractingUpdate { tell(@"unpacking", @""); }
- (void)showExtractionReceivedProgress:(double)progress { (void)progress; }
- (void)showReadyToInstallAndRelaunch:(void (^)(Choice))reply {
    NSBundle *own = NSBundle.mainBundle;
    NSString *why = wrong_app(unpacked_app(), [own objectForInfoDictionaryKey:@"ClawbanUpdateRequirement"], own.bundleIdentifier, self.build);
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
    (void)check, (void)error;
    self.fetch = self.install = nil;
    // Sparkle writes down a leftover that is let go as skipped by the user, and never names it by itself again. Nobody can skip one here.
    for (NSString *key in @[@"SUSkippedVersion", @"SUSkippedMajorVersion", @"SUSkippedMajorSubreleaseVersion"]) [NSUserDefaults.standardUserDefaults removeObjectForKey:key];
    if (self.wanted) look(updater); else tell(@"ended", @"");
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

static ClawbanDriver *g_driver;
static id<Updater> g_updater;

static NSString *text_of(const uint8_t *text, size_t n) { return [[NSString alloc] initWithBytes:text length:n encoding:NSUTF8StringEncoding] ?: @""; }

// The feeds are in the app itself, under the names that they have in every Clawban.
static NSString *feed_key(bool beta) { return beta ? @"ClawbanBetaFeedURL" : @"SUFeedURL"; }

// What the user chose. A stored wish that updates go in by themselves is neither read nor changed, and Sparkle doesn't heed its own key for that
// (SUAutomaticallyUpdate) where the Info.plist says no.
static NSString *const BETA = @"ClawbanBetaUpdates";
enum { RUNS = 1, LOOKS = 2, IS_BETA = 4 };

// What of these is so. Without RUNS this copy can't update itself: one without Sparkle in it, without its feeds, without what it trusts, or
// one whose Info.plist doesn't forbid Sparkle's silent way.
uint64_t update_start(void) {
    NSBundle *app = NSBundle.mainBundle;
    NSUserDefaults *chosen = NSUserDefaults.standardUserDefaults;
    if (g_updater) return 0;
    for (NSString *key in @[@"SUPublicEDKey", @"ClawbanUpdateRequirement", feed_key(false), feed_key(true)]) if (![app objectForInfoDictionaryKey:key]) return 0;
    if (![[app objectForInfoDictionaryKey:@"SUAllowsAutomaticUpdates"] isEqual:@NO] || ![[app objectForInfoDictionaryKey:@"SURequireSignedFeed"] isEqual:@YES]) return 0;
    g_news = [NSMutableArray array];
    NSError *error = nil;
    if (![[NSBundle bundleWithURL:[app.privateFrameworksURL URLByAppendingPathComponent:@"Sparkle.framework"]] loadAndReturnError:&error]) return tell(@"refused", reason(error)), 0;
    [chosen registerDefaults:@{ @"SUEnableAutomaticChecks": @YES }];
    bool beta = [chosen boolForKey:BETA];
    g_driver = [ClawbanDriver new], g_driver.feed = [app objectForInfoDictionaryKey:feed_key(beta)];
    id<Updater> updater = [(id<Updater>)[NSClassFromString(@"SPUUpdater") alloc] initWithHostBundle:app applicationBundle:app userDriver:g_driver delegate:g_driver];
    if (!updater) return tell(@"refused", @"Sparkle has another shape than this app knows."), 0;
    if (![updater startUpdater:&error]) return tell(@"refused", reason(error)), 0;
    g_updater = updater;
    return RUNS | (updater.automaticallyChecksForUpdates ? LOOKS : 0) | (beta ? IS_BETA : 0);
}
// While Sparkle is busy by itself, it starts no other look, and says nothing of it.
static void look(id<Updater> updater) {
    g_driver.wanted = updater.sessionInProgress;
    if (g_driver.wanted) tell(@"busy", @""); else [updater checkForUpdates];
}
void update_look(void) { look(g_updater); }
void update_by_itself(uint64_t on) { g_updater.automaticallyChecksForUpdates = on != 0; }
void update_fetch(void) { void (^go)(Choice) = g_driver.fetch; g_driver.fetch = nil; if (go) go(ChoiceInstall); else tell(@"gone", @""); }
// Ends the app, puts the new one in its place and opens that.
void update_install(void) { if (g_driver.install) g_driver.install(ChoiceInstall); }
// Not that one after all: also when it only waits for the app to quit.
void update_skip(void) { void (^go)(Choice) = g_driver.install; g_driver.install = nil; if (go) go(ChoiceSkip); }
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

uint64_t update_next(void) { return g_news.firstObject.length; }
void update_take(uint8_t *text, size_t n) { [g_news.firstObject getBytes:text length:n]; if (g_news.count) [g_news removeObjectAtIndex:0]; }

// For tests: 1 when the app at this path may take the place of one with that requirement, id and build, and else 0 with the reason in `out`.
uint64_t update_accepts(const uint8_t *parts, size_t n, uint8_t *out, size_t room) {
    @autoreleasepool {
        NSArray<NSString *> *all = [text_of(parts, n) componentsSeparatedByString:@"\0"];
        NSString *why = all.count == 4 ? wrong_app([NSURL fileURLWithPath:all[0]], all[1], all[2], all[3]) : @"four parts are needed";
        NSData *text = [why dataUsingEncoding:NSUTF8StringEncoding];
        [text getBytes:out length:MIN(room, text.length)];
        return why == nil;
    }
}
