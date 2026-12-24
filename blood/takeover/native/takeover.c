// What putting a new app into the old one's place needs of macOS: which program a process is, whether a bundle is signed as ours, a copy that
// is on the disk for sure, two folders that change places in one step, and starting an app and hearing whether it came up.
#include <Security/Security.h>
#include <copyfile.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <fts.h>
#include <libproc.h>
#include <poll.h>
#include <signal.h>
#include <spawn.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/sysctl.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include <bsm/audit_session.h>

extern char **environ;

static uint64_t now_ms(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000000; }

static bool copied(char out[PATH_MAX], const uint8_t *text, size_t length) {
    if (length >= PATH_MAX || memchr(text, 0, length)) return false;
    memcpy(out, text, length);
    out[length] = 0;
    return true;
}

// Where the program of a process lies now, also after its bundle was moved. 0 is this one. Its length, or 0 when nobody can say.
uint64_t takeover_program(uint64_t pid, uint8_t *out, size_t room) {
    char path[PROC_PIDPATHINFO_MAXSIZE];
    int n = pid > INT32_MAX ? 0 : proc_pidpath(pid ? (int)pid : getpid(), path, sizeof path);
    if (n <= 0 || (size_t)n > room) return 0;
    memcpy(out, path, (size_t)n);
    return (uint64_t)n;
}

// When a process began, in microseconds. With its number that names it for good: numbers are given again. 0 once it has ended.
uint64_t takeover_born(uint64_t pid) {
    struct proc_bsdinfo about;
    if (pid > INT32_MAX || proc_pidinfo(pid ? (int)pid : getpid(), PROC_PIDTBSDINFO, 0, &about, sizeof about) != sizeof about || about.pbi_status == SZOMB) return 0;
    return about.pbi_start_tvsec * 1000000 + about.pbi_start_tvusec;
}

// 1 when the process that was `born` then has ended within the time.
uint64_t takeover_waited(uint64_t pid, uint64_t born, uint64_t limit_ms) {
    if (pid == 0 || pid > INT32_MAX) return 1;
    int queue = kqueue();
    if (queue < 0) return 0;
    struct kevent change, came;
    EV_SET(&change, pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
    uint64_t gone;
    if (kevent(queue, &change, 1, NULL, 0, NULL)) gone = errno == ESRCH;
    else gone = takeover_born(pid) != born || kevent(queue, NULL, 0, &came, 1, &(struct timespec){(time_t)(limit_ms / 1000), (long)(limit_ms % 1000) * 1000000}) == 1;
    close(queue);
    return gone;
}

// Which start of the Mac and which login this is.
uint64_t takeover_session(void) {
    struct timeval boot = {0};
    size_t size = sizeof boot;
    auditinfo_addr_t login = {0};
    sysctlbyname("kern.boottime", &boot, &size, NULL, 0);
    getaudit_addr(&login, sizeof login);
    return (uint64_t)boot.tv_sec << 20 ^ (uint64_t)(uint32_t)login.ai_asid;
}

// The team in this program's own signature, or "". Whoever wrote a wrong one there gains nothing: what is asked for is Apple's certificate for it.
static bool has_team(char team[11]) {
    SecCodeRef code = NULL;
    CFDictionaryRef about = NULL;
    team[0] = 0;
    bool is_read = SecCodeCopySelf(kSecCSDefaultFlags, &code) == errSecSuccess && SecCodeCopySigningInformation(code, kSecCSSigningInformation, &about) == errSecSuccess;
    CFStringRef name = is_read ? CFDictionaryGetValue(about, kSecCodeInfoTeamIdentifier) : NULL;
    if (name && (!CFStringGetCString(name, team, 11, kCFStringEncodingASCII) || strspn(team, "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789") != 10)) is_read = false;
    if (about) CFRelease(about);
    if (code) CFRelease(code);
    return is_read;
}

// 1 when macOS finds every file of a bundle as it was signed, with this id and by a certificate of Apple's for our own team. A program without
// a team takes only an app without a certificate, and only one with an id for development.
uint64_t takeover_is_ours(const uint8_t *path, size_t length, const uint8_t *id, size_t id_length) {
    char team[11], name[200], text[400];
    if (!has_team(team) || id_length >= sizeof name) return 0;
    memcpy(name, id, id_length);
    name[id_length] = 0;
    if (!*name || strspn(name, "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.-") != id_length) return 0;
    if (!*team && strncmp(name, "dev.clawban.blood.", 18)) return 0;
    if (*team) snprintf(text, sizeof text, "identifier \"%s\" and anchor apple generic and certificate leaf[subject.OU] = \"%s\"", name, team);
    else snprintf(text, sizeof text, "identifier \"%s\"", name);
    CFStringRef rule = CFStringCreateWithCString(NULL, text, kCFStringEncodingASCII);
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, path, (CFIndex)length, true);
    SecRequirementRef wanted = NULL;
    SecStaticCodeRef code = NULL;
    CFDictionaryRef about = NULL;
    uint32_t flags = 0;
    bool is_ours = rule && url && SecRequirementCreateWithString(rule, kSecCSDefaultFlags, &wanted) == errSecSuccess
        && SecStaticCodeCreateWithPath(url, kSecCSDefaultFlags, &code) == errSecSuccess
        && SecStaticCodeCheckValidity(code, kSecCSStrictValidate | kSecCSCheckNestedCode | kSecCSCheckAllArchitectures, wanted) == errSecSuccess
        && SecCodeCopySigningInformation(code, kSecCSSigningInformation, &about) == errSecSuccess;
    CFNumberRef number = is_ours ? CFDictionaryGetValue(about, kSecCodeInfoFlags) : NULL;
    is_ours = number && CFNumberGetValue(number, kCFNumberSInt32Type, &flags) && !(flags & kSecCodeSignatureAdhoc) == !!*team;
    if (about) CFRelease(about);
    if (code) CFRelease(code);
    if (wanted) CFRelease(wanted);
    if (url) CFRelease(url);
    if (rule) CFRelease(rule);
    return is_ours;
}

// Copies a bundle to where nothing is, and waits until the drive has all of it: else a power cut after the change could leave an app with
// holes in it. 0, or macOS's error.
int32_t takeover_copy(const uint8_t *from, size_t from_length, const uint8_t *to, size_t to_length) {
    char source[PATH_MAX], copy[PATH_MAX];
    if (!copied(source, from, from_length) || !copied(copy, to, to_length)) return EINVAL;
    if (copyfile(source, copy, NULL, COPYFILE_ALL | COPYFILE_RECURSIVE | COPYFILE_CLONE | COPYFILE_EXCL | COPYFILE_NOFOLLOW)) return errno ?: EIO;
    char *const roots[] = {copy, NULL};
    FTS *walk = fts_open(roots, FTS_PHYSICAL | FTS_NOCHDIR, NULL);
    int bad = walk ? 0 : errno;
    for (FTSENT *one; !bad && (errno = 0, one = fts_read(walk));) {
        if (one->fts_info != FTS_F && one->fts_info != FTS_DP) { if (one->fts_errno) bad = one->fts_errno; continue; }
        int fd = open(one->fts_accpath, O_RDONLY | O_NOFOLLOW | O_CLOEXEC);
        if (fd < 0 || (one->fts_level == 0 ? fcntl(fd, F_FULLFSYNC) : fsync(fd))) bad = errno;
        if (fd >= 0) close(fd);
    }
    if (walk) { if (!bad) bad = errno; fts_close(walk); }
    return bad;
}

// Two folders change places in one step, or nothing happens. 0, or macOS's error.
int32_t takeover_trade(const uint8_t *a, size_t a_length, const uint8_t *b, size_t b_length) {
    char one[PATH_MAX], other[PATH_MAX];
    if (!copied(one, a, a_length) || !copied(other, b, b_length)) return EINVAL;
    return renamex_np(one, other, RENAME_SWAP) ? errno : 0;
}

// Whether a process is one of an app's own, out of the bundle at `app`. Those that agents start there, by exactly these paths, live as long
// as the agents: they hold neither the boards nor their lock.
static bool is_of(pid_t pid, const char *app) {
    static const char *const agents[] = {"/Contents/MacOS/clawban-mcp", "/Contents/MacOS/clawban-mcp-bridge", "/Contents/MacOS/clawban-rex-hook"};
    char path[PROC_PIDPATHINFO_MAXSIZE];
    size_t length = strlen(app);
    if (pid == getpid() || proc_pidpath(pid, path, sizeof path) <= 0 || strncmp(path, app, length) || path[length] != '/') return false;
    for (int i = 0; i < 3; i++) if (!strcmp(path + length, agents[i])) return false;
    return true;
}

static bool is_left(const char *app) {
    static pid_t all[65536];
    int n = proc_listallpids(all, sizeof all);
    if (n <= 0) return true;
    for (int i = 0; i < n; i++) if (is_of(all[i], app)) return true;
    return false;
}

// 1 once no program of that app runs any more but this one. Nothing is ended for it.
uint64_t takeover_alone(const uint8_t *path, size_t length, uint64_t limit_ms) {
    char app[PATH_MAX];
    if (!copied(app, path, length)) return 0;
    for (uint64_t until = now_ms() + limit_ms; is_left(app); usleep(50000)) if (now_ms() >= until) return 0;
    return 1;
}

enum { FAILED = 0, UP = 1, QUIT = 2, STAYS = 3 };

// Starts a program of `app` with one word, away from us and with none of our files. Without a limit that is all. With one it is waited for
// until it says that it is up. FAILED: it ended by itself or took longer, and it is gone, with all that it started of the app. QUIT: somebody
// ended it in the ordinary way. STAYS: it failed and something of it can't be ended.
uint64_t takeover_start(const uint8_t *path, size_t length, const uint8_t *in, size_t in_length, const uint8_t *with, size_t with_length, uint64_t limit_ms) {
    char program[PATH_MAX], app[PATH_MAX], word[PATH_MAX];
    int ends[2] = {-1, -1};
    if (!copied(program, path, length) || !copied(app, in, in_length) || !copied(word, with, with_length) || (limit_ms && pipe(ends))) return FAILED;
    char *const args[] = {program, *word ? word : NULL, NULL};
    posix_spawn_file_actions_t files;
    posix_spawnattr_t how;
    sigset_t none, all;
    sigemptyset(&none);
    sigfillset(&all);
    posix_spawn_file_actions_init(&files);
    posix_spawnattr_init(&how);
    posix_spawn_file_actions_addopen(&files, 0, "/dev/null", O_RDONLY, 0);
    if (limit_ms) posix_spawn_file_actions_adddup2(&files, ends[1], 1);
    else posix_spawn_file_actions_addopen(&files, 1, "/dev/null", O_WRONLY, 0);
    posix_spawn_file_actions_addopen(&files, 2, "/dev/null", O_WRONLY, 0);
    posix_spawnattr_setflags(&how, POSIX_SPAWN_SETSID | POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK);
    posix_spawnattr_setsigdefault(&how, &all);
    posix_spawnattr_setsigmask(&how, &none);
    // Else macOS would ask for the app's permissions in the name of this program, which is gone soon. It has no public name.
    int (*disclaim)(posix_spawnattr_t *, int) = (int (*)(posix_spawnattr_t *, int))dlsym(RTLD_DEFAULT, "responsibility_spawnattrs_setdisclaim");
    if (disclaim) disclaim(&how, 1);
    pid_t pid = 0;
    int bad = posix_spawn(&pid, program, &files, &how, args, environ);
    posix_spawnattr_destroy(&how);
    posix_spawn_file_actions_destroy(&files);
    if (!limit_ms) return bad ? FAILED : UP;
    close(ends[1]);
    if (bad) { close(ends[0]); return FAILED; }

    // What it starts is noted while it runs: afterwards nobody could tell whose that was.
    struct { pid_t pid; uint64_t born; } its[64];
    int count = 0, status = 0;
    bool is_up = false, has_ended = false;
    for (uint64_t until = now_ms() + limit_ms; !is_up && !has_ended && now_ms() < until;) {
        uint8_t said = 0;
        struct pollfd told = {.fd = ends[0], .events = POLLIN};
        bool is_shut = false;
        if (poll(&told, 1, 50) == 1) is_shut = !(is_up = read(ends[0], &said, 1) == 1);
        pid_t now[64];
        int n = proc_listchildpids(pid, now, sizeof now);
        for (int i = 0; i < n && i < 64; i++) {
            uint64_t born = takeover_born((uint64_t)now[i]);
            bool is_new = born && count < 64 && is_of(now[i], app);
            for (int k = 0; k < count; k++) if (its[k].pid == now[i] && its[k].born == born) is_new = false;
            if (is_new) { its[count].pid = now[i]; its[count++].born = born; }
        }
        has_ended = waitpid(pid, &status, WNOHANG) == pid;
        if (is_shut && !has_ended) usleep(20000);
    }
    close(ends[0]);
    if (is_up) return UP;
    if (has_ended && (WIFEXITED(status) ? WEXITSTATUS(status) == 0 : WTERMSIG(status) == SIGTERM || WTERMSIG(status) == SIGHUP || WTERMSIG(status) == SIGINT)) return QUIT;
    if (!has_ended) {
        kill(pid, SIGKILL);
        for (int i = 0; i < 500 && !has_ended; i++) if (!(has_ended = waitpid(pid, &status, WNOHANG) == pid)) usleep(10000);
    }
    for (int k = 0; k < count; k++) if (takeover_born((uint64_t)its[k].pid) == its[k].born) kill(its[k].pid, SIGKILL);
    return has_ended && takeover_alone(in, in_length, 5000) ? FAILED : STAYS;
}

// The other side: says that this program is up. Afterwards nobody listens any more, and whoever did may be gone.
void takeover_say_up(void) {
    fcntl(1, F_SETNOSIGPIPE, 1);
    (void)!write(1, "R", 1);
    int nowhere = open("/dev/null", O_WRONLY | O_CLOEXEC);
    if (nowhere >= 0) { dup2(nowhere, 1); close(nowhere); }
}
