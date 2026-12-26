// Starting programs and seeing them to their end. Each leads a process group of its own, so that what it started can be ended
// with it, and stays unreaped until it is forgotten here: until then nobody else can get its id, and a signal can't hit a stranger.
//
// Nothing here waits but `work_end`. A program is a number, and a queue of the system's says when there is something to take, so
// Blood waits in its own poller and no thread is held.
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

// What `work_take` found. The same names are in `programs.blood`.
enum { NOTHING = 0, OUTPUT = 1, ERRORS = 2, EXITED = 3, CLOSED = 4, GONE = 5 };

struct program {
    uint64_t id;
    struct program *next;
    pthread_mutex_t lock; // Around the streams.
    int uses;             // The list's and one for each call that is under way. Under `list_lock`.
    pid_t pid;
    int queue, out, errors, input;
    uint8_t *typed; // What its input still gets.
    size_t length, at;
    int is_leaving, exited, told;
    int errors_next; // Whose turn it is to be read first.
};

static pthread_mutex_t list_lock = PTHREAD_MUTEX_INITIALIZER;
static struct program *list;
static uint64_t last_id;

static void shut(int *fd) {
    if (*fd >= 0) close(*fd);
    *fd = -1;
}

// Whether it has exited, and leaves it to be reaped. A look that fails says no: then the time limit decides. The system tells
// of an exit a moment before it can be seen here. For one that `is_leaving` this waits that moment, as nothing tells of it again.
static int has_exited(pid_t pid, int is_leaving, int32_t *status) {
    siginfo_t info = {0};
    int seen;
    do seen = waitid(P_PID, (id_t)pid, &info, WEXITED | WNOWAIT | (is_leaving ? 0 : WNOHANG)); while (seen && errno == EINTR);
    if (seen || info.si_pid != pid) return 0;
    *status = info.si_code == CLD_EXITED ? info.si_status : -info.si_status;
    return 1;
}

static struct program *use(uint64_t id) {
    pthread_mutex_lock(&list_lock);
    struct program *p = list;
    while (p && p->id != id) p = p->next;
    if (p) p->uses++;
    pthread_mutex_unlock(&list_lock);
    return p;
}

// Ends all that is left of a program's group. A child that is just being made can miss the signal, so it goes again until nobody
// is there, for two seconds at most. The group's number is ours only until the program is reaped, so its caller reaps it later.
// A group in which all have exited counts as empty: `kill` fails with EPERM then. That is so a moment before the program's exit can
// be seen, which on a busy Mac is long enough for a reader to miss it, so this waits for that too.
static void end_group(pid_t pid) {
    int32_t status;
    uint64_t until = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + 2000000000;
    while ((!kill(-pid, SIGKILL) || !has_exited(pid, 0, &status)) && clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < until) nanosleep(&(struct timespec){0, 1000000}, NULL);
}

// The last one to leave reaps it, and ends it first when it still runs.
static void leave(struct program *p) {
    pthread_mutex_lock(&list_lock);
    int left = --p->uses;
    pthread_mutex_unlock(&list_lock);
    if (left) return;
    int32_t status;
    if (!has_exited(p->pid, 0, &status)) end_group(p->pid);
    while (waitpid(p->pid, NULL, 0) < 0 && errno == EINTR) {}
    shut(&p->out); shut(&p->errors); shut(&p->input); shut(&p->queue);
    pthread_mutex_destroy(&p->lock);
    free(p->typed);
    free(p);
}

// A pipe whose end `ours` stays here and doesn't block.
static int piped(int ends[2], int ours) {
    if (pipe(ends)) return errno;
    if (fcntl(ends[0], F_SETFD, FD_CLOEXEC) || fcntl(ends[1], F_SETFD, FD_CLOEXEC) || fcntl(ends[ours], F_SETFL, O_NONBLOCK)) return errno;
    // Writing to a program that has stopped reading must not end us.
    return fcntl(ends[ours], F_SETNOSIGPIPE, 1) ? errno : 0;
}

// The texts between the NULs of `bytes`, as a list that ends with NULL.
static char **texts(const uint8_t *bytes, size_t length) {
    size_t count = 0, at = 0;
    for (size_t i = 0; i < length; i++) count += !bytes[i];
    char **out = calloc(count + 1, sizeof *out);
    for (size_t i = 0; out && i < count; i++) {
        out[i] = (char *)bytes + at;
        at += strlen(out[i]) + 1;
    }
    return out;
}

// macOS 26 has it under another name and still takes this one, which older ones know.
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
static int spawned(pid_t *pid, char **words, char **env, const char *folder, int in, int out, int errors) {
    posix_spawn_file_actions_t actions;
    posix_spawnattr_t how;
    sigset_t none, all;
    sigemptyset(&none);
    sigfillset(&all);
    int bad = posix_spawn_file_actions_init(&actions);
    if (bad) return bad;
    if ((bad = posix_spawnattr_init(&how))) { posix_spawn_file_actions_destroy(&actions); return bad; }
    // It gets the three streams and no other file that is open here, and none of our signal settings.
    if (!(bad = posix_spawnattr_setflags(&how, POSIX_SPAWN_SETPGROUP | POSIX_SPAWN_CLOEXEC_DEFAULT | POSIX_SPAWN_SETSIGDEF | POSIX_SPAWN_SETSIGMASK))
        && !(bad = posix_spawnattr_setpgroup(&how, 0)) && !(bad = posix_spawnattr_setsigdefault(&how, &all))
        && !(bad = posix_spawnattr_setsigmask(&how, &none)) && !(bad = posix_spawn_file_actions_adddup2(&actions, in, 0))
        && !(bad = posix_spawn_file_actions_adddup2(&actions, out, 1)) && !(bad = posix_spawn_file_actions_adddup2(&actions, errors, 2))
        && !(bad = *folder ? posix_spawn_file_actions_addchdir_np(&actions, folder) : 0))
        bad = posix_spawn(pid, words[0], &actions, &how, words, env);
    posix_spawnattr_destroy(&how);
    posix_spawn_file_actions_destroy(&actions);
    return bad;
}

static void watch(struct program *p) {
    struct kevent wanted[4];
    int n = 0;
    EV_SET(&wanted[n++], p->pid, EVFILT_PROC, EV_ADD, NOTE_EXIT, 0, NULL);
    EV_SET(&wanted[n++], p->out, EVFILT_READ, EV_ADD, 0, 0, NULL);
    if (p->errors >= 0) EV_SET(&wanted[n++], p->errors, EVFILT_READ, EV_ADD, 0, 0, NULL);
    if (p->input >= 0) EV_SET(&wanted[n++], p->input, EVFILT_WRITE, EV_ADD, 0, 0, NULL);
    // One that is exiting already can't be watched for that.
    for (int i = 0; i < n; i++) if (kevent(p->queue, &wanted[i], 1, NULL, 0, NULL) && !i && errno == ESRCH) p->is_leaving = 1;
}

// Starts `words`, whose first is the program's whole path. `words`, `env` and `folder` end each text with a NUL. With
// `is_followed` its errors go nowhere. 0 and the errno when it can't be started.
uint64_t work_start(const uint8_t *words, size_t words_length, const uint8_t *env, size_t env_length, const uint8_t *folder, size_t folder_length,
                    const uint8_t *typed, size_t length, uint32_t is_followed, int32_t *error) {
    int out[2] = {-1, -1}, errors[2] = {-1, -1}, in[2] = {-1, -1}, bad = 0, null = open("/dev/null", O_RDWR | O_CLOEXEC);
    char **argv = texts(words, words_length), **variables = texts(env, env_length);
    struct program *p = calloc(1, sizeof *p);
    uint8_t *kept = length ? malloc(length) : NULL;
    uint64_t id = 0;
    int queue = kqueue();
    if (queue >= 0 && fcntl(queue, F_SETFD, FD_CLOEXEC) != 0) { bad = errno; shut(&queue); }
    if (!argv || !variables || !p || (length && !kept)) bad = ENOMEM;
    else if (null < 0 || queue < 0) bad = errno;
    else if (!folder_length || !words_length) bad = EINVAL;
    if (!bad) bad = piped(out, 0);
    if (!bad && !is_followed) bad = piped(errors, 0);
    if (!bad && length) bad = piped(in, 1);
    if (!bad) bad = spawned(&p->pid, argv, variables, (const char *)folder, length ? in[0] : null, out[1], is_followed ? null : errors[1]);
    shut(&null); shut(&out[1]); shut(&errors[1]); shut(&in[0]);
    free(argv);
    free(variables);
    if (bad) {
        shut(&out[0]); shut(&errors[0]); shut(&in[1]); shut(&queue);
        free(p);
        free(kept);
        *error = bad;
        return 0;
    }
    if (length) memcpy(kept, typed, length);
    pthread_mutex_init(&p->lock, NULL);
    p->uses = 1;
    p->queue = queue; p->out = out[0]; p->errors = errors[0]; p->input = in[1];
    p->typed = kept; p->length = length;
    watch(p);
    pthread_mutex_lock(&list_lock);
    p->id = id = ++last_id;
    p->next = list;
    list = p;
    pthread_mutex_unlock(&list_lock);
    return id;
}

// A file descriptor that can be read when there is something to take. It is the caller's to `work_unwatch`, and stays good when
// somebody else forgets the program. -1 when there is none: `error` is 0 when the program is gone, else why.
int32_t work_watch(uint64_t id, int32_t *error) {
    struct program *p = use(id);
    *error = 0;
    if (!p) return -1;
    int fd = fcntl(p->queue, F_DUPFD_CLOEXEC, 0);
    if (fd < 0) *error = errno;
    leave(p);
    return fd;
}

void work_unwatch(int32_t fd) { close(fd); }

static void type(struct program *p) {
    while (p->input >= 0) {
        ssize_t n = write(p->input, p->typed + p->at, p->length - p->at);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && errno == EAGAIN) return;
        // One that doesn't read it all closes the pipe, which is its own business.
        if (n > 0) p->at += (size_t)n;
        if (n < 0 || p->at == p->length) shut(&p->input);
    }
}

// Some of what the stream has. At its end it is closed.
static ssize_t some(int *fd, uint8_t *buffer, size_t size) {
    if (*fd < 0) return 0;
    ssize_t n;
    do n = read(*fd, buffer, size); while (n < 0 && errno == EINTR);
    if (n == 0 || (n < 0 && errno != EAGAIN)) shut(fd);
    return n > 0 ? n : 0;
}

// Takes what there is without waiting. EXITED comes once, with the status in `number`: less than nothing for the signal that
// ended it. CLOSED repeats: both streams are at their end.
int32_t work_take(uint64_t id, uint8_t *buffer, size_t size, uint64_t *length, int32_t *number) {
    struct program *p = use(id);
    if (!p) return GONE;
    pthread_mutex_lock(&p->lock);
    struct kevent events[4];
    int n = kevent(p->queue, NULL, 0, events, 4, &(struct timespec){0, 0});
    for (int i = 0; i < n; i++) p->is_leaving |= events[i].filter == EVFILT_PROC;
    type(p);
    int found = NOTHING;
    if (!p->exited) p->exited = has_exited(p->pid, p->is_leaving, number);
    if (p->exited && !p->told) p->told = 1, found = EXITED;
    else {
        // In turn: somebody who never stops talking on one stream would keep the other from being read.
        int first = p->errors_next;
        for (int i = 0; i < 2 && !found; i++) {
            int is_errors = first ^ i;
            if ((*length = (uint64_t)some(is_errors ? &p->errors : &p->out, buffer, size))) found = is_errors ? ERRORS : OUTPUT, p->errors_next = !is_errors;
        }
    }
    if (!found && p->out < 0 && p->errors < 0) found = CLOSED;
    pthread_mutex_unlock(&p->lock);
    leave(p);
    return found;
}

// Ends the program and all it started: asks first, and after `grace_ms` ends whatever is left. What it had printed can
// still be taken.
void work_end(uint64_t id, uint64_t grace_ms) {
    struct program *p = use(id);
    if (!p) return;
    kill(-p->pid, SIGTERM);
    // Fails once nothing in the group runs. One that has exited and isn't reaped doesn't count on macOS.
    for (uint64_t waited = 0; waited < grace_ms && !kill(-p->pid, 0); waited += 10) nanosleep(&(struct timespec){0, 10000000}, NULL);
    end_group(p->pid);
    leave(p);
}

// Forgets the program. One that still runs is ended; what a finished one left running stays.
void work_forget(uint64_t id) {
    pthread_mutex_lock(&list_lock);
    struct program **at = &list, *p;
    while (*at && (*at)->id != id) at = &(*at)->next;
    if ((p = *at)) *at = p->next;
    pthread_mutex_unlock(&list_lock);
    if (p) leave(p);
}

uint32_t work_user(void) { return getuid(); }

#define OWNED(s) ((s).st_uid == user || (s).st_uid == 0)
#define SAFE(s) (OWNED(s) && !((s).st_mode & (S_IWGRP | S_IWOTH)))

// Whether each folder above this opened one belongs to `user` or root and can't be written by everybody: whoever else could would put
// another in the place of the one below. In one like /tmp, whose sticky bit is set, everybody may write and still can't do that.
int32_t work_is_kept(int32_t folder, uint32_t user) {
    struct stat here, above;
    int at = openat(folder, ".", O_SEARCH | O_CLOEXEC), kept = at >= 0 && !fstat(at, &here);
    while (kept) {
        int up = openat(at, "..", O_SEARCH | O_CLOEXEC);
        close(at);
        at = up;
        kept = at >= 0 && !fstat(at, &above) && OWNED(above) && (!(above.st_mode & S_IWOTH) || above.st_mode & S_ISVTX);
        // The top one is its own.
        if (kept && above.st_ino == here.st_ino && above.st_dev == here.st_dev) break;
        here = above;
    }
    if (at >= 0) close(at);
    return kept;
}

// The real path of `path`, which ends with a NUL, when nobody but `user` or root could have put the program there or changed
// it: each link on the way belongs to one of them, and so do the file they lead to and every folder above it. No one else may write
// the file or its own folder, and not everybody a folder further up. 0 when there is no such program.
// Its own folder may be written by the group `shared` too, if that is the folder's: Homebrew's own program lies in such a one. -1 is no group.
// All of it is asked of what was opened, a file only through its opened folder, so nothing can take a place between two questions.
// It is started by this path later, not by the file that was opened here. So whoever may still change something on the way can swap it
// in between: this user, root, and the group of each folder further up. Homebrew's folders need that the group may.
int64_t work_trusted(const uint8_t *path, size_t length, uint32_t user, uint32_t shared, uint8_t *out, size_t size) {
    char next[PATH_MAX], real[PATH_MAX], target[PATH_MAX];
    if (!length || path[0] != '/' || strlcpy(next, (const char *)path, sizeof next) >= sizeof next) return 0;
    for (int links = 0; links < 16; links++) {
        char *name = strrchr(next, '/');
        *name++ = 0;
        int folder = realpath(*next ? next : "/", real) ? open(real, O_SEARCH | O_NOFOLLOW_ANY | O_CLOEXEC) : -1;
        if (folder < 0) return 0;
        struct stat above, seen;
        // Opens only what may be run, and no link.
        int file = openat(folder, name, O_EXEC | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
        int link = file < 0 && errno == ELOOP ? openat(folder, name, O_RDONLY | O_SYMLINK | O_NONBLOCK | O_CLOEXEC) : -1;
        int is_safe = file >= 0 && !fstat(folder, &above) && !fstat(file, &seen) && S_ISREG(seen.st_mode) && SAFE(seen) && (SAFE(above) || (OWNED(above) && above.st_gid == shared && !(above.st_mode & S_IWOTH))) && work_is_kept(folder, user);
        ssize_t to = link >= 0 && !fstat(link, &seen) && S_ISLNK(seen.st_mode) && OWNED(seen) ? freadlink(link, target, sizeof target - 1) : -1;
        close(folder);
        if (file >= 0) close(file);
        if (link >= 0) close(link);
        if (is_safe) {
            int n = snprintf((char *)out, size, "%s/%s", strcmp(real, "/") ? real : "", name);
            return n < 0 || (size_t)n >= size ? 0 : n;
        }
        if (to <= 0) return 0;
        target[to] = 0;
        int n = *target == '/' ? snprintf(next, sizeof next, "%s", target) : snprintf(next, sizeof next, "%s/%s", real, target);
        if (n < 0 || (size_t)n >= sizeof next) return 0;
    }
    return 0;
}

// Opens what lies at `below` in the folder `above`, and looks at it. Links on the way to `above` are followed; a link anywhere after
// it is refused by the system itself, so none can be slipped in. Both texts end with a NUL. -1 with `errno` when it doesn't open or
// isn't `user`'s.
static int open_below(const uint8_t *above, const uint8_t *below, int flags, uint32_t user, struct stat *seen) {
    char path[PATH_MAX];
    if (!realpath((const char *)above, path)) return -1;
    if (strlcat(path, "/", sizeof path) >= sizeof path || strlcat(path, (const char *)below, sizeof path) >= sizeof path) return errno = ENAMETOOLONG, -1;
    // One that nobody writes to would hold an ordinary `open` for ever, if it is a pipe.
    int fd = open(path, flags | O_RDONLY | O_NOFOLLOW_ANY | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) return -1;
    int error = fstat(fd, seen) ? errno : seen->st_uid == user ? 0 : EPERM;
    if (!error) return fd;
    close(fd);
    return errno = error, -1;
}

// Reads up to `size` bytes, from byte `from`, of a plain file. `facts`: bytes read, size, device, number of the file, and when it
// was changed, in nanoseconds. Gives `errno`.
int32_t work_part(const uint8_t *above, size_t above_length, const uint8_t *below, size_t below_length, uint32_t user, uint64_t from,
                  uint8_t *buffer, size_t size, uint64_t *facts, size_t facts_length) {
    struct stat file = {0};
    if (!above_length || !below_length || facts_length < 5) return EINVAL;
    int fd = open_below(above, below, 0, user, &file);
    if (fd < 0) return errno;
    int error = S_ISREG(file.st_mode) ? 0 : EPERM;
    uint64_t length = error ? 0 : (uint64_t)file.st_size, at = 0;
    // What is added from here on belongs to the next look, whose size and time say so.
    uint64_t want = from >= length ? 0 : length - from < size ? length - from : size;
    while (!error && at < want) {
        ssize_t n = pread(fd, buffer + at, want - at, (off_t)(from + at));
        if (n == 0) break;
        if (n > 0) at += (uint64_t)n;
        else if (errno != EINTR) error = errno;
    }
    close(fd);
    facts[0] = at, facts[1] = length, facts[2] = (uint64_t)file.st_dev, facts[3] = file.st_ino;
    facts[4] = (uint64_t)file.st_mtimespec.tv_sec * 1000000000 + (uint64_t)file.st_mtimespec.tv_nsec;
    return error;
}

// The plain files and folders right in a folder, each as "f12 1700000000000 name", a NUL, where it leads to, and a NUL: `d` or `f`, the
// size, and when it was changed in milliseconds. With `links` also those to one of this user's, told as what they lead to, and the folder may be reached
// over links too; without, the second text is empty. Gives `errno`: EFBIG for more than `most`, ERANGE when `buffer` is too small.
int32_t work_list(const uint8_t *above, size_t above_length, const uint8_t *below, size_t below_length, uint32_t user, uint32_t most,
                  uint32_t links, uint8_t *buffer, size_t size, uint64_t *length) {
    struct stat seen;
    *length = 0;
    if (!above_length || !below_length) return EINVAL;
    char whole[PATH_MAX], path[PATH_MAX], place[PATH_MAX] = "";
    if (links) {
        // From here on it is a place without links, which the system holds it to.
        if (snprintf(path, sizeof path, "%s/%s", (const char *)above, (const char *)below) >= (int)sizeof path) return ENAMETOOLONG;
        if (!realpath(path, whole)) return errno;
        above = (const uint8_t *)"/", below = (const uint8_t *)whole + 1;
    }
    int fd = open_below(above, below, O_DIRECTORY, user, &seen);
    if (fd < 0) return errno;
    DIR *folder = fdopendir(fd);
    int error = folder ? 0 : errno;
    if (!folder) close(fd);
    for (uint32_t count = 0; !error;) {
        errno = 0;
        struct dirent *entry = readdir(folder);
        if (!entry) { error = errno; break; }
        if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) continue;
        // One that has gone meanwhile isn't there.
        if (fstatat(dirfd(folder), entry->d_name, &seen, AT_SYMLINK_NOFOLLOW)) continue;
        int is_link = S_ISLNK(seen.st_mode);
        if (links && (snprintf(path, sizeof path, "%s/%s", whole, entry->d_name) >= (int)sizeof path || !realpath(path, place) || lstat(place, &seen))) continue;
        int is_folder = S_ISDIR(seen.st_mode);
        if ((!is_folder && !S_ISREG(seen.st_mode)) || (is_link && seen.st_uid != user)) continue;
        if (count++ == most) { error = EFBIG; break; }
        int n = snprintf((char *)buffer + *length, size - *length, "%c%lld %lld %s%c%s", is_folder ? 'd' : 'f', is_folder ? 0LL : (long long)seen.st_size,
                         (long long)seen.st_mtimespec.tv_sec * 1000 + seen.st_mtimespec.tv_nsec / 1000000, entry->d_name, 0, place);
        if (n < 0 || (size_t)n + 1 > size - *length) error = ERANGE;
        else *length += (uint64_t)n + 1;
    }
    if (folder) closedir(folder);
    return error;
}

// Whether `name` in the folder is still what it was: missing without `is_there`, else a plain file of `user`'s with those bytes. 0, EEXIST
// when it isn't, or why it can't be told: ELOOP for a link. `mode` is set to the file's.
static int is_still(int folder, const char *name, uint32_t user, uint32_t is_there, const uint8_t *was, size_t length, mode_t *mode) {
    int fd = openat(folder, name, O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC);
    if (fd < 0) return errno == ENOENT ? (is_there ? EEXIST : 0) : errno;
    struct stat file;
    int error = fstat(fd, &file) ? errno : !S_ISREG(file.st_mode) || file.st_uid != user ? EPERM : !is_there || (uint64_t)file.st_size != length ? EEXIST : 0;
    uint8_t part[16384];
    for (size_t at = 0; !error && at < length;) {
        ssize_t n = read(fd, part, length - at < sizeof part ? length - at : sizeof part);
        if (n > 0 && !memcmp(part, was + at, (size_t)n)) at += (size_t)n;
        else if (n >= 0) error = EEXIST;
        else if (errno != EINTR) error = errno;
    }
    close(fd);
    if (!error && is_there) *mode = file.st_mode & 0777;
    return error;
}

// Puts `now` in the place of `name` in `folder`, whole or not at all, when it still is `was`, or missing without `is_there`. No link counts: on the way to the
// folder the system refuses one, and from there on everything goes by the open folder, whatever takes its place. The texts end with
// a NUL. Gives `errno`: EEXIST when somebody else changed it.
int32_t work_save(const uint8_t *folder, size_t folder_length, const uint8_t *name, size_t name_length, const uint8_t *temp, size_t temp_length,
                  uint32_t user, uint32_t is_there, const uint8_t *was, size_t was_length, const uint8_t *now, size_t length) {
    if (!folder_length || !name_length || !temp_length) return EINVAL;
    const char *to = (const char *)name, *beside = (const char *)temp;
    int in = open((const char *)folder, O_RDONLY | O_DIRECTORY | O_NOFOLLOW_ANY | O_CLOEXEC);
    if (in < 0) return errno;
    mode_t mode = 0600;
    int error = is_still(in, to, user, is_there, was, was_length, &mode);
    int fd = error ? -1 : openat(in, beside, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
    if (fd < 0) {
        if (!error) error = errno == EEXIST ? EIO : errno;
        close(in);
        return error;
    }
    for (size_t at = 0; !error && at < length;) {
        ssize_t n = write(fd, now + at, length - at);
        if (n > 0) at += (size_t)n;
        else if (n == 0) error = EIO;
        else if (errno != EINTR) error = errno;
    }
    // What the user's settings take off the mode of new files isn't taken off one that is replaced.
    if (!error && fchmod(fd, mode)) error = errno;
    if (!error && fcntl(fd, F_FULLFSYNC) && fsync(fd)) error = errno;
    if (close(fd) && !error) error = errno;
    // Again, right before it: writing took a while.
    if (!error) error = is_still(in, to, user, is_there, was, was_length, &mode);
    // A rename replaces a link, and never what it leads to. A new file takes the place of nothing.
    if (!error && renameatx_np(in, beside, in, to, is_there ? 0 : RENAME_EXCL)) error = errno;
    if (error) unlinkat(in, beside, 0);
    else fsync(in); // The content is whole either way, so a disk that can't do this is no failure.
    close(in);
    return error;
}
