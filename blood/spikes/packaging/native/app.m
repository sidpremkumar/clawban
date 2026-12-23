// The event queue between AppKit and Blood, links, and Info.plist.
#import "lab.h"
#import <fcntl.h>
#import <sys/sysctl.h>
#import <unistd.h>

static NSMutableArray<NSData *> *queue;
static int wake[2] = {-1, -1};

static NSMutableArray<NSData *> *events(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{ queue = [NSMutableArray array]; });
    return queue;
}

NSString *LabString(const uint8_t *bytes, size_t length) {
    return [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding] ?: @"";
}

static uint64_t copy_out(NSData *data, uint8_t *out, size_t capacity) {
    size_t length = MIN(data.length, capacity);
    if (length > 0) memcpy(out, data.bytes, length);
    return length;
}

void lab_post(const uint8_t *line, size_t length) {
    if (length == 0) return;
    @synchronized(events()) { [events() addObject:[NSData dataWithBytes:line length:length]]; }
    if (wake[1] >= 0) (void)write(wake[1], "x", 1);
}

void LabPost(NSString *line) {
    // One event is one line, whatever an error message has in it.
    NSArray *lines = [line componentsSeparatedByCharactersInSet:NSCharacterSet.newlineCharacterSet];
    NSData *data = [[lines componentsJoinedByString:@" "] dataUsingEncoding:NSUTF8StringEncoding];
    lab_post(data.bytes, data.length);
}

uint64_t lab_next(uint8_t *out, size_t capacity) {
    @autoreleasepool {
        @synchronized(events()) {
            NSData *first = events().firstObject;
            if (first) {
                [events() removeObjectAtIndex:0];
                return copy_out(first, out, capacity);
            }
            char drained[64];
            while (wake[0] >= 0 && read(wake[0], drained, sizeof drained) > 0) {}
            return 0;
        }
    }
}

uint64_t lab_info(const uint8_t *key, size_t key_length, uint8_t *out, size_t capacity) {
    @autoreleasepool {
        id value = [NSBundle.mainBundle objectForInfoDictionaryKey:LabString(key, key_length)];
        if (![value isKindOfClass:NSString.class]) return 0;
        return copy_out([value dataUsingEncoding:NSUTF8StringEncoding], out, capacity);
    }
}

uint64_t lab_uptime_ms(void) {
    struct kinfo_proc self_info;
    size_t size = sizeof self_info;
    int name[] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()};
    if (sysctl(name, 4, &self_info, &size, NULL, 0) != 0) return 0;
    struct timeval began = self_info.kp_proc.p_starttime, now;
    gettimeofday(&now, NULL);
    return (uint64_t)((now.tv_sec - began.tv_sec) * 1000 + (now.tv_usec - began.tv_usec) / 1000);
}

// Blood's window package owns NSApp's delegate, so links come in as the Apple event below it.
@interface LabLinks : NSObject
@end
@implementation LabLinks
- (void)open:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    (void)reply;
    NSString *url = [event paramDescriptorForKeyword:keyDirectObject].stringValue;
    if (url) LabPost([@"link " stringByAppendingString:url]);
}
@end

int32_t lab_start(void) {
    static LabLinks *links;
    if (links) return wake[0];
    links = [LabLinks new];
    if (pipe(wake) == 0) {
        for (int i = 0; i < 2; i++) {
            fcntl(wake[i], F_SETFL, O_NONBLOCK);
            fcntl(wake[i], F_SETFD, FD_CLOEXEC);
        }
    }
    [NSAppleEventManager.sharedAppleEventManager setEventHandler:links andSelector:@selector(open:reply:)
                                                   forEventClass:kInternetEventClass andEventID:kAEGetURL];
    return wake[0];
}
