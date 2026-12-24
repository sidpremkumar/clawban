#import <UIKit/UIKit.h>
#if SPIKE_STOCK
#import "ios/BloodViewController.h"
#else
#import "BoardView.h"

@interface BoardController : UIViewController
@end

@implementation BoardController
- (void)loadView { self.view = [BoardView new]; }
- (void)viewDidAppear:(BOOL)animated {
    [super viewDidAppear:animated];
    // `-scroll 20` on the launch line: see scripts/measure.sh.
    double seconds = [NSUserDefaults.standardUserDefaults doubleForKey:@"scroll"];
    if (seconds > 0) dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        [(BoardView *)self.view scrollByItselfFor:seconds];
    });
}
@end
#endif

@interface SceneDelegate : UIResponder <UIWindowSceneDelegate>
@property(nonatomic) UIWindow *window;
@end

@implementation SceneDelegate
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    (void)session; (void)options;
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
#if SPIKE_STOCK
    NSURL *file = [NSFileManager.defaultManager.temporaryDirectory URLByAppendingPathComponent:@"board.snapshot"];
    self.window.rootViewController = [[BloodViewController alloc] initWithSnapshotURL:file];
#else
    self.window.rootViewController = [BoardController new];
#endif
    [self.window makeKeyAndVisible];
}
@end

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@end

@implementation AppDelegate
@end

int main(int argc, char *argv[]) {
    @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class)); }
}
