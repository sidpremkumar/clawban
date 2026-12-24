// Web addresses for the user's browser.
#import "shell.h"

// Nothing but a web address leaves this way: another scheme could start any app that asked macOS for it.
void shell_open_web(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    NSURL *to = text ? [NSURL URLWithString:text] : nil;
    if (!to.host.length || ![@[@"http", @"https"] containsObject:to.scheme.lowercaseString] || ![NSWorkspace.sharedWorkspace openURL:to]) NSBeep();
}

// Whether an app on this Mac takes such an address. It only looks.
uint64_t shell_takes(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    NSURL *to = text ? [NSURL URLWithString:text] : nil;
    return to.scheme.length && !to.isFileURL && [NSWorkspace.sharedWorkspace URLForApplicationToOpenURL:to] ? 1 : 0;
}

// An address that the settings lead to, in whichever app takes it. A file could be a program, so none is opened. 0 if no app takes
// it, 1 if it was opened, 2 if that failed.
uint64_t shell_open_app(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    NSURL *to = text ? [NSURL URLWithString:text] : nil;
    if (!to.scheme.length || to.isFileURL || ![NSWorkspace.sharedWorkspace URLForApplicationToOpenURL:to]) return 0;
    return [NSWorkspace.sharedWorkspace openURL:to] ? 1 : 2;
}

// After an app was asked, with the page it was to show or none. When it couldn't, the browser gets the page, and only when that fails too
// there is a beep. What browses and beeps comes from outside, so that a test can do it with nothing opened.
static void went(NSURL *page, BOOL ok, BOOL (^browse)(NSURL *), void (^beep)(void)) {
    if (!ok && (!page || !browse(page))) beep();
}

// For tests: 1 when the browser was asked, and 2 more when it beeped.
uint64_t shell_open_went(const uint8_t *page, size_t n, uint64_t ok, uint64_t browser) {
    __block uint64_t did = 0;
    NSString *text = [[NSString alloc] initWithBytes:page length:n encoding:NSUTF8StringEncoding];
    went(n ? [NSURL URLWithString:text] : nil, ok != 0, ^BOOL(NSURL *to) { did |= 1; return [to.absoluteString isEqualToString:text] && browser; }, ^{ did |= 2; });
    return did;
}

// Opens one of the two apps that agents run in: 1 is T3 Code, also with the page of a thread in its web app, and 2 is Rex. 1 when
// that app is on this Mac and was asked. The caller checked the page already; it is looked at again here, as this is what leaves the app.
uint64_t shell_open_in(uint64_t app, const uint8_t *page, size_t n) {
    NSString *which = app == 1 ? @"com.t3tools.t3code" : app == 2 ? @"com.superlogical.rex" : nil;
    if (!which || (app == 2 && n)) return 0;
    NSURLComponents *to = nil;
    if (n) {
        NSString *text = [[NSString alloc] initWithBytes:page length:n encoding:NSUTF8StringEncoding];
        to = text ? [NSURLComponents componentsWithString:text] : nil;
        if (![to.scheme isEqualToString:@"https"] || ![to.host isEqualToString:@"app.t3.codes"] || ![to.path hasPrefix:@"/threads/"] ||
            to.user || to.password || to.port || to.query || to.fragment || !to.URL) return 0;
    }
    NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
    NSURL *there = [workspace URLForApplicationWithBundleIdentifier:which];
    if (!there) return 0;
    NSWorkspaceOpenConfiguration *how = [NSWorkspaceOpenConfiguration configuration];
    NSURL *shown = to.URL;
    void (^done)(NSRunningApplication *, NSError *) = ^(NSRunningApplication *opened, NSError *error) {
        (void)opened;
        dispatch_async(dispatch_get_main_queue(), ^{
            went(shown, error == nil, ^BOOL(NSURL *url) { return [NSWorkspace.sharedWorkspace openURL:url]; }, ^{ NSBeep(); });
        });
    };
    if (shown) [workspace openURLs:@[shown] withApplicationAtURL:there configuration:how completionHandler:done];
    else [workspace openApplicationAtURL:there configuration:how completionHandler:done];
    return 1;
}
