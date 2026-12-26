// What Blood 0.0.19 can't do itself: a second process that notices how the app ends, and a message without any of our windows.
#import <AppKit/AppKit.h>
#include <fcntl.h>
#include <mach-o/dyld.h>
#include <spawn.h>
#include <sys/event.h>
#include <sys/wait.h>

extern char **environ;

// The guard. The app's standard error goes to it through a pipe, so what a fault prints is never on the disk as it is.
void recover_guard_start(const uint8_t *path, size_t length) {
    int ends[2];
    char own[4096], real[PATH_MAX], program[PATH_MAX + 32], folder[4096], pid[16];
    uint32_t size = sizeof own;
    // Beside where the app really lies, also when it was started by a link.
    if (length >= sizeof folder || _NSGetExecutablePath(own, &size) != 0 || !realpath(own, real)) return;
    snprintf(program, sizeof program, "%.*s/clawban-guard", (int)(strrchr(real, '/') - real), real);
    if (pipe(ends) != 0) return;
    snprintf(folder, sizeof folder, "%.*s", (int)length, (const char *)path);
    snprintf(pid, sizeof pid, "%d", getpid());
    fcntl(ends[0], F_SETFD, FD_CLOEXEC);
    fcntl(ends[1], F_SETFD, FD_CLOEXEC);
    // Neither a guard that died nor one that hangs may end or hold up the app: a write that can't go through fails.
    // Not by ignoring SIGPIPE, which every program the app starts would inherit.
    fcntl(ends[1], F_SETNOSIGPIPE, 1);
    fcntl(ends[1], F_SETFL, O_NONBLOCK);
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
    posix_spawn_file_actions_adddup2(&files, ends[0], 0);
    // It outlives the app, so it gets nothing else that the app has open: a lock it kept would shut out the copy that it opens.
    posix_spawnattr_t only;
    posix_spawnattr_init(&only);
    posix_spawnattr_setflags(&only, POSIX_SPAWN_CLOEXEC_DEFAULT);
    for (int one = 1; one <= 2; one++) if (fcntl(one, F_GETFD) != -1) posix_spawn_file_actions_addinherit_np(&files, one);
    char *const args[] = { program, folder, pid, NULL };
    if (posix_spawn(NULL, program, &files, &only, args, environ) == 0) dup2(ends[1], 2);
    posix_spawnattr_destroy(&only);
    posix_spawn_file_actions_destroy(&files);
    close(ends[0]);
    close(ends[1]);
}

// The next bytes that `pid` printed, or -1 once it has ended. It waits for the process and not only for the pipe to close:
// programs the app started may still hold that. What was printed goes on to where the app's would have gone.
static bool g_was_ended;
int64_t recover_guard_next(uint64_t pid, uint8_t *out, size_t room) {
    static int queue = -1;
    static bool over;
    if (queue < 0) {
        struct kevent watch[2];
        EV_SET(&watch[0], 0, EVFILT_READ, EV_ADD, 0, 0, NULL);
        EV_SET(&watch[1], pid, EVFILT_PROC, EV_ADD, NOTE_EXIT | NOTE_EXITSTATUS, 0, NULL);
        fcntl(0, F_SETFL, O_NONBLOCK);
        signal(SIGPIPE, SIG_IGN);
        queue = kqueue();
        over = kevent(queue, &watch[0], 1, NULL, 0, NULL) != 0 || kevent(queue, &watch[1], 1, NULL, 0, NULL) != 0;
    }
    for (;;) {
        ssize_t n = read(0, out, room);
        if (n > 0) { (void)!write(2, out, (size_t)n); return n; }
        if (over) return -1;
        if (n == 0) {
            // The pipe closes a moment before the process is gone, and only its end says how it ended.
            struct kevent off;
            EV_SET(&off, 0, EVFILT_READ, EV_DELETE, 0, 0, NULL);
            kevent(queue, &off, 1, NULL, 0, NULL);
        }
        struct kevent came;
        if (kevent(queue, NULL, 0, &came, 1, NULL) != 1 || came.filter != EVFILT_PROC) continue;
        int how = (int)(came.data & NOTE_PDATAMASK), by = WIFSIGNALED(how) ? WTERMSIG(how) : 0;
        g_was_ended = by == SIGKILL || by == SIGTERM || by == SIGINT || by == SIGHUP;
        over = true;
    }
}

// 1 when somebody ended the app: the user by force, or macOS. No fault ends it so.
uint64_t recover_was_ended(void) { return g_was_ended; }

// 1 when the user wants the board.
uint64_t recover_ask(void) {
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    // Before that, an app answers nothing that VoiceOver asks.
    [NSApp finishLaunching];
    NSAlert *alert = [NSAlert new];
    alert.window.title = @"Clawban stopped";
    alert.messageText = @"Clawban hit a bug several times in a row";
    alert.informativeText = @"It stays closed for now. What you typed is saved.";
    [alert addButtonWithTitle:@"Open the Board"];
    [alert addButtonWithTitle:@"Close"].keyEquivalent = @"\e";
    [NSApp activateIgnoringOtherApps:YES];
    return [alert runModal] == NSAlertFirstButtonReturn;
}
