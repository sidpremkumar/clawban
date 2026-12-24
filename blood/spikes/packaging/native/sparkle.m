// Sparkle 2, loaded from Contents/Frameworks when the app starts. The few names used are declared here rather than taken
// from Sparkle's headers, so that the package builds without a copy of Sparkle.
#import "lab.h"
#import <Security/Security.h>

typedef NS_ENUM(NSInteger, Choice) { ChoiceSkip, ChoiceInstall, ChoiceDismiss }; // SPUUserUpdateChoice

@protocol Updater // SPUUpdater
- (instancetype)initWithHostBundle:(NSBundle *)host applicationBundle:(NSBundle *)app userDriver:(id)driver delegate:(id)delegate;
- (BOOL)startUpdater:(NSError **)error;
- (void)checkForUpdates;
@property(readonly) BOOL canCheckForUpdates;
@end
@protocol StandardDriver // SPUStandardUserDriver
- (instancetype)initWithHostBundle:(NSBundle *)host delegate:(id)delegate;
- (void)showUpdateFoundWithAppcastItem:(id)item state:(id)state reply:(void (^)(Choice))reply;
- (void)showUpdateNotFoundWithError:(NSError *)error acknowledgement:(void (^)(void))done;
- (void)showUpdaterError:(NSError *)error acknowledgement:(void (^)(void))done;
- (void)showReadyToInstallAndRelaunch:(void (^)(Choice))reply;
- (void)dismissUpdateInstallation;
@end
@protocol Item // SUAppcastItem
@property(readonly) NSString *displayVersionString;
@end

static NSString *reason(NSError *error) {
    NSMutableArray *parts = [NSMutableArray array];
    for (NSError *at = error; at && parts.count < 6; at = at.userInfo[NSUnderlyingErrorKey]) {
        if (at.localizedDescription) [parts addObject:at.localizedDescription];
    }
    return [parts componentsJoinedByString:@" / "];
}

/// The app Sparkle has unpacked, which waits in its cache until this one quits.
static NSURL *unpacked_app(void) {
    NSFileManager *files = NSFileManager.defaultManager;
    NSURL *caches = [files URLForDirectory:NSCachesDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:NO error:nil];
    NSURL *root = [caches URLByAppendingPathComponent:
        [NSBundle.mainBundle.bundleIdentifier stringByAppendingString:@"/org.sparkle-project.Sparkle/Installation"]];
    NSMutableArray<NSURL *> *found = [NSMutableArray array];
    NSDirectoryEnumerator *walk = [files enumeratorAtURL:root includingPropertiesForKeys:nil
                                                 options:NSDirectoryEnumerationSkipsPackageDescendants errorHandler:nil];
    for (NSURL *url in walk) if ([url.pathExtension isEqual:@"app"]) [found addObject:url];
    return found.count == 1 ? found.firstObject : nil; // None, or more than one: nobody can say which is meant.
}

/// Why the unpacked app may not be installed, or nil. With a valid Sparkle signature, Sparkle itself takes an app signed
/// by anyone, so the certificate is checked here, by macOS, against the requirement in this app's own Info.plist.
static NSString *wrong_signer(void) {
    NSString *wanted = [NSBundle.mainBundle objectForInfoDictionaryKey:@"ClawbanUpdateRequirement"];
    if (!wanted) return nil;
    NSURL *app = unpacked_app();
    if (!app) return @"can't find the unpacked app to check who signed it";
    SecStaticCodeRef code = NULL;
    SecRequirementRef requirement = NULL;
    OSStatus status = SecStaticCodeCreateWithPath((__bridge CFURLRef)app, kSecCSDefaultFlags, &code);
    if (status == 0) status = SecRequirementCreateWithString((__bridge CFStringRef)wanted, kSecCSDefaultFlags, &requirement);
    SecCSFlags flags = kSecCSCheckAllArchitectures | kSecCSCheckNestedCode | kSecCSStrictValidate;
    if (status == 0) status = SecStaticCodeCheckValidity(code, flags, requirement);
    if (code) CFRelease(code);
    if (requirement) CFRelease(requirement);
    if (status == 0) return nil;
    NSString *why = CFBridgingRelease(SecCopyErrorMessageString(status, NULL));
    return [NSString stringWithFormat:@"signed by another certificate (%@)", why ?: @(status)];
}

/// Sparkle's own windows, with one check added before an update may be installed.
@interface LabDriver : NSObject
@property id<StandardDriver> standard;
@end
@implementation LabDriver
- (BOOL)respondsToSelector:(SEL)name { return [super respondsToSelector:name] || [(id)self.standard respondsToSelector:name]; }
- (id)forwardingTargetForSelector:(SEL)name { (void)name; return self.standard; }
- (void)showUpdateFoundWithAppcastItem:(id<Item>)item state:(id)state reply:(void (^)(Choice))reply {
    LabPost([@"found " stringByAppendingString:item.displayVersionString]);
    [self.standard showUpdateFoundWithAppcastItem:item state:state reply:reply];
}
- (void)showUpdateNotFoundWithError:(NSError *)error acknowledgement:(void (^)(void))done {
    LabPost(@"up-to-date");
    [self.standard showUpdateNotFoundWithError:error acknowledgement:done];
}
- (void)showUpdaterError:(NSError *)error acknowledgement:(void (^)(void))done {
    LabPost([@"refused " stringByAppendingString:reason(error)]);
    [self.standard showUpdaterError:error acknowledgement:done];
}
- (void)showReadyToInstallAndRelaunch:(void (^)(Choice))reply {
    NSString *why = wrong_signer();
    if (!why) {
        LabPost(@"install");
        [self.standard showReadyToInstallAndRelaunch:reply];
        return;
    }
    // Skip, not dismiss: a dismissed update is still installed when the app quits.
    reply(ChoiceSkip);
    NSString *text = @"The update isn't signed by the maker of this app, so it was not installed.";
    NSError *error = [NSError errorWithDomain:@"ClawbanUpdate" code:1 userInfo:@{
        NSLocalizedDescriptionKey : text,
        NSUnderlyingErrorKey : [NSError errorWithDomain:@"ClawbanUpdate" code:2 userInfo:@{NSLocalizedDescriptionKey : why}],
    }];
    [self.standard dismissUpdateInstallation];
    [self showUpdaterError:error acknowledgement:^{}];
}
@end

@interface LabUpdater : NSObject
@property id<Updater> updater;
@property LabDriver *driver;
@property BOOL mayInstall;
@end
@implementation LabUpdater
- (void)check:(id)sender {
    (void)sender;
    if (!self.updater.canCheckForUpdates) return;
    LabPost(@"checking");
    [self.updater checkForUpdates];
}
- (void)updater:(id)updater didDownloadUpdate:(id<Item>)item {
    (void)updater;
    LabPost([@"downloaded " stringByAppendingString:item.displayVersionString]);
}
/// The lab's hands: presses the default button of whatever window Sparkle has open.
- (void)press:(NSTimer *)timer {
    (void)timer;
    NSMutableSet *names = [NSMutableSet setWithArray:@[ @"Install Update", @"Cancel Update", @"OK" ]];
    if (self.mayInstall) [names addObject:@"Install and Relaunch"];
    for (NSWindow *window in NSApp.windows) {
        if (!window.visible) continue;
        NSMutableArray<NSView *> *views = [NSMutableArray arrayWithObject:window.contentView ?: [NSView new]];
        while (views.count > 0) {
            NSView *view = views.lastObject;
            [views removeLastObject];
            [views addObjectsFromArray:view.subviews];
            NSButton *button = [view isKindOfClass:NSButton.class] ? (NSButton *)view : nil;
            if (button.enabled && [names containsObject:button.title]) {
                [button performClick:nil];
                return;
            }
        }
    }
}
@end

static LabUpdater *shared;

void lab_updater_start(uint32_t hands) {
    if (shared) return;
    NSURL *place = [NSBundle.mainBundle.privateFrameworksURL URLByAppendingPathComponent:@"Sparkle.framework"];
    NSError *error = nil;
    if (![[NSBundle bundleWithURL:place] loadAndReturnError:&error]) {
        LabPost([@"refused can't load Sparkle: " stringByAppendingString:reason(error) ?: @"it isn't in the bundle"]);
        return;
    }
    shared = [LabUpdater new];
    shared.driver = [LabDriver new];
    NSBundle *app = NSBundle.mainBundle;
    shared.driver.standard = [(id<StandardDriver>)[NSClassFromString(@"SPUStandardUserDriver") alloc] initWithHostBundle:app delegate:nil];
    shared.updater = [(id<Updater>)[NSClassFromString(@"SPUUpdater") alloc] initWithHostBundle:app applicationBundle:app
                                                                                    userDriver:shared.driver delegate:shared];
    if (![shared.updater startUpdater:&error]) {
        LabPost([@"refused can't start Sparkle: " stringByAppendingString:reason(error)]);
        return;
    }
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:@"Check for Updates…" action:@selector(check:) keyEquivalent:@""];
    item.target = shared;
    [NSApp.mainMenu.itemArray.firstObject.submenu insertItem:item atIndex:0];
    if (hands != 0) {
        shared.mayInstall = hands == 1;
        NSTimer *presses = [NSTimer timerWithTimeInterval:0.3 target:shared selector:@selector(press:) userInfo:nil repeats:YES];
        [NSRunLoop.mainRunLoop addTimer:presses forMode:NSRunLoopCommonModes];
        [NSRunLoop.mainRunLoop addTimer:presses forMode:NSModalPanelRunLoopMode];
    }
    LabPost(@"ready");
}

void lab_updater_check(void) { [shared check:nil]; }
