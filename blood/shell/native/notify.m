// The user's notifications, the number on the Dock icon and the alert sound. macOS takes notifications only from an app in a bundle:
// without one nothing here asks macOS for anything. Everything is for the main thread, macOS answers on others.
#import "shell.h"
#import <UserNotifications/UserNotifications.h>

static UNUserNotificationCenter *center(void) {
    NSBundle *app = NSBundle.mainBundle;
    return app.bundleIdentifier && [app.bundlePath.pathExtension isEqual:@"app"] ? UNUserNotificationCenter.currentNotificationCenter : nil;
}
static NSArray<NSString *> *parts_of(const uint8_t *text, size_t n) {
    return [[[NSString alloc] initWithBytes:text length:n encoding:NSUTF8StringEncoding] ?: @"" componentsSeparatedByString:@"\0"];
}

// What the last click brings back, until the loop takes it. The click that started the app comes before there is a loop.
static NSData *g_click;
// The newest of each id that waits for the user's yes: one taken back meanwhile isn't shown.
static NSMutableDictionary<NSString *, UNNotificationRequest *> *g_waiting;

@interface ShellNotices : NSObject <UNUserNotificationCenterDelegate>
@end
@implementation ShellNotices
// Whether it is shown was decided before it came here, so one that comes while the app is in front shows, too.
- (void)userNotificationCenter:(UNUserNotificationCenter *)c willPresentNotification:(UNNotification *)n withCompletionHandler:(void (^)(UNNotificationPresentationOptions))done {
    (void)c, (void)n;
    done(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList | UNNotificationPresentationOptionSound);
}
- (void)userNotificationCenter:(UNUserNotificationCenter *)c didReceiveNotificationResponse:(UNNotificationResponse *)answer withCompletionHandler:(void (^)(void))done {
    (void)c;
    NSString *opens = answer.notification.request.content.userInfo[@"opens"];
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([answer.actionIdentifier isEqual:UNNotificationDefaultActionIdentifier]) {
            g_click = [opens dataUsingEncoding:NSUTF8StringEncoding];
            shell_wake();
        }
        done();
    });
}
@end

uint64_t shell_notices_can_post(void) { return center() != nil; }

// Before the app runs, or the click that started it is lost.
void shell_notices_start(void) {
    static ShellNotices *hears;
    hears = [ShellNotices new], g_waiting = [NSMutableDictionary new];
    center().delegate = hears;
}

// `text` is the id, the title, the text, the group and what a click brings back. macOS asks the user the first time, and only then.
void shell_notice_post(const uint8_t *text, size_t n, uint64_t sound) {
    NSArray<NSString *> *all = parts_of(text, n);
    if (!center() || all.count < 5) return;
    UNMutableNotificationContent *is = [UNMutableNotificationContent new];
    is.title = all[1], is.body = all[2], is.threadIdentifier = all[3], is.userInfo = @{ @"opens": all[4] };
    is.sound = sound ? UNNotificationSound.defaultSound : nil;
    UNNotificationRequest *request = g_waiting[all[0]] = [UNNotificationRequest requestWithIdentifier:all[0] content:is trigger:nil];
    [center() requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound | UNAuthorizationOptionBadge completionHandler:^(BOOL yes, NSError *why) {
        (void)why;
        dispatch_async(dispatch_get_main_queue(), ^{
            if (g_waiting[request.identifier] != request) return;
            g_waiting[request.identifier] = nil;
            if (yes) [center() addNotificationRequest:request withCompletionHandler:nil];
        });
    }];
}
void shell_notices_clear(const uint8_t *ids, size_t n) {
    [g_waiting removeObjectsForKeys:parts_of(ids, n)];
    [center() removeDeliveredNotificationsWithIdentifiers:parts_of(ids, n)];
}

// How long what the click brings back is, 0 for none, and then that, once.
uint64_t shell_notice_next(void) { return g_click.length; }
void shell_notice_take(uint8_t *text, size_t n) { [g_click getBytes:text length:n], g_click = nil; }

// How macOS has it, asked by `look` and kept for the loop. A user can change it in macOS's settings at any time.
static uint64_t g_permission;
void shell_notices_look(void) {
    [center() getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings *has) {
        UNAuthorizationStatus how = has.authorizationStatus;
        uint64_t is = how == UNAuthorizationStatusAuthorized ? 1 : how == UNAuthorizationStatusProvisional ? 2 : how == UNAuthorizationStatusDenied ? 3 : how == UNAuthorizationStatusNotDetermined ? 4 : 0;
        dispatch_async(dispatch_get_main_queue(), ^{ g_permission = is, shell_wake(); });
    }];
}
uint64_t shell_notices_permission(void) { return g_permission; }
void shell_notices_ask(void) {
    [center() requestAuthorizationWithOptions:UNAuthorizationOptionAlert | UNAuthorizationOptionSound | UNAuthorizationOptionBadge completionHandler:^(BOOL yes, NSError *why) {
        (void)yes, (void)why;
        dispatch_async(dispatch_get_main_queue(), ^{ shell_notices_look(); });
    }];
}
void shell_notices_settings(void) {
    if (!center()) return;
    NSString *at = [@"x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=" stringByAppendingString:NSBundle.mainBundle.bundleIdentifier];
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:at]];
}
// How long it is, 0 for none or one that has no room.
uint64_t shell_bundle_id(uint8_t *text, size_t n) {
    NSData *is = [NSBundle.mainBundle.bundleIdentifier dataUsingEncoding:NSUTF8StringEncoding];
    if (is.length > n) return 0;
    [is getBytes:text length:is.length];
    return is.length;
}

void shell_badge(uint64_t count) { NSApp.dockTile.badgeLabel = count ? @(count).stringValue : nil; }
void shell_alert_sound(void) { NSBeep(); }
