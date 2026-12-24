// Web addresses for the user's browser.
#import "shell.h"

// Nothing but a web address leaves this way: another scheme could start any app that asked macOS for it.
void shell_open_web(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    NSURL *to = text ? [NSURL URLWithString:text] : nil;
    if (!to.host.length || ![@[@"http", @"https"] containsObject:to.scheme.lowercaseString] || ![NSWorkspace.sharedWorkspace openURL:to]) NSBeep();
}

// An address that the settings lead to, in whichever app takes it. A file could be a program, so none is opened. 0 if no app takes
// it, 1 if it was opened, 2 if that failed.
uint64_t shell_open_app(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    NSURL *to = text ? [NSURL URLWithString:text] : nil;
    if (!to.scheme.length || to.isFileURL || ![NSWorkspace.sharedWorkspace URLForApplicationToOpenURL:to]) return 0;
    return [NSWorkspace.sharedWorkspace openURL:to] ? 1 : 2;
}
