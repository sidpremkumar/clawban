// One GET through URLSession, to this Mac only.
#import <Foundation/Foundation.h>
#import <SystemConfiguration/SystemConfiguration.h>
#import <arpa/inet.h>
#import <unistd.h>

/// Whether `host` can only be this Mac, or nobody at all (`.invalid`).
static BOOL isThisMac(NSString *host) {
    if ([host isEqualToString:@"localhost"] || [host hasSuffix:@".localhost"] || [host hasSuffix:@".invalid"]) return YES;
    NSString *name = CFBridgingRelease(SCDynamicStoreCopyLocalHostName(NULL));
    if (name && [host caseInsensitiveCompare:[name stringByAppendingString:@".local"]] == NSOrderedSame) return YES;
    // A socket can only be bound to an address this Mac has.
    struct sockaddr_in a = {.sin_len = sizeof a, .sin_family = AF_INET};
    if (inet_pton(AF_INET, host.UTF8String, &a.sin_addr) != 1 || a.sin_addr.s_addr == INADDR_ANY) return NO;
    int s = socket(AF_INET, SOCK_STREAM, 0);
    BOOL ours = bind(s, (struct sockaddr *)&a, sizeof a) == 0;
    close(s);
    return ours;
}

int32_t ats_get(const uint8_t *url, size_t len) {
    @autoreleasepool {
        NSURL *address = [NSURL URLWithString:[[NSString alloc] initWithBytes:url length:len encoding:NSUTF8StringEncoding]];
        if (!address.host || !isThisMac(address.host)) return 0;
        NSURLSessionConfiguration *c = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        c.connectionProxyDictionary = @{@"HTTPEnable" : @0, @"HTTPSEnable" : @0, @"SOCKSEnable" : @0,
                                        @"ProxyAutoConfigEnable" : @0, @"ProxyAutoDiscoveryEnable" : @0};
        c.HTTPAdditionalHeaders = @{@"User-Agent" : @"http-client", @"Accept-Language" : @"en"};
        c.timeoutIntervalForResource = 10;
        __block int32_t code = 0;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [[[NSURLSession sessionWithConfiguration:c] dataTaskWithURL:address
                                                  completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
            (void)data;
            code = error ? (int32_t)error.code : (int32_t)((NSHTTPURLResponse *)response).statusCode;
            dispatch_semaphore_signal(done);
        }] resume];
        dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
        return code;
    }
}
