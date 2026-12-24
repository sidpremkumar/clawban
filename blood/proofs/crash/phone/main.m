// The iPhone app around Blood's own view controller. Blood's library ends a call with a fault early and says so afterwards,
// and that controller then only stops drawing. So every call goes through `ran`, and a fault shows a fresh screen instead.
#import <UIKit/UIKit.h>
#import "ios/BloodViewController.h"
#import "BloodApp.h"

/// Blood's screen with UIKit's text view over the place Blood keeps free for it.
@interface Screen : BloodViewController <UITextViewDelegate>
@property(nonatomic) uint64_t handle;
@end

static UIWindow *window;
static BOOL asked(NSString *option) { return [NSProcessInfo.processInfo.arguments containsObject:option]; }
static NSData *folder(void) {
    NSURL *home = [NSFileManager.defaultManager URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:YES error:NULL];
    return [[home URLByAppendingPathComponent:asked(@"-fault-shown") ? @"Shown trial" : @"Crash trial"].path dataUsingEncoding:NSUTF8StringEncoding];
}
/// Runs one call into Blood. False when it ended in a fault, which is then being dealt with, and its answer is no use.
static BOOL ran(void (^call)(void));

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
        uint64_t handle = _handle;
        __block uint64_t length = 0;
        if (!ran(^{ length = crash_phone_draft(handle, NULL, 0); })) return;
        NSMutableData *draft = [NSMutableData dataWithLength:length];
        if (!ran(^{ crash_phone_draft(handle, draft.mutableBytes, draft.length); })) return;
        _text.text = [[NSString alloc] initWithData:draft encoding:NSUTF8StringEncoding];
        _text.hidden = NO;
    }
    CGPoint corner = self.view.subviews.firstObject.frame.origin;
    _text.frame = CGRectMake(corner.x + at[0], corner.y + at[1], at[2], at[3]);
}
- (void)textViewDidChange:(UITextView *)view {
    NSData *text = [view.text dataUsingEncoding:NSUTF8StringEncoding];
    uint64_t handle = _handle;
    if (handle) ran(^{ crash_phone_typed(handle, text.bytes, text.length); });
}

+ (void)open {
    static int screens;
    window.accessibilityIdentifier = [NSString stringWithFormat:@"Screen %d", ++screens]; // The UI tests count them.
    window.rootViewController = [[Screen alloc] initWithSnapshotURL:nil];
}

/// After too many faults the app no longer starts itself, so that it can't go round for ever.
+ (void)stay {
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"The app has stopped"
        message:@"It hit a bug several times in a row. Your text is saved." preferredStyle:UIAlertControllerStyleAlert];
    [alert addAction:[UIAlertAction actionWithTitle:@"Open the board" style:UIAlertActionStyleDefault handler:^(UIAlertAction *a) { (void)a; [Screen open]; }]];
    [window.rootViewController presentViewController:alert animated:YES completion:nil];
}
@end

static BOOL ran(void (^call)(void)) {
    static BOOL dealing;
    call();
    if (!blood_last_trap_code()) return YES;
    // `-stock` shows what Blood's controller does when left alone.
    if (asked(@"-stock")) return NO;
    // One screen for one fault, also when the old screen's last calls fail too.
    if (dealing) return NO;
    dealing = YES;
    NSData *printed = [NSData dataWithBytes:blood_last_trap_msg() length:strlen(blood_last_trap_msg())], *home = folder();
    // Not here: Blood's controller is in the middle of its call.
    // A fault in `crash_phone_stopped` itself answers false, so that the app stays closed.
    dispatch_async(dispatch_get_main_queue(), ^{
        if (crash_phone_stopped(home.bytes, home.length, printed.bytes, printed.length)) [Screen open];
        else [Screen stay];
        dealing = NO;
    });
    return NO;
}

uint64_t blood_ios_open(const uint8_t *snapshot, size_t length) {
    (void)snapshot, (void)length;
    NSData *home = folder();
    __block uint64_t handle = 0;
    if (ran(^{ handle = crash_phone_open(home.bytes, home.length); })) ((Screen *)window.rootViewController).handle = handle;
    return handle;
}
bool blood_ios_close(uint64_t handle) {
    __block bool closed = false;
    ran(^{ closed = crash_phone_close(handle); });
    return closed;
}
uint64_t blood_ios_snapshot(uint64_t handle, uint8_t *out, size_t room) { (void)handle, (void)out, (void)room; return 0; }
uint32_t blood_ios_event(uint64_t handle, uint32_t kind, uint32_t mods, int32_t a, int32_t b, uint64_t t_ns, bool reduced, const uint8_t *text, size_t length) {
    (void)text, (void)length;
    float slot[4] = { 0 }, *at = slot;
    __block uint32_t wants = 0;
    if (ran(^{ wants = crash_phone_event(handle, kind, mods, a, b, t_ns, reduced, at, 4); })) [(Screen *)window.rootViewController place:slot];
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
- (void)shown:(BOOL)shown {
    NSData *home = folder();
    ran(^{
        if (shown && asked(@"-fault-shown")) crash_phone_fault((const uint8_t *)"index", 5); // For the UI test.
        else crash_phone_shown(home.bytes, home.length, shown);
    });
}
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
