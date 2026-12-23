// Which program is at the other end of a socket, by its code and not by its path or number: both can be another's by now.
#include <Security/Security.h>
#include <stdint.h>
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

// Of the process with this token. 0 when it is gone, or is another program by now, or its code isn't what was signed.
int32_t engine_caller_code(const uint8_t *token, size_t size, uint8_t *out, size_t room) {
    if (size != TOKEN || room != HASH) { return 0; }
    CFDataRef data = CFDataCreate(NULL, token, TOKEN);
    const void *key = kSecGuestAttributeAudit, *value = data;
    CFDictionaryRef which = CFDictionaryCreate(NULL, &key, &value, 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    SecCodeRef code = NULL;
    int32_t found = SecCodeCopyGuestWithAttributes(NULL, which, kSecCSDefaultFlags, &code) == errSecSuccess
        && SecCodeCheckValidity(code, kSecCSDefaultFlags, NULL) == errSecSuccess && hash_of(code, out);
    if (code != NULL) { CFRelease(code); }
    CFRelease(which);
    CFRelease(data);
    return found;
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
