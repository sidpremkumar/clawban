// The native side of `web` once more, as `webt_*`. It also trusts the authority that server.py makes for each run, and it
// can't reach anything but this Mac, redirects included.
#define WEB(name) webt_##name
#define WEB_TEST_BUILD
#include "../../web/native/web.m"
#import <CommonCrypto/CommonDigest.h>

static NSData *g_authority;

static BOOL testReaches(NSString *host) {
    // `.invalid` never exists.
    return [@[ @"localhost", @"127.0.0.1" ] containsObject:host.lowercaseString] || [host hasSuffix:@".invalid"];
}

/// Trusts what the certificate with this SHA-256 has signed. Its dates and names are still checked. Call it before a request.
void webt_trust(const uint8_t *sha256, size_t len) {
    pthread_mutex_lock(&g_lock);
    g_authority = [NSData dataWithBytes:sha256 length:len];
    pthread_mutex_unlock(&g_lock);
}

static dispatch_group_t exchanges(void) {
    static dispatch_group_t all;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ all = dispatch_group_create(); });
    return all;
}

static void testCounts(int by) {
    if (by > 0) dispatch_group_enter(exchanges());
    else dispatch_group_leave(exchanges());
}

/// Waits until every exchange is freed. 0 when some are left after `ms`.
uint32_t webt_all_freed(uint64_t ms) {
    return dispatch_group_wait(exchanges(), dispatch_time(DISPATCH_TIME_NOW, (int64_t)(ms * NSEC_PER_MSEC))) == 0;
}

static BOOL testTrusts(SecTrustRef trust, uint32_t *why) {
    pthread_mutex_lock(&g_lock);
    NSData *authority = g_authority;
    pthread_mutex_unlock(&g_lock);
    for (id item in CFBridgingRelease(SecTrustCopyCertificateChain(trust))) {
        NSData *der = CFBridgingRelease(SecCertificateCopyData((__bridge SecCertificateRef)item));
        uint8_t digest[CC_SHA256_DIGEST_LENGTH];
        CC_SHA256(der.bytes, (CC_LONG)der.length, digest);
        if (![authority isEqualToData:[NSData dataWithBytes:digest length:sizeof digest]]) continue;
        SecTrustSetAnchorCertificates(trust, (__bridge CFArrayRef) @[ item ]);
        SecTrustSetAnchorCertificatesOnly(trust, true);
        CFErrorRef error = NULL;
        if (SecTrustEvaluateWithError(trust, &error)) return YES;
        CFIndex code = error ? CFErrorGetCode(error) : 0;
        if (error) CFRelease(error);
        *why = code == errSecCertificateExpired ? WEB_E_EXPIRED
               : code == errSecHostNameMismatch ? WEB_E_WRONG_NAME
                                                : WEB_E_UNTRUSTED;
        return NO;
    }
    return NO;
}
