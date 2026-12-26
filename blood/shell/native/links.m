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

// It is let go of once it is copied.
uint64_t shell_link_next(uint8_t *text, size_t cap) {
    uint64_t n = shell_copy(g_link, text, cap);
    if (n <= cap) g_link = nil;
    return n;
}
