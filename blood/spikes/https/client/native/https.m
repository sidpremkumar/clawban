// URLSession and Network.framework behind the C interface in https.h.
#import "https.h"
#import <CommonCrypto/CommonDigest.h>
#import <Foundation/Foundation.h>
#import <Network/Network.h>
#import <Security/Security.h>
#import <arpa/inet.h>
#import <fcntl.h>
#import <netdb.h>
#import <pthread.h>
#import <stdatomic.h>
#import <unistd.h>

/// Above this an exchange stops reading, so a slow reader doesn't gather a whole answer in memory.
static const size_t HIGH_WATER = 1024 * 1024;
/// Ours is the only clock: Apple's are set out of its way.
static const NSTimeInterval NEVER = 7 * 24 * 60 * 60;
static const size_t MOST_HEADER_BYTES = 256 * 1024;

static _Atomic uint64_t g_live, g_late, g_peak, g_next_id = 1;
static _Atomic bool g_this_machine_only;

void CW(this_machine_only)(void) { atomic_store(&g_this_machine_only, true); }

static BOOL isLoopback(NSString *host) {
    return [@[ @"localhost", @"127.0.0.1", @"::1", @"[::1]" ] containsObject:host.lowercaseString];
}

static BOOL hostAllowed(NSString *host) {
    if (!atomic_load(&g_this_machine_only)) return YES;
    return isLoopback(host) || [host isEqualToString:@"example.com"] || [host hasSuffix:@".invalid"];
}

#ifdef CW_TEST_BUILD
static BOOL trustTestCA(SecTrustRef trust, uint32_t *why);
#endif

static int openPipeEnds(int fds[2]) {
    if (pipe(fds) != 0) return -1;
    for (int i = 0; i < 2; i++) {
        fcntl(fds[i], F_SETFD, FD_CLOEXEC);
        fcntl(fds[i], F_SETFL, O_NONBLOCK);
    }
    return 0;
}

// MARK: - Events

@interface CW(Event) : NSObject {
  @public
    int32_t kind;
    uint32_t code;
    uint64_t number;
    NSData *data;
    size_t taken;
}
@end
@implementation CW(Event)
@end
typedef CW(Event) Event;

/// One request, WebSocket, TLS connection or lookup. Apple calls it on its queues; Blood reads it through `take`.
@interface CW(Exchange) : NSObject <NSURLSessionDataDelegate, NSURLSessionWebSocketDelegate> {
  @public
    pthread_mutex_t lock;
    int ends[2];
    // Under `lock`.
    NSMutableArray<Event *> *events;
    BOOL signalled, ended, cancelled, paused;
    size_t held;
    uint64_t total;
    NSURLSessionTask *task;
    nw_connection_t connection;
    dispatch_source_t timer;
    uint32_t redirects;
    uint32_t redirectError;
    uint32_t certError;
    // Set once, before the start.
    uint64_t maxBytes;
    uint32_t follow;
}
@end
typedef CW(Exchange) Exchange;

@implementation CW(Exchange)

- (instancetype)init {
    if (!(self = [super init])) return nil;
    atomic_fetch_add(&g_live, 1);
    pthread_mutex_init(&lock, NULL);
    events = [NSMutableArray new];
    if (openPipeEnds(ends) != 0) {
        ends[0] = ends[1] = -1;
        return nil;
    }
    return self;
}

- (void)dealloc {
    if (ends[0] >= 0) close(ends[0]);
    if (ends[1] >= 0) close(ends[1]);
    pthread_mutex_destroy(&lock);
    atomic_fetch_sub(&g_live, 1);
}

// The functions called `locked...` need `lock`.

- (void)lockedSignal {
    if (signalled) return;
    signalled = YES;
    (void)!write(ends[1], "!", 1);
}

- (void)lockedAdd:(int32_t)kind code:(uint32_t)code number:(uint64_t)number data:(NSData *)data {
    Event *event = [Event new];
    event->kind = kind;
    event->code = code;
    event->number = number;
    event->data = data;
    [events addObject:event];
    held += data.length;
    if (held > atomic_load(&g_peak)) atomic_store(&g_peak, held);
    [self lockedSignal];
}

/// Adds an event, unless the exchange is over: then the call is only counted.
- (BOOL)add:(int32_t)kind code:(uint32_t)code number:(uint64_t)number data:(NSData *)data {
    pthread_mutex_lock(&lock);
    BOOL open = !ended;
    if (open) [self lockedAdd:kind code:code number:number data:data];
    if (cancelled) atomic_fetch_add(&g_late, 1);
    pthread_mutex_unlock(&lock);
    return open;
}

/// The last event. Whatever Apple says after it is dropped, and the work behind it is stopped.
- (void)end:(int32_t)kind code:(uint32_t)code number:(uint64_t)number {
    pthread_mutex_lock(&lock);
    if (cancelled) atomic_fetch_add(&g_late, 1);
    if (!ended) {
        ended = YES;
        [self lockedAdd:kind code:code number:number data:nil];
    }
    pthread_mutex_unlock(&lock);
    [self stop];
}

- (void)fail:(uint32_t)code {
    [self end:CW_FAILED code:code number:0];
}

- (void)stop {
    pthread_mutex_lock(&lock);
    NSURLSessionTask *oldTask = task;
    nw_connection_t oldConnection = connection;
    dispatch_source_t oldTimer = timer;
    task = nil;
    connection = nil;
    timer = nil;
    pthread_mutex_unlock(&lock);
    if (oldTimer) dispatch_source_cancel(oldTimer);
    if ([oldTask isKindOfClass:NSURLSessionWebSocketTask.class]) {
        [(NSURLSessionWebSocketTask *)oldTask cancelWithCloseCode:NSURLSessionWebSocketCloseCodeNormalClosure reason:nil];
    } else {
        [oldTask cancel];
    }
    if (oldConnection) nw_connection_cancel(oldConnection);
}

- (void)cancel {
    pthread_mutex_lock(&lock);
    if (!cancelled) {
        // An exchange that is already over keeps no queue either: the caller has said it wants nothing more.
        ended = cancelled = YES;
        [events removeAllObjects];
        held = 0;
        [self lockedAdd:CW_FAILED code:CW_E_CANCELLED number:0 data:nil];
    }
    pthread_mutex_unlock(&lock);
    [self stop];
}

- (void)startTimer:(uint64_t)ms {
    dispatch_source_t t = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
    int64_t ns = (int64_t)(MIN(ms, (uint64_t)(NEVER * 1000)) * NSEC_PER_MSEC);
    dispatch_source_set_timer(t, dispatch_time(DISPATCH_TIME_NOW, ns), DISPATCH_TIME_FOREVER, NSEC_PER_MSEC);
    __weak Exchange *weak = self;
    dispatch_source_set_event_handler(t, ^{
        [weak fail:CW_E_TIMED_OUT];
    });
    pthread_mutex_lock(&lock);
    timer = t;
    pthread_mutex_unlock(&lock);
    dispatch_resume(t);
}

- (void)stopTimer {
    pthread_mutex_lock(&lock);
    dispatch_source_t old = timer;
    timer = nil;
    pthread_mutex_unlock(&lock);
    if (old) dispatch_source_cancel(old);
}

- (int32_t)take:(uint8_t *)buf cap:(size_t)cap len:(uint64_t *)len code:(uint32_t *)code {
    *len = 0;
    *code = 0;
    pthread_mutex_lock(&lock);
    Event *event = events.firstObject;
    if (!event) {
        pthread_mutex_unlock(&lock);
        return CW_PENDING;
    }
    int32_t kind = event->kind;
    *code = event->code;
    *len = event->number;
    BOOL last = kind == CW_DONE || kind == CW_FAILED;
    if (event->data) {
        size_t left = event->data.length - event->taken;
        size_t n = MIN(left, cap);
        if (n) memcpy(buf, (const uint8_t *)event->data.bytes + event->taken, n);
        event->taken += n;
        *len = n;
        if (n < left) {
            last = YES;
            kind |= CW_MORE;
        }
        held -= n;
    }
    if (!last) [events removeObjectAtIndex:0];
    if (events.count == 0) {
        uint8_t drain[8];
        while (read(ends[0], drain, sizeof drain) > 0) {}
        signalled = NO;
    }
    BOOL resume = paused && held < HIGH_WATER / 2 && !ended;
    if (resume) paused = NO;
    NSURLSessionTask *t = task;
    nw_connection_t c = connection;
    pthread_mutex_unlock(&lock);
    if (resume) {
        if (c) [self receive:c];
        else if ([t isKindOfClass:NSURLSessionWebSocketTask.class]) [self receiveMessage:(NSURLSessionWebSocketTask *)t];
        else [t resume];
    }
    return kind;
}

/// Counts body bytes in. NO when they are over the limit, and then the exchange has failed.
- (BOOL)addBody:(NSData *)data {
    pthread_mutex_lock(&lock);
    total += data.length;
    BOOL over = total > maxBytes;
    pthread_mutex_unlock(&lock);
    if (over) {
        [self fail:CW_E_TOO_LARGE];
        return NO;
    }
    // Apple's buffer may be in pieces, and may point into its own memory: keep a flat copy.
    return [self add:CW_CHUNK code:0 number:0 data:[NSData dataWithBytes:data.bytes length:data.length]];
}

/// Whether to stop reading for now. `take` starts it again.
- (BOOL)pauseIfFull {
    pthread_mutex_lock(&lock);
    BOOL pause = held >= HIGH_WATER && !paused && !ended;
    if (pause) paused = YES;
    pthread_mutex_unlock(&lock);
    return pause;
}

// MARK: - URLSession

static uint32_t codeOf(NSError *error) {
    if (![error.domain isEqualToString:NSURLErrorDomain]) return CW_E_LOST;
    switch (error.code) {
        case NSURLErrorTimedOut: return CW_E_TIMED_OUT;
        case NSURLErrorCannotFindHost:
        case NSURLErrorDNSLookupFailed: return CW_E_HOST_NOT_FOUND;
        case NSURLErrorServerCertificateHasBadDate:
        case NSURLErrorServerCertificateNotYetValid: return CW_E_CERT_EXPIRED;
        case NSURLErrorServerCertificateUntrusted:
        case NSURLErrorServerCertificateHasUnknownRoot: return CW_E_CERT_UNTRUSTED;
        case NSURLErrorSecureConnectionFailed:
        case NSURLErrorClientCertificateRejected:
        case NSURLErrorClientCertificateRequired: return CW_E_TLS;
        case NSURLErrorHTTPTooManyRedirects: return CW_E_TOO_MANY_REDIRECTS;
        case NSURLErrorCannotConnectToHost:
        case NSURLErrorNotConnectedToInternet: return CW_E_CONNECT;
        case NSURLErrorBadURL:
        case NSURLErrorUnsupportedURL:
        case NSURLErrorAppTransportSecurityRequiresSecureConnection: return CW_E_INVALID;
        default: return CW_E_LOST;
    }
}

- (void)URLSession:(NSURLSession *)session
                          task:(NSURLSessionTask *)t
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
                    newRequest:(NSURLRequest *)request
             completionHandler:(void (^)(NSURLRequest *))completionHandler {
    if (follow == 0) return completionHandler(nil);
    pthread_mutex_lock(&lock);
    redirects++;
    BOOL tooMany = redirects > follow;
    pthread_mutex_unlock(&lock);
    if (tooMany) {
        completionHandler(nil);
        return [self fail:CW_E_TOO_MANY_REDIRECTS];
    }
    NSURL *url = request.URL;
    // Never on to plain `http`, not to this machine either: another server has no business sending us there.
    if (![url.scheme.lowercaseString isEqualToString:@"https"] || url.user || url.password || !hostAllowed(url.host)) {
        completionHandler(nil);
        return [self fail:CW_E_REDIRECT_REFUSED];
    }
    NSMutableURLRequest *next = [request mutableCopy];
    [next setValue:nil forHTTPHeaderField:@"Authorization"];
    completionHandler(next);
}

- (void)URLSession:(NSURLSession *)session
                   task:(NSURLSessionTask *)t
    didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
      completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completionHandler {
    // Never answer a password or client-certificate question with something from the user's keychain.
    if (![challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust]) {
        return completionHandler(NSURLSessionAuthChallengeRejectProtectionSpace, nil);
    }
#ifdef CW_TEST_BUILD
    SecTrustRef trust = challenge.protectionSpace.serverTrust;
    uint32_t why = 0;
    if (trustTestCA(trust, &why)) {
        return completionHandler(NSURLSessionAuthChallengeUseCredential, [NSURLCredential credentialForTrust:trust]);
    }
    if (why) {
        pthread_mutex_lock(&lock);
        certError = why;
        pthread_mutex_unlock(&lock);
        return completionHandler(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
    }
#endif
    completionHandler(NSURLSessionAuthChallengePerformDefaultHandling, nil);
}

- (void)URLSession:(NSURLSession *)session
              dataTask:(NSURLSessionDataTask *)t
    didReceiveResponse:(NSURLResponse *)response
     completionHandler:(void (^)(NSURLSessionResponseDisposition))completionHandler {
    if (response.expectedContentLength > 0 && (uint64_t)response.expectedContentLength > maxBytes) {
        completionHandler(NSURLSessionResponseCancel);
        return [self fail:CW_E_TOO_LARGE];
    }
    NSHTTPURLResponse *http = (NSHTTPURLResponse *)response;
    NSMutableData *headers = [NSMutableData new];
    [http.allHeaderFields enumerateKeysAndObjectsUsingBlock:^(NSString *name, NSString *value, BOOL *stop) {
        [headers appendData:[name.lowercaseString dataUsingEncoding:NSUTF8StringEncoding]];
        [headers appendBytes:"" length:1];
        [headers appendData:[value dataUsingEncoding:NSUTF8StringEncoding]];
        [headers appendBytes:"" length:1];
    }];
    if (headers.length > MOST_HEADER_BYTES) {
        completionHandler(NSURLSessionResponseCancel);
        return [self fail:CW_E_TOO_LARGE];
    }
    BOOL open = [self add:CW_HEAD code:(uint32_t)http.statusCode number:0 data:headers];
    completionHandler(open ? NSURLSessionResponseAllow : NSURLSessionResponseCancel);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)t didReceiveData:(NSData *)data {
    if ([self addBody:data] && [self pauseIfFull]) [t suspend];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)t didCompleteWithError:(NSError *)error {
    BOOL webSocket = [t isKindOfClass:NSURLSessionWebSocketTask.class];
    if (!error) return webSocket ? [self fail:CW_E_LOST] : [self end:CW_DONE code:0 number:0];
    pthread_mutex_lock(&lock);
    uint32_t why = certError ? certError : codeOf(error);
    pthread_mutex_unlock(&lock);
    if (webSocket && !certError && [t.response isKindOfClass:NSHTTPURLResponse.class]) {
        NSInteger status = ((NSHTTPURLResponse *)t.response).statusCode;
        if (status != 101) return [self end:CW_FAILED code:CW_E_REFUSED number:(uint64_t)status];
    }
    [self fail:why];
}

// MARK: - WebSocket

- (void)URLSession:(NSURLSession *)session
          webSocketTask:(NSURLSessionWebSocketTask *)t
    didOpenWithProtocol:(NSString *)protocol {
    [self stopTimer];
    if ([self add:CW_OPENED code:0 number:0 data:nil]) [self receiveMessage:t];
}

- (void)URLSession:(NSURLSession *)session
       webSocketTask:(NSURLSessionWebSocketTask *)t
    didCloseWithCode:(NSURLSessionWebSocketCloseCode)code
              reason:(NSData *)reason {
    [self end:CW_DONE code:(uint32_t)code number:0];
}

- (void)receiveMessage:(NSURLSessionWebSocketTask *)t {
    [t receiveMessageWithCompletionHandler:^(NSURLSessionWebSocketMessage *message, NSError *error) {
        // The delegate says why it ended.
        if (error) {
            if ([error.domain isEqualToString:NSPOSIXErrorDomain] && error.code == EMSGSIZE) [self fail:CW_E_TOO_LARGE];
            return;
        }
        BOOL text = message.type == NSURLSessionWebSocketMessageTypeString;
        NSData *data = text ? [message.string dataUsingEncoding:NSUTF8StringEncoding] : message.data;
        BOOL open = [self add:text ? CW_TEXT : CW_BINARY code:0 number:0 data:[data copy]];
        if (open && ![self pauseIfFull]) [self receiveMessage:t];
    }];
}

// MARK: - Network.framework

static uint32_t codeOfNetworkError(nw_error_t error) {
    int code = nw_error_get_error_code(error);
    switch (nw_error_get_error_domain(error)) {
        case nw_error_domain_tls:
            if (code == errSSLCertExpired || code == errSSLCertNotYetValid) return CW_E_CERT_EXPIRED;
            if (code == errSSLHostNameMismatch) return CW_E_CERT_WRONG_HOST;
            if (code == errSSLUnknownRootCert || code == errSSLNoRootCert || code == errSSLXCertChainInvalid ||
                code == errSSLBadCert)
                return CW_E_CERT_UNTRUSTED;
            return CW_E_TLS;
        case nw_error_domain_dns: return CW_E_HOST_NOT_FOUND;
        default: return code == ETIMEDOUT ? CW_E_TIMED_OUT : code == ECONNREFUSED ? CW_E_CONNECT : CW_E_LOST;
    }
}

- (void)receive:(nw_connection_t)c {
    nw_connection_receive(c, 1, 64 * 1024, ^(dispatch_data_t content, nw_content_context_t context, bool complete, nw_error_t error) {
        if (content && ![self addBody:(NSData *)content]) return;
        // A server that stops without TLS's goodbye has cut the answer short.
        if (error) return [self fail:codeOfNetworkError(error)];
        if (complete) return [self end:CW_DONE code:0 number:0];
        if (![self pauseIfFull]) [self receive:c];
    });
}

- (void)openPipe:(NSString *)address port:(uint32_t)port name:(NSString *)name {
    nw_parameters_t parameters = nw_parameters_create_secure_tcp(
        ^(nw_protocol_options_t options) {
            sec_protocol_options_t tls = nw_tls_copy_sec_protocol_options(options);
            sec_protocol_options_set_tls_server_name(tls, name.UTF8String);
            sec_protocol_options_set_min_tls_protocol_version(tls, tls_protocol_version_TLSv12);
            sec_protocol_options_add_tls_application_protocol(tls, "http/1.1");
#ifdef CW_TEST_BUILD
            // Setting a verify block replaces the system's check, so it repeats it for every chain that isn't ours.
            sec_protocol_options_set_verify_block(
                tls,
                ^(sec_protocol_metadata_t metadata, sec_trust_t secTrust, sec_protocol_verify_complete_t complete) {
                    SecTrustRef trust = sec_trust_copy_ref(secTrust);
                    uint32_t why = 0;
                    BOOL ok = trustTestCA(trust, &why);
                    if (!ok && !why) {
                        ok = SecTrustEvaluateWithError(trust, NULL);
                        why = ok ? 0 : CW_E_CERT_UNTRUSTED;
                    }
                    CFRelease(trust);
                    pthread_mutex_lock(&self->lock);
                    self->certError = why;
                    pthread_mutex_unlock(&self->lock);
                    complete(ok);
                },
                dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
#endif
        },
        NW_PARAMETERS_DEFAULT_CONFIGURATION);
    nw_parameters_set_prefer_no_proxy(parameters, true);
    nw_endpoint_t endpoint = nw_endpoint_create_host(address.UTF8String, [NSString stringWithFormat:@"%u", port].UTF8String);
    nw_connection_t c = nw_connection_create(endpoint, parameters);
    nw_connection_set_queue(c, dispatch_queue_create("https.pipe", DISPATCH_QUEUE_SERIAL));
    __weak Exchange *weak = self;
    nw_connection_set_state_changed_handler(c, ^(nw_connection_state_t state, nw_error_t error) {
        Exchange *me = weak;
        if (state == nw_connection_state_ready) {
            if ([me add:CW_OPENED code:0 number:0 data:nil]) [me receive:c];
        } else if (state == nw_connection_state_waiting || state == nw_connection_state_failed) {
            // `waiting` is Apple's wish to try again later; this address was the one to try.
            if (!me) return;
            pthread_mutex_lock(&me->lock);
            uint32_t why = me->certError ? me->certError : codeOfNetworkError(error);
            pthread_mutex_unlock(&me->lock);
            [me fail:why];
        } else if (state == nw_connection_state_cancelled) {
            nw_connection_set_state_changed_handler(c, nil);
        }
    });
    pthread_mutex_lock(&lock);
    connection = c;
    BOOL over = ended;
    pthread_mutex_unlock(&lock);
    nw_connection_start(c);
    // The timer may have been faster than this line.
    if (over) [self stop];
}

- (int32_t)send:(uint32_t)kind data:(NSData *)data {
    pthread_mutex_lock(&lock);
    NSURLSessionTask *t = ended ? nil : task;
    nw_connection_t c = ended ? nil : connection;
    pthread_mutex_unlock(&lock);
    if (kind == CW_SEND_RAW) {
        if (!c) return 0;
        dispatch_data_t bytes = dispatch_data_create(data.bytes, data.length, nil, DISPATCH_DATA_DESTRUCTOR_DEFAULT);
        nw_connection_send(c, bytes, NW_CONNECTION_DEFAULT_MESSAGE_CONTEXT, false, ^(nw_error_t error) {
            if (error) [self fail:codeOfNetworkError(error)];
        });
        return 1;
    }
    if (![t isKindOfClass:NSURLSessionWebSocketTask.class]) return 0;
    NSURLSessionWebSocketTask *socket = (NSURLSessionWebSocketTask *)t;
    if (kind == CW_SEND_PING) {
        [socket sendPingWithPongReceiveHandler:^(NSError *error) {
            if (!error) [self add:CW_PONG code:0 number:0 data:nil];
        }];
        return 1;
    }
    NSURLSessionWebSocketMessage *message;
    if (kind == CW_SEND_TEXT) {
        NSString *text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
        if (!text) return 0;
        message = [[NSURLSessionWebSocketMessage alloc] initWithString:text];
    } else {
        message = [[NSURLSessionWebSocketMessage alloc] initWithData:data];
    }
    // A failure ends the task, and the delegate reports that.
    [socket sendMessage:message completionHandler:^(NSError *error) {}];
    return 1;
}

@end

// MARK: - Trust, in the test build only

#ifdef CW_TEST_BUILD
static pthread_mutex_t g_ca_lock = PTHREAD_MUTEX_INITIALIZER;
static NSMutableSet<NSData *> *g_cas;

void CW(trust_ca)(const uint8_t *sha256, size_t len) {
    if (len != CC_SHA256_DIGEST_LENGTH) return;
    pthread_mutex_lock(&g_ca_lock);
    if (!g_cas) g_cas = [NSMutableSet new];
    [g_cas addObject:[NSData dataWithBytes:sha256 length:len]];
    pthread_mutex_unlock(&g_ca_lock);
}

/// Whether `trust` holds with one of the run's own CAs as its only root. `why` stays 0 when none of them is in the chain.
static BOOL trustTestCA(SecTrustRef trust, uint32_t *why) {
    NSArray *chain = CFBridgingRelease(SecTrustCopyCertificateChain(trust));
    for (id item in chain) {
        SecCertificateRef certificate = (__bridge SecCertificateRef)item;
        NSData *der = CFBridgingRelease(SecCertificateCopyData(certificate));
        uint8_t digest[CC_SHA256_DIGEST_LENGTH];
        CC_SHA256(der.bytes, (CC_LONG)der.length, digest);
        pthread_mutex_lock(&g_ca_lock);
        BOOL ours = [g_cas containsObject:[NSData dataWithBytes:digest length:sizeof digest]];
        pthread_mutex_unlock(&g_ca_lock);
        if (!ours) continue;
        SecTrustSetAnchorCertificates(trust, (__bridge CFArrayRef) @[ item ]);
        SecTrustSetAnchorCertificatesOnly(trust, true);
        CFErrorRef error = NULL;
        if (SecTrustEvaluateWithError(trust, &error)) return YES;
        CFIndex code = error ? CFErrorGetCode(error) : 0;
        if (error) CFRelease(error);
        *why = code == errSecCertificateExpired     ? CW_E_CERT_EXPIRED
               : code == errSecHostNameMismatch     ? CW_E_CERT_WRONG_HOST
                                                    : CW_E_CERT_UNTRUSTED;
        return NO;
    }
    return NO;
}
#endif

// MARK: - The C functions

static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;
static NSMutableDictionary<NSNumber *, Exchange *> *g_open;

static Exchange *find(uint64_t id) {
    pthread_mutex_lock(&g_lock);
    Exchange *found = g_open[@(id)];
    pthread_mutex_unlock(&g_lock);
    return found;
}

static uint64_t keep(Exchange *exchange, int32_t *fd) {
    uint64_t id = atomic_fetch_add(&g_next_id, 1);
    pthread_mutex_lock(&g_lock);
    if (!g_open) g_open = [NSMutableDictionary new];
    g_open[@(id)] = exchange;
    pthread_mutex_unlock(&g_lock);
    *fd = exchange->ends[0];
    return id;
}

static NSString *text(const uint8_t *bytes, size_t len) {
    return len ? [[NSString alloc] initWithBytes:bytes length:len encoding:NSUTF8StringEncoding] : @"";
}

static NSURLSession *session(void) {
    static NSURLSession *shared;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        // Ephemeral, and then every store it still has taken away: no cache, cookies or saved passwords.
        NSURLSessionConfiguration *c = NSURLSessionConfiguration.ephemeralSessionConfiguration;
        c.URLCache = nil;
        c.HTTPCookieStorage = nil;
        c.HTTPShouldSetCookies = NO;
        c.HTTPCookieAcceptPolicy = NSHTTPCookieAcceptPolicyNever;
        c.URLCredentialStorage = nil;
        c.requestCachePolicy = NSURLRequestReloadIgnoringLocalCacheData;
        // Without this the system's proxies apply.
        c.connectionProxyDictionary = @{
            @"HTTPEnable" : @0, @"HTTPSEnable" : @0, @"SOCKSEnable" : @0,
            @"ProxyAutoConfigEnable" : @0, @"ProxyAutoDiscoveryEnable" : @0,
        };
        c.TLSMinimumSupportedProtocolVersion = tls_protocol_version_TLSv12;
        c.timeoutIntervalForRequest = NEVER;
        c.timeoutIntervalForResource = NEVER;
        c.waitsForConnectivity = NO;
        // The default is 6 on macOS.
        c.HTTPMaximumConnectionsPerHost = 64;
        // Left alone, URLSession sends the program's name, the macOS version and the user's languages. It also asks for
        // gzip, which would let a small answer grow past what its length said.
        c.HTTPAdditionalHeaders = @{
            @"User-Agent" : @"http-client", @"Accept-Language" : @"en", @"Accept" : @"*/*", @"Accept-Encoding" : @"identity",
        };
        shared = [NSURLSession sessionWithConfiguration:c];
    });
    return shared;
}

/// Sets `name\0value\0`... on `request`. NO when one can't be sent as it is.
static BOOL setHeaders(NSMutableURLRequest *request, const uint8_t *bytes, size_t len) {
    if (len == 0) return YES;
    if (bytes[len - 1] != 0) return NO;
    NSArray<NSString *> *parts = [text(bytes, len - 1) componentsSeparatedByString:@"\0"];
    if (parts.count % 2) return NO;
    NSCharacterSet *control = NSCharacterSet.controlCharacterSet;
    for (NSUInteger i = 0; i < parts.count; i += 2) {
        if (parts[i].length == 0 || [parts[i] rangeOfCharacterFromSet:control].length ||
            [parts[i] containsString:@":"] || [parts[i + 1] rangeOfCharacterFromSet:control].length)
            return NO;
        [request setValue:parts[i + 1] forHTTPHeaderField:parts[i]];
    }
    return YES;
}

static uint64_t startTask(NSURLSessionTask *task, Exchange *exchange, uint64_t timeout_ms, int32_t *fd) {
    exchange->task = task;
    task.delegate = exchange;
    uint64_t id = keep(exchange, fd);
    [exchange startTimer:timeout_ms];
    [task resume];
    return id;
}

/// An exchange that has already failed, so every caller hears why in the same place.
static uint64_t refuse(uint32_t why, int32_t *fd) {
    Exchange *exchange = [Exchange new];
    if (!exchange) return 0;
    [exchange fail:why];
    return keep(exchange, fd);
}

/// `secure` to any host. `plain` only to `127.0.0.1`, which is how T3 Code and the app's own MCP server are reached. No
/// name will do for that, not even `localhost`: a name is looked up, and the answer can be another machine.
static BOOL mayRequest(NSURL *address, NSString *secure, NSString *plain) {
    if (!address.host.length || address.user || address.password) return NO;
    return [address.scheme isEqualToString:secure] ||
           ([address.scheme isEqualToString:plain] && [address.host isEqualToString:@"127.0.0.1"]);
}

uint64_t CW(http_start)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len,
                        const uint8_t *body, size_t body_len, uint32_t has_body, uint64_t timeout_ms,
                        uint64_t max_bytes, uint32_t follow, int32_t *fd) {
    @autoreleasepool {
        NSURL *address = [NSURL URLWithString:text(url, url_len) ?: @""];
        if (!mayRequest(address, @"https", @"http")) return refuse(CW_E_INVALID, fd);
        if (!hostAllowed(address.host)) return refuse(CW_E_NOT_ALLOWED_HERE, fd);
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:address];
        request.timeoutInterval = NEVER;
        if (!setHeaders(request, headers, headers_len)) return refuse(CW_E_INVALID, fd);
        if (has_body) {
            request.HTTPMethod = @"POST";
            request.HTTPBody = [NSData dataWithBytes:body length:body_len];
        }
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        exchange->maxBytes = max_bytes;
        exchange->follow = follow;
        return startTask([session() dataTaskWithRequest:request], exchange, timeout_ms, fd);
    }
}

uint64_t CW(ws_start)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len,
                      uint64_t timeout_ms, uint64_t max_bytes, int32_t *fd) {
    @autoreleasepool {
        NSURL *address = [NSURL URLWithString:text(url, url_len) ?: @""];
        if (!mayRequest(address, @"wss", @"ws")) return refuse(CW_E_INVALID, fd);
        if (!hostAllowed(address.host)) return refuse(CW_E_NOT_ALLOWED_HERE, fd);
        NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:address];
        request.timeoutInterval = NEVER;
        if (!setHeaders(request, headers, headers_len)) return refuse(CW_E_INVALID, fd);
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        exchange->maxBytes = max_bytes;
        NSURLSessionWebSocketTask *task = [session() webSocketTaskWithRequest:request];
        task.maximumMessageSize = (NSInteger)MIN(max_bytes, (uint64_t)NSIntegerMax);
        return startTask(task, exchange, timeout_ms, fd);
    }
}

uint64_t CW(pipe_start)(const uint8_t *address, size_t address_len, uint32_t port, const uint8_t *name,
                        size_t name_len, uint64_t timeout_ms, uint64_t max_bytes, int32_t *fd) {
    @autoreleasepool {
        NSString *numeric = text(address, address_len), *server = text(name, name_len);
        // Anything but a plain numeric address would be looked up again, which is what this function exists to prevent.
        struct in6_addr parsed;
        if (!numeric || !server.length || port == 0 || port > 65535 ||
            (inet_pton(AF_INET, numeric.UTF8String, &parsed) != 1 && inet_pton(AF_INET6, numeric.UTF8String, &parsed) != 1))
            return refuse(CW_E_INVALID, fd);
        if (!isLoopback(numeric) && !hostAllowed(server)) return refuse(CW_E_NOT_ALLOWED_HERE, fd);
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        exchange->maxBytes = max_bytes;
        uint64_t id = keep(exchange, fd);
        [exchange startTimer:timeout_ms];
        [exchange openPipe:numeric port:port name:server];
        return id;
    }
}

uint64_t CW(lookup_start)(const uint8_t *host, size_t host_len, uint64_t timeout_ms, int32_t *fd) {
    @autoreleasepool {
        NSString *name = text(host, host_len);
        if (!name.length || [name containsString:@"\0"]) return refuse(CW_E_INVALID, fd);
        if (!hostAllowed(name)) return refuse(CW_E_NOT_ALLOWED_HERE, fd);
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        uint64_t id = keep(exchange, fd);
        [exchange startTimer:timeout_ms];
        // `getaddrinfo` can't be stopped. After a cancel or a timeout it finishes alone and its answer is dropped.
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
            struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM}, *found = NULL;
            if (getaddrinfo(name.UTF8String, NULL, &hints, &found) != 0) return [exchange fail:CW_E_HOST_NOT_FOUND];
            NSMutableData *addresses = [NSMutableData new];
            for (struct addrinfo *a = found; a; a = a->ai_next) {
                char out[INET6_ADDRSTRLEN];
                const void *raw = a->ai_family == AF_INET ? (void *)&((struct sockaddr_in *)a->ai_addr)->sin_addr
                                                          : (void *)&((struct sockaddr_in6 *)a->ai_addr)->sin6_addr;
                if (inet_ntop(a->ai_family, raw, out, sizeof out)) [addresses appendBytes:out length:strlen(out) + 1];
            }
            freeaddrinfo(found);
            [exchange add:CW_ADDRESSES code:0 number:0 data:addresses];
            [exchange end:CW_DONE code:0 number:0];
        });
        return id;
    }
}

int32_t CW(send)(uint64_t id, uint32_t kind, const uint8_t *bytes, size_t len) {
    @autoreleasepool {
        return [find(id) send:kind data:[NSData dataWithBytes:bytes length:len]];
    }
}

int32_t CW(take)(uint64_t id, uint8_t *buf, size_t cap, uint64_t *len, uint32_t *code) {
    @autoreleasepool {
        Exchange *exchange = find(id);
        if (exchange) return [exchange take:buf cap:cap len:len code:code];
        *len = 0;
        *code = CW_E_CANCELLED;
        return CW_FAILED;
    }
}

void CW(cancel)(uint64_t id) {
    @autoreleasepool {
        [find(id) cancel];
    }
}

void CW(close)(uint64_t id) {
    @autoreleasepool {
        [find(id) cancel];
        pthread_mutex_lock(&g_lock);
        [g_open removeObjectForKey:@(id)];
        pthread_mutex_unlock(&g_lock);
    }
}

void CW(stats)(uint64_t *live, uint64_t *late, uint64_t *peak) {
    *live = atomic_load(&g_live);
    *late = atomic_load(&g_late);
    *peak = atomic_load(&g_peak);
}
