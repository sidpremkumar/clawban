// Blood lists a folder with __getdirentries64 and takes random bytes from getentropy, which no header of the iPhone's SDK has. The app has its
// own functions with those names, so the linker takes these and imports only Apple's public ones.
#include <Security/SecRandom.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <string.h>
#include <unistd.h>

#pragma GCC visibility push(hidden)

/// The next entries of a folder, as many as fit, and how many bytes they take: 0 after the last, -1 with `errno` when it can't be read.
/// `position` is the caller's and begins at 0. In between it holds the open stream, which goes after the last entry or a failure.
int64_t __getdirentries64(int folder, void *entries, size_t room, int64_t *position) {
    DIR *stream = (DIR *)*position;
    if (room < sizeof(struct dirent)) { errno = EINVAL; return -1; }
    if (!stream) {
        // Not on `folder` itself, which the caller closes.
        int own = openat(folder, ".", O_RDONLY | O_DIRECTORY | O_CLOEXEC);
        if (own < 0) return -1;
        if (!(stream = fdopendir(own))) {
            int why = errno;
            close(own);
            errno = why;
            return -1;
        }
    }
    size_t used = 0;
    int failed = 0;
    while (room - used >= sizeof(struct dirent)) {
        errno = 0;
        struct dirent *entry = readdir(stream);
        if (!entry && errno == EINTR) continue;
        if (!entry) { failed = errno; break; }
        memcpy((char *)entries + used, entry, entry->d_reclen);
        used += entry->d_reclen;
    }
    if (failed || !used) { closedir(stream); stream = NULL; }
    *position = (int64_t)stream;
    if (failed) errno = failed;
    return failed ? -1 : (int64_t)used;
}

/// Fills all of `bytes`, or fails: never with fewer, and never with anything that isn't random.
int getentropy(void *bytes, size_t count) {
    if (count <= 256 && SecRandomCopyBytes(kSecRandomDefault, count, bytes) == errSecSuccess) return 0;
    errno = EIO;
    return -1;
}
