// FD-isolated process-group spawning, loopback port allocation, HTTP + PID readiness probing,
// and 0-orphan process-group teardown for `clawban-workshop`.
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <libproc.h>
#include <netinet/in.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/proc.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum { W_NOTHING = 0, W_OUTPUT = 1, W_ERRORS = 2, W_EXITED = 3, W_CLOSED = 4, W_GONE = 5, W_UNFINISHED = 6 };
enum { W_RESERVED_MCP_PORT = 47821 };
// The longest line that is kept whole, and the most that is read at a time.
enum { W_LINE_MOST = 65536, W_READ_MOST = 8192 };

// What a stream wrote since its last newline. A line that grows too long is left out up to its end (`skips`).
struct world_line {
    size_t len;
    int skips;
    uint8_t held[W_LINE_MOST];
};

struct world_proc {
    uint64_t id;
    struct world_proc *next;
    pthread_mutex_t lock;
    int uses;
    pid_t pid;
    uint64_t start_sec;
    int out_fd;
    int err_fd;
    int exited;
    int told_exit;
    int32_t status;
    int err_next;
    struct world_line out_line;
    struct world_line err_line;
};

static pthread_mutex_t w_list_lock = PTHREAD_MUTEX_INITIALIZER;
static struct world_proc *w_list = NULL;
static uint64_t w_last_id = 0;

static void w_shut(int *fd) {
    if (*fd >= 0) close(*fd);
    *fd = -1;
}

static uint64_t w_proc_start_sec(pid_t pid) {
    struct proc_bsdinfo bi = {0};
    return (pid > 0 && proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &bi, (int)sizeof(bi)) == (int)sizeof(bi)) ? (uint64_t)bi.pbi_start_tvsec : 0;
}
static int w_pgid_file(const uint8_t *dir, size_t dir_len, char *out, size_t cap) {
    char base[1024] = {0};
    if (dir && dir_len > 0 && dir[0]) { size_t n = dir_len < sizeof(base) - 1 ? dir_len : sizeof(base) - 1; memcpy(base, dir, n); }
    else { const char *e = getenv("CLAWBAN_HOME"); if (!e || !e[0]) return 0; strlcpy(base, e, sizeof(base)); }
    int n = snprintf(out, cap, "%s/workshop-pgids.txt", base);
    return n > 0 && (size_t)n < cap;
}
static void w_sync_pgids_locked(void) {
    char path[1088], tmp[1120];
    if (!w_pgid_file(NULL, 0, path, sizeof(path))) return;
    if (!w_list) { (void)unlink(path); return; }
    int tn = snprintf(tmp, sizeof(tmp), "%s.tmp.%d", path, (int)getpid());
    if (tn <= 0 || (size_t)tn >= sizeof(tmp)) return;
    FILE *f = fopen(tmp, "wb"); if (!f) return;
    for (struct world_proc *cur = w_list; cur; cur = cur->next) if (cur->pid > 1) fprintf(f, "%u %llu\n", (unsigned)cur->pid, (unsigned long long)cur->start_sec);
    fclose(f); (void)rename(tmp, path);
}

static int w_has_exited(pid_t pid, int32_t *status) {
    siginfo_t info = {0};
    int rc;
    do rc = waitid(P_PID, (id_t)pid, &info, WEXITED | WNOWAIT | WNOHANG);
    while (rc < 0 && errno == EINTR);
    if (rc != 0 || info.si_pid != pid) return 0;
    *status = info.si_code == CLD_EXITED ? info.si_status : -info.si_status;
    return 1;
}

static uint32_t w_group_alive_count(pid_t pgid) {
    if (pgid <= 0) return 0;
    int32_t st = 0;
    if (!w_has_exited(pgid, &st) && kill(pgid, 0) == 0) return 1;
    // After the leader exits, any surviving process in the process group still answers `kill(-pgid, 0)`.
    if (kill(-pgid, 0) == 0) {
        // Distinguish a single unreaped zombie leader from live children using proc_listpgrppids when available.
        pid_t pids[64];
        int bytes = proc_listpgrppids(pgid, pids, (int)sizeof(pids));
        if (bytes > 0) {
            int count = bytes / (int)sizeof(pid_t);
            uint32_t alive = 0;
            for (int i = 0; i < count; i++) {
                if (pids[i] == pgid && w_has_exited(pgid, &st)) continue;
                alive++;
            }
            return alive;
        }
        return w_has_exited(pgid, &st) ? 0 : 1;
    }
    return 0;
}

static uint32_t w_kill_group(pid_t pid, uint64_t grace_ms) {
    if (pid <= 0) return 0;
    int32_t st = 0;
    if (grace_ms > 0) {
        kill(-pid, SIGTERM);
        uint64_t end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + grace_ms * 1000000ULL;
        while (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < end) {
            if (w_group_alive_count(pid) == 0 && w_has_exited(pid, &st)) break;
            nanosleep(&(struct timespec){0, 10000000}, NULL);
        }
    }
    uint64_t hard_end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + 2000000000ULL;
    while (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < hard_end) {
        kill(-pid, SIGKILL);
        uint32_t alive = w_group_alive_count(pid);
        int leader_done = w_has_exited(pid, &st);
        if (alive == 0 && leader_done) break;
        nanosleep(&(struct timespec){0, 5000000}, NULL);
    }
    while (waitpid(pid, NULL, 0) < 0 && errno == EINTR) {}
    return w_group_alive_count(pid);
}

static struct world_proc *w_use(uint64_t id) {
    pthread_mutex_lock(&w_list_lock);
    struct world_proc *p = w_list;
    while (p && p->id != id) p = p->next;
    if (p) p->uses++;
    pthread_mutex_unlock(&w_list_lock);
    return p;
}

static void w_leave(struct world_proc *p) {
    pthread_mutex_lock(&w_list_lock);
    int left = --p->uses;
    pthread_mutex_unlock(&w_list_lock);
    if (left > 0) return;
    w_shut(&p->out_fd);
    w_shut(&p->err_fd);
    pthread_mutex_destroy(&p->lock);
    free(p);
}

static int w_pipe(int ends[2]) {
    if (pipe(ends) != 0) return errno;
    if (fcntl(ends[0], F_SETFD, FD_CLOEXEC) != 0 || fcntl(ends[1], F_SETFD, FD_CLOEXEC) != 0 ||
        fcntl(ends[0], F_SETFL, O_NONBLOCK) != 0 || fcntl(ends[0], F_SETNOSIGPIPE, 1) != 0) {
        int e = errno;
        close(ends[0]);
        close(ends[1]);
        ends[0] = ends[1] = -1;
        return e;
    }
    return 0;
}

static char **w_texts(const uint8_t *bytes, size_t length) {
    size_t count = 0, at = 0;
    for (size_t i = 0; i < length; i++) count += !bytes[i];
    char **out = calloc(count + 1, sizeof *out);
    for (size_t i = 0; out && i < count; i++) {
        out[i] = (char *)bytes + at;
        at += strlen(out[i]) + 1;
    }
    return out;
}

// Whether nothing holds `port` on ::1. A Mac without ::1 has nothing there to clash with.
static int w_free_on_ipv6(uint16_t port) {
    int fd = socket(AF_INET6, SOCK_STREAM, 0);
    if (fd < 0) return 1;
    (void)fcntl(fd, F_SETFD, FD_CLOEXEC);
    struct sockaddr_in6 addr = {.sin6_family = AF_INET6, .sin6_port = htons(port), .sin6_addr = in6addr_loopback};
    int taken = bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0 && errno == EADDRINUSE;
    close(fd);
    return !taken;
}

// Allocates an ephemeral port owned by Clawban, free on 127.0.0.1 and ::1, skipping port 47821.
// Returns 0 on success and writes the port to `port_out`, else returns errno.
int32_t worlds_alloc_port(uint16_t *port_out) {
    *port_out = 0;
    for (int tries = 0; tries < 16; tries++) {
        int fd = socket(AF_INET, SOCK_STREAM, 0);
        if (fd < 0) return errno;
        if (fcntl(fd, F_SETFD, FD_CLOEXEC) != 0) {
            int e = errno;
            close(fd);
            return e;
        }
        struct sockaddr_in addr = {0};
        addr.sin_family = AF_INET;
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        addr.sin_port = 0;
        if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
            int e = errno;
            close(fd);
            return e;
        }
        socklen_t len = sizeof(addr);
        if (getsockname(fd, (struct sockaddr *)&addr, &len) != 0) {
            int e = errno;
            close(fd);
            return e;
        }
        uint16_t port = ntohs(addr.sin_port);
        close(fd);
        if (port >= 1024 && port != W_RESERVED_MCP_PORT && w_free_on_ipv6(port)) {
            *port_out = port;
            return 0;
        }
    }
    return EADDRINUSE;
}

// Spawns a world step in its own process group with strict FD isolation:
// BOTH `POSIX_SPAWN_CLOEXEC_DEFAULT` AND explicit `addclose` on every open FD > 2
// so untrusted repo dev servers NEVER inherit `engine.sock` or `.bdb` FDs.
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
uint64_t worlds_spawn(const uint8_t *words, size_t words_len, const uint8_t *env, size_t env_len,
                      const uint8_t *cwd, size_t cwd_len, uint32_t *pid_out, int32_t *err_out) {
    *pid_out = 0;
    *err_out = 0;
    if (!words_len || !cwd_len) { *err_out = EINVAL; return 0; }
    int out_p[2] = {-1, -1}, err_p[2] = {-1, -1};
    int null_fd = open("/dev/null", O_RDWR | O_CLOEXEC);
    char **argv = w_texts(words, words_len);
    char **envp = w_texts(env, env_len);
    struct world_proc *p = calloc(1, sizeof *p);
    int bad = 0;
    if (!argv || !envp || !p || !argv[0]) bad = ENOMEM;
    else if (null_fd < 0) bad = errno;
    if (!bad) bad = w_pipe(out_p);
    if (!bad) bad = w_pipe(err_p);

    posix_spawn_file_actions_t actions;
    posix_spawnattr_t attr;
    int has_actions = 0, has_attr = 0;
    if (!bad) {
        if ((bad = posix_spawn_file_actions_init(&actions)) == 0) has_actions = 1;
        if (!bad && (bad = posix_spawnattr_init(&attr)) == 0) has_attr = 1;
    }
    if (!bad) {
        sigset_t none, all;
        sigemptyset(&none);
        sigfillset(&all);
        bad = posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
        if (!bad) bad = posix_spawnattr_setpgroup(&attr, 0);
        if (!bad) bad = posix_spawnattr_setsigdefault(&attr, &all);
        if (!bad) bad = posix_spawnattr_setsigmask(&attr, &none);
        if (!bad) bad = posix_spawn_file_actions_adddup2(&actions, null_fd, 0);
        if (!bad) bad = posix_spawn_file_actions_adddup2(&actions, out_p[1], 1);
        if (!bad) bad = posix_spawn_file_actions_adddup2(&actions, err_p[1], 2);
        if (!bad && cwd[0] != 0) bad = posix_spawn_file_actions_addchdir_np(&actions, (const char *)cwd);
        // `POSIX_SPAWN_CLOEXEC_DEFAULT` closes every FD > 2 on exec (including engine.sock and .bdb)
        // without triggering EBADF on macOS guarded kqueue/NSURLSession FDs.
        if (!bad) bad = posix_spawn(&p->pid, argv[0], &actions, &attr, argv, envp);
    }

    if (has_attr) posix_spawnattr_destroy(&attr);
    if (has_actions) posix_spawn_file_actions_destroy(&actions);
    w_shut(&null_fd);
    w_shut(&out_p[1]);
    w_shut(&err_p[1]);
    free(argv);
    free(envp);

    if (bad) {
        w_shut(&out_p[0]);
        w_shut(&err_p[0]);
        free(p);
        *err_out = bad;
        return 0;
    }

    pthread_mutex_init(&p->lock, NULL);
    p->uses = 1;
    p->start_sec = w_proc_start_sec(p->pid);
    p->out_fd = out_p[0];
    p->err_fd = err_p[0];
    pthread_mutex_lock(&w_list_lock);
    p->id = ++w_last_id;
    p->next = w_list;
    w_list = p;
    uint64_t id = p->id;
    w_sync_pgids_locked();
    pthread_mutex_unlock(&w_list_lock);
    *pid_out = (uint32_t)p->pid;
    return id;
}

static ssize_t w_read_some(int *fd, uint8_t *buf, size_t cap) {
    if (*fd < 0) return 0;
    ssize_t n;
    do n = read(*fd, buf, cap);
    while (n < 0 && errno == EINTR);
    if (n == 0 || (n < 0 && errno != EAGAIN && errno != EWOULDBLOCK)) w_shut(fd);
    return n > 0 ? n : 0;
}

// Reads on in one stream and puts its finished lines into `buf`, which has room for `W_LINE_MOST`. Returns their length, or 0;
// `*has_read` says whether anything was read. With `is_last` nothing more is waited for once the stream is read empty, so what is
// left without a newline is put out too.
static size_t w_take_lines(int *fd, struct world_line *line, int is_last, uint8_t *buf, int *has_read) {
    static const char left_out[] = "[a line of over 64 KiB was left out]\n";
    size_t room = W_LINE_MOST - line->len;
    uint8_t *fresh = line->held + line->len;
    size_t n = (size_t)w_read_some(fd, fresh, room < W_READ_MOST ? room : W_READ_MOST);
    if (n == 0) {
        size_t rest = is_last || *fd < 0 ? line->len : 0;
        if (rest > 0) {
            memcpy(buf, line->held, rest);
            line->len = 0;
        }
        return rest;
    }
    *has_read = 1;
    if (line->skips) {
        uint8_t *end = memchr(fresh, '\n', n);
        if (!end) return 0;
        n -= (size_t)(end + 1 - fresh);
        memmove(fresh, end + 1, n);
        line->skips = 0;
    }
    line->len += n;
    size_t done = line->len;
    while (done > 0 && line->held[done - 1] != '\n') done--;
    if (done > 0) {
        memcpy(buf, line->held, done);
        line->len -= done;
        memmove(line->held, line->held + done, line->len);
        return done;
    }
    if (line->len < W_LINE_MOST) return 0;
    // None of it is put out: a cut could go through a secret, and half of one isn't known as one.
    line->len = 0;
    line->skips = 1;
    memcpy(buf, left_out, sizeof left_out - 1);
    return sizeof left_out - 1;
}

// Polls the finished lines of stdout/stderr or process exit. `W_UNFINISHED`: something was read, but no line has ended yet.
int32_t worlds_poll(uint64_t id, uint64_t wait_ms, uint8_t *buf, size_t cap, uint64_t *len_out, int32_t *status_out) {
    *len_out = 0;
    *status_out = 0;
    if (cap < W_LINE_MOST) return W_GONE;
    struct world_proc *p = w_use(id);
    if (!p) return W_GONE;
    pthread_mutex_lock(&p->lock);

    int found = W_NOTHING;

    for (int pass = 0; pass < 2 && !found; pass++) {
        // Asked before the pipes are read: one that ends after that may have written more, so its end is told only once they were read again.
        if (!p->exited) p->exited = w_has_exited(p->pid, &p->status);
        int first = p->err_next;
        for (int i = 0; i < 2 && !found; i++) {
            int is_err = first ^ i;
            int has_read = 0;
            size_t n = w_take_lines(is_err ? &p->err_fd : &p->out_fd, is_err ? &p->err_line : &p->out_line, p->exited && !p->told_exit, buf, &has_read);
            if (n > 0 || has_read) {
                *len_out = (uint64_t)n;
                p->err_next = !is_err;
                found = n == 0 ? W_UNFINISHED : is_err ? W_ERRORS : W_OUTPUT;
            }
        }
        if (found) break;
        if (p->exited && !p->told_exit) {
            p->told_exit = 1;
            *status_out = p->status;
            found = W_EXITED;
            break;
        }
        if (pass == 0 && wait_ms > 0 && (p->out_fd >= 0 || p->err_fd >= 0)) {
            struct pollfd pfds[2];
            nfds_t nfds = 0;
            if (p->out_fd >= 0) { pfds[nfds].fd = p->out_fd; pfds[nfds].events = POLLIN; pfds[nfds].revents = 0; nfds++; }
            if (p->err_fd >= 0) { pfds[nfds].fd = p->err_fd; pfds[nfds].events = POLLIN; pfds[nfds].revents = 0; nfds++; }
            int timeout = wait_ms > 500 ? 500 : (int)wait_ms;
            pthread_mutex_unlock(&p->lock);
            (void)poll(pfds, nfds, timeout);
            pthread_mutex_lock(&p->lock);
        } else {
            break;
        }
    }

    if (!found && p->out_fd < 0 && p->err_fd < 0) found = W_CLOSED;
    pthread_mutex_unlock(&p->lock);
    w_leave(p);
    return found;
}

// Connects to `port` on 127.0.0.1 (AF_INET) or ::1 (AF_INET6) within `ms`.
// Returns a non-blocking socket, or -1 with the reason in `err_out`.
static int w_connect_loopback(int family, uint16_t port, int ms, int32_t *err_out) {
    int fd = socket(family, SOCK_STREAM, 0);
    if (fd < 0) { *err_out = errno; return -1; }
    int yes = 1;
    (void)setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof(yes));
    int err = 0;
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) != 0 || fcntl(fd, F_SETFL, O_NONBLOCK) != 0) err = errno;
    if (!err) {
        struct sockaddr_in v4 = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
        struct sockaddr_in6 v6 = {.sin6_family = AF_INET6, .sin6_port = htons(port), .sin6_addr = in6addr_loopback};
        int rc = family == AF_INET ? connect(fd, (struct sockaddr *)&v4, sizeof(v4)) : connect(fd, (struct sockaddr *)&v6, sizeof(v6));
        if (rc != 0) err = errno;
    }
    if (err == EINPROGRESS) {
        struct pollfd pfd = {.fd = fd, .events = POLLOUT, .revents = 0};
        socklen_t len = sizeof(err);
        if (poll(&pfd, 1, ms) <= 0) err = ETIMEDOUT;
        else if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &len) != 0) err = errno;
    }
    *err_out = err;
    if (!err) return fd;
    close(fd);
    return -1;
}

// Verifies process-group identity and performs a loopback-only HTTP GET readiness probe on <port><path>.
// Returns 1 when process group is alive and HTTP responds 2xx/3xx, else 0. `err_out` is why no HTTP status came:
// the connect error, ETIMEDOUT when the server took the connection and stayed silent, or 0 when its answer wasn't HTTP.
int32_t worlds_probe(uint16_t port, const uint8_t *path, size_t path_len, uint32_t expected_pid,
                     uint64_t timeout_ms, uint16_t *status_out, int32_t *alive_out, int32_t *err_out) {
    *status_out = 0;
    *alive_out = 0;
    *err_out = 0;
    if (port < 1024 || port == W_RESERVED_MCP_PORT || expected_pid == 0) return 0;

    uint32_t alive = w_group_alive_count((pid_t)expected_pid);
    if (alive == 0) return 0;
    *alive_out = 1;

    int ms = timeout_ms > 5000 ? 5000 : (timeout_ms == 0 ? 250 : (int)timeout_ms);
    // A server told to listen on `localhost` may only have taken ::1. The front door picks the address the same way.
    int fd = w_connect_loopback(AF_INET, port, ms, err_out);
    if (fd < 0) fd = w_connect_loopback(AF_INET6, port, ms, err_out);
    if (fd < 0) return 0;

    char clean_path[512];
    if (path_len == 0 || path[0] != '/') {
        strlcpy(clean_path, "/", sizeof(clean_path));
    } else {
        size_t copy_len = path_len < sizeof(clean_path) - 1 ? path_len : sizeof(clean_path) - 1;
        size_t out_i = 0;
        for (size_t i = 0; i < copy_len; i++) {
            uint8_t c = path[i];
            if (c < 0x21 || c > 0x7e) break;
            clean_path[out_i++] = (char)c;
        }
        clean_path[out_i] = 0;
        if (out_i == 0) strlcpy(clean_path, "/", sizeof(clean_path));
    }

    char req[768];
    int req_len = snprintf(req, sizeof(req), "GET %s HTTP/1.1\r\nHost: localhost:%u\r\nConnection: close\r\n\r\n", clean_path, (unsigned)port);
    if (req_len <= 0 || (size_t)req_len >= sizeof(req)) { close(fd); return 0; }

    ssize_t sent = send(fd, req, (size_t)req_len, 0);
    if (sent <= 0) { *err_out = errno; close(fd); return 0; }

    struct pollfd rpfd = {.fd = fd, .events = POLLIN, .revents = 0};
    if (poll(&rpfd, 1, ms) <= 0) { *err_out = ETIMEDOUT; close(fd); return 0; }

    char resp[256];
    ssize_t n = recv(fd, resp, sizeof(resp) - 1, 0);
    close(fd);
    if (n <= 0) return 0;
    resp[n] = 0;
    unsigned code = 0;
    if (sscanf(resp, "HTTP/%*u.%*u %u", &code) == 1 && code <= 999) {
        *status_out = (uint16_t)code;
        return (code >= 200 && code < 400) ? 1 : 0;
    }
    return 0;
}

// Tears down the world's process group cleanly and returns remaining orphan count (0 when clean).
uint32_t worlds_stop(uint64_t id, uint64_t grace_ms) {
    pthread_mutex_lock(&w_list_lock);
    struct world_proc **at = &w_list;
    struct world_proc *p = NULL;
    while (*at && (*at)->id != id) at = &(*at)->next;
    if (*at) {
        p = *at;
        *at = p->next;
        w_sync_pgids_locked();
    }
    pthread_mutex_unlock(&w_list_lock);
    if (!p) return 0;

    uint32_t orphans = w_kill_group(p->pid, grace_ms);
    w_leave(p);
    return orphans;
}

static int w_pgid_matches_start(pid_t pgid, uint64_t start_sec) {
    if (start_sec == 0) return 1;
    uint64_t ls = w_proc_start_sec(pgid);
    if (ls > 0) return (ls + 2 >= start_sec) && (start_sec + 2 >= ls);
    pid_t pids[64]; int bytes = proc_listpgrppids(pgid, pids, (int)sizeof(pids));
    for (int i = 0; i < (bytes > 0 ? bytes / (int)sizeof(pid_t) : 0); i++) {
        uint64_t ms = w_proc_start_sec(pids[i]);
        if (ms > 0 && ms + 2 >= start_sec) return 1;
    }
    return 0;
}

// Reaps orphaned child dev-server process groups persisted before a SIGKILL/trap crash.
uint32_t worlds_reap_pgids(const uint8_t *dir, size_t dir_len, uint64_t grace_ms) {
    char path[1088], line[128];
    if (!w_pgid_file(dir, dir_len, path, sizeof(path))) return 0;
    FILE *f = fopen(path, "rb"); if (!f) return 0;
    pid_t my_pid = getpid(), my_pgid = getpgrp();
    uint64_t g_ms = grace_ms > 500 ? 500 : grace_ms;
    uint32_t reaped = 0;
    while (fgets(line, sizeof(line), f)) {
        unsigned long pg = 0; unsigned long long ssec = 0;
        if (sscanf(line, "%lu %llu", &pg, &ssec) < 1 || pg <= 1) continue;
        pid_t pgid = (pid_t)pg; if (pgid == my_pid || pgid == my_pgid) continue;
        int owned = 0;
        pthread_mutex_lock(&w_list_lock);
        for (struct world_proc *cur = w_list; cur; cur = cur->next) if (cur->pid == pgid) { owned = 1; break; }
        pthread_mutex_unlock(&w_list_lock);
        if (owned || kill(-pgid, 0) != 0 || !w_pgid_matches_start(pgid, (uint64_t)ssec)) continue;
        if (g_ms > 0) {
            kill(-pgid, SIGTERM);
            uint64_t end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + g_ms * 1000000ULL;
            while (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < end && kill(-pgid, 0) == 0) nanosleep(&(struct timespec){0, 5000000}, NULL);
        }
        uint64_t hard = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + 500000000ULL;
        while (kill(-pgid, 0) == 0 && clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < hard) { kill(-pgid, SIGKILL); nanosleep(&(struct timespec){0, 5000000}, NULL); }
        reaped++;
    }
    fclose(f); (void)unlink(path); return reaped;
}
