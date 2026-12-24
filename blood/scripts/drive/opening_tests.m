// What a chat may open, with macOS's own calls for it played here, so that nothing is opened or shown. box_tests.sh runs it.
#import "../../shell/native/shell.h"
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <objc/runtime.h>
#include <sys/stat.h>

void shell_open_media(const uint8_t *, size_t), shell_open_web(const uint8_t *, size_t);
uint64_t shell_open_app(const uint8_t *, size_t);

static NSString *g_did;
static int g_failed;
// box_tests.sh has opening.m call this in the place of NSBeep.
void beeped(void) { g_did = @"a beep"; }
// Of app.m, for the panel that picks a folder, which no test opens.
NSWindow *shell_window(uint64_t host) { (void)host; return nil; }
void shell_wake(void) {}
static NSString *name_of(NSArray<NSURL *> *files) { return files.count == 1 ? files[0].lastPathComponent : @"not one file"; }

// Puts `block` in the place of a method of NSWorkspace, and stops all if there is none: it would open something.
static void play(SEL what, id block) {
    Method m = class_getInstanceMethod(object_getClass(NSWorkspace.sharedWorkspace), what);
    if (!m) exit(2);
    method_setImplementation(m, imp_implementationWithBlock(block));
}

static void check(const char *name, NSString *path, NSString *want) {
    g_did = nil;
    NSData *d = [path dataUsingEncoding:NSUTF8StringEncoding];
    shell_open_media(d.bytes, d.length);
    for (double end = CACurrentMediaTime() + 5; !g_did && CACurrentMediaTime() < end;) [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.005]];
    bool ok = [g_did isEqual:want];
    g_failed += !ok;
    printf("%s %s%s\n", ok ? "ok  " : "FAIL", name, ok ? "" : [NSString stringWithFormat:@": %@, wanted %@", g_did, want].UTF8String);
}

int main(void) { @autoreleasepool {
    play(@selector(openURLs:withApplicationAtURL:configuration:completionHandler:), ^(id space, NSArray<NSURL *> *files, NSURL *app, id how, id then) {
        (void)space, (void)how, (void)then;
        g_did = [NSString stringWithFormat:@"%@ in %@", name_of(files), app.lastPathComponent];
    });
    play(@selector(activateFileViewerSelectingURLs:), ^(id space, NSArray<NSURL *> *files) { (void)space; g_did = [NSString stringWithFormat:@"%@ in the Finder", name_of(files)]; });
    play(@selector(URLForApplicationToOpenContentType:), ^NSURL *(id space, UTType *type) {
        (void)space;
        return [NSURL fileURLWithPath:[type conformsToType:UTTypeMovie] ? @"/Player.app" : [type conformsToType:UTTypeImage] ? @"/Viewer.app" : @"/Wrong.app"];
    });
    __block bool has_t3 = true, fails = false;
    play(@selector(openURL:), ^BOOL(id space, NSURL *url) { (void)space, (void)url; g_did = @"opened as it is"; return !fails; });
    play(@selector(URLForApplicationWithBundleIdentifier:), ^NSURL *(id space, NSString *app) { (void)space; return has_t3 && [app isEqual:@"com.t3tools.t3code"] ? [NSURL fileURLWithPath:@"/T3.app"] : nil; });
    play(@selector(URLForApplicationToOpenURL:), ^NSURL *(id space, NSURL *url) { (void)space; return [@[@"linear", @"https", @"file"] containsObject:url.scheme] ? [NSURL fileURLWithPath:@"/Taker.app"] : nil; });
    for (NSString *url in @[@"https://example.com/a", @"HTTP://example.com", @"clawban://board/x", @"file:///usr/bin/true", @"javascript:1", @"https:a", @"x-man-page://ls", @""]) {
        g_did = nil, shell_open_web((const uint8_t *)url.UTF8String, strlen(url.UTF8String));
        bool ok = [g_did isEqual:[url.lowercaseString hasPrefix:@"http"] && [url containsString:@"//"] ? @"opened as it is" : @"a beep"];
        g_failed += !ok, printf("%s the address %s\n", ok ? "ok  " : "FAIL", url.UTF8String);
    }

    // A page of T3 Code's goes to its app while that is there, and no other host passes for it.
    for (int there = 1; there >= 0; there--) for (NSString *url in @[@"https://app.t3.codes/a/b", @"https://T3.codes/a", @"https://t3.codes.example.com/a", @"https://not-t3.codes/a"]) {
        has_t3 = there, g_did = nil, shell_open_web((const uint8_t *)url.UTF8String, strlen(url.UTF8String));
        bool ours = there && ([url containsString:@"app.t3.codes/"] || [url containsString:@"/T3.codes/"]), ok = ours ? [g_did hasSuffix:@" in T3.app"] : [g_did isEqual:@"opened as it is"];
        g_failed += !ok, printf("%s %s %s T3 Code\n", ok ? "ok  " : "FAIL", url.UTF8String, there ? "with" : "without");
    }
    // An address in an app: opened only if one takes it, and never a file. It makes no sound, as the next one is tried then.
    for (int failing = 0; failing < 2; failing++) for (NSString *url in @[@"linear://linear.app/a", @"https://example.com/a", @"donzo://task/a", @"file:///usr/bin/true", @"FILE:///usr/bin/true", @"no address", @"/usr/bin/true", @""]) {
        g_did = nil, fails = failing;
        uint64_t came = shell_open_app((const uint8_t *)url.UTF8String, strlen(url.UTF8String));
        bool wanted = [url hasPrefix:@"linear:"] || [url hasPrefix:@"https:"], ok = came == (wanted ? 1u + (unsigned)failing : 0u) && (wanted ? [g_did isEqual:@"opened as it is"] : !g_did);
        g_failed += !ok, printf("%s in an app%s: %s\n", ok ? "ok  " : "FAIL", failing ? " that fails" : "", url.UTF8String);
    }
    fails = false;

    NSFileManager *files = NSFileManager.defaultManager;
    NSString *dir = [NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
    [files createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:NULL];
    NSString *(^at)(NSString *) = ^(NSString *name) { return [dir stringByAppendingPathComponent:name]; };
    NSBitmapImageRep *dot = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:8 pixelsHigh:8 bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    NSData *png = [dot representationUsingType:NSBitmapImageFileTypePNG properties:@{}], *jpeg = [dot representationUsingType:NSBitmapImageFileTypeJPEG properties:@{}];
    NSData *mov = [NSData dataWithBytes:"\0\0\0\x14" "ftypqt  \0\0\0\0qt  " length:20];
    NSData *script = [@"#!/bin/sh\necho no\n" dataUsingEncoding:NSUTF8StringEncoding], *program = [NSData dataWithContentsOfFile:@"/usr/bin/true"];
    NSData *svg = [@"<svg xmlns='http://www.w3.org/2000/svg'><script>1</script></svg>" dataUsingEncoding:NSUTF8StringEncoding];
    NSDictionary<NSString *, NSData *> *all = @{ @"good.png": png, @"good.jpg": jpeg, @"good.mov": mov, @"named.png": jpeg, @"run.command": script, @"run.sh": script, @"program": program,
        @"script.png": script, @"program.mov": program, @"program.png": program, @"picture.command": png, @"picture.app": png, @"picture": png, @"a.svg": svg, @"svg.png": svg, @"empty.png": NSData.data, @"text.txt": script };
    for (NSString *name in all) [all[name] writeToFile:at(name) atomically:NO], chmod(at(name).fileSystemRepresentation, 0755);
    [files createDirectoryAtPath:at(@"Tool.app/Contents/MacOS") withIntermediateDirectories:YES attributes:nil error:NULL];
    [files createDirectoryAtPath:at(@"folder.png") withIntermediateDirectories:YES attributes:nil error:NULL];
    mkfifo(at(@"pipe.png").fileSystemRepresentation, 0600);
    NSDictionary<NSString *, NSString *> *links = @{ @"to-good.png": @"good.png", @"to-script.png": @"run.command", @"to-app.png": @"Tool.app", @"twice.png": @"to-script.png", @"nowhere.png": @"missing", @"round.png": @"round.png", @"plain": @"good.png" };
    for (NSString *name in links) symlink(links[name].fileSystemRepresentation, at(name).fileSystemRepresentation);
    NSData *alias = [[NSURL fileURLWithPath:at(@"run.command")] bookmarkDataWithOptions:NSURLBookmarkCreationSuitableForBookmarkFile includingResourceValuesForKeys:nil relativeToURL:nil error:NULL];
    [NSURL writeBookmarkData:alias toURL:[NSURL fileURLWithPath:at(@"alias.png")] options:0 error:NULL];

    check("a picture", at(@"good.png"), @"good.png in Viewer.app");
    check("a photo", at(@"good.jpg"), @"good.jpg in Viewer.app");
    check("a video", at(@"good.mov"), @"good.mov in Player.app");
    check("a photo that is called .png", at(@"named.png"), @"named.png in Viewer.app");
    check("a link to a picture opens the picture", at(@"to-good.png"), @"good.png in Viewer.app");
    check("and one without an ending", at(@"plain"), @"good.png in Viewer.app");
    for (NSString *name in @[@"run.command", @"run.sh", @"program", @"script.png", @"program.mov", @"program.png", @"picture.command", @"picture.app", @"picture", @"a.svg", @"svg.png", @"empty.png",
        @"text.txt", @"Tool.app", @"folder.png", @"pipe.png", @"alias.png"]) check(name.UTF8String, at(name), [name stringByAppendingString:@" in the Finder"]);
    check("a link to a script", at(@"to-script.png"), @"run.command in the Finder");
    check("a link to a link to a script", at(@"twice.png"), @"run.command in the Finder");
    check("a link to an app", at(@"to-app.png"), @"Tool.app in the Finder");
    // Nothing is there.
    for (NSString *name in @[@"missing.png", @"nowhere.png", @"round.png"]) check(name.UTF8String, at(name), @"a beep");
    check("a path from nowhere", @"good.png", @"a beep");
    check("no path", @"", @"a beep");
    // macOS's own calls throw for some of these, or stop reading at the NUL.
    check("a script behind a NUL", [at(@"good.png") stringByAppendingString:@"\0.command"], @"a beep");
    check("a picture behind a NUL", [at(@"run.command") stringByAppendingString:@"\0.png"], @"a beep");
    check("100,000 characters", [at(@"") stringByPaddingToLength:100000 withString:@"a" startingAtIndex:0], @"a beep");
    check("too long only once macOS spells it out", [at(@"") stringByPaddingToLength:500 withString:@"é" startingAtIndex:0], @"a beep");
    [files removeItemAtPath:dir error:NULL];
    if (g_failed) printf("%d failed\n", g_failed);
    return g_failed > 0;
} }
