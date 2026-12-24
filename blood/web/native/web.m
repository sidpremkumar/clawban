// URLSession and Network.framework behind the C interface in web.h.
#import "web.h"
#import <Foundation/Foundation.h>
#import <Network/Network.h>
#import <Security/Security.h>
#import <arpa/inet.h>
#import <fcntl.h>
#import <netdb.h>
#import <pthread.h>
#import <unistd.h>

/// Our own clock is the only one: Apple's are set out of its way.
static const NSTimeInterval NEVER = 7 * 24 * 60 * 60;
static const size_t MOST_HEADER_BYTES = 256 * 1024;

#ifdef WEB_TEST_BUILD
/// In scripts/web. Whether `trust` holds with the test's own authority; `why` stays 0 when that has no part in it.
static BOOL testTrusts(SecTrustRef trust, uint32_t *why);
/// 1 for an exchange that is made, -1 for one that is freed.
static void testCounts(int by);
/// Whether a test may talk to `host`.
static BOOL testReaches(NSString *host);
#endif

@interface WEB(Event) : NSObject {
  @public
    int32_t kind;
    uint32_t number;
    NSData *data;
    size_t taken;
}
@end
@implementation WEB(Event)
@end
typedef WEB(Event) Event;

/// One request, socket, lookup or guarded connection. Apple calls it on its own queues; Blood reads it through `take`.
@interface WEB(Exchange) : NSObject <NSURLSessionDataDelegate, NSURLSessionWebSocketDelegate> {
  @public
    pthread_mutex_t lock;
    // Under `lock`.
    int ends[2];
    NSMutableArray<Event *> *events;
    BOOL ended, opened;
    uint64_t total;
    uint32_t followed, certificateError;
    NSURLSessionTask *task;
    nw_connection_t connection;
    // Set once, before the start.
    uint64_t maxBytes;
    uint32_t redirects;
}
@end
typedef WEB(Exchange) Exchange;

@implementation WEB(Exchange)

- (instancetype)init {
    if (!(self = [super init])) return nil;
#ifdef WEB_TEST_BUILD
    testCounts(1);
#endif
    pthread_mutex_init(&lock, NULL);
    events = [NSMutableArray new];
    if (pipe(ends) != 0) {
        ends[0] = ends[1] = -1;
        return nil;
    }
    for (int i = 0; i < 2; i++) {
        fcntl(ends[i], F_SETFD, FD_CLOEXEC);
        fcntl(ends[i], F_SETFL, O_NONBLOCK);
    }
    return self;
}

- (void)dealloc {
    if (ends[0] >= 0) close(ends[0]);
    if (ends[1] >= 0) close(ends[1]);
    pthread_mutex_destroy(&lock);
#ifdef WEB_TEST_BUILD
    testCounts(-1);
#endif
}

/// Adds an event unless the exchange is over. DONE and FAILED are the last: what Apple says after them is dropped, and the
/// work behind them is stopped.
- (BOOL)add:(int32_t)kind number:(uint32_t)number data:(NSData *)data {
    BOOL last = kind == WEB_DONE || kind == WEB_FAILED;
    NSURLSessionTask *old = nil;
    nw_connection_t oldConnection = nil;
    pthread_mutex_lock(&lock);
    BOOL open = !ended;
    if (open) {
        Event *event = [Event new];
        event->kind = kind;
        event->number = number;
        event->data = data;
        if (events.count == 0) (void)!write(ends[1], "!", 1);
        [events addObject:event];
        if (last) {
            ended = YES;
            old = task;
            task = nil;
            oldConnection = connection;
            connection = nil;
        }
    }
    pthread_mutex_unlock(&lock);
    if (oldConnection) nw_connection_cancel(oldConnection);
    if ([old isKindOfClass:NSURLSessionWebSocketTask.class])
        [(NSURLSessionWebSocketTask *)old cancelWithCloseCode:NSURLSessionWebSocketCloseCodeNormalClosure reason:nil];
    else
        [old cancel];
    return open;
}

- (void)fail:(uint32_t)why {
    [self add:WEB_FAILED number:why data:nil];
}

- (void)startClock:(uint64_t)ms {
    __weak Exchange *weak = self;
    int64_t ns = (int64_t)(MIN(ms, (uint64_t)NEVER * 1000) * NSEC_PER_MSEC);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, ns), dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
        [weak timeIsUp];
    });
}

- (void)start:(NSURLSessionTask *)t within:(uint64_t)ms {
    task = t;
    t.delegate = self;
    [self startClock:ms];
    [t resume];
}

- (void)timeIsUp {
    pthread_mutex_lock(&lock);
    BOOL stays = opened;
    pthread_mutex_unlock(&lock);
    if (!stays) [self fail:WEB_E_TIMED_OUT];
}

- (int32_t)take:(uint8_t *)buffer size:(size_t)size len:(uint64_t *)len number:(uint32_t *)number {
    pthread_mutex_lock(&lock);
    Event *event = events.firstObject;
    int32_t kind = event ? event->kind : WEB_PENDING;
    BOOL stays = kind == WEB_DONE || kind == WEB_FAILED;
    if (event) *number = event->number;
    if (event && event->data) {
        size_t left = event->data.length - event->taken, n = MIN(left, size);
        if (n) memcpy(buffer, (const uint8_t *)event->data.bytes + event->taken, n);
        event->taken += n;
        *len = n;
        if (n < left) {
            stays = YES;
            kind |= WEB_MORE;
        }
    }
    if (event && !stays) [events removeObjectAtIndex:0];
    if (events.count == 0) {
        uint8_t drain[8];
        while (read(ends[0], drain, sizeof drain) > 0) {}
    }
    NSURLSessionTask *t = task;
    pthread_mutex_unlock(&lock);
    if (kind == WEB_OPENED || kind == WEB_TEXT) [self hear:t];
    return kind;
}

// MARK: - URLSession

static uint32_t reason(NSError *error) {
    if (![error.domain isEqualToString:NSURLErrorDomain]) return WEB_E_LOST;
    switch (error.code) {
        case NSURLErrorTimedOut: return WEB_E_TIMED_OUT;
        case NSURLErrorCannotFindHost:
        case NSURLErrorDNSLookupFailed: return WEB_E_NOT_FOUND;
        case NSURLErrorCannotConnectToHost:
        case NSURLErrorInternationalRoamingOff:
        case NSURLErrorDataNotAllowed:
        case NSURLErrorNotConnectedToInternet: return WEB_E_UNREACHABLE;
        case NSURLErrorServerCertificateHasBadDate:
        case NSURLErrorServerCertificateNotYetValid: return WEB_E_EXPIRED;
        // Apple says the same of a certificate for another name.
        case NSURLErrorServerCertificateUntrusted:
        case NSURLErrorServerCertificateHasUnknownRoot: return WEB_E_UNTRUSTED;
        case NSURLErrorSecureConnectionFailed:
        case NSURLErrorClientCertificateRejected:
        case NSURLErrorClientCertificateRequired: return WEB_E_TLS;
        case NSURLErrorBadURL:
        case NSURLErrorUnsupportedURL:
        case NSURLErrorAppTransportSecurityRequiresSecureConnection: return WEB_E_ADDRESS;
        default: return WEB_E_LOST;
    }
}

- (void)URLSession:(NSURLSession *)session
                          task:(NSURLSessionTask *)t
    willPerformHTTPRedirection:(NSHTTPURLResponse *)response
                    newRequest:(NSURLRequest *)request
             completionHandler:(void (^)(NSURLRequest *))completionHandler {
    if (redirects == 0) return completionHandler(nil);
    pthread_mutex_lock(&lock);
    BOOL tooMany = ++followed > redirects;
    pthread_mutex_unlock(&lock);
    NSURL *to = request.URL;
    BOOL allowed = [response.URL.scheme.lowercaseString isEqualToString:@"https"] &&
                   [to.scheme.lowercaseString isEqualToString:@"https"] && to.host.length && !to.user && !to.password;
#ifdef WEB_TEST_BUILD
    allowed = allowed && testReaches(to.host);
#endif
    if (tooMany || !allowed) {
        [self fail:tooMany ? WEB_E_REDIRECTS : WEB_E_REDIRECT];
        return completionHandler(nil);
    }
    // A request of its own, so that nothing the caller sent goes along: any header can have a token in it.
    NSMutableURLRequest *next = [NSMutableURLRequest requestWithURL:to];
    next.timeoutInterval = NEVER;
    completionHandler(next);
}

- (void)URLSession:(NSURLSession *)session
                   task:(NSURLSessionTask *)t
    didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
      completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completionHandler {
    // A question for a password or a certificate of ours is never answered from the user's keychain.
    if (![challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust])
        return completionHandler(NSURLSessionAuthChallengeRejectProtectionSpace, nil);
#ifdef WEB_TEST_BUILD
    SecTrustRef trust = challenge.protectionSpace.serverTrust;
    uint32_t why = 0;
    if (testTrusts(trust, &why))
        return completionHandler(NSURLSessionAuthChallengeUseCredential, [NSURLCredential credentialForTrust:trust]);
    if (why) {
        pthread_mutex_lock(&lock);
        certificateError = why;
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
    NSHTTPURLResponse *http = (NSHTTPURLResponse *)response;
    NSMutableData *headers = [NSMutableData new];
    [http.allHeaderFields enumerateKeysAndObjectsUsingBlock:^(NSString *name, NSString *value, BOOL *stop) {
        for (NSString *part in @[ name.lowercaseString, value ]) {
            [headers appendData:[part dataUsingEncoding:NSUTF8StringEncoding]];
            [headers appendBytes:"" length:1];
        }
    }];
    BOOL large = headers.length > MOST_HEADER_BYTES ||
                 (response.expectedContentLength > 0 && (uint64_t)response.expectedContentLength > maxBytes);
    if (large) [self fail:WEB_E_TOO_LARGE];
    BOOL open = [self add:WEB_HEAD number:(uint32_t)http.statusCode data:headers];
    completionHandler(open ? NSURLSessionResponseAllow : NSURLSessionResponseCancel);
}

- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)t didReceiveData:(NSData *)data {
    [self addBody:data];
}

- (BOOL)addBody:(NSData *)data {
    pthread_mutex_lock(&lock);
    total += data.length;
    BOOL over = total > maxBytes;
    pthread_mutex_unlock(&lock);
    if (over) [self fail:WEB_E_TOO_LARGE];
    // Apple's may be in pieces and point into its own memory: keep a flat copy.
    return [self add:WEB_BYTES number:0 data:[NSData dataWithBytes:data.bytes length:data.length]];
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)t didCompleteWithError:(NSError *)error {
    if ([t isKindOfClass:NSURLSessionWebSocketTask.class]) {
        NSInteger status = [t.response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)t.response).statusCode : 101;
        if (status != 101) return [self fail:status == 401 || status == 403 ? WEB_E_TOKEN : WEB_E_NO_SOCKET];
        return [self fail:error ? reason(error) : WEB_E_LOST];
    }
    if (!error) {
        [self add:WEB_DONE number:0 data:nil];
        return;
    }
    pthread_mutex_lock(&lock);
    uint32_t why = certificateError ? certificateError : reason(error);
    pthread_mutex_unlock(&lock);
    // The network can go away after the request went out.
    if (why == WEB_E_UNREACHABLE && t.countOfBytesSent > 0) why = WEB_E_LOST;
    [self fail:why];
}

// MARK: - WebSocket

- (void)URLSession:(NSURLSession *)session
          webSocketTask:(NSURLSessionWebSocketTask *)t
    didOpenWithProtocol:(NSString *)protocol {
    pthread_mutex_lock(&lock);
    opened = YES;
    pthread_mutex_unlock(&lock);
    [self add:WEB_OPENED number:0 data:nil];
}

- (void)URLSession:(NSURLSession *)session
       webSocketTask:(NSURLSessionWebSocketTask *)t
    didCloseWithCode:(NSURLSessionWebSocketCloseCode)code
              reason:(NSData *)reason {
    [self fail:WEB_E_STOPPED];
}

/// Asks for one message. The next is asked for when this one has been taken, so at most one waits here and a server that is
/// faster than its reader is held up.
- (void)hear:(NSURLSessionTask *)t {
    // Whole and binary messages alike: T3 Code sends JSON either way.
    [(NSURLSessionWebSocketTask *)t receiveMessageWithCompletionHandler:^(NSURLSessionWebSocketMessage *message, NSError *error) {
        if (message) {
            BOOL text = message.type == NSURLSessionWebSocketMessageTypeString;
            [self add:WEB_TEXT number:0 data:text ? [message.string dataUsingEncoding:NSUTF8StringEncoding] : message.data];
        } else if ([error.domain isEqualToString:NSPOSIXErrorDomain] && error.code == EMSGSIZE) {
            [self fail:WEB_E_TOO_LARGE];
        }
        // Of any other error the delegate says why.
    }];
}

- (int32_t)say:(NSData *)bytes {
    pthread_mutex_lock(&lock);
    NSURLSessionTask *t = opened ? task : nil;
    pthread_mutex_unlock(&lock);
    NSString *text = [[NSString alloc] initWithData:bytes encoding:NSUTF8StringEncoding];
    if (!text || ![t isKindOfClass:NSURLSessionWebSocketTask.class]) return 0;
    // A failure ends the task, and the delegate says so.
    [(NSURLSessionWebSocketTask *)t sendMessage:[[NSURLSessionWebSocketMessage alloc] initWithString:text]
                              completionHandler:^(NSError *error) {}];
    return 1;
}

// MARK: - Network.framework

static uint32_t reasonOf(nw_error_t error) {
    int code = error ? nw_error_get_error_code(error) : 0;
    switch (error ? nw_error_get_error_domain(error) : nw_error_domain_invalid) {
        case nw_error_domain_tls:
            if (code == errSSLCertExpired || code == errSSLCertNotYetValid) return WEB_E_EXPIRED;
            if (code == errSSLHostNameMismatch) return WEB_E_WRONG_NAME;
            if (code == errSSLUnknownRootCert || code == errSSLNoRootCert || code == errSSLXCertChainInvalid || code == errSSLBadCert)
                return WEB_E_UNTRUSTED;
            return WEB_E_TLS;
        case nw_error_domain_posix:
            return code == ETIMEDOUT ? WEB_E_TIMED_OUT
                   : code == ECONNREFUSED || code == EHOSTUNREACH || code == ENETUNREACH ? WEB_E_UNREACHABLE
                                                                                         : WEB_E_LOST;
        default: return WEB_E_LOST;
    }
}

- (void)receive:(nw_connection_t)c {
    nw_connection_receive(c, 1, 64 * 1024, ^(dispatch_data_t content, nw_content_context_t context, bool complete, nw_error_t error) {
        if (content && ![self addBody:(NSData *)content]) return;
        // Without TLS's goodbye the answer was cut short.
        if (error) return [self fail:reasonOf(error)];
        if (!complete) return [self receive:c];
        [self add:WEB_DONE number:0 data:nil];
    });
}

- (void)connect:(NSString *)address port:(uint32_t)port name:(NSString *)name saying:(NSData *)request {
    nw_parameters_configure_protocol_block_t tls = ^(nw_protocol_options_t all) {
        sec_protocol_options_t options = nw_tls_copy_sec_protocol_options(all);
        sec_protocol_options_set_tls_server_name(options, name.UTF8String);
        sec_protocol_options_set_min_tls_protocol_version(options, tls_protocol_version_TLSv12);
        sec_protocol_options_add_tls_application_protocol(options, "http/1.1");
#ifdef WEB_TEST_BUILD
        // A block of our own replaces the system's check, so it repeats that for every chain that isn't the test's.
        sec_protocol_options_set_verify_block(
            options,
            ^(sec_protocol_metadata_t metadata, sec_trust_t given, sec_protocol_verify_complete_t complete) {
                SecTrustRef trust = sec_trust_copy_ref(given);
                uint32_t why = 0;
                BOOL ok = testTrusts(trust, &why);
                if (!ok && !why) {
                    ok = SecTrustEvaluateWithError(trust, NULL);
                    why = ok ? 0 : WEB_E_UNTRUSTED;
                }
                CFRelease(trust);
                pthread_mutex_lock(&self->lock);
                self->certificateError = why;
                pthread_mutex_unlock(&self->lock);
                complete(ok);
            },
            dispatch_get_global_queue(QOS_CLASS_UTILITY, 0));
#endif
    };
    nw_parameters_t parameters = nw_parameters_create_secure_tcp(tls, NW_PARAMETERS_DEFAULT_CONFIGURATION);
    // A proxy would look the name up again.
    nw_parameters_set_prefer_no_proxy(parameters, true);
    NSString *service = [NSString stringWithFormat:@"%u", port];
    nw_connection_t c = nw_connection_create(nw_endpoint_create_host(address.UTF8String, service.UTF8String), parameters);
    nw_connection_set_queue(c, dispatch_queue_create("web.pipe", DISPATCH_QUEUE_SERIAL));
    dispatch_data_t bytes = dispatch_data_create(request.bytes, request.length, nil, DISPATCH_DATA_DESTRUCTOR_DEFAULT);
    __weak Exchange *weak = self;
    nw_connection_set_state_changed_handler(c, ^(nw_connection_state_t state, nw_error_t error) {
        Exchange *me = weak;
        if (state == nw_connection_state_ready) {
            nw_connection_send(c, bytes, NW_CONNECTION_DEFAULT_MESSAGE_CONTEXT, false, ^(nw_error_t failed) {
                if (failed) [weak fail:reasonOf(failed)];
            });
            [me receive:c];
        } else if (me && (state == nw_connection_state_waiting || state == nw_connection_state_failed)) {
            // `waiting` means that Apple would try again later. This address was the one to try, now.
            pthread_mutex_lock(&me->lock);
            uint32_t why = me->certificateError ? me->certificateError : reasonOf(error);
            pthread_mutex_unlock(&me->lock);
            [me fail:why];
        } else if (state == nw_connection_state_cancelled) {
            nw_connection_set_state_changed_handler(c, nil);
        }
    });
    connection = c;
    nw_connection_start(c);
}

@end

/// A session for one exchange: whoever starts its task then calls `finishTasksAndInvalidate`. With one session for all,
/// URLSession uses connections again, and there it often misses that the server hung up in the middle of an answer. The
/// request then waits for its time limit.
static NSURLSession *session(void) {
    static NSURLSessionConfiguration *c;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        // Nothing is kept: no cache, cookies or passwords, neither on disk nor in memory.
        c = NSURLSessionConfiguration.ephemeralSessionConfiguration;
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
        // Left alone, URLSession sends the macOS version and the user's languages. It also asks for gzip, and then a small
        // answer could grow past the limit.
        c.HTTPAdditionalHeaders = @{
            @"User-Agent" : @"Clawban", @"Accept-Language" : @"en", @"Accept" : @"*/*", @"Accept-Encoding" : @"identity",
        };
    });
    return [NSURLSession sessionWithConfiguration:c];
}

// MARK: - The C functions

static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;
static NSMutableDictionary<NSNumber *, Exchange *> *g_open;

static Exchange *find(uint64_t id) {
    pthread_mutex_lock(&g_lock);
    Exchange *found = g_open[@(id)];
    pthread_mutex_unlock(&g_lock);
    return found;
}

static uint64_t keep(Exchange *exchange) {
    static uint64_t last;
    if (!exchange) return 0;
    pthread_mutex_lock(&g_lock);
    if (!g_open) g_open = [NSMutableDictionary new];
    uint64_t id = ++last;
    g_open[@(id)] = exchange;
    pthread_mutex_unlock(&g_lock);
    return id;
}

/// An exchange that has already failed, so that the caller hears why in the usual place.
static uint64_t refuse(uint32_t why) {
    Exchange *exchange = [Exchange new];
    [exchange fail:why];
    return keep(exchange);
}

static NSString *text(const uint8_t *bytes, size_t len) {
    return len ? [[NSString alloc] initWithBytes:bytes length:len encoding:NSUTF8StringEncoding] : @"";
}

/// A request for `url` with these headers, or nil when that isn't allowed. `secure` may go anywhere. `plain` only to
/// `127.0.0.1`, unless the user typed the address: any name is looked up, also `localhost`, and may turn out to be another
/// machine.
static NSMutableURLRequest *requestTo(NSString *url, NSString *secure, NSString *plain, BOOL typed, const uint8_t *headers,
                                      size_t headers_len) {
    NSURL *address = [NSURL URLWithString:url ?: @""];
    NSString *scheme = address.scheme.lowercaseString;
    if (!address.host.length || address.user || address.password) return nil;
    BOOL here = [address.host isEqualToString:@"127.0.0.1"];
    if (![scheme isEqualToString:secure] && !([scheme isEqualToString:plain] && (typed || here))) return nil;
#ifdef WEB_TEST_BUILD
    if (!testReaches(address.host)) return nil;
#endif
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:address];
    request.timeoutInterval = NEVER;
    if (headers_len == 0) return request;
    // What follows the last NUL is nothing.
    NSArray<NSString *> *parts = [text(headers, headers_len) componentsSeparatedByString:@"\0"];
    if (parts.count % 2 == 0) return nil;
    NSCharacterSet *control = NSCharacterSet.controlCharacterSet;
    for (NSUInteger i = 0; i + 1 < parts.count; i += 2) {
        NSString *name = parts[i], *value = parts[i + 1];
        // A line break would start a header of its own.
        if (!name.length || [name containsString:@":"] || [name rangeOfCharacterFromSet:control].length ||
            [value rangeOfCharacterFromSet:control].length)
            return nil;
        [request setValue:value forHTTPHeaderField:name];
    }
    return request;
}

uint64_t WEB(ask)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len, const uint8_t *body,
                  size_t body_len, uint32_t post, uint32_t typed, uint64_t timeout_ms, uint64_t max_bytes, uint32_t redirects) {
    @autoreleasepool {
        NSMutableURLRequest *request = requestTo(text(url, url_len), @"https", @"http", typed, headers, headers_len);
        if (!request) return refuse(WEB_E_ADDRESS);
        if (post) {
            request.HTTPMethod = @"POST";
            request.HTTPBody = [NSData dataWithBytes:body length:body_len];
        }
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        exchange->maxBytes = max_bytes;
        exchange->redirects = redirects;
        NSURLSession *own = session();
        [exchange start:[own dataTaskWithRequest:request] within:timeout_ms];
        [own finishTasksAndInvalidate];
        return keep(exchange);
    }
}

uint64_t WEB(connect)(const uint8_t *url, size_t url_len, const uint8_t *headers, size_t headers_len, uint64_t timeout_ms,
                      uint64_t max_bytes) {
    @autoreleasepool {
        // No `wss`: nothing the app talks to over a socket is on another machine.
        NSMutableURLRequest *request = requestTo(text(url, url_len), @"", @"ws", NO, headers, headers_len);
        if (!request) return refuse(WEB_E_ADDRESS);
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        NSURLSession *own = session();
        NSURLSessionWebSocketTask *task = [own webSocketTaskWithRequest:request];
        task.maximumMessageSize = (NSInteger)MIN(max_bytes, (uint64_t)NSIntegerMax);
        [exchange start:task within:timeout_ms];
        [own finishTasksAndInvalidate];
        return keep(exchange);
    }
}

int32_t WEB(say)(uint64_t id, const uint8_t *bytes, size_t len) {
    @autoreleasepool {
        return [find(id) say:[NSData dataWithBytes:bytes length:len]];
    }
}

uint64_t WEB(lookup)(const uint8_t *host, size_t host_len, uint64_t timeout_ms) {
    @autoreleasepool {
        NSString *name = text(host, host_len);
        if (!name.length || [name containsString:@"\0"]) return refuse(WEB_E_ADDRESS);
#ifdef WEB_TEST_BUILD
        if (!testReaches(name)) return refuse(WEB_E_ADDRESS);
#endif
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        [exchange startClock:timeout_ms];
        // `getaddrinfo` can't be stopped. After a cancel or the time limit it ends alone, and its answer is dropped.
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
            struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM}, *found = NULL;
            if (getaddrinfo(name.UTF8String, NULL, &hints, &found) != 0) return [exchange fail:WEB_E_NOT_FOUND];
            NSMutableData *addresses = [NSMutableData new];
            for (struct addrinfo *a = found; a; a = a->ai_next) {
                char out[INET6_ADDRSTRLEN];
                const void *raw = a->ai_family == AF_INET ? (void *)&((struct sockaddr_in *)a->ai_addr)->sin_addr
                                                          : (void *)&((struct sockaddr_in6 *)a->ai_addr)->sin6_addr;
                if (inet_ntop(a->ai_family, raw, out, sizeof out)) [addresses appendBytes:out length:strlen(out) + 1];
            }
            freeaddrinfo(found);
            [exchange add:WEB_BYTES number:0 data:addresses];
        });
        return keep(exchange);
    }
}

uint64_t WEB(pipe)(const uint8_t *address, size_t address_len, uint32_t port, const uint8_t *name, size_t name_len,
                   const uint8_t *request, size_t request_len, uint64_t timeout_ms, uint64_t max_bytes) {
    @autoreleasepool {
        NSString *number = text(address, address_len), *server = text(name, name_len);
        // Anything but a number would be looked up again, and that is what this function is there to prevent.
        struct in6_addr parsed;
        BOOL numeric = number && (inet_pton(AF_INET, number.UTF8String, &parsed) == 1 || inet_pton(AF_INET6, number.UTF8String, &parsed) == 1);
        if (!numeric || !server.length || port == 0 || port > 65535) return refuse(WEB_E_ADDRESS);
#ifdef WEB_TEST_BUILD
        if (!testReaches(number)) return refuse(WEB_E_ADDRESS);
#endif
        Exchange *exchange = [Exchange new];
        if (!exchange) return 0;
        exchange->maxBytes = max_bytes;
        [exchange connect:number port:port name:server saying:[NSData dataWithBytes:request length:request_len]];
        [exchange startClock:timeout_ms];
        return keep(exchange);
    }
}

int32_t WEB(watch)(uint64_t id) {
    @autoreleasepool {
        Exchange *exchange = find(id);
        return exchange ? fcntl(exchange->ends[0], F_DUPFD_CLOEXEC, 0) : -1;
    }
}

void WEB(unwatch)(int32_t fd) {
    if (fd >= 0) close(fd);
}

int32_t WEB(take)(uint64_t id, uint8_t *buffer, size_t size, uint64_t *len, uint32_t *number) {
    @autoreleasepool {
        *len = 0;
        *number = WEB_E_STOPPED;
        Exchange *exchange = find(id);
        return exchange ? [exchange take:buffer size:size len:len number:number] : WEB_FAILED;
    }
}

void WEB(close)(uint64_t id) {
    @autoreleasepool {
        pthread_mutex_lock(&g_lock);
        Exchange *exchange = g_open[@(id)];
        [g_open removeObjectForKey:@(id)];
        pthread_mutex_unlock(&g_lock);
        [exchange fail:WEB_E_STOPPED];
    }
}
