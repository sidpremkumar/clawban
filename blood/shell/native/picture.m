// Pictures from files, and stills of videos: decoded on a thread of their own, small enough for where they are shown, and then given to Blood for one
// window.
#import "shell.h"
#import <AVFoundation/AVFoundation.h>
#import <Accelerate/Accelerate.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

// Exported by Blood 0.0.20: a new picture's number, or 0; and its end, on the GPU too once no frame needs it.
uint64_t blood_ui_image(uint64_t host, uint64_t image, const uint8_t *rgba, size_t len, uint64_t w, uint64_t h);
uint64_t blood_ui_image_release(uint64_t host, uint64_t image);

// A file or a picture over these isn't opened: one of 50 million pixels takes 200 MB while it is decoded. A phone's have 49.
static off_t const MOST_BYTES = 20 << 20;
static double const MOST_PIXELS = 50e6;
static uint64_t const MOST_SIDE = 4096;
// How many may lie decoded until the loop takes them.
enum { WAITING = 2 };
// How long macOS gets for a video, each time it is asked something.
static int64_t const FILM_WAIT = 10 * NSEC_PER_SEC;

@interface ShellPicture : NSObject
@property uint64_t host, number;
@property size_t w, h;
// How long the video is, 0 when that isn't known.
@property uint64_t ms;
@property NSData *pixels;
// Blood's number, once it is shown.
@property uint64_t image;
@property (atomic) bool dropped;
@end
@implementation ShellPicture
@end

// `path` as the list of disks has it: what lies on the data disk also goes by its place there.
static NSString *plain(NSString *path) {
    NSString *data = @"/System/Volumes/Data";
    return [path hasPrefix:[data stringByAppendingString:@"/"]] ? [path substringFromIndex:data.length] : path;
}

// Whether `path` lies on a disk of this Mac, by the list of what is mounted. The path itself isn't touched: that alone could mount a
// server's disk.
static bool is_here(NSString *path) {
    struct statfs *all;
    int n = getmntinfo_r_np(&all, MNT_NOWAIT);
    if (n <= 0) return false;
    NSUInteger longest = 0;
    bool local = false;
    path = plain(path);
    for (int i = 0; i < n; i++) {
        NSString *disk = plain(@(all[i].f_mntonname) ?: @"/");
        // Names count as the disk takes them: large or small, and an accent in one piece or two.
        NSRange in = [path rangeOfString:disk options:NSAnchoredSearch | NSCaseInsensitiveSearch];
        bool holds = in.length && (in.length == path.length || [disk isEqual:@"/"] || [path characterAtIndex:in.length] == '/');
        if (holds && in.length >= longest) longest = in.length, local = all[i].f_flags & MNT_LOCAL && strcmp(all[i].f_fstypename, "autofs");
    }
    free(all);
    return local;
}

// Where `path` leads to, with no link left in it. Each step is looked at only once it is known to be on this Mac. Nil when one isn't, or
// when nothing is there.
static NSString *place(NSString *path) {
    // For the system a path ends at a NUL, so it would be another one than what is looked at here.
    if (!path.isAbsolutePath || [path rangeOfString:@"\0"].length) return nil;
    NSMutableArray<NSString *> *left = [path componentsSeparatedByString:@"/"].mutableCopy;
    NSString *at = @"";
    for (int links = 0; left.count;) {
        NSString *name = left[0];
        [left removeObjectAtIndex:0];
        if (!name.length || [name isEqual:@"."]) continue;
        if ([name isEqual:@".."]) { at = [at substringToIndex:at.length ? [at rangeOfString:@"/" options:NSBackwardsSearch].location : 0]; continue; }
        NSString *next = [NSString stringWithFormat:@"%@/%@", at, name];
        char to[PATH_MAX];
        if (!is_here(next)) return nil;
        ssize_t n = readlink(next.UTF8String, to, sizeof to);
        if (n < 0) { if (errno != EINVAL) return nil; at = next; continue; }
        NSString *target = [[NSString alloc] initWithBytes:to length:(NSUInteger)n encoding:NSUTF8StringEncoding];
        if (!target.length || ++links > 32) return nil;
        if (target.isAbsolutePath) at = @"";
        [left replaceObjectsInRange:NSMakeRange(0, 0) withObjectsFromArray:[target componentsSeparatedByString:@"/"]];
    }
    return at;
}

// Opens a file that has something in it and lies on this Mac, or gives -1. A pipe or a device never gets to `read`. What is looked at is
// the open file, so nobody can put another in its place.
static int opened(NSString *real, struct stat *is) {
    int file = real ? open(real.UTF8String, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW_ANY) : -1;
    struct statfs disk;
    if (file >= 0 && !fstatfs(file, &disk) && disk.f_flags & MNT_LOCAL && !fstat(file, is) && S_ISREG(is->st_mode) && is->st_size > 0) return file;
    if (file >= 0) close(file);
    return -1;
}

// Copied, not mapped: a mapped file that gets shorter meanwhile ends the app.
static NSData *contents(NSString *path) {
    // A file that is only in the cloud stays there.
    int was = getiopolicy_np(IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, IOPOL_SCOPE_THREAD);
    if (setiopolicy_np(IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, IOPOL_SCOPE_THREAD, IOPOL_MATERIALIZE_DATALESS_FILES_OFF)) return nil;
    struct stat is;
    int file = opened(place(path), &is);
    NSMutableData *all = nil;
    if (file >= 0 && is.st_size <= MOST_BYTES) {
        all = [NSMutableData dataWithLength:(NSUInteger)is.st_size];
        size_t got = 0;
        for (ssize_t n; got < all.length && (n = read(file, (char *)all.mutableBytes + got, all.length - got)) > 0;) got += (size_t)n;
        all.length = got;
    }
    if (file >= 0) close(file);
    setiopolicy_np(IOPOL_TYPE_VFS_MATERIALIZE_DATALESS_FILES, IOPOL_SCOPE_THREAD, was);
    return all;
}

// Whether it is one of the kinds that are shown. macOS goes by the first bytes: it isn't told the file's name.
static bool is_shown(CGImageSourceRef source) {
    NSString *kind = (__bridge NSString *)CGImageSourceGetType(source);
    return kind && [@[@"public.png", @"public.jpeg", @"com.compuserve.gif", @"org.webmproject.webp", @"com.microsoft.bmp", @"com.microsoft.ico", @"com.apple.icns"] containsObject:kind];
}

// What a picture's sides are multiplied with, so that it fits.
static double fit(double w, double h, double most_w, double most_h) { return fmin(1, fmin(most_w / w, most_h / h)); }

// ImageIO doesn't know SVG, but AppKit does. Given as data, it has no folder in which it could look for other files.
static NSImage *drawing(NSData *file) {
    NSData *mark = [@"<svg" dataUsingEncoding:NSASCIIStringEncoding];
    NSImage *is = file && [file rangeOfData:mark options:0 range:NSMakeRange(0, file.length)].length ? [[NSImage alloc] initWithData:file] : nil;
    return is.size.width >= 1 && is.size.height >= 1 && is.size.width * is.size.height <= MOST_PIXELS ? is : nil;
}

// Whether macOS answered in time, by `done`.
static bool in_time(dispatch_semaphore_t done) { return !dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, FILM_WAIT)); }

// A picture from near the start of a video, which the caller releases, and its length. NULL when this Mac can't play it. A video is read
// by its path, so that is the one whose file was looked at; what it refers to outside itself isn't followed.
static CGImageRef film(ShellPicture *p, NSString *path, double most_w, double most_h) {
    struct stat is;
    NSString *real = place(path);
    int file = opened(real, &is);
    if (file < 0) return NULL;
    close(file);
    // It is only in the cloud, and stays there.
    if (is.st_flags & SF_DATALESS) return NULL;
    NSDictionary *own = @{ AVURLAssetReferenceRestrictionsKey: @(AVAssetReferenceRestrictionForbidAll) };
    AVURLAsset *video = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:real] options:own];
    dispatch_semaphore_t known = dispatch_semaphore_create(0), drawn = dispatch_semaphore_create(0);
    [video loadValuesAsynchronouslyForKeys:@[@"playable", @"duration"] completionHandler:^{ dispatch_semaphore_signal(known); }];
    if (!in_time(known)) { [video cancelLoading]; return NULL; }
    if (!video.playable) return NULL;
    double seconds = CMTIME_IS_NUMERIC(video.duration) ? fmax(0, CMTimeGetSeconds(video.duration)) : 0;
    p.ms = (uint64_t)fmin(seconds * 1000, UINT32_MAX);
    AVAssetImageGenerator *from = [AVAssetImageGenerator assetImageGeneratorWithAsset:video];
    from.appliesPreferredTrackTransform = YES;
    from.maximumSize = CGSizeMake(fmax(1, most_w), fmax(1, most_h));
    __block CGImageRef still = NULL;
    // A little way in: the very first picture of a video that was cut is often black.
    [from generateCGImageAsynchronouslyForTime:CMTimeMakeWithSeconds(fmin(1, seconds / 4), 600) completionHandler:^(CGImageRef image, CMTime at, NSError *why) {
        (void)at, (void)why;
        still = CGImageRetain(image);
        dispatch_semaphore_signal(drawn);
    }];
    if (in_time(drawn)) return still;
    [from cancelAllCGImageGeneration];
    return NULL;
}

// Gives `p` the pixels of one of the two, `image` or `drawn`.
static void paint(ShellPicture *p, CGImageRef image, NSImage *drawn, double most_w, double most_h) {
    double by = drawn ? fit(drawn.size.width, drawn.size.height, most_w, most_h) : 0;
    p.w = drawn ? (size_t)fmax(1, floor(drawn.size.width * by)) : CGImageGetWidth(image);
    p.h = drawn ? (size_t)fmax(1, floor(drawn.size.height * by)) : CGImageGetHeight(image);
    size_t size = p.w * p.h * 4;
    // Straight from the system: malloc keeps 16 blocks of this size after they are freed, about 90 MB, and never gives them back.
    void *at = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    if (at == MAP_FAILED) return;
    NSData *pixels = [[NSData alloc] initWithBytesNoCopy:at length:size deallocator:^(void *all, NSUInteger n) { munmap(all, n); }];
    CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef to = CGBitmapContextCreate(at, p.w, p.h, 8, p.w * 4, srgb, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    if (to) {
        if (drawn) {
            NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:to flipped:NO];
            [drawn drawInRect:NSMakeRect(0, 0, p.w, p.h)];
            NSGraphicsContext.currentContext = nil;
        } else {
            CGContextDrawImage(to, CGRectMake(0, 0, p.w, p.h), image);
        }
        // Blood wants the colours as they are without their alpha.
        vImage_Buffer all = { at, p.h, p.w, p.w * 4 };
        vImageUnpremultiplyData_RGBA8888(&all, &all, kvImageNoFlags);
        p.pixels = pixels;
    }
    CGContextRelease(to), CGColorSpaceRelease(srgb);
}

// Leaves `p` without pixels when there is nothing to show.
static void decode(ShellPicture *p, NSData *file, bool svg, double most_w, double most_h) {
    CGImageSourceRef source = file.length ? CGImageSourceCreateWithData((__bridge CFDataRef)file, NULL) : NULL;
    if (!source) return;
    NSDictionary *is = is_shown(source) ? CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL)) : nil;
    double w = [is[(id)kCGImagePropertyPixelWidth] doubleValue], h = [is[(id)kCGImagePropertyPixelHeight] doubleValue];
    CGImageRef image = NULL;
    if (w >= 1 && h >= 1 && w * h <= MOST_PIXELS) {
        // From 5 on, the camera lay on its side.
        if ([is[(id)kCGImagePropertyOrientation] intValue] >= 5) { double was = w; w = h, h = was; }
        double side = fmax(1, floor(fmax(w, h) * fit(w, h, most_w, most_h)));
        image = CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)@{ (id)kCGImageSourceCreateThumbnailFromImageAlways: @YES,
            (id)kCGImageSourceCreateThumbnailWithTransform: @YES, (id)kCGImageSourceThumbnailMaxPixelSize: @(side), (id)kCGImageSourceShouldCache: @NO });
    }
    CFRelease(source);
    NSImage *drawn = !image && svg ? drawing(file) : nil;
    if (image || drawn) paint(p, image, drawn, most_w, most_h);
    CGImageRelease(image);
}

// Every picture that was asked for and not dropped, for the main thread; and those the other thread is done with.
static NSMutableArray<ShellPicture *> *g_all, *g_done;
static dispatch_semaphore_t g_room;

static void drop(ShellPicture *p) {
    p.dropped = true;
    if (p.image) blood_ui_image_release(p.host, p.image);
    [g_all removeObjectIdenticalTo:p];
}

void shell_picture_drop(uint64_t host, uint64_t number) {
    for (ShellPicture *p in g_all.copy) if (p.host == host && p.number == number) drop(p);
}
void shell_pictures_drop(uint64_t host) {
    for (ShellPicture *p in g_all.copy) if (p.host == host) drop(p);
}

// A message may name any path: `contents` and `is_shown` say what is read and shown of it.
// Asked again under the same number, the new one takes the place of the old, which stays until then.
void shell_picture_ask(uint64_t host, uint64_t number, const uint8_t *path, size_t n, uint64_t most_w, uint64_t most_h) {
    // A video takes macOS longer, so no picture waits for one.
    static dispatch_queue_t queue, films;
    if (!queue) {
        dispatch_queue_attr_t one = dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_DEFAULT, 0);
        queue = dispatch_queue_create("pictures", one), films = dispatch_queue_create("films", one);
        g_all = [NSMutableArray new], g_done = [NSMutableArray new], g_room = dispatch_semaphore_create(WAITING);
    }
    for (ShellPicture *old in g_all.copy) if (old.host == host && old.number == number && !old.image) drop(old);
    ShellPicture *p = [ShellPicture new];
    p.host = host, p.number = number;
    [g_all addObject:p];
    NSString *at = [[NSString alloc] initWithBytes:path length:n encoding:NSUTF8StringEncoding] ?: @"";
    if ([at hasPrefix:@"~/"]) at = [NSHomeDirectory() stringByAppendingString:[at substringFromIndex:1]];
    double w = fmin(most_w, MOST_SIDE), h = fmin(most_h, MOST_SIDE);
    bool is_film = [[UTType typeWithFilenameExtension:at.pathExtension] conformsToType:UTTypeMovie];
    // What was scrolled away before its turn came isn't read at all.
    dispatch_async(is_film ? films : queue, ^{
        @autoreleasepool {
            CGImageRef still = is_film && !p.dropped ? film(p, at, w, h) : NULL;
            dispatch_semaphore_wait(g_room, DISPATCH_TIME_FOREVER);
            if (still) paint(p, still, nil, w, h);
            else if (!is_film && !p.dropped) decode(p, contents(at), [at.pathExtension.lowercaseString isEqual:@"svg"], w, h);
            CGImageRelease(still);
        }
        @synchronized(g_room) { [g_done addObject:p]; }
        shell_wake();
    });
}

// Gives Blood the next decoded picture and says which it is: host, number, Blood's number (0: it can't be shown), width and
// height in pixels, and a video's length in milliseconds. 0 when there is none.
uint64_t shell_picture_next(uint64_t *out, size_t cap) {
    while (g_room && cap >= 6) {
        ShellPicture *p;
        @synchronized(g_room) {
            p = g_done.firstObject;
            if (p) [g_done removeObjectAtIndex:0];
        }
        if (!p) return 0;
        dispatch_semaphore_signal(g_room);
        if (p.dropped) continue;
        uint64_t image = p.pixels ? blood_ui_image(p.host, 0, p.pixels.bytes, p.pixels.length, p.w, p.h) : 0;
        p.pixels = nil;
        // The one it replaces goes only now; a failure takes this one out too.
        for (ShellPicture *old in g_all.copy) if (old.host == p.host && old.number == p.number && (old != p || !image)) drop(old);
        p.image = image;
        out[0] = p.host, out[1] = p.number, out[2] = image, out[3] = p.w, out[4] = p.h, out[5] = p.ms;
        return 1;
    }
    return 0;
}
