// The app's own functions for what Blood asks of a folder and of random bytes, on this Mac: files_tests.sh.
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

int64_t our_entries(int, void *, size_t, int64_t *);
int our_random(void *, size_t);

static int g_failed, g_refuses;
int played_random(const void *source, size_t count, void *bytes) {
    (void)source;
    memset(bytes, 7, count);
    return g_refuses ? -1 : 0;
}

static void is(const char *what, int ok) { printf("%s %s\n", ok ? "ok  " : "FAIL", what); g_failed += !ok; }

enum { MANY = 3000 };

/// How often each of the files was listed, all in all and at most, and how many other entries there were. -1 for a failure.
static int listed(int folder, size_t room, int *most, int *others) {
    char *seen = calloc(MANY, 1), *entries = malloc(room);
    int64_t position = 0, got;
    int all = 0;
    *most = *others = 0;
    while ((got = our_entries(folder, entries, room, &position)) > 0) {
        for (int64_t at = 0; at < got;) {
            struct dirent *one = (struct dirent *)(entries + at);
            int n = -1;
            if (sscanf(one->d_name, "a file with a name of some length %d", &n) == 1 && n >= 0 && n < MANY && one->d_type == DT_REG && one->d_namlen == strlen(one->d_name)) {
                all++;
                if (++seen[n] > *most) *most = seen[n];
            } else { ++*others; }
            at += one->d_reclen;
        }
    }
    free(seen), free(entries);
    return got < 0 || position ? -1 : all;
}

/// The lowest descriptor that is free, to see that none stays open.
static int next_free(void) { int one = dup(0); close(one); return one; }

int main(int count, char **words) {
    if (count != 2 || chdir(words[1])) return 2;
    int most, others, before, empty, folder;
    mkdir("empty", 0700); mkdir("full", 0700);
    folder = open("full", O_RDONLY | O_DIRECTORY); empty = open("empty", O_RDONLY | O_DIRECTORY);
    before = next_free();
    is("an empty folder has only itself and the one above", listed(empty, 0x8000, &most, &others) == 0 && others == 2);
    for (int i = 0; i < MANY; i++) {
        char name[80];
        snprintf(name, sizeof name, "a file with a name of some length %d", i);
        close(openat(folder, name, O_CREAT | O_WRONLY, 0600));
    }
    is("each of many files is listed once, in many parts", listed(folder, 0x8000, &most, &others) == MANY && most == 1 && others == 2);
    is("the same a second time, with room for one entry at a time", listed(folder, sizeof(struct dirent), &most, &others) == MANY && most == 1 && others == 2);
    is("nothing stays open", next_free() == before);

    char entries[0x8000];
    int64_t position = 0;
    is("no room is a failure", our_entries(folder, entries, 10, &position) == -1 && errno == EINVAL);
    is("so is what isn't open", our_entries(999, entries, sizeof entries, &position) == -1 && errno == EBADF && !position);
    int file = openat(folder, "a file with a name of some length 1", O_RDONLY);
    is("and a file", our_entries(file, entries, sizeof entries, &position) == -1 && errno == ENOTDIR && !position);

    unsigned char bytes[300] = { 0 };
    is("random bytes fill what is asked for, and no more", our_random(bytes, 256) == 0 && bytes[0] == 7 && bytes[255] == 7 && !bytes[256]);
    errno = 0;
    is("too many at once is a failure", our_random(bytes, 257) == -1 && errno == EIO);
    g_refuses = 1; errno = 0;
    is("none from macOS is a failure", our_random(bytes, 16) == -1 && errno == EIO);
    return g_failed > 0;
}
