// The iPhone app around Blood's own view controller. Blood's library ends a call with a fault early and says so afterwards,
// and that controller then only stops drawing. So every call goes through here, and a fault shows a fresh screen instead.
#import <UIKit/UIKit.h>
#import "ios/BloodViewController.h"
#import "BloodApp.h"

/// Blood's screen with UIKit's text view over the place Blood keeps free for it.
@interface Screen : BloodViewController <UITextViewDelegate>
@property(nonatomic) uint64_t handle;
@end

static UIWindow *window;
static NSData *folder(void) {
    NSURL *home = [NSFileManager.defaultManager URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:YES error:NULL];
    return [[home URLByAppendingPathComponent:@"Crash trial"].path dataUsingEncoding:NSUTF8StringEncoding];
}
static BOOL asked(NSString *option) { return [NSProcessInfo.processInfo.arguments containsObject:option]; }

@implementation Screen {
    UITextView *_text;
}
- (void)viewDidLoad {
    [super viewDidLoad];
    _text = [UITextView new];
    _text.delegate = self;
    _text.hidden = YES;
    _text.backgroundColor = UIColor.clearColor;
    _text.textColor = UIColor.blackColor;
    _text.font = [UIFont systemFontOfSize:16];
    _text.accessibilityLabel = @"Message";
    [self.view addSubview:_text];
}
- (void)place:(const float *)at {
    if (_text.hidden) {
        NSMutableData *draft = [NSMutableData dataWithLength:crash_phone_draft(_handle, NULL, 0)];
        crash_phone_draft(_handle, draft.mutableBytes, draft.length);
        _text.text = [[NSString alloc] initWithData:draft encoding:NSUTF8StringEncoding];
        _text.hidden = NO;
    }
    CGPoint corner = self.view.subviews.firstObject.frame.origin;
    _text.frame = CGRectMake(corner.x + at[0], corner.y + at[1], at[2], at[3]);
}
- (void)textViewDidChange:(UITextView *)view {
    NSData *text = [view.text dataUsingEncoding:NSUTF8StringEncoding];
    if (_handle) crash_phone_typed(_handle, text.bytes, text.length);
    [self.class look];
}

+ (void)open { window.rootViewController = [[Screen alloc] initWithSnapshotURL:nil]; }

/// After too many faults the app no longer starts itself, so that it can't go round for ever.
+ (void)stay {
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"The app has stopped"
        message:@"It hit a bug several times in a row. Your text is saved." preferredStyle:UIAlertControllerStyleAlert];
    [alert addAction:[UIAlertAction actionWithTitle:@"Open the board" style:UIAlertActionStyleDefault handler:^(UIAlertAction *a) { (void)a; [Screen open]; }]];
    [window.rootViewController presentViewController:alert animated:YES completion:nil];
}

/// Looks whether the last call into Blood ended in a fault.
+ (BOOL)look {
    if (!blood_last_trap_code()) return NO;
    // `-stock` shows what Blood's controller does when left alone.
    if (asked(@"-stock")) return YES;
    NSData *printed = [NSData dataWithBytes:blood_last_trap_msg() length:strlen(blood_last_trap_msg())], *home = folder();
    // Not here: Blood's controller is in the middle of its call.
    dispatch_async(dispatch_get_main_queue(), ^{
        if (crash_phone_stopped(home.bytes, home.length, printed.bytes, printed.length)) [Screen open];
        else [Screen stay];
    });
    return YES;
}
@end

uint64_t blood_ios_open(const uint8_t *snapshot, size_t length) {
    (void)snapshot, (void)length;
    NSData *home = folder();
    uint64_t handle = crash_phone_open(home.bytes, home.length);
    if (![Screen look]) ((Screen *)window.rootViewController).handle = handle;
    return handle;
}
bool blood_ios_close(uint64_t handle) { return crash_phone_close(handle); }
uint64_t blood_ios_snapshot(uint64_t handle, uint8_t *out, size_t room) { (void)handle, (void)out, (void)room; return 0; }
uint32_t blood_ios_event(uint64_t handle, uint32_t kind, uint32_t mods, int32_t a, int32_t b, uint64_t t_ns, bool reduced, const uint8_t *text, size_t length) {
    (void)text, (void)length;
    float slot[4] = { 0 };
    uint32_t wants = crash_phone_event(handle, kind, mods, a, b, t_ns, reduced, slot, 4);
    if (![Screen look]) [(Screen *)window.rootViewController place:slot];
    return wants;
}

@interface SceneDelegate : UIResponder <UIWindowSceneDelegate>
@end
@implementation SceneDelegate {
    BOOL _away;
}
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    (void)session, (void)options;
    window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    [Screen open];
    [window makeKeyAndVisible];
}
- (void)shown:(BOOL)shown { NSData *home = folder(); crash_phone_shown(home.bytes, home.length, shown); }
- (void)sceneDidEnterBackground:(UIScene *)scene { (void)scene; _away = YES; [self shown:NO]; }
// Also called at the start, where Blood's own opening has to find the mark of the last time as it was.
- (void)sceneWillEnterForeground:(UIScene *)scene { (void)scene; if (_away) [self shown:YES]; _away = NO; }
@end

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@end
@implementation AppDelegate
@end

int main(int argc, char *argv[]) {
    @autoreleasepool {
        if (argc == 3 && !strcmp(argv[1], "-fault")) { // For the README's table: one fault and what is left after it.
            uint64_t answer = crash_phone_fault((const uint8_t *)argv[2], strlen(argv[2]));
            printf("back with %llu, code %d: %s\n", answer, blood_last_trap_code(), blood_last_trap_msg());
            return 0;
        }
        return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class));
    }
}
