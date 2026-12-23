// Reading a SQLite file with the library macOS brings. It is opened for reading only, so T3 Code goes on writing meanwhile.
// Texts come as pointer and length. A text goes out by copying it when it fits, and answering how long it is.
#include <errno.h>
#include <limits.h>
#include <sqlite3.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

// How long to wait for T3 Code to finish writing.
enum { BUSY_MS = 1000 };

static int terminated(const uint8_t *path, size_t length, char out[PATH_MAX]) {
    if (length >= PATH_MAX || memchr(path, 0, length)) return 0;
    memcpy(out, path, length);
    out[length] = 0;
    return 1;
}

static int64_t copied(const void *text, size_t length, uint8_t *out, size_t room) {
    if (length && length <= room) memcpy(out, text, length);
    return (int64_t)length;
}

// Which file lies at `path`, to notice when it is replaced, and when it was last written, in nanoseconds. 0, or the errno.
int32_t t3_which(const uint8_t *path, size_t length, uint64_t *device, uint64_t *file, uint64_t *written) {
    char name[PATH_MAX];
    struct stat found;
    if (!terminated(path, length, name)) return ENOENT;
    if (stat(name, &found)) return errno;
    *device = (uint64_t)found.st_dev;
    *file = found.st_ino;
    *written = (uint64_t)found.st_mtimespec.tv_sec * 1000000000u + (uint64_t)found.st_mtimespec.tv_nsec;
    return 0;
}

static sqlite3 *opened(const char *name, int flags) {
    sqlite3 *db = NULL;
    if (sqlite3_open_v2(name, &db, SQLITE_OPEN_READONLY | SQLITE_OPEN_FULLMUTEX | flags, NULL) == SQLITE_OK
        && sqlite3_busy_timeout(db, BUSY_MS) == SQLITE_OK
        && sqlite3_exec(db, "PRAGMA query_only = 1", NULL, NULL, NULL) == SQLITE_OK) return db;
    sqlite3_close_v2(db);
    return NULL;
}

// 0 when it can't be opened. T3 Code takes the log beside its database away when it quits, and without one macOS's SQLite
// won't open it for reading only. Then nobody writes, and it is opened as a file that doesn't change: `*still` is 1. Such a
// one is good for a single query, since it wouldn't notice T3 Code starting again. `*mark` is another number every time.
uint64_t t3_open(const uint8_t *path, size_t length, uint64_t *still, uint64_t *mark) {
    char name[PATH_MAX], uri[3 * PATH_MAX + 32] = "file:";
    struct stat log;
    *still = 0;
    arc4random_buf(mark, sizeof *mark);
    if (length + 4 >= PATH_MAX || !terminated(path, length, name)) return 0;
    sqlite3 *db = opened(name, 0);
    if (!db || sqlite3_exec(db, "SELECT 1 FROM sqlite_schema LIMIT 1", NULL, NULL, NULL) != SQLITE_CANTOPEN) return (uint64_t)db;
    memcpy(name + length, "-wal", 5);
    if (!stat(name, &log)) return (uint64_t)db;
    sqlite3_close_v2(db);
    char *end = uri + strlen(uri);
    for (size_t i = 0; i < length; i++) {
        static const char HEX[] = "0123456789ABCDEF";
        if (path[i] != '%' && path[i] != '?' && path[i] != '#') { *end++ = (char)path[i]; continue; }
        *end++ = '%'; *end++ = HEX[path[i] >> 4]; *end++ = HEX[path[i] & 15];
    }
    strcpy(end, "?immutable=1");
    *still = 1;
    return (uint64_t)opened(uri, SQLITE_OPEN_URI);
}

void t3_close(uint64_t db) { sqlite3_close_v2((sqlite3 *)db); }

// 0 when it doesn't compile.
uint64_t t3_prepare(uint64_t db, const uint8_t *sql, size_t length) {
    sqlite3_stmt *query = NULL;
    if (length > INT_MAX || sqlite3_prepare_v2((sqlite3 *)db, (const char *)sql, (int)length, &query, NULL) != SQLITE_OK) return 0;
    return (uint64_t)query;
}

int32_t t3_bind(uint64_t query, int32_t at, const uint8_t *text, size_t length) {
    // An empty text may come as NULL, which would bind a null.
    const char *bytes = length ? (const char *)text : "";
    return sqlite3_bind_text64((sqlite3_stmt *)query, at, bytes, length, SQLITE_TRANSIENT, SQLITE_UTF8) == SQLITE_OK;
}

// 1 with a row, 0 at the end, -1 when T3 Code kept it locked, -2 for anything else.
int32_t t3_step(uint64_t query) {
    switch (sqlite3_step((sqlite3_stmt *)query)) {
        case SQLITE_ROW: return 1;
        case SQLITE_DONE: return 0;
        case SQLITE_BUSY: case SQLITE_LOCKED: return -1;
        default: return -2;
    }
}

int32_t t3_columns(uint64_t query) { return sqlite3_column_count((sqlite3_stmt *)query); }

// A cell as text, whatever its type; -1 for a null or a blob.
int64_t t3_cell(uint64_t query, int32_t at, uint8_t *out, size_t room) {
    sqlite3_stmt *row = (sqlite3_stmt *)query;
    int type = sqlite3_column_type(row, at);
    if (type == SQLITE_NULL || type == SQLITE_BLOB) return -1;
    const unsigned char *text = sqlite3_column_text(row, at);
    return text ? copied(text, (size_t)sqlite3_column_bytes(row, at), out, room) : -1;
}

void t3_finish(uint64_t query) { sqlite3_finalize((sqlite3_stmt *)query); }

// SQLite's words for what went wrong last.
int64_t t3_reason(uint64_t db, uint8_t *out, size_t room) {
    const char *said = sqlite3_errmsg((sqlite3 *)db);
    return copied(said, strlen(said), out, room);
}
