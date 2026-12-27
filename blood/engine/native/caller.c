// Which program is at the other end of a socket, by its code and not by its path or number: both can be another's by now.
#include "caller_cache.h"

#include <Security/Security.h>
#include <dispatch/dispatch.h>
#include <fcntl.h>
#include <libproc.h>
#include <pwd.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <sys/un.h>

enum { TOKEN = sizeof(audit_token_t), HASH = 20 };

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

enum { AD_HOC = 1, LOADS_ANY = 2, IS_OPEN = 4, IS_REAL = 8, IS_OURS = 16 };

// What a program has to be signed like to have our certificate: by a certificate of Apple's for the team of this process, as that was
// when it was first asked. The team in the signature alone says nothing, for anybody can write one there. NULL without a team.
static SecRequirementRef our_certificate(void) {
    static SecRequirementRef ours = NULL;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        SecCodeRef code = NULL;
        CFDictionaryRef about = NULL;
        char team[11] = "";
        if (SecCodeCopySelf(kSecCSDefaultFlags, &code) == errSecSuccess && SecCodeCopySigningInformation(code, kSecCSSigningInformation, &about) == errSecSuccess) {
            CFStringRef name = CFDictionaryGetValue(about, kSecCodeInfoTeamIdentifier);
            if (name != NULL && !CFStringGetCString(name, team, sizeof(team), kCFStringEncodingASCII)) { team[0] = 0; }
        }
        if (strlen(team) == 10 && strspn(team, "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789") == 10) {
            CFStringRef rule = CFStringCreateWithFormat(NULL, NULL, CFSTR("anchor apple generic and certificate leaf[subject.OU] = \"%s\""), team);
            if (SecRequirementCreateWithString(rule, kSecCSDefaultFlags, &ours) != errSecSuccess) { ours = NULL; }
            CFRelease(rule);
        }
        if (about != NULL) { CFRelease(about); }
        if (code != NULL) { CFRelease(code); }
    });
    return ours;
}

static bool has(CFDictionaryRef entitlements, CFStringRef key) { return entitlements != NULL && CFDictionaryContainsKey(entitlements, key); }

// How it is signed, as `Signs` in caller.blood has it. An entitlement counts whatever its value is. -1 when that can't be read.
static int32_t signs_of(SecCodeRef code, const uint8_t *real, size_t length) {
    CFDictionaryRef about = NULL;
    int32_t signs = -1;
    uint32_t flags = 0;
    CFStringRef installed = CFStringCreateWithBytes(NULL, real, (CFIndex)length, kCFStringEncodingUTF8, false);
    if (installed != NULL && SecCodeCopySigningInformation(code, kSecCSSigningInformation | kSecCSRequirementInformation, &about) == errSecSuccess) {
        CFNumberRef number = CFDictionaryGetValue(about, kSecCodeInfoFlags);
        CFStringRef id = CFDictionaryGetValue(about, kSecCodeInfoIdentifier);
        CFDictionaryRef own = CFDictionaryGetValue(about, kSecCodeInfoEntitlementsDict);
        bool is_read = own != NULL ? CFGetTypeID(own) == CFDictionaryGetTypeID() : !CFDictionaryContainsKey(about, kSecCodeInfoEntitlements);
        if (is_read && id != NULL && number != NULL && CFNumberGetValue(number, kCFNumberSInt32Type, &flags)) {
            signs = (flags & kSecCodeSignatureAdhoc ? AD_HOC : 0)
                | (has(own, CFSTR("com.apple.security.cs.disable-library-validation")) ? LOADS_ANY : 0)
                | (has(own, CFSTR("com.apple.security.get-task-allow")) || has(own, CFSTR("com.apple.security.cs.allow-dyld-environment-variables")) ? IS_OPEN : 0)
                | (CFStringHasPrefix(id, installed) ? IS_REAL : 0)
                | (our_certificate() != NULL && SecCodeCheckValidity(code, kSecCSNoNetworkAccess, our_certificate()) == errSecSuccess ? IS_OURS : 0);
        }
    }
    if (about != NULL) { CFRelease(about); }
    if (installed != NULL) { CFRelease(installed); }
    return signs;
}

// Of this process. -1 when it can't be read.
int32_t engine_own_signs(const uint8_t *real, size_t length) {
    SecCodeRef code = NULL;
    int32_t signs = SecCodeCopySelf(kSecCSDefaultFlags, &code) == errSecSuccess ? signs_of(code, real, length) : -1;
    if (code != NULL) { CFRelease(code); }
    return signs;
}

// Of the process with this token: its code in `out`, and how it is signed. -1 when it is gone, or is another program by now, or its code
// isn't what was signed, or it runs without the hardened runtime, or any of it can't be read.
// Everybody waits while one is looked at, so macOS isn't to ask the network for it. What was found is kept for as long as the process
// lives as that program, for its calls come many times a second; what wasn't is looked for again.
int32_t engine_caller_code(const uint8_t *token, size_t size, const uint8_t *real, size_t length, uint8_t *out, size_t room) {
    if (size != TOKEN || room != HASH) { return -1; }
    struct caller_start start;
    int32_t kept = caller_kept(token, real, length, out, &start);
    if (kept >= 0) { return kept; }
    CFDataRef data = CFDataCreate(NULL, token, TOKEN);
    const void *key = kSecGuestAttributeAudit, *value = data;
    CFDictionaryRef which = CFDictionaryCreate(NULL, &key, &value, 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    SecCodeRef code = NULL;
    bool found = SecCodeCopyGuestWithAttributes(NULL, which, kSecCSDefaultFlags, &code) == errSecSuccess
        && SecCodeCheckValidity(code, kSecCSNoNetworkAccess, NULL) == errSecSuccess && is_hardened(code) && hash_of(code, out);
    int32_t signs = found ? signs_of(code, real, length) : -1;
    if (code != NULL) { CFRelease(code); }
    CFRelease(which);
    CFRelease(data);
    if (signs >= 0) { caller_keep(token, real, length, out, signs, &start); }
    return signs;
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
    // Only for our own programs, and macOS has read it by now. What they start, as agents' commands and an app to try, would else get it too.
    unsetenv("MallocLargeCache");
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
