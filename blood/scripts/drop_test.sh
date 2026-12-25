#!/bin/bash
# Drops what another app only promises on the box that messages are written in (shell/native/composer.m): what is told, where the files lie,
# who can read them and what is left of them once the box is gone. It stands in for macOS's
# side of a drag, touches no pasteboard, and its window never shows.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build
clang -std=c23 -fobjc-arc -Wall -Wextra -Werror -Ishell/native -framework AppKit -framework QuartzCore -x objective-c - shell/native/composer.m -o build/drop_test <<'END'
#import "shell.h"
#include <sys/stat.h>

void shell_composer_open(uint64_t, uint32_t);
uint64_t shell_composer_heard(uint64_t, uint32_t);
uint64_t shell_composer_files(uint64_t, uint32_t, uint8_t *, size_t);
uint64_t shell_composer_folder(uint8_t *, size_t);

static NSWindow *g_window;
static NSView *g_box;
NSWindow *shell_window(uint64_t host) { return host ? g_window : nil; }
void shell_wake(void) {}
void shell_hold(void) {}
// Not the view beside it that takes what is dropped on the rest of a chat.
void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) { (void)host; if (!(slot & DROP_SLOTS)) g_box = view, [g_window.contentView addSubview:view]; }
static bool g_covered;
bool shell_slot_takes(NSView *view, NSPoint at) { (void)view, (void)at; return !g_covered; }

// What another app promises: macOS itself only has it written during a real drag. Nameless ones fail.
@interface Promised : NSFilePromiseReceiver
@property NSArray<NSString *> *names;
@property bool elsewhere, refused;
@end
@implementation Promised
- (NSArray<NSString *> *)fileNames { return self.names; }
- (void)receivePromisedFilesAtDestination:(NSURL *)folder options:(NSDictionary *)options operationQueue:(NSOperationQueue *)queue reader:(void (^)(NSURL *, NSError *))reader {
    (void)options;
    if (self.refused) [NSException raise:NSInternalInconsistencyException format:@"nobody drags"];
    NSArray<NSString *> *names = self.names;
    bool elsewhere = self.elsewhere;
    if (!names.count) [queue addOperationWithBlock:^{ reader(folder, [NSError errorWithDomain:NSCocoaErrorDomain code:1 userInfo:nil]); }];
    for (NSString *name in names) [queue addOperationWithBlock:^{
        NSURL *at = [folder URLByAppendingPathComponent:name];
        if (elsewhere) symlink("/etc/hosts", at.fileSystemRepresentation);
        else [name writeToURL:at atomically:NO encoding:NSUTF8StringEncoding error:NULL];
        reader(at, nil);
    }];
}
@end
static Promised *promise(NSArray<NSString *> *names) {
    Promised *p = [Promised new];
    p.names = names;
    return p;
}

// Holds only promises, or a file.
@interface Board : NSObject
@property NSArray *has;
@end
@implementation Board
- (BOOL)canReadObjectForClasses:(NSArray<Class> *)kinds options:(NSDictionary *)options { (void)options; return [self.has.firstObject isKindOfClass:kinds[0]]; }
- (NSArray *)readObjectsForClasses:(NSArray<Class> *)kinds options:(NSDictionary *)options { return [self canReadObjectForClasses:kinds options:options] ? self.has : @[]; }
@end

@interface Drag : NSObject
@property Board *draggingPasteboard;
@property id draggingSource;
@end
@implementation Drag
- (NSPoint)draggingLocation { return NSZeroPoint; }
- (NSDragOperation)draggingSourceOperationMask { return NSDragOperationCopy; }
@end

static int g_bad;
static void is(const char *what, bool ok) { printf("%s  %s\n", ok ? "pass" : "FAIL", what); if (!ok) g_bad = 1; }

static uint64_t next(uint64_t skip) {
    for (int i = 0; i < 1000; i++) {
        uint64_t got = shell_composer_heard(1, 1);
        if (got && got != skip) return got;
        if (!got) [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
    }
    return 0;
}
static NSArray<NSString *> *files(void) {
    uint8_t all[4096];
    uint64_t n = shell_composer_files(1, 1, all, sizeof all);
    NSString *s = [[NSString alloc] initWithBytes:all length:n encoding:NSUTF8StringEncoding];
    return [[s componentsSeparatedByString:@"\0"] filteredArrayUsingPredicate:[NSPredicate predicateWithFormat:@"length > 0"]];
}
static BOOL drop(NSTextView *box, NSArray *what, id source) {
    Drag *d = [Drag new];
    d.draggingPasteboard = [Board new], d.draggingPasteboard.has = what, d.draggingSource = source;
    id<NSDraggingInfo> drag = (id)d;
    [box draggingEntered:drag];
    BOOL took = [box prepareForDragOperation:drag] && [box performDragOperation:drag];
    if (took) [box concludeDragOperation:drag];
    return took;
}
int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        NSFileManager *disk = NSFileManager.defaultManager;
        g_window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 200, 100) styleMask:0 backing:NSBackingStoreBuffered defer:YES];
        g_window.releasedWhenClosed = NO;
        shell_composer_open(1, 1);
        NSTextView *box = ((NSScrollView *)g_box).documentView;
        while (shell_composer_heard(1, 1)) {}
        uint8_t path[1024];
        NSString *folder = [[NSString alloc] initWithBytes:path length:shell_composer_folder(path, sizeof path) encoding:NSUTF8StringEncoding];
        enum { FILES = 15, PROMISED, OVER, AWAY, WRITTEN };

        is("a drop of three is taken", drop(box, @[promise(@[@"one.eml", @"two.eml"]), promise(@[@"three.eml"])], nil));
        is("  it lights up, goes out", next(1) == OVER && next(1) == AWAY);
        uint64_t told = next(1), came = next(1);
        is("  it is told at once, and its files by the same number", (told & 0xff) == PROMISED && (came & 0xff) == WRITTEN && told >> 8 == came >> 8 && told >> 8);
        NSArray<NSString *> *all = files();
        is("  all files are told, once", all.count == 3 && !files().count);
        for (NSString *one in all) {
            struct stat s;
            NSString *own = one.stringByDeletingLastPathComponent;
            is("  one lies in a folder of the drop's own, for the user alone", [own.stringByDeletingLastPathComponent isEqual:folder] && !stat(own.fileSystemRepresentation, &s) && (s.st_mode & 0777) == 0700);
            is("  it has what the app wrote", [[NSString stringWithContentsOfFile:one encoding:NSUTF8StringEncoding error:NULL] isEqual:one.lastPathComponent]);
        }
        is("nothing is written into the message", !box.string.length);

        Promised *link = promise(@[@"link.eml"]);
        link.elsewhere = true;
        uint64_t last = told;
        NSUInteger kept = [disk contentsOfDirectoryAtPath:folder error:NULL].count;
        for (Promised *one in @[promise(@[]), promise(@[@".hidden"]), link]) {
            drop(box, @[one], nil), next(1), next(1);
            told = next(1), came = next(1);
            is("an app that fails, or writes a hidden file or a link, gives none", (came & 0xff) == WRITTEN && came >> 8 == told >> 8 && told != last && !files().count);
            is("  and nothing of it stays", [disk contentsOfDirectoryAtPath:folder error:NULL].count == kept);
            last = told;
        }
        Promised *none = promise(@[@"none.eml", @"nor this.eml"]);
        none.refused = true;
        for (int beside = 0; beside < 2; beside++) {
            drop(box, beside ? @[none, promise(@[@"there.eml"])] : @[none], nil), next(1), next(1);
            told = next(1), came = next(1);
            is(beside ? "a file beside one that macOS refuses still comes" : "one that macOS refuses is told as none, at once", (came & 0xff) == WRITTEN && came >> 8 == told >> 8 && files().count == (NSUInteger)beside);
        }

        drop(box, @[promise(@[@"early.eml"])], nil), next(1), next(1);
        drop(box, @[[NSURL fileURLWithPath:@"/etc/hosts"]], nil);
        // Its own files, whichever comes first.
        for (int i = 0; i < 2;) {
            uint64_t what = next(1) & 0xff;
            if (what == FILES || what == WRITTEN) is(what == FILES ? "a file beside a promise keeps its path" : "and the promise its own", [files().firstObject hasSuffix:what == FILES ? @"/etc/hosts" : @"/early.eml"]), i++;
            if (!what) break;
        }

        is("a drag from this app is refused", !drop(box, @[promise(@[@"four.eml"])], box) && !shell_composer_heard(1, 1));

        g_covered = true;
        is("a drop behind a dialog is refused", !drop(box, @[promise(@[@"four.eml"])], nil) && !drop(box, @[[NSURL fileURLWithPath:@"/etc/hosts"]], nil) && !shell_composer_heard(1, 1));
        g_covered = false;

        NSUInteger before = [disk contentsOfDirectoryAtPath:folder error:NULL].count;
        drop(box, @[promise(@[@"five.eml"])], nil);
        is("  a drop has its folder", [disk contentsOfDirectoryAtPath:folder error:NULL].count == before + 1);
        [g_box removeFromSuperview];
        for (int i = 0; i < 500 && [disk contentsOfDirectoryAtPath:folder error:NULL].count > before; i++) [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
        is("one whose box is gone leaves nothing", [disk contentsOfDirectoryAtPath:folder error:NULL].count == before);
        [disk removeItemAtPath:folder error:NULL];
    }
    return g_bad;
}
END
build/drop_test
