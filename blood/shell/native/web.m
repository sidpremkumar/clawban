// Web addresses for the user's browser.
#import "shell.h"

// Nothing but a web address leaves this way: another scheme could start any app that asked macOS for it.
void shell_open_web(const uint8_t *url, size_t n) {
    NSString *text = [[NSString alloc] initWithBytes:url length:n encoding:NSUTF8StringEncoding];
    NSURL *to = text ? [NSURL URLWithString:text] : nil;
    if (!to.host.length || ![@[@"http", @"https"] containsObject:to.scheme.lowercaseString] || ![NSWorkspace.sharedWorkspace openURL:to]) NSBeep();
}
