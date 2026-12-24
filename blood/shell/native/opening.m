// Opens a picture or a video that a chat names, and nothing else, and at the end has the user pick a folder, files or a picture. A path in a chat is anyone's word, and what a file is called says
// little: so the file itself is looked at just before.
#import "shell.h"
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <fcntl.h>
#include <sys/mount.h>
#include <sys/param.h>
#include <sys/stat.h>
#include <unistd.h>

static bool is_seen(UTType *type) { return [type conformsToType:UTTypeImage] || [type conformsToType:UTTypeMovie]; }

// Whether these first bytes of a file are those of a picture or a video. An SVG isn't one here: it can hold a script, and a browser
// would run it.
static bool looks_seen(NSData *head) {
    CGImageSourceRef source = CGImageSourceCreateIncremental(NULL);
    CGImageSourceUpdateData(source, (__bridge CFDataRef)head, false);
    NSString *is = (__bridge NSString *)CGImageSourceGetType(source);
    bool picture = is && [[UTType typeWithIdentifier:is] conformsToType:UTTypeImage];
    CFRelease(source);
    if (picture) return true;
    static const struct { size_t at, n; const char *mark; } videos[] = {
        { 4, 4, "ftyp" }, { 4, 4, "moov" }, { 4, 4, "mdat" }, { 4, 4, "wide" }, { 0, 4, "\x1a\x45\xdf\xa3" }, { 8, 4, "AVI " },
        { 0, 4, "\0\0\1\xba" }, { 0, 4, "\0\0\1\xb3" }, { 0, 4, "FLV\1" }, { 0, 4, "OggS" }, { 0, 4, "\x30\x26\xb2\x75" },
    };
    for (size_t i = 0; i < sizeof videos / sizeof *videos; i++)
        if (head.length >= videos[i].at + videos[i].n && !memcmp((const char *)head.bytes + videos[i].at, videos[i].mark, videos[i].n)) return true;
    return false;
}

// What `path` leads to, and in `type` its kind if it is a regular file that is a picture or a video by its name and by what is in it.
static NSURL *look(NSString *path, UTType **type) {
    char given[PATH_MAX], real[PATH_MAX];
    // `fileSystemRepresentation` would throw for a path it can't write down, and end the app.
    if (!path.isAbsolutePath || ![path getFileSystemRepresentation:given maxLength:sizeof given] || !realpath(given, real)) return nil;
    NSURL *file = [NSURL fileURLWithFileSystemRepresentation:real isDirectory:NO relativeToURL:nil];
    // There are no links left in it, unless someone puts one there right now.
    int in = open(real, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW_ANY);
    struct stat is;
    NSMutableData *head = [NSMutableData dataWithLength:1 << 16];
    ssize_t got = in >= 0 && !fstat(in, &is) && S_ISREG(is.st_mode) ? read(in, head.mutableBytes, head.length) : 0;
    if (in >= 0) close(in);
    head.length = got > 0 ? (NSUInteger)got : 0;
    UTType *named;
    [file getResourceValue:&named forKey:NSURLContentTypeKey error:NULL];
    if (head.length && is_seen(named) && looks_seen(head)) *type = named;
    return file;
}

void shell_open_media(const uint8_t *path, size_t n) {
    // What is behind a NUL would be left out below, so the path would name another file than it seems to.
    if (n >= PATH_MAX || memchr(path, 0, n)) return NSBeep();
    NSString *at = [[NSString alloc] initWithBytes:path length:n encoding:NSUTF8StringEncoding].stringByExpandingTildeInPath;
    // A disk that is far away or asleep may take its time.
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{ @autoreleasepool {
        UTType *type;
        NSURL *file = look(at, &type);
        dispatch_async(dispatch_get_main_queue(), ^{
            NSWorkspace *space = NSWorkspace.sharedWorkspace;
            // The app for that kind of file, not the one this file may ask for. So even a file that is swapped now isn't run.
            NSURL *app = type ? [space URLForApplicationToOpenContentType:type] : nil;
            if (app) [space openURLs:@[file] withApplicationAtURL:app configuration:NSWorkspaceOpenConfiguration.configuration completionHandler:nil];
            else if (file) [space activateFileViewerSelectingURLs:@[file]];
            else NSBeep();
        });
    } });
}

// What the user picked last, until the loop takes it, with a NUL behind each path, which none has in it. `files` is 0 for a folder, 1 for files and 2 for one picture.
static struct { uint64_t host, files; NSData *paths; } g_picked;

void shell_picked_keep(uint64_t host, uint64_t files, const uint8_t *paths, size_t n) {
    g_picked.host = host, g_picked.files = files, g_picked.paths = [NSData dataWithBytes:paths length:n];
    shell_wake();
}

void shell_pick(uint64_t host, uint64_t files) {
    NSWindow *window = shell_window(host);
    if (!window || window.attachedSheet) return;
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    panel.appearance = window.appearance;
    panel.canChooseFiles = files != 0, panel.allowsMultipleSelection = files == 1, panel.canChooseDirectories = !files;
    if (files == 2) panel.allowedContentTypes = @[UTTypePNG, UTTypeJPEG, UTTypeGIF, UTTypeWebP], panel.message = @"Choose a picture for the board.";
    [panel beginSheetModalForWindow:window completionHandler:^(NSModalResponse answer) {
        NSData *paths = shell_paths(panel.URLs);
        // The window has another handle, or none, if it closed under the panel.
        if (answer == NSModalResponseOK && paths.length && shell_window(host) == window) shell_picked_keep(host, files, paths.bytes, paths.length);
    }];
}

// 1 if something was picked: over which window, how long the paths are, and what they are. `shell_picked_take` then gives them, once.
uint64_t shell_picked_next(uint64_t *head, size_t n) {
    if (!g_picked.paths || n < 3) return 0;
    head[0] = g_picked.host, head[1] = g_picked.paths.length, head[2] = g_picked.files;
    return 1;
}

void shell_picked_take(uint8_t *text, size_t n) {
    [g_picked.paths getBytes:text length:n];
    g_picked.paths = nil;
}

// How many bytes the disk with the folder `path` still has for this user; 0 if that can't be told. Any thread may ask.
uint64_t shell_room_free(const uint8_t *path, size_t n) {
    char at[PATH_MAX];
    struct statfs disk;
    if (n >= sizeof at || memchr(path, 0, n)) return 0;
    memcpy(at, path, n), at[n] = 0;
    uint64_t room;
    return statfs(at, &disk) || __builtin_mul_overflow(disk.f_bavail, (uint64_t)disk.f_bsize, &room) ? 0 : room;
}
