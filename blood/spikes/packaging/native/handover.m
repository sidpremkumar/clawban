// What Blood 0.0.19 has no call for when the Rust app's updater starts a Blood app with `--apply-update`: wait for a
// process that isn't a child, swap two folders in one step, and open an app through LaunchServices.
#import "lab.h"
#import <errno.h>
#import <signal.h>
#import <stdio.h>
#import <sys/event.h>
#import <unistd.h>

int32_t lab_wait_exit(uint32_t pid, uint32_t seconds) {
    if (pid == 0) return 0;
    int kq = kqueue();
    if (kq < 0) return 1;
    struct kevent change, event;
    EV_SET(&change, pid, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
    int32_t result = 1;
    if (kevent(kq, &change, 1, NULL, 0, NULL) < 0) {
        result = errno == ESRCH ? 0 : 1;
    } else {
        struct timespec limit = {.tv_sec = seconds};
        result = kevent(kq, NULL, 0, &event, 1, &limit) == 1 ? 0 : 1;
    }
    close(kq);
    return result;
}

int32_t lab_swap(const uint8_t *a, size_t a_length, const uint8_t *b, size_t b_length) {
    @autoreleasepool {
        const char *first = LabString(a, a_length).fileSystemRepresentation;
        const char *second = LabString(b, b_length).fileSystemRepresentation;
        return renamex_np(first, second, RENAME_SWAP) == 0 ? 0 : errno;
    }
}

int32_t lab_open_app(const uint8_t *path, size_t length, bool activate) {
    @autoreleasepool {
        NSWorkspaceOpenConfiguration *how = [NSWorkspaceOpenConfiguration configuration];
        how.activates = activate;
        how.createsNewApplicationInstance = YES;
        dispatch_semaphore_t opened = dispatch_semaphore_create(0);
        __block pid_t pid = 0;
        [NSWorkspace.sharedWorkspace openApplicationAtURL:[NSURL fileURLWithPath:LabString(path, length)]
                                            configuration:how
                                        completionHandler:^(NSRunningApplication *app, NSError *error) {
                                            pid = error ? 0 : app.processIdentifier;
                                            dispatch_semaphore_signal(opened);
                                        }];
        if (dispatch_semaphore_wait(opened, dispatch_time(DISPATCH_TIME_NOW, 20 * NSEC_PER_SEC)) != 0 || pid <= 0) return 1;
        return lab_wait_exit((uint32_t)pid, 1) == 1 ? 0 : 1;
    }
}
