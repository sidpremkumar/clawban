// The last link that macOS handed over, until the loop takes it. It is anyone's word: here it is only kept.
#import "shell.h"

static NSData *g_link;

@interface ShellLinks : NSObject
@end
@implementation ShellLinks
- (void)open:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    (void)reply;
    NSData *link = [[event paramDescriptorForKeyword:keyDirectObject].stringValue dataUsingEncoding:NSUTF8StringEncoding];
    // None of ours is that long.
    if (!link.length || link.length > 2048) return;
    g_link = link;
    shell_wake();
}
@end

void shell_links_start(void) {
    static ShellLinks *links;
    if (links) return;
    links = [ShellLinks new];
    [NSAppleEventManager.sharedAppleEventManager setEventHandler:links andSelector:@selector(open:reply:) forEventClass:kInternetEventClass andEventID:kAEGetURL];
}

uint64_t shell_link_next(void) { return g_link.length; }

void shell_link_take(uint8_t *text, size_t n) {
    [g_link getBytes:text length:n];
    g_link = nil;
}
