// Loopback-only authenticated HTTP/1.1 + WebSocket + SSE reverse-proxy front door for `clawban-workshop`.
// Binds strictly to 127.0.0.1:<front-door> and [::1]:<front-door> -> 127.0.0.1:<app-port>, enforces strict Host + Origin + per-World
// HttpOnly/SameSite=Strict cookie or bootstrap header authentication (403 on failure, never forwarded upstream),
// executes S2 event-order schedules (HoldUntil/Delay/Drop/Duplicate) with bounded queues, records 100% traffic
// telemetry, and tears down cleanly with 0 leaked sockets.
#include <arpa/inet.h>
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

enum {
    P_RESERVED_MCP_PORT = 47821,
    P_MAX_CONNS = 64,
    P_MAX_RULES = 64,
    P_MAX_FLOWS = 256,
    P_MAX_HDR_BYTES = 65536,
    P_MAX_BODY_BYTES = 4 * 1024 * 1024,
    P_MAX_OTEL_QUEUE_BYTES = 16 * 1024 * 1024,
    P_MAX_WS_FRAME = 256 * 1024,
    P_READ_TIMEOUT_MS = 15000,
    P_ACT_PASS = 0,
    P_ACT_HOLD = 1,
    P_ACT_DELAY = 2,
    P_ACT_DROP = 3,
    P_ACT_DUP = 4,
};

struct proxy_rule {
    uint64_t id;
    int action;
    uint64_t delay_ms;
    uint32_t dup_count;
    char m_transport[16];
    char m_method[16];
    char m_path[256];
    uint64_t m_occ;
    uint64_t hits;
    char r_transport[16];
    char r_method[16];
    char r_path[256];
    uint64_t r_occ;
};

struct proxy_hold {
    struct proxy_hold *next;
    char r_transport[16];
    char r_method[16];
    char r_path[256];
    uint64_t r_occ;
    uint64_t r_seen;
    uint64_t bytes;
    int released;
};

struct proxy_flow {
    uint64_t seq;
    char transport[16];
    char method[16];
    char path[256];
    uint16_t status;
    uint64_t start_us;
    uint64_t duration_us;
    char state[16];
    char detail[96];
    char traceparent[64];
};

struct proxy_server;

struct proxy_conn {
    int in_use;
    int finished;
    int client_fd;
    int upstream_fd;
    pthread_t tid;
    struct proxy_server *srv;
};

typedef int64_t (*ask_fn)(const uint8_t *text, size_t len); // a question to Blood; it runs on the connection thread
enum server_kind { FRONT_DOOR, OTLP_RECEIVER, POSTHOG_STUB };
struct proxy_server {
    uint64_t handle;
    struct proxy_server *next;
    uint16_t front_port;
    uint16_t upstream_port;
    char token[129];
    size_t token_len;
    char cookie_name[40];
    int listen_fd, listen_fd6; // 127.0.0.1 and ::1; the second is -1 where the Mac has no IPv6
    int wake_pipe[2];
    pthread_t accept_tid;

    pthread_mutex_t lock;
    pthread_cond_t hold_cond;
    _Atomic int stopping;

    struct proxy_conn conns[P_MAX_CONNS];

    struct proxy_rule rules[P_MAX_RULES];
    size_t rule_count;
    uint64_t cap_bytes;
    uint64_t cap_messages;
    uint64_t cap_duration_ms;

    struct proxy_hold *holds;
    uint64_t held_count;
    uint64_t held_bytes;

    struct proxy_flow flows[P_MAX_FLOWS];
    size_t flow_head;
    size_t flow_count;
    uint64_t started_ns;
    uint64_t next_seq;
    uint64_t total_requests;
    uint64_t total_rejected;
    enum server_kind kind;
    // FRONT_DOOR: 1 = the path is a bundler's module. OTLP_RECEIVER: 1 = the batch decodes. POSTHOG_STUB: how to answer the path (`posthog_answer`).
    ask_fn ask;
    uint8_t *otel_q[64]; size_t otel_ql[64]; size_t otel_qh, otel_qc, otel_qbytes; uint64_t otel_rx, otel_drop; // received bodies until they are polled
};

static pthread_mutex_t g_proxy_lock = PTHREAD_MUTEX_INITIALIZER;
static struct proxy_server *g_proxies = NULL;
static uint64_t g_next_handle = 0;

static uint64_t now_ns(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }

static void close_fd(int *fd) {
    if (*fd >= 0) {
        close(*fd);
        *fd = -1;
    }
}

static int ci_eq(const char *a, const char *b) {
    while (*a && *b) {
        if (tolower((unsigned char)*a) != tolower((unsigned char)*b)) return 0;
        a++;
        b++;
    }
    return *a == 0 && *b == 0;
}

static int ci_starts_with(const char *s, const char *prefix) {
    while (*prefix) {
        if (tolower((unsigned char)*s) != tolower((unsigned char)*prefix)) return 0;
        s++;
        prefix++;
    }
    return 1;
}

static int ci_contains(const char *h, const char *n) { for (; *h; h++) if (ci_starts_with(h, n)) return 1; return 0; }
static int append_fmt(char *buf, size_t cap, size_t *len, const char *fmt, ...) __attribute__((format(printf, 4, 5)));
static int append_fmt(char *buf, size_t cap, size_t *len, const char *fmt, ...) {
    if (*len >= cap) return -1;
    va_list ap; va_start(ap, fmt); int n = vsnprintf(buf + *len, cap - *len, fmt, ap); va_end(ap);
    if (n < 0 || (size_t)n >= cap - *len) return -1;
    *len += (size_t)n; return 0;
}
static int parse_content_length(const char *s, size_t *out) {
    if (!s || !s[0]) return -1;
    uint64_t v = 0;
    for (const char *p = s; *p; p++) {
        if (*p < '0' || *p > '9') return -1;
        uint64_t d = (uint64_t)(*p - '0');
        if (v > (UINT64_MAX - d) / 10ULL) return -1;
        v = v * 10ULL + d;
    }
    if (v > SIZE_MAX) return -1;
    *out = (size_t)v; return 0;
}

// Constant-time equality for cryptographic token verification.
static int ct_eq(const char *a, size_t alen, const char *b, size_t blen) {
    if (alen != blen || alen == 0) return 0;
    unsigned char diff = 0;
    for (size_t i = 0; i < alen; i++) diff |= (unsigned char)(a[i] ^ b[i]);
    return diff == 0;
}

// Whether a trimmed `Authorization` value is `Bearer <the World's own front-door token>`.
static int is_world_bearer(const char *val, const char *token, size_t token_len) {
    if (strncasecmp(val, "Bearer", 6) != 0 || (val[6] != ' ' && val[6] != '\t')) return 0;
    const char *bt = val + 6;
    while (*bt == ' ' || *bt == '\t') bt++;
    return ct_eq(bt, strlen(bt), token, token_len);
}

static void trim_ws(const char *src, size_t len, char *dst, size_t cap) {
    size_t start = 0;
    while (start < len && (src[start] == ' ' || src[start] == '\t' || src[start] == '\r' || src[start] == '\n')) start++;
    size_t end = len;
    while (end > start && (src[end - 1] == ' ' || src[end - 1] == '\t' || src[end - 1] == '\r' || src[end - 1] == '\n')) end--;
    size_t n = end - start;
    if (n >= cap) n = cap - 1;
    memcpy(dst, src + start, n);
    dst[n] = 0;
}

static void sanitize_field(const char *src, char *dst, size_t cap) {
    size_t j = 0;
    for (size_t i = 0; src[i] && j + 1 < cap; i++) {
        unsigned char c = (unsigned char)src[i];
        dst[j++] = (c == '\t' || c == '\r' || c == '\n' || c < 0x20) ? ' ' : (char)c;
    }
    dst[j] = 0;
}

static int write_all(int fd, const void *buf, size_t len) {
    const uint8_t *p = (const uint8_t *)buf;
    size_t left = len;
    while (left > 0) {
        ssize_t n = send(fd, p, left, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            return -1;
        }
        if (n == 0) return -1;
        p += n;
        left -= (size_t)n;
    }
    return 0;
}

static int transport_matches(const char *rule_t, const char *req_t) {
    if (!rule_t[0]) return 1;
    if (ci_eq(rule_t, req_t)) return 1;
    // Allow S2 fetch/xhr/http rules to match front-door HTTP requests seamlessly.
    int rule_http = ci_eq(rule_t, "http") || ci_eq(rule_t, "fetch") || ci_eq(rule_t, "xhr");
    int req_http = ci_eq(req_t, "http") || ci_eq(req_t, "fetch") || ci_eq(req_t, "xhr") ||
                   ci_eq(req_t, "doc") || ci_eq(req_t, "script") || ci_eq(req_t, "img") || ci_eq(req_t, "style");
    return rule_http && req_http;
}

static int op_matches(const char *r_t, const char *r_m, const char *r_p,
                      const char *t, const char *m, const char *p) {
    if (!transport_matches(r_t, t)) return 0;
    if (r_m[0] && !ci_eq(r_m, m)) return 0;
    if (r_p[0] && strstr(p, r_p) == NULL) return 0;
    return 1;
}

static int is_hex_span(const char *s, size_t n, int *all_zero) {
    int zero = 1;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F'))) return 0;
        if (c != '0') zero = 0;
    }
    if (all_zero) *all_zero = zero;
    return 1;
}
static int is_valid_traceparent(const char *s) {
    int tz = 1, sz = 1;
    return strlen(s) == 55 && s[0] == '0' && s[1] == '0' && s[2] == '-' && s[35] == '-' && s[52] == '-'
        && is_hex_span(s + 3, 32, &tz) && !tz && is_hex_span(s + 36, 16, &sz) && !sz && is_hex_span(s + 53, 2, NULL);
}
static void mint_traceparent(char out[64]) {
    static const char hex[] = "0123456789abcdef";
    uint8_t r[24]; arc4random_buf(r, sizeof(r)); r[0] |= 1; r[16] |= 1;
    out[0] = '0'; out[1] = '0'; out[2] = '-'; out[35] = '-'; out[52] = '-'; out[53] = '0'; out[54] = '1'; out[55] = 0;
    for (int i = 0; i < 16; i++) { out[3 + i * 2] = hex[r[i] >> 4]; out[4 + i * 2] = hex[r[i] & 15]; }
    for (int i = 0; i < 8; i++) { out[36 + i * 2] = hex[r[16 + i] >> 4]; out[37 + i * 2] = hex[r[16 + i] & 15]; }
}

static uint64_t start_us_of(const struct proxy_server *srv, uint64_t t0) {
    uint64_t diff_us = t0 > srv->started_ns ? (t0 - srv->started_ns) / 1000 : 0;
    return diff_us > 0 ? diff_us : 1;
}

static void record_flow(struct proxy_server *srv, const char *transport, const char *method,
                        const char *path, uint16_t status, uint64_t start_us, uint64_t duration_us,
                        const char *state, const char *detail, const char *traceparent) {
    int is_module = srv->ask((const uint8_t *)path, strlen(path)) == 1;
    pthread_mutex_lock(&srv->lock);
    srv->total_requests++;
    if (is_module) { pthread_mutex_unlock(&srv->lock); return; } // counted, but a page load has hundreds and would push the calls out
    size_t idx = (srv->flow_head + srv->flow_count) % P_MAX_FLOWS;
    if (srv->flow_count == P_MAX_FLOWS) {
        srv->flow_head = (srv->flow_head + 1) % P_MAX_FLOWS;
    } else {
        srv->flow_count++;
    }
    struct proxy_flow *f = &srv->flows[idx];
    f->seq = ++srv->next_seq;
    sanitize_field(transport, f->transport, sizeof(f->transport));
    sanitize_field(method, f->method, sizeof(f->method));
    sanitize_field(path, f->path, sizeof(f->path));
    f->status = status;
    f->start_us = start_us;
    f->duration_us = duration_us;
    sanitize_field(state, f->state, sizeof(f->state));
    sanitize_field(detail, f->detail, sizeof(f->detail));
    sanitize_field(traceparent ? traceparent : "", f->traceparent, sizeof(f->traceparent));
    pthread_mutex_unlock(&srv->lock);
}

static void signal_complete(struct proxy_server *srv, const char *transport, const char *method, const char *path) {
    pthread_mutex_lock(&srv->lock);
    int woke = 0;
    for (struct proxy_hold *h = srv->holds; h != NULL; h = h->next) {
        if (h->released) continue;
        if (op_matches(h->r_transport, h->r_method, h->r_path, transport, method, path)) {
            h->r_seen++;
            uint64_t want = h->r_occ > 0 ? h->r_occ : 1;
            if (h->r_seen >= want) {
                h->released = 1;
                woke = 1;
            }
        }
    }
    if (woke) pthread_cond_broadcast(&srv->hold_cond);
    pthread_mutex_unlock(&srv->lock);
}

struct eval_result {
    int action;
    uint64_t delay_ms;
    uint32_t dup_count;
    char r_transport[16];
    char r_method[16];
    char r_path[256];
    uint64_t r_occ;
};

static struct eval_result eval_rule(struct proxy_server *srv, const char *transport, const char *method, const char *path) {
    struct eval_result out = {0};
    out.action = P_ACT_PASS;
    pthread_mutex_lock(&srv->lock);
    for (size_t i = 0; i < srv->rule_count; i++) {
        struct proxy_rule *r = &srv->rules[i];
        if (!op_matches(r->m_transport, r->m_method, r->m_path, transport, method, path)) continue;
        r->hits++;
        if (r->m_occ > 0 && r->hits != r->m_occ) continue;
        out.action = r->action;
        out.delay_ms = r->delay_ms;
        out.dup_count = r->dup_count;
        strlcpy(out.r_transport, r->r_transport, sizeof(out.r_transport));
        strlcpy(out.r_method, r->r_method, sizeof(out.r_method));
        strlcpy(out.r_path, r->r_path, sizeof(out.r_path));
        out.r_occ = r->r_occ;
        break;
    }
    pthread_mutex_unlock(&srv->lock);
    return out;
}

static int wait_hold(struct proxy_server *srv, const struct eval_result *ev, uint64_t bytes) {
    struct proxy_hold h = {0};
    strlcpy(h.r_transport, ev->r_transport, sizeof(h.r_transport));
    strlcpy(h.r_method, ev->r_method, sizeof(h.r_method));
    strlcpy(h.r_path, ev->r_path, sizeof(h.r_path));
    h.r_occ = ev->r_occ;
    h.bytes = bytes;

    pthread_mutex_lock(&srv->lock);
    if (atomic_load(&srv->stopping) || srv->held_count >= srv->cap_messages || srv->held_bytes + bytes > srv->cap_bytes) {
        int stopping = atomic_load(&srv->stopping);
        pthread_mutex_unlock(&srv->lock);
        return stopping ? -1 : 0;
    }
    h.next = srv->holds;
    srv->holds = &h;
    srv->held_count++;
    srv->held_bytes += bytes;

    uint64_t cap_ms = srv->cap_duration_ms > 0 ? srv->cap_duration_ms : 15000;
    uint64_t deadline = now_ns() + cap_ms * 1000000ULL;
    while (!h.released && !atomic_load(&srv->stopping)) {
        uint64_t cur = now_ns();
        if (cur >= deadline) break;
        uint64_t rem = deadline - cur;
        struct timespec rel = { .tv_sec = (time_t)(rem / 1000000000ULL), .tv_nsec = (long)(rem % 1000000000ULL) };
        (void)pthread_cond_timedwait_relative_np(&srv->hold_cond, &srv->lock, &rel);
    }

    struct proxy_hold **pp = &srv->holds;
    while (*pp && *pp != &h) pp = &(*pp)->next;
    if (*pp == &h) *pp = h.next;
    if (srv->held_count > 0) srv->held_count--;
    srv->held_bytes = srv->held_bytes >= bytes ? (srv->held_bytes - bytes) : 0;
    int stopping = atomic_load(&srv->stopping);
    int was_released = h.released;
    pthread_mutex_unlock(&srv->lock);
    if (stopping) return -1;
    return was_released ? 1 : 0;
}

static int wait_delay(struct proxy_server *srv, uint64_t delay_ms) {
    pthread_mutex_lock(&srv->lock);
    uint64_t cap_ms = srv->cap_duration_ms > 0 ? srv->cap_duration_ms : 15000;
    if (delay_ms > cap_ms) delay_ms = cap_ms;
    uint64_t deadline = now_ns() + delay_ms * 1000000ULL;
    while (!atomic_load(&srv->stopping)) {
        uint64_t cur = now_ns();
        if (cur >= deadline) break;
        uint64_t rem = deadline - cur;
        struct timespec rel = { .tv_sec = (time_t)(rem / 1000000000ULL), .tv_nsec = (long)(rem % 1000000000ULL) };
        (void)pthread_cond_timedwait_relative_np(&srv->hold_cond, &srv->lock, &rel);
    }
    int stopping = atomic_load(&srv->stopping);
    pthread_mutex_unlock(&srv->lock);
    return stopping ? -1 : 0;
}

static int connect_family(int family, uint16_t port) {
    int fd = socket(family, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    (void)fcntl(fd, F_SETFD, FD_CLOEXEC);
    int yes = 1;
    (void)setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof(yes));
    struct sockaddr_in v4 = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    struct sockaddr_in6 v6 = {.sin6_family = AF_INET6, .sin6_port = htons(port), .sin6_addr = in6addr_loopback};
    int rc = family == AF_INET ? connect(fd, (struct sockaddr *)&v4, sizeof(v4)) : connect(fd, (struct sockaddr *)&v6, sizeof(v6));
    if (rc == 0) return fd;
    close(fd);
    return -1;
}

// The app's server on 127.0.0.1, or on ::1 when it only listens there. `worlds_probe` picks the address the same way.
static int connect_upstream(uint16_t port) {
    int fd = connect_family(AF_INET, port);
    return fd >= 0 ? fd : connect_family(AF_INET6, port);
}

static void send_simple_response(int fd, int status, const char *reason, const char *extra_hdr, const char *body) {
    char resp[1024];
    size_t blen = body ? strlen(body) : 0;
    int n = snprintf(resp, sizeof(resp),
        "HTTP/1.1 %d %s\r\n"
        "Content-Type: text/plain; charset=utf-8\r\n"
        "Content-Length: %zu\r\n"
        "Cache-Control: no-store\r\n"
        "%s"
        "Connection: close\r\n\r\n",
        status, reason, blen, extra_hdr ? extra_hdr : "");
    if (n > 0 && (size_t)n < sizeof(resp)) {
        (void)write_all(fd, resp, (size_t)n);
        if (blen > 0) (void)write_all(fd, body, blen);
    }
}

// Takes the oldest queued batch out; the caller holds `lock`, has checked `otel_qc > 0` and frees the result.
static uint8_t *otel_pop(struct proxy_server *srv, size_t *n) {
    uint8_t *p = srv->otel_q[srv->otel_qh]; *n = srv->otel_ql[srv->otel_qh];
    srv->otel_q[srv->otel_qh] = NULL; srv->otel_ql[srv->otel_qh] = 0;
    srv->otel_qh = (srv->otel_qh + 1) % 64; srv->otel_qc--; srv->otel_qbytes -= *n;
    return p;
}

// Keeps `body` until it is polled; the oldest ones make room. The caller holds the lock, and gives `body` away.
static void otel_push(struct proxy_server *srv, uint8_t *body, size_t len) {
    while (srv->otel_qc > 0 && (srv->otel_qc == 64 || srv->otel_qbytes + len > P_MAX_OTEL_QUEUE_BYTES)) {
        size_t n; uint8_t *old = otel_pop(srv, &n);
        memset(old, 0, n); free(old); srv->otel_drop++;
    }
    size_t at = (srv->otel_qh + srv->otel_qc++) % 64;
    srv->otel_q[at] = body; srv->otel_ql[at] = len; srv->otel_qbytes += len;
}

// The name by which `host` asks for this server at its own port, or NULL for a stranger's: with it, a page whose DNS points here
// would reach the server. An exporter of traces only ever uses the address.
static const char *own_name(const struct proxy_server *srv, const char *host) {
    static const char *const names[] = { "127.0.0.1", "localhost" };
    for (int i = 0; i < (srv->kind == OTLP_RECEIVER ? 1 : 2); i++) {
        char want[40];
        snprintf(want, sizeof(want), "%s:%u", names[i], (unsigned)srv->front_port);
        if (strcmp(host, want) == 0) return names[i];
    }
    return NULL;
}

// Whether `origin` is a page of this Mac: http, `localhost` or 127.0.0.1, and nothing but a port after it.
static int is_loopback_origin(const char *origin) {
    static const char *const starts[] = { "http://localhost", "http://127.0.0.1" };
    for (int i = 0; i < 2; i++) {
        size_t n = strlen(starts[i]);
        if (strncmp(origin, starts[i], n) != 0) continue;
        const char *rest = origin + n;
        if (!rest[0]) return 1;
        if (rest[0] == ':' && rest[1] && strlen(rest) <= 6 && strspn(rest + 1, "0123456789") == strlen(rest + 1)) return 1;
    }
    return 0;
}

static int cookie_has_token(const char *cookie_hdr, const char *cookie_name, const char *token, size_t token_len) {
    size_t name_len = strlen(cookie_name);
    const char *p = cookie_hdr;
    while (*p) {
        while (*p == ' ' || *p == '\t' || *p == ';') p++;
        if (!*p) break;
        const char *semi = strchr(p, ';');
        size_t part_len = semi ? (size_t)(semi - p) : strlen(p);
        const char *eq = memchr(p, '=', part_len);
        if (eq) {
            size_t klen = (size_t)(eq - p);
            while (klen > 0 && (p[klen - 1] == ' ' || p[klen - 1] == '\t')) klen--;
            if (klen == name_len && memcmp(p, cookie_name, name_len) == 0) {
                const char *v = eq + 1;
                size_t vlen = part_len - (size_t)(v - p);
                while (vlen > 0 && (*v == ' ' || *v == '\t')) { v++; vlen--; }
                while (vlen > 0 && (v[vlen - 1] == ' ' || v[vlen - 1] == '\t')) vlen--;
                if (ct_eq(v, vlen, token, token_len)) return 1;
            }
        }
        if (!semi) break;
        p = semi + 1;
    }
    return 0;
}

// Removes all Workshop front-door session cookies (`__clawban_ws_*`) from Cookie before forwarding upstream.
static void strip_front_door_cookie(const char *cookie_hdr, const char *cookie_name, char *out, size_t cap) {
    size_t name_len = strlen(cookie_name);
    size_t used = 0;
    out[0] = 0;
    const char *p = cookie_hdr;
    while (*p) {
        while (*p == ' ' || *p == '\t' || *p == ';') p++;
        if (!*p) break;
        const char *semi = strchr(p, ';');
        size_t part_len = semi ? (size_t)(semi - p) : strlen(p);
        while (part_len > 0 && (p[part_len - 1] == ' ' || p[part_len - 1] == '\t')) part_len--;
        const char *eq = memchr(p, '=', part_len);
        int is_ours = 0;
        if (eq) {
            size_t klen = (size_t)(eq - p);
            while (klen > 0 && (p[klen - 1] == ' ' || p[klen - 1] == '\t')) klen--;
            if ((klen == name_len && memcmp(p, cookie_name, name_len) == 0) ||
                (klen >= 13 && memcmp(p, "__clawban_ws_", 13) == 0)) {
                is_ours = 1;
            }
        }
        if (!is_ours && part_len > 0) {
            if (used > 0 && used + 2 < cap) { out[used++] = ';'; out[used++] = ' '; }
            size_t copy = part_len < cap - 1 - used ? part_len : cap - 1 - used;
            memcpy(out + used, p, copy);
            used += copy;
            out[used] = 0;
        }
        if (!semi) break;
        p = semi + 1;
    }
}

static const char *classify_http_transport(const char *path, const char *accept, const char *sec_dest, int is_ws) {
    if (is_ws) return "ws";
    if (strstr(accept, "text/event-stream") != NULL || strstr(path, "/api/events") != NULL) return "sse";
    if (ci_eq(sec_dest, "document")) return "doc";
    if (ci_eq(sec_dest, "script")) return "script";
    if (ci_eq(sec_dest, "image")) return "img";
    if (ci_eq(sec_dest, "style")) return "style";
    // Fallback by path suffix for curl/non-browser clients without Sec-Fetch-Dest.
    const char *q = strchr(path, '?');
    size_t plen = q ? (size_t)(q - path) : strlen(path);
    if (plen == 1 && path[0] == '/') return "doc";
    if (plen >= 5 && ci_eq(path + plen - 5, ".html")) return "doc";
    if (plen >= 3 && memcmp(path + plen - 3, ".js", 3) == 0) return "script";
    if (plen >= 4 && (memcmp(path + plen - 4, ".gif", 4) == 0 || memcmp(path + plen - 4, ".png", 4) == 0 ||
                      memcmp(path + plen - 4, ".jpg", 4) == 0 || memcmp(path + plen - 4, ".svg", 4) == 0 ||
                      memcmp(path + plen - 4, ".ico", 4) == 0)) return "img";
    if (plen >= 4 && memcmp(path + plen - 4, ".css", 4) == 0) return "style";
    return "http";
}

// Reads bytes until `needle` appears or `cap` is reached, returning total bytes read and setting `*hdr_end`.
// -431 when the headers are longer than `cap`, -1 when they never came.
static ssize_t read_until_hdr_end(struct proxy_server *srv, int fd, uint8_t *buf, size_t cap, size_t *hdr_end) {
    size_t total = 0;
    uint64_t deadline = now_ns() + 5000000000ULL;
    while (total < cap) {
        if (atomic_load(&srv->stopping)) return -1;
        uint64_t cur = now_ns();
        if (cur >= deadline) return -1;
        struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
        int rc = poll(&pfd, 1, 50);
        if (rc < 0) { if (errno == EINTR) continue; return -1; }
        if (rc == 0) continue;
        ssize_t n = recv(fd, buf + total, cap - total, 0);
        if (n < 0) { if (errno == EINTR) continue; return -1; }
        if (n == 0) return total > 0 ? (ssize_t)total : -1;
        total += (size_t)n;
        for (size_t i = 0; i + 3 < total; i++) {
            if (buf[i] == '\r' && buf[i + 1] == '\n' && buf[i + 2] == '\r' && buf[i + 3] == '\n') {
                *hdr_end = i + 4;
                return (ssize_t)total;
            }
        }
    }
    return -431;
}

static int read_exact(struct proxy_server *srv, int fd, uint8_t *buf, size_t want, uint64_t timeout_ms) {
    size_t got = 0;
    uint64_t deadline = now_ns() + (timeout_ms > 0 ? timeout_ms : P_READ_TIMEOUT_MS) * 1000000ULL;
    while (got < want) {
        if (atomic_load(&srv->stopping)) return -1;
        uint64_t cur = now_ns();
        if (cur >= deadline) return -1;
        uint64_t rem_ms = (deadline - cur) / 1000000ULL;
        int wait_ms = rem_ms < 50 ? (int)(rem_ms > 0 ? rem_ms : 1) : 50;
        struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
        int rc = poll(&pfd, 1, wait_ms);
        if (rc < 0) { if (errno == EINTR) continue; return -1; }
        if (rc == 0) continue;
        ssize_t n = recv(fd, buf + got, want - got, 0);
        if (n < 0) { if (errno == EINTR) continue; return -1; }
        if (n == 0) return -1;
        got += (size_t)n;
    }
    return 0;
}

// Reads away what the client of a refused request still sends, for a quarter of a second at most: closing with unread bytes resets
// the connection, and the client would lose the answer.
static void drain_refused(struct proxy_server *srv, int fd) {
    uint8_t sink[4096];
    uint64_t deadline = now_ns() + 250000000ULL;
    (void)shutdown(fd, SHUT_WR);
    while (now_ns() < deadline && !atomic_load(&srv->stopping)) {
        struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
        if (poll(&pfd, 1, 50) > 0 && recv(fd, sink, sizeof(sink), 0) <= 0) return;
    }
}

struct chunk_reader { struct proxy_server *srv; int fd; const uint8_t *pre; size_t pre_len, pre_pos, tmp_len, tmp_pos; uint8_t tmp[4096]; uint64_t deadline; };

static int cr_read(struct chunk_reader *cr, uint8_t *dst, size_t want) {
    size_t got = 0;
    while (got < want) {
        if (cr->pre_pos < cr->pre_len) {
            size_t t = cr->pre_len - cr->pre_pos; if (t > want - got) t = want - got;
            memcpy(dst + got, cr->pre + cr->pre_pos, t); cr->pre_pos += t; got += t; continue;
        }
        if (cr->tmp_pos < cr->tmp_len) {
            size_t t = cr->tmp_len - cr->tmp_pos; if (t > want - got) t = want - got;
            memcpy(dst + got, cr->tmp + cr->tmp_pos, t); cr->tmp_pos += t; got += t; continue;
        }
        if (atomic_load(&cr->srv->stopping)) return -1;
        uint64_t cur = now_ns(); if (cur >= cr->deadline) return -1;
        uint64_t rem = (cr->deadline - cur) / 1000000ULL;
        struct pollfd pfd = { .fd = cr->fd, .events = POLLIN, .revents = 0 };
        int rc = poll(&pfd, 1, rem < 50 ? (int)(rem ? rem : 1) : 50);
        if (rc < 0) { if (errno == EINTR) continue; return -1; }
        if (rc == 0) continue;
        ssize_t n = recv(cr->fd, cr->tmp, sizeof(cr->tmp), 0);
        if (n < 0) { if (errno == EINTR) continue; return -1; }
        if (n == 0) return -1;
        cr->tmp_len = (size_t)n; cr->tmp_pos = 0;
    }
    return 0;
}

// Decodes a complete HTTP/1.1 Transfer-Encoding: chunked body up to `max_bytes` (0 ok, -400 bad, -413 too big, -1 I/O).
static int read_chunked_body(struct proxy_server *srv, int fd, const uint8_t *pre, size_t pre_len,
                             size_t max_bytes, uint8_t **out_buf, size_t *out_len) {
    *out_buf = NULL; *out_len = 0;
    struct chunk_reader cr = { .srv = srv, .fd = fd, .pre = pre, .pre_len = pre_len, .deadline = now_ns() + P_READ_TIMEOUT_MS * 1000000ULL };
    uint8_t *buf = NULL; size_t len = 0, cap = 0;
    for (;;) {
        char line[128]; size_t llen = 0; int got_cr = 0;
        for (;;) {
            uint8_t c = 0; if (cr_read(&cr, &c, 1) != 0) { free(buf); return -1; }
            if (got_cr) { if (c != '\n') { free(buf); return -400; } break; }
            if (c == '\r') { got_cr = 1; continue; }
            if (llen + 1 >= sizeof(line)) { free(buf); return -400; }
            line[llen++] = (char)c;
        }
        line[llen] = 0; char *semi = strchr(line, ';'); if (semi) *semi = 0;
        size_t slen = strlen(line); while (slen && (line[slen - 1] == ' ' || line[slen - 1] == '\t')) line[--slen] = 0;
        if (!slen) { free(buf); return -400; }
        uint64_t csz = 0;
        for (size_t i = 0; i < slen; i++) {
            unsigned char ch = (unsigned char)line[i]; uint64_t d;
            if (ch >= '0' && ch <= '9') d = (uint64_t)(ch - '0');
            else if (ch >= 'a' && ch <= 'f') d = (uint64_t)(10 + ch - 'a');
            else if (ch >= 'A' && ch <= 'F') d = (uint64_t)(10 + ch - 'A');
            else { free(buf); return -400; }
            if (csz > (UINT64_MAX - d) / 16ULL) { free(buf); return -413; }
            csz = csz * 16ULL + d;
        }
        if (csz == 0) {
            size_t tb = 0, lc = 0; int pcr = 0;
            for (;;) {
                uint8_t c = 0; if (cr_read(&cr, &c, 1) != 0) { free(buf); return -1; }
                if (++tb > 8192) { free(buf); return -400; }
                if (pcr) { if (c != '\n') { free(buf); return -400; } if (!lc) break; lc = 0; pcr = 0; continue; }
                if (c == '\r') pcr = 1; else lc++;
            }
            break;
        }
        if (csz > max_bytes || len > max_bytes - (size_t)csz) { free(buf); return -413; }
        if (len + (size_t)csz + 1 > cap) {
            size_t nc = cap ? cap * 2 : 4096; while (nc < len + (size_t)csz + 1) nc *= 2;
            uint8_t *nb = realloc(buf, nc); if (!nb) { free(buf); return -1; }
            buf = nb; cap = nc;
        }
        if (cr_read(&cr, buf + len, (size_t)csz) != 0) { free(buf); return -1; }
        len += (size_t)csz;
        uint8_t crlf[2]; if (cr_read(&cr, crlf, 2) != 0) { free(buf); return -1; }
        if (crlf[0] != '\r' || crlf[1] != '\n') { free(buf); return -400; }
    }
    if (!buf && !(buf = calloc(1, 1))) return -1;
    buf[len] = 0; *out_buf = buf; *out_len = len; return 0;
}

// Reads the rest of a body of `want` bytes, or of a chunked one, into `*out`, with a spare byte after it. 0, -400 or -413.
static int read_whole_body(struct proxy_server *srv, int fd, const uint8_t *pre, size_t pre_len, int is_chunked, size_t want, uint8_t **out, size_t *out_len) {
    if (is_chunked) return read_chunked_body(srv, fd, pre, pre_len, P_MAX_BODY_BYTES, out, out_len);
    if (want > P_MAX_BODY_BYTES) return -413;
    if (!(*out = calloc(want + 1, 1))) return -400;
    *out_len = want;
    size_t have = pre_len < want ? pre_len : want;
    if (have > 0) memcpy(*out, pre, have);
    return have < want && read_exact(srv, fd, *out + have, want - have, P_READ_TIMEOUT_MS) != 0 ? -400 : 0;
}

// Answers as PostHog would to an account without flags, surveys or recordings, and keeps the body of events for `posthog.blood`.
// Nothing is sent on. It takes `body`.
static void serve_posthog(struct proxy_server *srv, int fd, const char *method, const char *target, const char *origin,
                          const char *asked_headers, uint8_t *body, size_t len) {
    enum { UNKNOWN, CONFIG, SCRIPT, LISTS, EVENTS }; // as in `posthog.blood`
    static const char *const answers[] = {
        [UNKNOWN] = "{}",
        [CONFIG] = "{\"supportedCompression\":[],\"featureFlags\":{},\"featureFlagPayloads\":{},\"flags\":{},\"errorsWhileComputingFlags\":false,"
                   "\"sessionRecording\":false,\"surveys\":false,\"heatmaps\":false,\"capturePerformance\":false,\"siteApps\":[],"
                   "\"toolbarParams\":{},\"isAuthenticated\":false}",
        [SCRIPT] = "",
        [LISTS] = "{\"flags\":[],\"group_type_mapping\":{},\"cohorts\":{},\"surveys\":[],\"earlyAccessFeatures\":[],\"experiments\":[]}",
        [EVENTS] = "{\"status\":1}",
    };
    int64_t kind = srv->ask((const uint8_t *)target, strcspn(target, "?"));
    if (kind < UNKNOWN || kind > EVENTS) kind = UNKNOWN;
    int is_preflight = ci_eq(method, "OPTIONS"), is_post = ci_eq(method, "POST");
    int status = is_preflight ? 204 : !is_post && !ci_eq(method, "GET") ? 405 : kind == UNKNOWN ? 404 : 200;
    const char *reason = status == 200 ? "OK" : status == 204 ? "No Content" : status == 404 ? "Not Found" : "Method Not Allowed";
    const char *answer = status == 204 ? "" : status == 200 ? answers[kind] : answers[UNKNOWN];

    if (status == 200 && kind == EVENTS && body && len > 0) {
        pthread_mutex_lock(&srv->lock);
        otel_push(srv, body, len); body = NULL;
        pthread_mutex_unlock(&srv->lock);
    }
    if (body) { memset(body, 0, len); free(body); }

    char out[2048];
    size_t n = 0;
    int full = append_fmt(out, sizeof(out), &n, "HTTP/1.1 %d %s\r\nContent-Type: %s\r\nCache-Control: no-store\r\nConnection: close\r\n",
                          status, reason, kind == SCRIPT ? "text/javascript" : "application/json");
    if (status != 204) full |= append_fmt(out, sizeof(out), &n, "Content-Length: %zu\r\n", strlen(answer));
    if (origin[0]) full |= append_fmt(out, sizeof(out), &n, "Access-Control-Allow-Origin: %s\r\nVary: Origin\r\n", origin);
    if (origin[0] && is_preflight) full |= append_fmt(out, sizeof(out), &n, "Access-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Max-Age: 600\r\n");
    if (origin[0] && is_preflight && asked_headers[0]) full |= append_fmt(out, sizeof(out), &n, "Access-Control-Allow-Headers: %s\r\n", asked_headers);
    full |= append_fmt(out, sizeof(out), &n, "\r\n%s", answer);
    if (!full) (void)write_all(fd, out, n);
}

// Relays a WebSocket connection after 101 Switching Protocols, applying S2 WS schedule rules to client->server frames.
static void relay_websocket(struct proxy_server *srv, int cfd, int ufd, const char *path,
                            const uint8_t *extra_up, size_t extra_up_len) {
    if (extra_up_len > 0) (void)write_all(cfd, extra_up, extra_up_len);
    uint8_t frame_buf[P_MAX_WS_FRAME + 16];
    uint8_t up_buf[16384];

    while (!atomic_load(&srv->stopping)) {
        struct pollfd pfds[2] = {
            { .fd = cfd, .events = POLLIN, .revents = 0 },
            { .fd = ufd, .events = POLLIN, .revents = 0 },
        };
        int rc = poll(pfds, 2, 50);
        if (rc < 0) { if (errno == EINTR) continue; break; }
        if (rc == 0) continue;

        if (pfds[1].revents & (POLLIN | POLLHUP | POLLERR)) {
            ssize_t n = recv(ufd, up_buf, sizeof(up_buf), 0);
            if (n <= 0) break;
            if (write_all(cfd, up_buf, (size_t)n) != 0) break;
        }
        if (pfds[0].revents & (POLLIN | POLLHUP | POLLERR)) {
            uint64_t t0 = now_ns();
            uint8_t h2[2];
            if (read_exact(srv, cfd, h2, 2, P_READ_TIMEOUT_MS) != 0) break;
            size_t flen = 2;
            frame_buf[0] = h2[0];
            frame_buf[1] = h2[1];
            int opcode = h2[0] & 0x0F;
            int masked = (h2[1] & 0x80) != 0;
            uint64_t plen = (uint64_t)(h2[1] & 0x7F);
            if (plen == 126) {
                uint8_t ext[2];
                if (read_exact(srv, cfd, ext, 2, P_READ_TIMEOUT_MS) != 0) break;
                memcpy(frame_buf + flen, ext, 2);
                flen += 2;
                plen = ((uint64_t)ext[0] << 8) | (uint64_t)ext[1];
            } else if (plen == 127) {
                uint8_t ext[8];
                if (read_exact(srv, cfd, ext, 8, P_READ_TIMEOUT_MS) != 0) break;
                memcpy(frame_buf + flen, ext, 8);
                flen += 8;
                plen = 0;
                for (int i = 0; i < 8; i++) plen = (plen << 8) | (uint64_t)ext[i];
            }
            if (masked) {
                if (read_exact(srv, cfd, frame_buf + flen, 4, P_READ_TIMEOUT_MS) != 0) break;
                flen += 4;
            }
            if (plen > P_MAX_WS_FRAME) break;
            if (plen > 0) {
                if (read_exact(srv, cfd, frame_buf + flen, (size_t)plen, P_READ_TIMEOUT_MS) != 0) break;
                flen += (size_t)plen;
            }
            if (opcode == 8) {
                (void)write_all(ufd, frame_buf, flen);
                break;
            }
            struct eval_result ev = eval_rule(srv, "ws", "WS", path);
            if (ev.action == P_ACT_DROP) {
                record_flow(srv, "ws", "WS", path, 101, start_us_of(srv, t0), (now_ns() - t0) / 1000, "dropped", "Dropped WS frame", "");
                continue;
            }
            const char *det = "ws send";
            const char *st = "done";
            if (ev.action == P_ACT_HOLD) {
                int hr = wait_hold(srv, &ev, flen);
                if (hr < 0) break;
                det = hr ? "Released after hold" : "Hold cap expired";
            } else if (ev.action == P_ACT_DELAY && ev.delay_ms > 0) {
                if (wait_delay(srv, ev.delay_ms) < 0) break;
                st = "delayed";
                det = "Delayed WS frame";
            }
            if (write_all(ufd, frame_buf, flen) != 0) break;
            if (ev.action == P_ACT_DUP) {
                uint32_t copies = ev.dup_count > 5 ? 5 : (ev.dup_count == 0 ? 1 : ev.dup_count);
                for (uint32_t c = 0; c < copies; c++) (void)write_all(ufd, frame_buf, flen);
                det = "Duplicated WS frame";
            }
            record_flow(srv, "ws", "WS", path, 101, start_us_of(srv, t0), (now_ns() - t0) / 1000, st, det, "");
            signal_complete(srv, "ws", "WS", path);
        }
    }
}

static void forward_once_discard(uint16_t upstream_port, const uint8_t *req_hdr, size_t req_hdr_len,
                                 const uint8_t *body, size_t body_len) {
    int fd = connect_upstream(upstream_port);
    if (fd < 0) return;
    if (write_all(fd, req_hdr, req_hdr_len) == 0 && (body_len == 0 || write_all(fd, body, body_len) == 0)) {
        uint8_t sink[4096];
        struct pollfd pfd = { .fd = fd, .events = POLLIN, .revents = 0 };
        for (int i = 0; i < 60; i++) {
            if (poll(&pfd, 1, 50) <= 0) break;
            ssize_t n = recv(fd, sink, sizeof(sink), 0);
            if (n <= 0) break;
        }
    }
    close(fd);
}

static void *conn_worker(void *arg) {
    struct proxy_conn *conn = (struct proxy_conn *)arg;
    struct proxy_server *srv = conn->srv;
    int cfd = conn->client_fd;
    uint64_t t0 = now_ns();

    uint8_t *hdr_buf = malloc(P_MAX_HDR_BYTES + 1);
    uint8_t *out_hdr = malloc(P_MAX_HDR_BYTES + 1024);
    uint8_t *resp_buf = malloc(P_MAX_HDR_BYTES + 1);
    uint8_t *body_buf = NULL;
    if (!hdr_buf || !out_hdr || !resp_buf) {
        free(hdr_buf); free(out_hdr); free(resp_buf);
        goto done;
    }

    size_t hdr_end = 0;
    ssize_t total = read_until_hdr_end(srv, cfd, hdr_buf, P_MAX_HDR_BYTES, &hdr_end);
    if (total == -431) goto hdr_too_large;
    if (total <= 0 || hdr_end == 0) goto cleanup;
    uint8_t saved_first_body = hdr_buf[hdr_end];
    hdr_buf[hdr_end] = 0;

    // Parse request line: METHOD TARGET HTTP/1.x
    char *line_end = strstr((char *)hdr_buf, "\r\n");
    if (!line_end) { send_simple_response(cfd, 400, "Bad Request", NULL, "Malformed request line\n"); goto cleanup; }
    *line_end = 0;
    char method[16] = {0}, target[1024] = {0}, version[16] = {0};
    if (sscanf((char *)hdr_buf, "%15s %1023s %15s", method, target, version) != 3) {
        send_simple_response(cfd, 400, "Bad Request", NULL, "Malformed request line\n");
        goto cleanup;
    }

    char host_val[256] = {0}, origin_val[256] = {0}, cookie_val[4096] = {0};
    char token_hdr[256] = {0}, upgrade_val[64] = {0};
    char sec_fetch_site[64] = {0}, sec_fetch_dest[64] = {0}, accept_val[256] = {0}, traceparent_val[64] = {0}, ctype[128] = {0}, cenc[64] = {0};
    char asked_headers[512] = {0};
    int host_count = 0, has_origin = 0, has_cl = 0, has_te = 0, is_chunked = 0, authed_bearer = 0;
    size_t content_len = 0, out_len = 0;

    // Build filtered upstream request headers in one pass (checked bounds on every append).
    if (append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, "%s %s HTTP/1.1\r\n", method, target) != 0) goto hdr_too_large;

    char *p = line_end + 2, *hdr_limit = (char *)hdr_buf + hdr_end - 2;
    while (p < hdr_limit) {
        char *next = strstr(p, "\r\n"); if (!next) break;
        size_t llen = (size_t)(next - p); if (llen == 0) break;
        char *colon = memchr(p, ':', llen);
        if (colon) {
            char hname[128] = {0}, hval[4096] = {0};
            trim_ws(p, (size_t)(colon - p), hname, sizeof(hname));
            trim_ws(colon + 1, llen - (size_t)(colon + 1 - p), hval, sizeof(hval));
            if (ci_eq(hname, "Host")) { host_count++; strlcpy(host_val, hval, sizeof(host_val)); }
            else if (ci_eq(hname, "Origin")) { has_origin = 1; strlcpy(origin_val, hval, sizeof(origin_val)); }
            else if (ci_eq(hname, "Cookie")) {
                if (cookie_val[0]) strlcat(cookie_val, "; ", sizeof(cookie_val));
                strlcat(cookie_val, hval, sizeof(cookie_val));
            } else if (ci_eq(hname, "X-Clawban-World-Token")) strlcpy(token_hdr, hval, sizeof(token_hdr));
            else if (ci_eq(hname, "Authorization") && is_world_bearer(hval, srv->token, srv->token_len)) authed_bearer = 1; // never forwarded
            else if (ci_eq(hname, "traceparent")) strlcpy(traceparent_val, hval, sizeof(traceparent_val));
            else if (ci_eq(hname, "Content-Length")) {
                size_t parsed_cl = 0;
                if (has_cl || parse_content_length(hval, &parsed_cl) != 0) { send_simple_response(cfd, 400, "Bad Request", NULL, "Invalid or duplicate Content-Length\n"); goto cleanup; }
                has_cl = 1; content_len = parsed_cl;
            } else if (ci_eq(hname, "Transfer-Encoding")) { has_te = 1; if (ci_contains(hval, "chunked")) is_chunked = 1; }
            else if (ci_eq(hname, "Connection") || ci_eq(hname, "Accept-Encoding")) { /* rewritten */ }
            else {
                if (ci_eq(hname, "Upgrade")) strlcpy(upgrade_val, hval, sizeof(upgrade_val));
                else if (ci_eq(hname, "Sec-Fetch-Site")) strlcpy(sec_fetch_site, hval, sizeof(sec_fetch_site));
                else if (ci_eq(hname, "Sec-Fetch-Dest")) strlcpy(sec_fetch_dest, hval, sizeof(sec_fetch_dest));
                else if (ci_eq(hname, "Accept")) strlcpy(accept_val, hval, sizeof(accept_val));
                else if (ci_eq(hname, "Content-Type")) { strlcpy(ctype, hval, sizeof(ctype)); ctype[strcspn(ctype, "; \t")] = 0; }
                else if (ci_eq(hname, "Content-Encoding")) strlcpy(cenc, hval, sizeof(cenc));
                else if (ci_eq(hname, "Access-Control-Request-Headers")) strlcpy(asked_headers, hval, sizeof(asked_headers));
                if (out_len + llen + 3 >= P_MAX_HDR_BYTES) goto hdr_too_large;
                memcpy(out_hdr + out_len, p, llen); out_len += llen; out_hdr[out_len++] = '\r'; out_hdr[out_len++] = '\n';
            }
        }
        p = next + 2;
    }

    if ((has_cl && has_te) || (has_te && !is_chunked)) { send_simple_response(cfd, 400, "Bad Request", NULL, "Conflicting Content-Length and Transfer-Encoding\n"); goto cleanup; }

    // === STRICT SECURITY GATE: Host, Origin, Sec-Fetch-Site, Per-World Token ===
    // `localhost` and 127.0.0.1 are two origins to a browser, so a page of one name may not ask by the other.
    const char *name = host_count == 1 ? own_name(srv, host_val) : NULL;
    char own_origin[64] = {0};
    if (name) snprintf(own_origin, sizeof(own_origin), "http://%s:%u", name, (unsigned)srv->front_port);
    int host_ok = name != NULL;
    int origin_ok = !has_origin || ci_eq(origin_val, own_origin);
    int fetch_site_ok = !ci_eq(sec_fetch_site, "cross-site");
    if (srv->kind == POSTHOG_STUB) { // any page on this Mac's own loopback may send its events here, also by the other name
        origin_ok = !has_origin || is_loopback_origin(origin_val);
        fetch_site_ok = fetch_site_ok || has_origin;
    }

    int authed_cookie = cookie_val[0] ? cookie_has_token(cookie_val, srv->cookie_name, srv->token, srv->token_len) : 0;
    int authed_header = ct_eq(token_hdr, strlen(token_hdr), srv->token, srv->token_len);
    // An SDK of PostHog sends no token of ours, and what the stand-in gets goes nowhere.
    int authed = srv->kind == POSTHOG_STUB || authed_header || authed_bearer || (srv->kind == FRONT_DOOR && authed_cookie);

    if (!host_ok || !origin_ok || !fetch_site_ok || !authed) {
        pthread_mutex_lock(&srv->lock);
        srv->total_rejected++;
        pthread_mutex_unlock(&srv->lock);
        int code = (srv->kind == OTLP_RECEIVER && host_ok && origin_ok && fetch_site_ok && !authed) ? 401 : 403;
        const char *reason = code == 401 ? "Unauthorized" : "Forbidden";
        const char *extra = code == 401 ? "WWW-Authenticate: Bearer\r\n" : NULL;
        const char *why = !host_ok ? "Forbidden: invalid Host header\n"
                        : !origin_ok ? "Forbidden: cross-origin request rejected\n"
                        : !fetch_site_ok ? "Forbidden: cross-site request rejected\n"
                        : (code == 401 ? "Unauthorized: missing or invalid OTLP bearer token\n"
                                       : "Forbidden: missing or invalid Clawban Workshop token\n");
        send_simple_response(cfd, code, reason, extra, why);
        drain_refused(srv, cfd);
        goto cleanup;
    }

    // Restore the first body byte (which sat at hdr_buf[hdr_end]) before reading request bodies.
    hdr_buf[hdr_end] = saved_first_body;
    size_t already = (size_t)total > hdr_end ? ((size_t)total - hdr_end) : 0;

    if (srv->kind == POSTHOG_STUB) {
        uint8_t *copy = NULL; size_t take = 0;
        int bad = read_whole_body(srv, cfd, hdr_buf + hdr_end, already, is_chunked, has_cl ? content_len : already, &copy, &take);
        if (bad == -400) { free(copy); goto cleanup; }
        serve_posthog(srv, cfd, method, target, origin_val, asked_headers, copy, bad ? 0 : take);
        goto cleanup;
    }

    // Written now that the name is known to be ours: the app sees the one that the browser used, with its own port.
    if (srv->kind == FRONT_DOOR) {
        if (append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, "Host: %s:%u\r\n", name, (unsigned)srv->upstream_port) != 0) goto hdr_too_large;
        if (has_origin && append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, "Origin: http://%s:%u\r\n", name, (unsigned)srv->upstream_port) != 0) goto hdr_too_large;
    }

    if (srv->kind == OTLP_RECEIVER) {
        if (!ci_eq(method, "POST")) { send_simple_response(cfd, 405, "Method Not Allowed", NULL, "POST required\n"); goto cleanup; }
        target[strcspn(target, "?")] = 0;
        int traces = strcmp(target, "/v1/traces") == 0, is_pb = ci_eq(ctype, "application/x-protobuf"), is_gz = ci_eq(cenc, "gzip"), bad = 0;
        int known = traces || strcmp(target, "/v1/metrics") == 0 || strcmp(target, "/v1/logs") == 0;
        uint8_t *copy = NULL; size_t take = 0;
        bad = read_whole_body(srv, cfd, hdr_buf + hdr_end, already, is_chunked, has_cl ? content_len : already, &copy, &take);
        if (!known) bad = -404; // only after the body is read: closing with unread bytes resets the connection and loses the answer
        // Metrics and logs are accepted and discarded. A trace batch is queued only when Workshop can decode it.
        if (traces && !bad && ((!is_pb && ctype[0] && !ci_eq(ctype, "application/json")) || (!is_gz && cenc[0] && !ci_eq(cenc, "identity")))) bad = -415;
        if (traces && !bad) { copy[take++] = (uint8_t)(is_pb | is_gz << 1); if (srv->ask(copy, take) != 1) bad = -400; } // both readers leave a spare byte for the format
        pthread_mutex_lock(&srv->lock);
        srv->otel_rx += (uint64_t)traces; srv->otel_drop += (uint64_t)(traces && bad);
        if (traces && !bad) { otel_push(srv, copy, take); copy = NULL; }
        pthread_mutex_unlock(&srv->lock);
        if (copy) { memset(copy, 0, take); free(copy); }
        if (bad == -404) send_simple_response(cfd, 404, "Not Found", NULL, "Use /v1/traces\n");
        else if (bad == -413) send_simple_response(cfd, 413, "Payload Too Large", NULL, "OTLP payload too large\n");
        else if (bad == -415) send_simple_response(cfd, 415, "Unsupported Media Type", NULL, "Send application/x-protobuf or application/json, plain or gzip\n");
        else if (bad) send_simple_response(cfd, 400, "Bad Request", NULL, "Could not read the OTLP body\n");
        else {
            const char *okay = is_pb ? "HTTP/1.1 200 OK\r\nContent-Type: application/x-protobuf\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                     : "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 21\r\nConnection: close\r\n\r\n{\"partialSuccess\":{}}";
            (void)write_all(cfd, okay, strlen(okay));
        }
        goto cleanup;
    }

    // Dedicated bootstrap endpoint sets HttpOnly; SameSite=Strict cookie without touching child app.
    if (ci_eq(method, "POST") && strcmp(target, "/__clawban_bootstrap") == 0) {
        char set_cookie[256];
        size_t scl = 0;
        if (append_fmt(set_cookie, sizeof(set_cookie), &scl, "Set-Cookie: %s=%s; Path=/; HttpOnly; SameSite=Strict\r\n",
                       srv->cookie_name, srv->token) == 0) {
            send_simple_response(cfd, 204, "No Content", set_cookie, "");
        }
        goto cleanup;
    }

    // Read request body (bounded to P_MAX_BODY_BYTES; decode chunked completely before forwarding).
    size_t body_len = 0;
    if (is_chunked) {
        int crc = read_chunked_body(srv, cfd, hdr_buf + hdr_end, already, P_MAX_BODY_BYTES, &body_buf, &body_len);
        if (crc == -413) { send_simple_response(cfd, 413, "Payload Too Large", NULL, "Request body exceeds 4 MiB proxy cap\n"); goto cleanup; }
        if (crc == -400) { send_simple_response(cfd, 400, "Bad Request", NULL, "Malformed chunked request body\n"); goto cleanup; }
        if (crc != 0) goto cleanup;
    } else if (content_len > P_MAX_BODY_BYTES) {
        send_simple_response(cfd, 413, "Payload Too Large", NULL, "Request body exceeds 4 MiB proxy cap\n");
        goto cleanup;
    } else if (content_len > 0) {
        body_buf = malloc(content_len);
        if (!body_buf) goto cleanup;
        size_t take = already < content_len ? already : content_len;
        if (take > 0) memcpy(body_buf, hdr_buf + hdr_end, take);
        if (take < content_len && read_exact(srv, cfd, body_buf + take, content_len - take, P_READ_TIMEOUT_MS) != 0) goto cleanup;
        body_len = content_len;
    }

    // Re-attach child app cookies (stripped of all `__clawban_ws_*` cookies). X-Clawban-World-Token and an Authorization
    // that carries the World's own token never reach `out_hdr`; the app's own Authorization is copied whole like any other header.
    if (cookie_val[0]) {
        char cleaned_cookie[4096];
        strip_front_door_cookie(cookie_val, srv->cookie_name, cleaned_cookie, sizeof(cleaned_cookie));
        if (cleaned_cookie[0] && append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, "Cookie: %s\r\n", cleaned_cookie) != 0) goto hdr_too_large;
    }
    if ((has_cl || is_chunked) && append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, "Content-Length: %zu\r\n", body_len) != 0) goto hdr_too_large;
    int is_ws = ci_eq(upgrade_val, "websocket");
    if (!is_ws) {
        if (!is_valid_traceparent(traceparent_val)) mint_traceparent(traceparent_val);
        if (append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, "traceparent: %s\r\n", traceparent_val) != 0) goto hdr_too_large;
    }
    if (append_fmt((char *)out_hdr, P_MAX_HDR_BYTES, &out_len, is_ws ? "Connection: Upgrade\r\n\r\n" : "Connection: close\r\n\r\n") != 0) goto hdr_too_large;

    const char *transport = classify_http_transport(target, accept_val, sec_fetch_dest, is_ws);
    const char *sched_method = is_ws ? "WS" : (strcmp(transport, "sse") == 0 ? "SSE" : method);

    // Apply S2 event-order schedule for HTTP & SSE requests (WS frames are scheduled per-frame after 101).
    struct eval_result ev = {0};
    ev.action = P_ACT_PASS;
    const char *flow_state = "done";
    const char *flow_detail = "";
    if (!is_ws) {
        ev = eval_rule(srv, transport, sched_method, target);
        if (ev.action == P_ACT_DROP) {
            record_flow(srv, transport, method, target, 0, start_us_of(srv, t0), (now_ns() - t0) / 1000, "dropped", "Dropped by schedule", traceparent_val);
            send_simple_response(cfd, 503, "Service Unavailable", NULL, "Dropped by Workshop schedule\n");
            goto cleanup;
        } else if (ev.action == P_ACT_HOLD) {
            int hr = wait_hold(srv, &ev, body_len);
            if (hr < 0) goto cleanup;
            flow_detail = hr ? "Released after hold" : "Hold cap expired";
        } else if (ev.action == P_ACT_DELAY && ev.delay_ms > 0) {
            if (wait_delay(srv, ev.delay_ms) < 0) goto cleanup;
            flow_state = "delayed";
            flow_detail = "Delayed by schedule";
        }
    }

    // Connect to upstream child app on 127.0.0.1:<upstream_port>.
    int ufd = connect_upstream(srv->upstream_port);
    if (ufd < 0) {
        record_flow(srv, transport, method, target, 502, start_us_of(srv, t0), (now_ns() - t0) / 1000, "done", "Upstream unavailable", traceparent_val);
        send_simple_response(cfd, 502, "Bad Gateway", NULL, "Child world app is not accepting connections\n");
        goto cleanup;
    }
    pthread_mutex_lock(&srv->lock);
    conn->upstream_fd = ufd;
    pthread_mutex_unlock(&srv->lock);

    if (write_all(ufd, out_hdr, out_len) != 0 || (body_len > 0 && write_all(ufd, body_buf, body_len) != 0)) {
        record_flow(srv, transport, method, target, 502, start_us_of(srv, t0), (now_ns() - t0) / 1000, "done", "Upstream write failed", traceparent_val);
        goto cleanup;
    }

    size_t resp_hdr_end = 0;
    ssize_t resp_total = read_until_hdr_end(srv, ufd, resp_buf, P_MAX_HDR_BYTES, &resp_hdr_end);
    if (resp_total <= 0 || resp_hdr_end == 0) {
        record_flow(srv, transport, method, target, 502, start_us_of(srv, t0), (now_ns() - t0) / 1000, "done", "Empty upstream response", traceparent_val);
        send_simple_response(cfd, 502, "Bad Gateway", NULL, "Empty response from child app\n");
        goto cleanup;
    }

    unsigned status_code = 200;
    (void)sscanf((char *)resp_buf, "HTTP/%*u.%*u %u", &status_code);
    int resp_is_sse = 0;
    {
        char saved = (char)resp_buf[resp_hdr_end];
        resp_buf[resp_hdr_end] = 0;
        if (strstr((char *)resp_buf, "text/event-stream") != NULL || strstr((char *)resp_buf, "Text/Event-Stream") != NULL) {
            resp_is_sse = 1;
        }
        resp_buf[resp_hdr_end] = (uint8_t)saved;
    }
    if (resp_is_sse) transport = "sse";

    // Forward response headers, injecting W3C traceparent (Owned Worlds only) and HttpOnly cookie on token bootstrap.
    char extra_hdrs[384] = {0}; size_t eh = 0;
    if (!is_ws && traceparent_val[0]) (void)append_fmt(extra_hdrs, sizeof(extra_hdrs), &eh, "traceparent: %s\r\n", traceparent_val);
    if (!authed_cookie && (authed_header || authed_bearer)) (void)append_fmt(extra_hdrs, sizeof(extra_hdrs), &eh, "Set-Cookie: %s=%s; Path=/; HttpOnly; SameSite=Strict\r\n", srv->cookie_name, srv->token);
    if (eh > 0) { if (write_all(cfd, resp_buf, resp_hdr_end - 2) != 0 || write_all(cfd, extra_hdrs, eh) != 0 || write_all(cfd, "\r\n", 2) != 0) goto cleanup; }
    else if (write_all(cfd, resp_buf, resp_hdr_end) != 0) goto cleanup;

    size_t resp_extra = (size_t)resp_total > resp_hdr_end ? ((size_t)resp_total - resp_hdr_end) : 0;

    if (is_ws && status_code == 101) {
        record_flow(srv, "ws", "WS", target, 101, start_us_of(srv, t0), (now_ns() - t0) / 1000, "done", "WebSocket upgraded", "");
        signal_complete(srv, "ws", "WS", target);
        relay_websocket(srv, cfd, ufd, target, resp_buf + resp_hdr_end, resp_extra);
        goto cleanup;
    }

    // Stream response body chunks while monitoring client `cfd` for disconnects so SSE/keep-alive slots never leak.
    if (resp_extra > 0) {
        if (write_all(cfd, resp_buf + resp_hdr_end, resp_extra) != 0) goto cleanup;
        if (resp_is_sse) signal_complete(srv, "sse", "SSE", target);
    }
    uint8_t chunk[16384];
    while (!atomic_load(&srv->stopping)) {
        struct pollfd pfds[2] = { { .fd = ufd, .events = POLLIN }, { .fd = cfd, .events = POLLIN | POLLHUP | POLLERR } };
        int rc = poll(pfds, 2, 50);
        if (rc < 0) { if (errno == EINTR) continue; break; }
        if (rc == 0) continue;
        if (pfds[0].revents & (POLLIN | POLLHUP | POLLERR)) {
            ssize_t n = recv(ufd, chunk, sizeof(chunk), 0);
            if (n <= 0 || write_all(cfd, chunk, (size_t)n) != 0) break;
            if (resp_is_sse) signal_complete(srv, "sse", "SSE", target);
        }
        if (pfds[1].revents & (POLLHUP | POLLERR | POLLNVAL)) break;
        if (pfds[1].revents & POLLIN) {
            uint8_t drain[256]; ssize_t cn = recv(cfd, drain, sizeof(drain), MSG_DONTWAIT);
            if (cn == 0 || (cn < 0 && errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR)) break;
        }
    }

    if (!is_ws && ev.action == P_ACT_DUP) {
        uint32_t copies = ev.dup_count > 5 ? 5 : (ev.dup_count == 0 ? 1 : ev.dup_count);
        for (uint32_t c = 0; c < copies; c++) {
            forward_once_discard(srv->upstream_port, out_hdr, out_len, body_buf, body_len);
        }
        flow_detail = "Duplicated by schedule";
    }

    record_flow(srv, transport, method, target, (uint16_t)(status_code <= 999 ? status_code : 0),
                start_us_of(srv, t0), (now_ns() - t0) / 1000, flow_state, flow_detail, traceparent_val);
    signal_complete(srv, transport, resp_is_sse ? "SSE" : method, target);
    goto cleanup;

hdr_too_large:
    send_simple_response(cfd, 431, "Request Header Fields Too Large", NULL, "Header too large\n");
    drain_refused(srv, cfd);
cleanup:
    free(body_buf);
    free(resp_buf);
    free(out_hdr);
    free(hdr_buf);
done:
    pthread_mutex_lock(&srv->lock);
    close_fd(&conn->upstream_fd);
    close_fd(&conn->client_fd);
    conn->finished = 1;
    pthread_mutex_unlock(&srv->lock);
    return NULL;
}

static void reap_finished_conns(struct proxy_server *srv) {
    for (int i = 0; i < P_MAX_CONNS; i++) {
        pthread_t tid = 0;
        int join_it = 0;
        pthread_mutex_lock(&srv->lock);
        if (srv->conns[i].in_use && srv->conns[i].finished) {
            tid = srv->conns[i].tid;
            srv->conns[i].in_use = 0;
            srv->conns[i].finished = 0;
            join_it = 1;
        }
        pthread_mutex_unlock(&srv->lock);
        if (join_it) (void)pthread_join(tid, NULL);
    }
}

static void *accept_loop(void *arg) {
    struct proxy_server *srv = (struct proxy_server *)arg;
    while (1) {
        reap_finished_conns(srv);
        struct pollfd pfds[3] = {
            { .fd = srv->listen_fd, .events = POLLIN, .revents = 0 },
            { .fd = srv->wake_pipe[0], .events = POLLIN, .revents = 0 },
            { .fd = srv->listen_fd6, .events = POLLIN, .revents = 0 }, // poll passes over -1
        };
        int rc = poll(pfds, 3, 100);
        if (rc < 0) { if (errno == EINTR) continue; break; }
        if (atomic_load(&srv->stopping)) break;
        if (pfds[1].revents & POLLIN) {
            uint8_t drain[16];
            (void)read(srv->wake_pipe[0], drain, sizeof(drain));
            break;
        }
        if (!((pfds[0].revents | pfds[2].revents) & POLLIN)) continue;

        int cfd = accept(pfds[0].revents & POLLIN ? srv->listen_fd : srv->listen_fd6, NULL, NULL);
        if (cfd < 0) continue;
        (void)fcntl(cfd, F_SETFD, FD_CLOEXEC);
        int yes = 1;
        (void)setsockopt(cfd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof(yes));
        struct timeval rtv = { .tv_sec = P_READ_TIMEOUT_MS / 1000, .tv_usec = 0 };
        (void)setsockopt(cfd, SOL_SOCKET, SO_RCVTIMEO, &rtv, sizeof(rtv));

        int slot = -1;
        for (int attempt = 0; attempt < 10 && slot < 0; attempt++) {
            reap_finished_conns(srv);
            pthread_mutex_lock(&srv->lock);
            if (!atomic_load(&srv->stopping)) {
                for (int i = 0; i < P_MAX_CONNS; i++) if (!srv->conns[i].in_use) {
                    srv->conns[i] = (struct proxy_conn){ .in_use = 1, .client_fd = cfd, .upstream_fd = -1, .srv = srv };
                    slot = i; break;
                }
            }
            pthread_mutex_unlock(&srv->lock);
            if (slot < 0 && !atomic_load(&srv->stopping)) nanosleep(&(struct timespec){0, 2000000}, NULL);
        }
        if (slot < 0) {
            send_simple_response(cfd, 503, "Service Unavailable", NULL, "Proxy connection limit reached\n");
            close(cfd);
            continue;
        }
        if (pthread_create(&srv->conns[slot].tid, NULL, conn_worker, &srv->conns[slot]) != 0) {
            pthread_mutex_lock(&srv->lock);
            srv->conns[slot].in_use = 0;
            srv->conns[slot].client_fd = -1;
            pthread_mutex_unlock(&srv->lock);
            close(cfd);
        }
    }
    return NULL;
}

static struct proxy_server *find_proxy(uint64_t handle) {
    struct proxy_server *p = g_proxies;
    while (p && p->handle != handle) p = p->next;
    return p;
}

// Listens on [::1]:`port` as well: `localhost` is that address first, and whoever else took it would be sent the World's cookie.
// -1 when the port is taken there, -2 when this Mac has no IPv6.
static int listen_on_v6(uint16_t port) {
    int fd = socket(AF_INET6, SOCK_STREAM, 0);
    if (fd < 0) return -2;
    (void)fcntl(fd, F_SETFD, FD_CLOEXEC);
    int yes = 1;
    (void)setsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &yes, sizeof(yes));
    struct sockaddr_in6 addr = { .sin6_family = AF_INET6, .sin6_addr = IN6ADDR_LOOPBACK_INIT, .sin6_port = htons(port) };
    if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) == 0 && listen(fd, 64) == 0) return fd;
    int is_taken = errno == EADDRINUSE;
    close(fd);
    return is_taken ? -1 : -2;
}

static uint64_t start_loopback_server(enum server_kind kind, uint16_t upstream_port, ask_fn ask, const uint8_t *token,
                                      size_t token_len, uint16_t *front_port_out) {
    *front_port_out = 0;
    if ((kind == FRONT_DOOR && (upstream_port < 1024 || upstream_port == P_RESERVED_MCP_PORT)) || !ask || token_len > 128 || (kind != POSTHOG_STUB && token_len < 32)) return 0;

    int lfd = -1, lfd6 = -1;
    uint16_t front_port = 0;
    for (int tries = 0; tries < 16; tries++) {
        int fd = socket(AF_INET, SOCK_STREAM, 0);
        if (fd < 0) return 0;
        (void)fcntl(fd, F_SETFD, FD_CLOEXEC);
        int yes = 1;
        (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof(yes));
        struct sockaddr_in addr = {0};
        addr.sin_family = AF_INET;
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        addr.sin_port = 0;
        if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) { close(fd); return 0; }
        socklen_t alen = sizeof(addr);
        if (getsockname(fd, (struct sockaddr *)&addr, &alen) != 0) { close(fd); return 0; }
        uint16_t port = ntohs(addr.sin_port);
        if (port < 1024 || port == P_RESERVED_MCP_PORT || port == upstream_port) { close(fd); continue; }
        if (listen(fd, 64) != 0) { close(fd); return 0; }
        if (kind != OTLP_RECEIVER && (lfd6 = listen_on_v6(port)) == -1) { close(fd); continue; }
        if (lfd6 < 0) lfd6 = -1;
        lfd = fd;
        front_port = port;
        break;
    }
    if (lfd < 0) return 0;

    int wpipe[2] = { -1, -1 };
    if (pipe(wpipe) != 0 ||
        fcntl(wpipe[0], F_SETFD, FD_CLOEXEC) != 0 || fcntl(wpipe[1], F_SETFD, FD_CLOEXEC) != 0 ||
        fcntl(wpipe[0], F_SETFL, O_NONBLOCK) != 0 || fcntl(wpipe[1], F_SETFL, O_NONBLOCK) != 0) {
        close(lfd);
        close_fd(&lfd6);
        close_fd(&wpipe[0]);
        close_fd(&wpipe[1]);
        return 0;
    }

    struct proxy_server *srv = calloc(1, sizeof(*srv));
    if (!srv) {
        close(lfd);
        close_fd(&lfd6);
        close_fd(&wpipe[0]);
        close_fd(&wpipe[1]);
        return 0;
    }
    srv->front_port = front_port;
    srv->upstream_port = upstream_port;
    srv->started_ns = now_ns();
    srv->kind = kind;
    srv->ask = ask;
    if (token_len > 0) memcpy(srv->token, token, token_len);
    srv->token[token_len] = 0;
    srv->token_len = token_len;
    snprintf(srv->cookie_name, sizeof(srv->cookie_name), "__clawban_ws_%u", (unsigned)front_port);
    srv->listen_fd = lfd;
    srv->listen_fd6 = lfd6;
    srv->wake_pipe[0] = wpipe[0];
    srv->wake_pipe[1] = wpipe[1];
    srv->cap_bytes = P_MAX_BODY_BYTES;
    srv->cap_messages = 128;
    srv->cap_duration_ms = 15000;
    for (int i = 0; i < P_MAX_CONNS; i++) {
        srv->conns[i].client_fd = -1;
        srv->conns[i].upstream_fd = -1;
    }
    pthread_mutex_init(&srv->lock, NULL);
    pthread_cond_init(&srv->hold_cond, NULL);

    if (pthread_create(&srv->accept_tid, NULL, accept_loop, srv) != 0) {
        pthread_cond_destroy(&srv->hold_cond);
        pthread_mutex_destroy(&srv->lock);
        close(lfd);
        close_fd(&lfd6);
        close_fd(&wpipe[0]);
        close_fd(&wpipe[1]);
        free(srv);
        return 0;
    }

    pthread_mutex_lock(&g_proxy_lock);
    srv->handle = ++g_next_handle;
    srv->next = g_proxies;
    g_proxies = srv;
    uint64_t handle = srv->handle;
    pthread_mutex_unlock(&g_proxy_lock);

    *front_port_out = front_port;
    return handle;
}

uint64_t worlds_proxy_start(uint16_t upstream_port, const uint8_t *token, size_t token_len, ask_fn is_module, uint16_t *front_port_out) { return start_loopback_server(FRONT_DOOR, upstream_port, is_module, token, token_len, front_port_out); }
uint64_t worlds_otel_start(const uint8_t *token, size_t token_len, ask_fn check, uint16_t *otel_port_out) { return start_loopback_server(OTLP_RECEIVER, 0, check, token, token_len, otel_port_out); }
uint64_t worlds_posthog_start(ask_fn answer, uint16_t *port_out) { return start_loopback_server(POSTHOG_STUB, 0, answer, NULL, 0, port_out); }

void worlds_otel_poll(uint64_t handle, uint8_t *buf, size_t cap, uint64_t *len_out, uint64_t *rx_out, uint64_t *drop_out, uint64_t *rej_out) {
    *len_out = 0; *rx_out = 0; *drop_out = 0; *rej_out = 0;
    pthread_mutex_lock(&g_proxy_lock);
    struct proxy_server *srv = find_proxy(handle);
    if (!srv) { pthread_mutex_unlock(&g_proxy_lock); return; }
    pthread_mutex_lock(&srv->lock); pthread_mutex_unlock(&g_proxy_lock);
    *rx_out = srv->otel_rx; *drop_out = srv->otel_drop; *rej_out = srv->total_rejected;
    if (srv->otel_qc > 0) {
        *len_out = srv->otel_ql[srv->otel_qh]; // longer than `cap`: it stays queued for a call with a buffer that fits
        if (*len_out <= cap) { size_t n; uint8_t *p = otel_pop(srv, &n); memcpy(buf, p, n); memset(p, 0, n); free(p); }
    }
    pthread_mutex_unlock(&srv->lock);
}

static const char *next_nul(const uint8_t *buf, size_t len, size_t *pos) {
    if (*pos >= len) return NULL;
    const char *s = (const char *)(buf + *pos);
    const void *z = memchr(s, 0, len - *pos);
    if (!z) return NULL;
    *pos = (size_t)((const uint8_t *)z - buf) + 1;
    return s;
}

// Replaces the active event-order schedule on a running front-door proxy.
// `rules_buf` packs 12 NUL-terminated fields per rule:
// id, action, delay_ms, dup_count, m_transport, m_method, m_path, m_occ, r_transport, r_method, r_path, r_occ.
void worlds_proxy_set_schedule(uint64_t handle, const uint8_t *rules_buf, size_t rules_len,
                               uint64_t cap_bytes, uint64_t cap_messages, uint64_t cap_duration_ms) {
    pthread_mutex_lock(&g_proxy_lock);
    struct proxy_server *srv = find_proxy(handle);
    if (!srv) { pthread_mutex_unlock(&g_proxy_lock); return; }
    pthread_mutex_lock(&srv->lock);
    pthread_mutex_unlock(&g_proxy_lock);

    // Release any currently held requests before installing the new schedule.
    for (struct proxy_hold *h = srv->holds; h != NULL; h = h->next) h->released = 1;
    pthread_cond_broadcast(&srv->hold_cond);

    srv->cap_bytes = cap_bytes > 0 ? cap_bytes : P_MAX_BODY_BYTES;
    srv->cap_messages = cap_messages > 0 ? cap_messages : 128;
    srv->cap_duration_ms = cap_duration_ms > 0 ? cap_duration_ms : 15000;
    srv->rule_count = 0;

    size_t pos = 0;
    while (pos < rules_len && srv->rule_count < P_MAX_RULES) {
        const char *f[12];
        int ok = 1;
        for (int i = 0; i < 12; i++) {
            f[i] = next_nul(rules_buf, rules_len, &pos);
            if (!f[i]) { ok = 0; break; }
        }
        if (!ok) break;
        struct proxy_rule *r = &srv->rules[srv->rule_count++];
        memset(r, 0, sizeof(*r));
        r->id = strtoull(f[0], NULL, 10);
        if (strcmp(f[1], "holdUntil") == 0) r->action = P_ACT_HOLD;
        else if (strcmp(f[1], "delay") == 0) r->action = P_ACT_DELAY;
        else if (strcmp(f[1], "drop") == 0) r->action = P_ACT_DROP;
        else if (strcmp(f[1], "duplicate") == 0) r->action = P_ACT_DUP;
        else r->action = P_ACT_PASS;
        r->delay_ms = strtoull(f[2], NULL, 10);
        r->dup_count = (uint32_t)strtoul(f[3], NULL, 10);
        strlcpy(r->m_transport, f[4], sizeof(r->m_transport));
        strlcpy(r->m_method, f[5], sizeof(r->m_method));
        strlcpy(r->m_path, f[6], sizeof(r->m_path));
        r->m_occ = strtoull(f[7], NULL, 10);
        strlcpy(r->r_transport, f[8], sizeof(r->r_transport));
        strlcpy(r->r_method, f[9], sizeof(r->r_method));
        strlcpy(r->r_path, f[10], sizeof(r->r_path));
        r->r_occ = strtoull(f[11], NULL, 10);
    }
    pthread_mutex_unlock(&srv->lock);
}

// Snapshots captured front-door flows as tab-separated lines (`seq\ttransport\tmethod\tpath\tstatus\tduration_us\tstate\tdetail\ttraceparent\tstart_us\n`)
// along with cumulative total request and 403-rejection counters.
void worlds_proxy_poll(uint64_t handle, uint8_t *buf, size_t cap, uint64_t *len_out,
                       uint64_t *requests_out, uint64_t *rejected_out) {
    *len_out = 0;
    *requests_out = 0;
    *rejected_out = 0;
    pthread_mutex_lock(&g_proxy_lock);
    struct proxy_server *srv = find_proxy(handle);
    if (!srv) { pthread_mutex_unlock(&g_proxy_lock); return; }
    pthread_mutex_lock(&srv->lock);
    pthread_mutex_unlock(&g_proxy_lock);

    *requests_out = srv->total_requests;
    *rejected_out = srv->total_rejected;

    size_t used = 0;
    size_t start = srv->flow_count > 64 ? (srv->flow_count - 64) : 0;
    for (size_t i = start; i < srv->flow_count; i++) {
        size_t idx = (srv->flow_head + i) % P_MAX_FLOWS;
        const struct proxy_flow *f = &srv->flows[idx];
        char line[640];
        int n = snprintf(line, sizeof(line), "%llu\t%s\t%s\t%s\t%u\t%llu\t%s\t%s\t%s\t%llu\n",
                         (unsigned long long)f->seq, f->transport, f->method, f->path,
                         (unsigned)f->status, (unsigned long long)f->duration_us, f->state, f->detail, f->traceparent,
                         (unsigned long long)f->start_us);
        if (n <= 0 || (size_t)n >= sizeof(line) || used + (size_t)n > cap) break;
        memcpy(buf + used, line, (size_t)n);
        used += (size_t)n;
    }
    *len_out = (uint64_t)used;
    pthread_mutex_unlock(&srv->lock);
}

// Cleanly stops the front-door listener, wakes/joins every worker thread, and closes all sockets (0 leaks).
void worlds_proxy_stop(uint64_t handle) {
    pthread_mutex_lock(&g_proxy_lock);
    struct proxy_server **at = &g_proxies;
    struct proxy_server *srv = NULL;
    while (*at && (*at)->handle != handle) at = &(*at)->next;
    if (*at) {
        srv = *at;
        *at = srv->next;
    }
    pthread_mutex_unlock(&g_proxy_lock);
    if (!srv) return;

    pthread_mutex_lock(&srv->lock);
    atomic_store(&srv->stopping, 1);
    for (struct proxy_hold *h = srv->holds; h != NULL; h = h->next) h->released = 1;
    pthread_cond_broadcast(&srv->hold_cond);
    if (srv->listen_fd >= 0) (void)shutdown(srv->listen_fd, SHUT_RDWR);
    if (srv->listen_fd6 >= 0) (void)shutdown(srv->listen_fd6, SHUT_RDWR);
    for (int i = 0; i < P_MAX_CONNS; i++) {
        if (srv->conns[i].client_fd >= 0) (void)shutdown(srv->conns[i].client_fd, SHUT_RDWR);
        if (srv->conns[i].upstream_fd >= 0) (void)shutdown(srv->conns[i].upstream_fd, SHUT_RDWR);
    }
    pthread_mutex_unlock(&srv->lock);

    uint8_t b = 1;
    (void)write(srv->wake_pipe[1], &b, 1);
    (void)pthread_join(srv->accept_tid, NULL);

    for (int i = 0; i < P_MAX_CONNS; i++) {
        pthread_t tid = 0;
        int join_it = 0;
        pthread_mutex_lock(&srv->lock);
        if (srv->conns[i].in_use) {
            tid = srv->conns[i].tid;
            srv->conns[i].in_use = 0;
            join_it = 1;
        }
        pthread_mutex_unlock(&srv->lock);
        if (join_it) (void)pthread_join(tid, NULL);
    }

    for (size_t i = 0; i < 64; i++) if (srv->otel_q[i]) { memset(srv->otel_q[i], 0, srv->otel_ql[i]); free(srv->otel_q[i]); }
    close_fd(&srv->listen_fd);
    close_fd(&srv->listen_fd6);
    close_fd(&srv->wake_pipe[0]);
    close_fd(&srv->wake_pipe[1]);
    pthread_cond_destroy(&srv->hold_cond);
    pthread_mutex_destroy(&srv->lock);
    free(srv);
}
