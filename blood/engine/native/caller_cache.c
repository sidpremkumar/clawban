// See caller_cache.h. Workshop's calls come many times a second, and to look at a signature takes milliseconds.
#include "caller_cache.h"
#include <bsm/libbsm.h>
#include <libproc.h>
#include <pthread.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>

enum { TOKEN = sizeof(audit_token_t), HASH = 20, KEPT = 16, REAL = 128 };

struct entry {
    bool is_valid;
    struct caller_start start;
    uint8_t token[TOKEN];
    uint8_t hash[HASH];
    // What it was compared with, and how it is signed.
    uint8_t real[REAL];
    size_t length;
    int32_t signs;
};

static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;
static struct entry entries[KEPT];
static size_t next = 0;
static uint64_t hits = 0;

static struct caller_start start_of(int32_t pid) {
    struct proc_bsdinfo info;
    memset(&info, 0, sizeof(info));
    if (pid <= 0 || proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, (int)sizeof(info)) != (int)sizeof(info)) { return (struct caller_start){ .pid = pid }; }
    return (struct caller_start){ .pid = pid, .is_known = true, .sec = info.pbi_start_tvsec, .usec = info.pbi_start_tvusec };
}

static bool same(const struct caller_start *a, const struct caller_start *b) {
    return a->is_known && b->is_known && a->pid == b->pid && a->sec == b->sec && a->usec == b->usec;
}

int32_t caller_kept(const uint8_t *token, const uint8_t *real, size_t length, uint8_t *out, struct caller_start *start) {
    audit_token_t whole;
    memcpy(&whole, token, TOKEN);
    *start = start_of((int32_t)whole.val[5]);
    int32_t signs = -1;
    pthread_mutex_lock(&mu);
    for (size_t i = 0; i < KEPT && signs < 0; i++) {
        struct entry *e = &entries[i];
        if (!e->is_valid || e->start.pid != start->pid) { continue; }
        if (same(&e->start, start) && memcmp(e->token, token, TOKEN) == 0 && e->length == length && memcmp(e->real, real, length) == 0) {
            memcpy(out, e->hash, HASH);
            signs = e->signs;
            hits++;
        } else {
            e->is_valid = false;
        }
    }
    pthread_mutex_unlock(&mu);
    return signs;
}

void caller_keep(const uint8_t *token, const uint8_t *real, size_t length, const uint8_t *hash, int32_t signs, const struct caller_start *start) {
    struct caller_start now = start_of(start->pid);
    if (length > REAL || !same(&now, start)) { return; }
    pthread_mutex_lock(&mu);
    size_t slot = 0;
    while (slot < KEPT && entries[slot].is_valid) { slot++; }
    if (slot == KEPT) { slot = next++ % KEPT; }
    struct entry *e = &entries[slot];
    *e = (struct entry){ .is_valid = true, .start = now, .length = length, .signs = signs };
    memcpy(e->token, token, TOKEN);
    memcpy(e->hash, hash, HASH);
    memcpy(e->real, real, length);
    pthread_mutex_unlock(&mu);
}

uint64_t engine_caller_cache_hits(void) {
    pthread_mutex_lock(&mu);
    uint64_t found = hits;
    pthread_mutex_unlock(&mu);
    return found;
}

int32_t engine_socket_timeout(int32_t fd, uint64_t ms) {
    struct timeval tv = { .tv_sec = (time_t)(ms / 1000), .tv_usec = (suseconds_t)((ms % 1000) * 1000) };
    return setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) == 0
        && setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv)) == 0;
}
