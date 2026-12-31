// Clawban for iPhone. When Blood fails, the app goes on with a fresh screen, and after the third time within a minute only when asked to.
#import "PhoneView.h"
#import "ClawbanPhone-Swift.h"
#if DEBUG
#import <mach/mach.h>
#endif

static UIWindow *window;

@interface Window : UIWindow
@end
@implementation Window
#if DEBUG
/// Counts the fingers iOS hands to the app, and says where the last came down, for the UI tests to compare with what was pressed.
- (void)sendEvent:(UIEvent *)event {
    static int fingers;
    for (UITouch *one in event.allTouches) {
        if (one.phase != UITouchPhaseBegan) continue;
        CGPoint at = [one locationInView:self];
        self.rootViewController.view.accessibilityIdentifier = [NSString stringWithFormat:@"Fingers %d %.0f %.0f", ++fingers, at.x, at.y];
    }
    [super sendEvent:event];
}
/// How much memory the app has now, in KB, as iOS counts it: for the test that measures what a restart leaves.
- (NSString *)accessibilityValue {
    task_vm_info_data_t info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) != KERN_SUCCESS) return nil;
    return [NSString stringWithFormat:@"%llu", info.phys_footprint / 1024];
}
#endif
@end

@interface Screen : UIViewController
@end
@implementation Screen
- (void)loadView { self.view = [PhoneView new]; }
+ (void)open {
    static int screens;
    window.accessibilityIdentifier = [NSString stringWithFormat:@"Screen %d", ++screens]; // The UI tests count them.
    window.rootViewController = [Screen new];
}
@end

static NSMutableArray<NSDate *> *times;
uint32_t phoneFaults(void) { return (uint32_t)times.count; }

void phoneFailed(PhoneView *view) {
    // An older screen may fail once more on its way out.
    if (view != window.rootViewController.viewIfLoaded) return;
    times = times ?: [NSMutableArray array];
    [times addObject:NSDate.now];
    [times filterUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(NSDate *at, id bound) { (void)bound; return at.timeIntervalSinceNow > -60; }]];
    if (times.count < 3) return [Screen open];
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"Clawban has stopped" message:@"It hit a bug several times in a row."
                                                            preferredStyle:UIAlertControllerStyleAlert];
    [alert addAction:[UIAlertAction actionWithTitle:@"Open Clawban" style:UIAlertActionStyleDefault handler:^(UIAlertAction *a) { (void)a; [Screen open]; }]];
    [window.rootViewController presentViewController:alert animated:YES completion:nil];
}

@interface SceneDelegate : UIResponder <UIWindowSceneDelegate>
@end
@implementation SceneDelegate
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    (void)session, (void)options;
    window = [[Window alloc] initWithWindowScene:(UIWindowScene *)scene];
    window.overrideUserInterfaceStyle = PhoneView.looks;
    // Behind the pages as they come and go.
    window.backgroundColor = PhoneView.ground;
    MacConnection.shared.other = ^{ [Screen open]; };
    [Screen open];
    [window makeKeyAndVisible];
    [self scene:scene openURLContexts:options.URLContexts];
}
/// The code on the Mac, which iOS's camera read.
- (void)scene:(UIScene *)scene openURLContexts:(NSSet<UIOpenURLContext *> *)all {
    (void)scene;
    UIWindow *shown = window;
    NSString *link = all.anyObject.URL.absoluteString;
    // The window has to stand first.
    if (link) dispatch_async(dispatch_get_main_queue(), ^{ [MacConnection.shared asks:link over:shown.rootViewController]; });
}
@end

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@end
@implementation AppDelegate
@end

int main(int argc, char *argv[]) {
    @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class)); }
}
