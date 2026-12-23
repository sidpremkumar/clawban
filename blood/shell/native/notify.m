// The user's notifications, the number on the Dock icon and the alert sound. macOS takes notifications only from an app in a bundle:
// without one nothing here asks macOS for anything. Everything is for the main thread, macOS answers on others.
#import "shell.h"
#import <UserNotifications/UserNotifications.h>

static NSString *text_of(const uint8_t *text, size_t n) { return [[NSString alloc] initWithBytes:text length:n encoding:NSUTF8StringEncoding] ?: @""; }

// What a click brings back, until the loop takes it. The click that started the app may come before there is a loop.
static NSMutableArray<NSData *> *g_clicks;
// How the permission stands: 0 for not known, 1 not asked yet, 2 off, 3 on.
static uint64_t g_allowed;

@interface ShellNotices : NSObject <UNUserNotificationCenterDelegate>
@end
@implementation ShellNotices
// Whether it is shown at all was decided before it came here, so one that comes while the app is in front shows, too.
- (void)userNotificationCenter:(UNUserNotificationCenter *)center willPresentNotification:(UNNotification *)note
    withCompletionHandler:(void (^)(UNNotificationPresentationOptions))done {
    (void)center;
    done(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList | (note.request.content.sound ? UNNotificationPresentationOptionSound : 0));
}
- (void)userNotificationCenter:(UNUserNotificationCenter *)center didReceiveNotificationResponse:(UNNotificationResponse *)answer
    withCompletionHandler:(void (^)(void))done {
    (void)center;
    NSString *opens = answer.notification.request.content.userInfo[@"opens"];
    bool clicked = [answer.actionIdentifier isEqual:UNNotificationDefaultActionIdentifier];
    dispatch_async(dispatch_get_main_queue(), ^{
        if (clicked && [opens isKindOfClass:NSString.class] && g_clicks.count < 16) {
            [g_clicks addObject:[opens dataUsingEncoding:NSUTF8StringEncoding]];
            shell_wake();
        }
        done();
    });
}
@end

static UNUserNotificationCenter *center(void) {
    NSBundle *app = NSBundle.mainBundle;
    if (!app.bundleIdentifier || ![app.bundlePath.pathExtension isEqual:@"app"]) return nil;
    return UNUserNotificationCenter.currentNotificationCenter;
}

static void look_at_permission(void) {
    [center() getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *is) {
        UNAuthorizationStatus status = is.authorizationStatus;
        dispatch_async(dispatch_get_main_queue(), ^{
            uint64_t now = status == UNAuthorizationStatusNotDetermined ? 1 : status == UNAuthorizationStatusDenied ? 2 : 3;
            if (now != g_allowed) g_allowed = now, shell_wake();
        });
    }];
}

// Before the app runs, or the click that started it is lost.
void shell_notices_start(void) {
    static ShellNotices *hears;
    if (hears) return;
    hears = [ShellNotices new], g_clicks = [NSMutableArray new];
    center().delegate = hears;
    look_at_permission();
    // The user may have changed it in System Settings meanwhile.
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification object:nil queue:nil
        usingBlock:^(NSNotification *n) { (void)n; look_at_permission(); }];
}

uint64_t shell_notices_allowed(void) { return g_allowed; }

// macOS asks the user the first time, and only then.
static void ask(void (^then)(BOOL)) {
    UNAuthorizationOptions all = UNAuthorizationOptionAlert | UNAuthorizationOptionSound | UNAuthorizationOptionBadge;
    [center() requestAuthorizationWithOptions:all completionHandler:^(BOOL yes, NSError *why) {
        (void)why;
        look_at_permission();
        dispatch_async(dispatch_get_main_queue(), ^{ if (then) then(yes); });
    }];
}
void shell_notices_ask(void) { ask(nil); }

// The newest post of each id that waits for the user's yes: one taken back meanwhile isn't posted.
static NSMutableDictionary<NSString *, UNNotificationRequest *> *g_waiting;

// `parts` are the id, the title, the text, the group and what a click brings back, with a NUL between them. 0 without a bundle.
uint64_t shell_notice_post(const uint8_t *parts, size_t n, uint64_t sound) {
    NSArray<NSString *> *all = [text_of(parts, n) componentsSeparatedByString:@"\0"];
    if (!center() || all.count < 5) return 0;
    UNMutableNotificationContent *is = [UNMutableNotificationContent new];
    is.title = all[1], is.body = all[2], is.threadIdentifier = all[3], is.userInfo = @{ @"opens": all[4] };
    if (sound) is.sound = UNNotificationSound.defaultSound;
    UNNotificationRequest *request = [UNNotificationRequest requestWithIdentifier:all[0] content:is trigger:nil];
    if (!g_waiting) g_waiting = [NSMutableDictionary new];
    g_waiting[all[0]] = request;
    ask(^(BOOL yes) {
        if (g_waiting[request.identifier] != request) return;
        [g_waiting removeObjectForKey:request.identifier];
        if (yes) [center() addNotificationRequest:request withCompletionHandler:nil];
    });
    return 1;
}

// Takes them out of Notification Center. `ids` has a NUL between them.
void shell_notices_clear(const uint8_t *ids, size_t n) {
    NSArray<NSString *> *all = [text_of(ids, n) componentsSeparatedByString:@"\0"];
    [g_waiting removeObjectsForKeys:all];
    [center() removeDeliveredNotificationsWithIdentifiers:all];
}

// How long what the oldest click brings back is, and `shell_notice_take` gives it, once. 0 for none.
uint64_t shell_notice_next(void) { return g_clicks.firstObject.length; }
void shell_notice_take(uint8_t *text, size_t n) {
    [g_clicks.firstObject getBytes:text length:n];
    if (g_clicks.count) [g_clicks removeObjectAtIndex:0];
}

void shell_badge(uint64_t count) { NSApp.dockTile.badgeLabel = count ? [NSString stringWithFormat:@"%llu", count] : nil; }
void shell_alert_sound(void) { NSBeep(); }
void shell_come_forward(void) { [NSApp activateIgnoringOtherApps:YES]; }
