// Bounded duplex stdio child channels (`outside.Channels`) with strict FD_CLOEXEC + close-above-2 isolation.
#include <errno.h>
#include <fcntl.h>
#include <libproc.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

struct chan_proc { uint64_t id; struct chan_proc *next; pthread_mutex_t lock; int uses, cancelled, closed; pid_t pid; int in_fd, out_fd, cancel_pipe[2]; uint8_t *buf; size_t len, cap; };
static pthread_mutex_t c_lock = PTHREAD_MUTEX_INITIALIZER;
static struct chan_proc *c_list = NULL;
static uint64_t c_last = 0;

static void c_shut(int *fd) { if (*fd >= 0) close(*fd); *fd = -1; }
static uint64_t c_ms(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000000ULL; }
static int c_pipe(int p[2], int ours, int both_nb) {
    if (pipe(p) != 0) return errno;
    if (fcntl(p[0], F_SETFD, FD_CLOEXEC) || fcntl(p[1], F_SETFD, FD_CLOEXEC) || fcntl(p[ours], F_SETFL, O_NONBLOCK) || fcntl(p[ours], F_SETNOSIGPIPE, 1) ||
        (both_nb && (fcntl(p[1 - ours], F_SETFL, O_NONBLOCK) || fcntl(p[1 - ours], F_SETNOSIGPIPE, 1)))) {
        int e = errno; close(p[0]); close(p[1]); p[0] = p[1] = -1; return e;
    }
    return 0;
}
static char **c_texts(const uint8_t *b, size_t n) {
    if (!b || !n || b[n - 1] != 0) return NULL;
    size_t cnt = 0, at = 0; for (size_t i = 0; i < n; i++) cnt += !b[i];
    char **out = calloc(cnt + 1, sizeof *out);
    for (size_t i = 0; out && i < cnt; i++) { out[i] = (char *)b + at; at += strlen(out[i]) + 1; }
    return out;
}
static struct chan_proc *c_use(uint64_t id) {
    pthread_mutex_lock(&c_lock);
    struct chan_proc *c = c_list; while (c && c->id != id) c = c->next;
    if (c) c->uses++;
    pthread_mutex_unlock(&c_lock); return c;
}
static void c_leave(struct chan_proc *c) {
    pthread_mutex_lock(&c_lock); int left = --c->uses; pthread_mutex_unlock(&c_lock);
    if (left > 0) return;
    c_shut(&c->in_fd); c_shut(&c->out_fd); c_shut(&c->cancel_pipe[0]); c_shut(&c->cancel_pipe[1]);
    free(c->buf); pthread_mutex_destroy(&c->lock); free(c);
}
static void c_wake(struct chan_proc *c) {
    if (c->cancel_pipe[1] >= 0) { uint8_t b = 1; (void)write(c->cancel_pipe[1], &b, 1); }
}

#pragma clang diagnostic ignored "-Wdeprecated-declarations"
uint64_t work_chan_open(const uint8_t *w, size_t wl, const uint8_t *e, size_t el, const uint8_t *cwd, size_t cl, uint32_t *pid_out, int32_t *err_out) {
    *pid_out = 0; *err_out = 0; if (!wl) { *err_out = EINVAL; return 0; }
    int ip[2] = {-1, -1}, op[2] = {-1, -1}, cp[2] = {-1, -1}, nul = open("/dev/null", O_RDWR | O_CLOEXEC), bad = 0;
    char **argv = c_texts(w, wl), **envp = c_texts(e, el);
    struct chan_proc *c = calloc(1, sizeof *c);
    if (!argv || !envp || !c || !argv[0]) bad = ENOMEM; else if (nul < 0) bad = errno;
    if (!bad) bad = c_pipe(ip, 1, 0); if (!bad) bad = c_pipe(op, 0, 0); if (!bad) bad = c_pipe(cp, 0, 1);
    posix_spawn_file_actions_t act; posix_spawnattr_t attr; int ha = 0, ht = 0;
    if (!bad && !(bad = posix_spawn_file_actions_init(&act))) ha = 1;
    if (!bad && !(bad = posix_spawnattr_init(&attr))) ht = 1;
    if (!bad) {
        sigset_t none, all; sigemptyset(&none); sigfillset(&all);
        bad = posix_spawnattr_setflags(&attr, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
        if (!bad) bad = posix_spawnattr_setpgroup(&attr, 0);
        if (!bad) bad = posix_spawnattr_setsigdefault(&attr, &all);
        if (!bad) bad = posix_spawnattr_setsigmask(&attr, &none);
        if (!bad) bad = posix_spawn_file_actions_adddup2(&act, ip[0], 0);
        if (!bad) bad = posix_spawn_file_actions_adddup2(&act, op[1], 1);
        if (!bad) bad = posix_spawn_file_actions_adddup2(&act, nul, 2);
        if (!bad && cl > 1 && cwd[0] && cwd[cl - 1] == 0) bad = posix_spawn_file_actions_addchdir_np(&act, (const char *)cwd);
        if (!bad) {
            int sz = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, NULL, 0);
            size_t cap_n = sz > 0 ? (size_t)sz / sizeof(struct proc_fdinfo) + 16 : 0;
            struct proc_fdinfo *fds = cap_n > 0 ? malloc(cap_n * sizeof(*fds)) : NULL;
            if (fds) {
                int got = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, fds, (int)(cap_n * sizeof(*fds)));
                size_t n = got > 0 ? (size_t)got / sizeof(*fds) : 0; if (n > cap_n) n = cap_n;
                for (size_t i = 0; i < n; i++) if (fds[i].proc_fd > 2 && (fds[i].proc_fdtype == PROX_FDTYPE_VNODE || fds[i].proc_fdtype == PROX_FDTYPE_SOCKET || fds[i].proc_fdtype == PROX_FDTYPE_PIPE)) (void)posix_spawn_file_actions_addclose(&act, fds[i].proc_fd);
                free(fds);
            }
            bad = posix_spawn(&c->pid, argv[0], &act, &attr, argv, envp);
        }
    }
    if (ht) posix_spawnattr_destroy(&attr); if (ha) posix_spawn_file_actions_destroy(&act);
    c_shut(&nul); c_shut(&ip[0]); c_shut(&op[1]); free(argv); free(envp);
    if (bad) { c_shut(&ip[1]); c_shut(&op[0]); c_shut(&cp[0]); c_shut(&cp[1]); free(c); *err_out = bad; return 0; }
    pthread_mutex_init(&c->lock, NULL); c->uses = 1; c->in_fd = ip[1]; c->out_fd = op[0]; c->cancel_pipe[0] = cp[0]; c->cancel_pipe[1] = cp[1];
    pthread_mutex_lock(&c_lock); c->id = ++c_last; c->next = c_list; c_list = c;
    uint64_t id = c->id; pthread_mutex_unlock(&c_lock); *pid_out = (uint32_t)c->pid; return id;
}

int32_t work_chan_send(uint64_t id, const uint8_t *buf, size_t len, uint64_t ms) {
    struct chan_proc *c = c_use(id); if (!c) return -1;
    pthread_mutex_lock(&c->lock);
    uint64_t end = c_ms() + (ms ? ms : 5000); size_t at = 0; int rc = 0;
    while (at < len) {
        if (c->cancelled || c->closed || c->in_fd < 0) { rc = -1; break; }
        ssize_t n = write(c->in_fd, buf + at, len - at);
        if (n > 0) { at += (size_t)n; continue; }
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            uint64_t now = c_ms(); if (now >= end) { rc = -2; break; }
            int fd = c->in_fd, cfd = c->cancel_pipe[0];
            pthread_mutex_unlock(&c->lock);
            struct pollfd pfds[2] = { {.fd = fd, .events = POLLOUT}, {.fd = cfd, .events = POLLIN} };
            int prc = poll(pfds, 2, (int)(end - now > 500 ? 500 : end - now));
            pthread_mutex_lock(&c->lock);
            if (prc < 0 && errno != EINTR) { rc = -1; break; }
            continue;
        }
        c_shut(&c->in_fd); rc = -1; break;
    }
    pthread_mutex_unlock(&c->lock); c_leave(c); return rc;
}

int32_t work_chan_recv(uint64_t id, uint8_t *out, size_t cap, uint64_t *len_out, uint64_t ms, uint64_t max_bytes) {
    *len_out = 0; struct chan_proc *c = c_use(id); if (!c) return -1;
    size_t limit = max_bytes > 0 ? (size_t)max_bytes : cap;
    pthread_mutex_lock(&c->lock);
    uint64_t end = c_ms() + (ms ? ms : 5000); int rc = 0;
    for (;;) {
        if (c->cancelled || c->closed) { rc = -1; break; }
        uint8_t *nl = c->buf ? memchr(c->buf, '\n', c->len) : NULL;
        if (nl) {
            size_t ll = (size_t)(nl - c->buf), tr = (ll && c->buf[ll - 1] == '\r') ? ll - 1 : ll;
            if (tr > limit) { size_t r = c->len - (ll + 1); if (r) memmove(c->buf, nl + 1, r); c->len = r; rc = -2; break; }
            if (tr > cap) { *len_out = tr; rc = 2; break; }
            memcpy(out, c->buf, tr); *len_out = tr;
            size_t r = c->len - (ll + 1); if (r) memmove(c->buf, nl + 1, r);
            c->len = r; rc = 1; break;
        }
        if (c->out_fd < 0) {
            if (!c->len) { rc = -1; break; }
            size_t tr = (c->len && c->buf[c->len - 1] == '\r') ? c->len - 1 : c->len;
            if (tr > limit) { c->len = 0; rc = -2; break; }
            if (tr > cap) { *len_out = tr; rc = 2; break; }
            memcpy(out, c->buf, tr); *len_out = tr; c->len = 0; rc = 1; break;
        }
        uint8_t tmp[4096]; ssize_t n = read(c->out_fd, tmp, sizeof tmp);
        if (n > 0) {
            uint8_t *tnl = memchr(tmp, '\n', (size_t)n);
            if (!tnl && c->len + (size_t)n > limit + 1) { c->len = 0; rc = -2; break; }
            if (c->len + (size_t)n > c->cap) {
                size_t nc = c->cap ? c->cap * 2 : 4096; while (nc < c->len + (size_t)n) nc *= 2;
                uint8_t *nb = realloc(c->buf, nc); if (!nb) { rc = -1; break; }
                c->buf = nb; c->cap = nc;
            }
            memcpy(c->buf + c->len, tmp, (size_t)n); c->len += (size_t)n; continue;
        }
        if (n == 0 || (n < 0 && errno != EINTR && errno != EAGAIN && errno != EWOULDBLOCK)) { c_shut(&c->out_fd); continue; }
        uint64_t now = c_ms(); if (now >= end) { rc = 0; break; }
        int fd = c->out_fd, cfd = c->cancel_pipe[0];
        pthread_mutex_unlock(&c->lock);
        struct pollfd pfds[2] = { {.fd = fd, .events = POLLIN}, {.fd = cfd, .events = POLLIN} };
        (void)poll(pfds, 2, (int)(end - now > 200 ? 200 : end - now));
        pthread_mutex_lock(&c->lock);
    }
    pthread_mutex_unlock(&c->lock); c_leave(c); return rc;
}

void work_chan_cancel(uint64_t id) {
    struct chan_proc *c = c_use(id); if (!c) return;
    pthread_mutex_lock(&c->lock); c->cancelled = 1; c_wake(c);
    if (c->pid > 0) kill(-c->pid, SIGTERM);
    pthread_mutex_unlock(&c->lock); c_leave(c);
}
void work_chan_close(uint64_t id) {
    pthread_mutex_lock(&c_lock);
    struct chan_proc **at = &c_list, *c = NULL; while (*at && (*at)->id != id) at = &(*at)->next;
    if (*at) { c = *at; *at = c->next; }
    pthread_mutex_unlock(&c_lock); if (!c) return;
    pthread_mutex_lock(&c->lock); c->closed = 1; c->cancelled = 1; c_wake(c);
    pid_t pid = c->pid; c->pid = 0;
    pthread_mutex_unlock(&c->lock);
    if (pid > 0) {
        kill(-pid, SIGTERM); for (int i = 0; i < 20 && waitpid(pid, NULL, WNOHANG) == 0; i++) nanosleep(&(struct timespec){0, 5000000}, NULL);
        kill(-pid, SIGKILL); while (waitpid(pid, NULL, 0) < 0 && errno == EINTR) {}
    }
    c_leave(c);
}
