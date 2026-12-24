// Web addresses for the user's browser.
#import "shell.h"

static NSURL *address(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    return text ? [NSURL URLWithString:text] : nil;
}

// Nothing but a web address leaves this way: another scheme could start any app that asked macOS for it. A page of T3 Code's opens in its
// app, for a browser only leads there.
void shell_open_web(const uint8_t *url, size_t n) {
    NSWorkspace *space = NSWorkspace.sharedWorkspace;
    NSURL *to = address(url, n);
    NSString *host = to.host.lowercaseString;
    if (!host.length || ![@[@"http", @"https"] containsObject:to.scheme.lowercaseString]) return NSBeep();
    NSURL *app = [host isEqual:@"t3.codes"] || [host hasSuffix:@".t3.codes"] ? [space URLForApplicationWithBundleIdentifier:@"com.t3tools.t3code"] : nil;
    if (app) [space openURLs:@[to] withApplicationAtURL:app configuration:NSWorkspaceOpenConfiguration.configuration completionHandler:nil];
    else if (![space openURL:to]) NSBeep();
}

// An address that the settings lead to, in whichever app takes it. A file could be a program, so none is opened. 0 if no app takes
// it, 1 if it was opened, 2 if that failed.
uint64_t shell_open_app(const uint8_t *url, size_t n) {
    NSWorkspace *space = NSWorkspace.sharedWorkspace;
    NSURL *to = address(url, n);
    if (!to.scheme.length || to.isFileURL || ![space URLForApplicationToOpenURL:to]) return 0;
    return [space openURL:to] ? 1 : 2;
}
