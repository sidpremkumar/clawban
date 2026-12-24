// Which program is at the other end of a socket, by its code and not by its path or number: both can be another's by now.
#include <Security/Security.h>
#include <fcntl.h>
#include <libproc.h>
#include <pthread.h>
#include <pwd.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/un.h>

enum { TOKEN = sizeof(audit_token_t), HASH = 20, CALLER_CACHE_CAP = 16 };

struct caller_cache_entry {
    uint8_t valid;
    pid_t pid;
    uint64_t start_sec;
    uint64_t start_usec;
    uint8_t token[TOKEN];
    uint8_t hash[HASH];
};

static pthread_mutex_t caller_cache_mu = PTHREAD_MUTEX_INITIALIZER;
static struct caller_cache_entry caller_cache[CALLER_CACHE_CAP];
static size_t caller_cache_next = 0;
static uint64_t caller_cache_hits = 0;

static int32_t proc_start_time(pid_t pid, uint64_t *sec, uint64_t *usec) {
    if (pid <= 0) { return 0; }
    struct proc_bsdinfo info;
    memset(&info, 0, sizeof(info));
    if (proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, (int)sizeof(info)) != (int)sizeof(info)) { return 0; }
    *sec = info.pbi_start_tvsec;
    *usec = info.pbi_start_tvusec;
    return 1;
}

// The process that used the other end last, as macOS names it: another number each time it becomes another program. 0 for
// another user's.
int32_t engine_caller_token(int32_t fd, uint8_t *out, size_t room) {
    socklen_t size = TOKEN;
    uid_t user;
    gid_t group;
    if (getpeereid(fd, &user, &group) != 0 || user != geteuid()) { return 0; }
    if (room != TOKEN || getsockopt(fd, SOL_LOCAL, LOCAL_PEERTOKEN, out, &size) != 0) { return 0; }
    return size == TOKEN;
}

// The hash of all its code, which every signature has, also one made without a certificate.
static int32_t hash_of(SecStaticCodeRef code, uint8_t *out) {
    CFDictionaryRef about = NULL;
    int32_t found = 0;
    if (SecCodeCopySigningInformation(code, kSecCSDefaultFlags, &about) == errSecSuccess) {
        CFDataRef hash = CFDictionaryGetValue(about, kSecCodeInfoUnique);
        if (hash != NULL && CFDataGetLength(hash) == HASH) {
            memcpy(out, CFDataGetBytePtr(hash), HASH);
            found = 1;
        }
    }
    if (about != NULL) { CFRelease(about); }
    return found;
}

// Whether macOS runs it with the hardened runtime. Without that anybody can start it with a library of theirs in it, and its code
// would still be the one that was signed. Asked of the process, not of its file.
static int32_t is_hardened(SecCodeRef code) {
    CFDictionaryRef about = NULL;
    uint32_t status = 0;
    if (SecCodeCopySigningInformation(code, kSecCSDynamicInformation, &about) == errSecSuccess) {
        CFNumberRef number = CFDictionaryGetValue(about, kSecCodeInfoStatus);
        if (number != NULL && !CFNumberGetValue(number, kCFNumberSInt32Type, &status)) { status = 0; }
    }
    if (about != NULL) { CFRelease(about); }
    return (status & kSecCodeSignatureRuntime) != 0;
}

// Of the process with this token. 0 when it is gone, or is another program by now, or its code isn't what was signed, or it runs
// without the hardened runtime. Caches verified CDHash per live `(pid, proc_start_time, audit_token)` to avoid 11 Hz re-checks.
int32_t engine_caller_code(const uint8_t *token, size_t size, uint8_t *out, size_t room) {
    if (size != TOKEN || room != HASH) { return 0; }
    audit_token_t atok;
    memcpy(&atok, token, TOKEN);
    pid_t pid = (pid_t)atok.val[5];
    uint64_t start_sec = 0, start_usec = 0;
    int32_t has_proc = proc_start_time(pid, &start_sec, &start_usec);

    pthread_mutex_lock(&caller_cache_mu);
    for (size_t i = 0; i < CALLER_CACHE_CAP; i++) {
        struct caller_cache_entry *e = &caller_cache[i];
        if (!e->valid || e->pid != pid) { continue; }
        if (has_proc && e->start_sec == start_sec && e->start_usec == start_usec && memcmp(e->token, token, TOKEN) == 0) {
            memcpy(out, e->hash, HASH);
            caller_cache_hits++;
            pthread_mutex_unlock(&caller_cache_mu);
            return 1;
        }
        e->valid = 0;
    }
    pthread_mutex_unlock(&caller_cache_mu);

    CFDataRef data = CFDataCreate(NULL, token, TOKEN);
    const void *key = kSecGuestAttributeAudit, *value = data;
    CFDictionaryRef which = CFDictionaryCreate(NULL, &key, &value, 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    SecCodeRef code = NULL;
    int32_t found = SecCodeCopyGuestWithAttributes(NULL, which, kSecCSDefaultFlags, &code) == errSecSuccess
        && SecCodeCheckValidity(code, kSecCSDefaultFlags, NULL) == errSecSuccess && is_hardened(code) && hash_of(code, out);
    if (code != NULL) { CFRelease(code); }
    CFRelease(which);
    CFRelease(data);

    uint64_t post_sec = 0, post_usec = 0;
    if (found && has_proc && proc_start_time(pid, &post_sec, &post_usec) && post_sec == start_sec && post_usec == start_usec) {
        pthread_mutex_lock(&caller_cache_mu);
        size_t slot = CALLER_CACHE_CAP;
        for (size_t i = 0; i < CALLER_CACHE_CAP; i++) { if (!caller_cache[i].valid) { slot = i; break; } }
        if (slot == CALLER_CACHE_CAP) { slot = (caller_cache_next++) % CALLER_CACHE_CAP; }
        struct caller_cache_entry *e = &caller_cache[slot];
        e->valid = 1;
        e->pid = pid;
        e->start_sec = start_sec;
        e->start_usec = start_usec;
        memcpy(e->token, token, TOKEN);
        memcpy(e->hash, out, HASH);
        pthread_mutex_unlock(&caller_cache_mu);
    }
    return found;
}

uint64_t engine_caller_cache_hits(void) {
    pthread_mutex_lock(&caller_cache_mu);
    uint64_t hits = caller_cache_hits;
    pthread_mutex_unlock(&caller_cache_mu);
    return hits;
}

int32_t engine_socket_timeout(int32_t fd, uint64_t ms) {
    struct timeval tv = { .tv_sec = (time_t)(ms / 1000), .tv_usec = (suseconds_t)((ms % 1000) * 1000) };
    return setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) == 0
        && setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof(tv)) == 0;
}

// Of a program on the disk.
int32_t engine_program_code(const uint8_t *path, size_t size, uint8_t *out, size_t room) {
    if (room != HASH) { return 0; }
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, path, (CFIndex)size, false);
    SecStaticCodeRef code = NULL;
    int32_t found = url != NULL && SecStaticCodeCreateWithPath(url, kSecCSDefaultFlags, &code) == errSecSuccess && hash_of(code, out);
    if (code != NULL) { CFRelease(code); }
    if (url != NULL) { CFRelease(url); }
    return found;
}

// The file this process runs, as macOS has it: no argument, environment or link says another one. Its length, 0 for none.
uint64_t engine_own_path(uint8_t *out, size_t room) {
    char path[PROC_PIDPATHINFO_MAXSIZE];
    int length = proc_pidpath(getpid(), path, sizeof(path));
    if (length <= 0 || (size_t)length > room) { return 0; }
    memcpy(out, path, (size_t)length);
    return (uint64_t)length;
}

// The user's home folder, as macOS has it and whatever `HOME` says. Its length, 0 for none.
uint64_t engine_user_home(uint8_t *out, size_t room) {
    struct passwd user, *found = NULL;
    char text[4096];
    if (getpwuid_r(getuid(), &user, text, sizeof(text), &found) != 0 || found == NULL || user.pw_dir == NULL) { return 0; }
    size_t length = strlen(user.pw_dir);
    if (length > room) { return 0; }
    memcpy(out, user.pw_dir, length);
    return length;
}

// Closes what this process was started with but 0, 1 and 2. 0 when it can't, or when one of those is a connection to the
// engine: whoever opened it may have spoken on it already, or still have it.
int32_t engine_begins_clean(void) {
    int size = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, NULL, 0);
    struct proc_fdinfo *open = size > 0 ? malloc((size_t)size) : NULL;
    if (open == NULL) { return 0; }
    size = proc_pidinfo(getpid(), PROC_PIDLISTFDS, 0, open, size);
    for (int i = 0; i < size / (int)sizeof(*open); i++) {
        if (open[i].proc_fd > 2) { close(open[i].proc_fd); }
    }
    free(open);
    for (int fd = 0; fd < 3; fd++) {
        struct sockaddr_un to = {0};
        socklen_t length = sizeof(to) - 1;
        if (getpeername(fd, (struct sockaddr *)&to, &length) != 0 || to.sun_family != AF_UNIX) { continue; }
        const char *name = strrchr(to.sun_path, '/');
        if (strcmp(name == NULL ? to.sun_path : name + 1, "engine.sock") == 0) { return 0; }
    }
    return size > 0;
}

// Each program, agent and call takes a descriptor, and macOS gives a process 256 unless it asks for more. How many it has now.
uint64_t engine_more_files(uint64_t wanted) {
    struct rlimit now;
    if (getrlimit(RLIMIT_NOFILE, &now) != 0) { return 0; }
    if (now.rlim_cur >= wanted) { return now.rlim_cur; }
    rlim_t before = now.rlim_cur;
    now.rlim_cur = now.rlim_max < wanted ? now.rlim_max : wanted;
    return setrlimit(RLIMIT_NOFILE, &now) == 0 ? now.rlim_cur : before;
}

// Only the user may open the socket.
int32_t engine_only_ours(const uint8_t *path, size_t length) {
    char text[sizeof(((struct sockaddr_un *)0)->sun_path)];
    if (length >= sizeof(text)) { return 0; }
    memcpy(text, path, length);
    text[length] = 0;
    return chmod(text, 0600) == 0;
}

// Connects to the socket at this path. -1 when nobody listens there. No program started from here gets the connection.
int32_t engine_connect(const uint8_t *path, size_t size) {
    struct sockaddr_un to = {.sun_family = AF_UNIX};
    int fd, on = 1;
    if (size == 0 || size >= sizeof(to.sun_path) || (fd = socket(AF_UNIX, SOCK_STREAM, 0)) < 0) { return -1; }
    memcpy(to.sun_path, path, size);
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 && setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof(on)) == 0 && connect(fd, (struct sockaddr *)&to, sizeof(to)) == 0) { return fd; }
    close(fd);
    return -1;
}
