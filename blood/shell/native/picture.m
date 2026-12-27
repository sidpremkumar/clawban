// Pictures from files, and stills of videos: decoded on a thread of their own, small enough for where they are shown, and then given to Blood for one
// window.
#import "shell.h"
#import <AVFoundation/AVFoundation.h>
#import <Accelerate/Accelerate.h>
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <fcntl.h>
#include <objc/runtime.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

// Exported by Blood 0.0.24: a new picture's number, or 0; and its end, on the GPU too once no frame needs it.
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
// An animated picture with more than this stands still: so many pixels a side, pictures, bytes of them for all that move, and pixels to
// decode for one.
enum { MOVING_SIDE = 96, MOST_FRAMES = 300, MOST_MOVING = 64 << 20 };
static double const MOST_WORK = 600e6;

@interface ShellPicture : NSObject
@property uint64_t host, number;
@property size_t w, h;
// How long the video is, 0 when that isn't known.
@property uint64_t ms;
@property NSData *pixels;
// Blood's number, once it is shown.
@property uint64_t image;
@property (atomic) bool dropped;
// Whether an animated one moves. Then its file, until `frames` has all of its pictures, and `ends` the seconds that each stays.
@property bool moves;
@property NSData *file;
@property NSArray<NSData *> *frames;
@property NSArray<NSNumber *> *ends;
// Which one shows, and until when. 0 before the first turn.
@property NSUInteger at;
@property uint64_t until;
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

// Whether the pictures in it follow each other in time. In an ICO or an ICNS they are one icon in several sizes.
static bool may_move(CGImageSourceRef source) {
    return [@[@"com.compuserve.gif", @"org.webmproject.webp", @"public.png"] containsObject:(__bridge NSString *)CGImageSourceGetType(source)];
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

// A picture from near the start of a video, which the caller releases, and its length. NULL when this Mac can't play it. macOS gets the open
// file that was looked at, and not its path, where another may lie by now. What it refers to outside itself isn't followed.
static CGImageRef film(ShellPicture *p, NSString *path, double most_w, double most_h) {
    struct stat is;
    NSString *real = place(path);
    int file = opened(real, &is);
    if (file < 0) return NULL;
    NSFileHandle *open = [[NSFileHandle alloc] initWithFileDescriptor:file closeOnDealloc:YES];
    // It is only in the cloud, and stays there.
    if (is.st_flags & SF_DATALESS) return NULL;
    // Without a name, macOS has to hear which kind it is.
    NSString *kind = [UTType typeWithFilenameExtension:path.pathExtension].preferredMIMEType ?: @"video/quicktime";
    NSDictionary *own = @{ AVURLAssetReferenceRestrictionsKey: @(AVAssetReferenceRestrictionForbidAll), AVURLAssetOverrideMIMETypeKey: kind };
    AVURLAsset *video = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:[NSString stringWithFormat:@"/dev/fd/%d", file]] options:own];
    // It stays open as long as macOS has the video, also after a wait that ran out: its number must not become another file's meanwhile.
    static char FILE_OF;
    objc_setAssociatedObject(video, &FILE_OF, open, OBJC_ASSOCIATION_RETAIN);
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

// Memory straight from the system, and back to it: malloc keeps large pieces after they are freed.
static vImage_Buffer room_for(size_t w, size_t h) {
    void *at = mmap(NULL, w * h * 4, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    return (vImage_Buffer){ at == MAP_FAILED ? NULL : at, h, w, w * 4 };
}
static void let_go(vImage_Buffer all) { if (all.data) munmap(all.data, all.height * all.rowBytes); }

// Puts `image` into `all`, turned upright from how `turn` says that it lies, as in EXIF: 1 is upright.
// It isn't drawn: macOS keeps the last 32 pictures that were drawn, decoded, whatever it is told.
static bool put(CGImageRef image, int turn, CGColorSpaceRef srgb, vImage_Buffer all) {
    static uint8_t const QUARTERS[] = { 0, 0, 0, 2, 2, 3, 3, 1, 1 };
    static bool const MIRRORED[] = { 0, 0, 1, 0, 1, 1, 0, 1, 0 };
    vImage_CGImageFormat as = { 8, 32, srgb, (CGBitmapInfo)kCGImageAlphaPremultipliedLast, 0, NULL, 0 };
    vImage_Buffer whole = room_for(CGImageGetWidth(image), CGImageGetHeight(image));
    vImage_Buffer lying = turn > 4 ? room_for(all.height, all.width) : turn > 1 ? room_for(all.width, all.height) : all;
    // What scaling needs besides is several megabytes too.
    ssize_t more = vImageScale_ARGB8888(&whole, &lying, NULL, kvImageHighQualityResampling | kvImageGetTempBufferSize);
    vImage_Buffer room = more > 0 ? room_for((size_t)more / 4 + 1, 1) : (vImage_Buffer){ 0 };
    bool there = whole.data && lying.data && !vImageBuffer_InitWithCGImage(&whole, &as, NULL, image, kvImageNoAllocate)
        && !vImageScale_ARGB8888(&whole, &lying, room.data, kvImageHighQualityResampling);
    if (there && turn > 1) there = !vImageRotate90_ARGB8888(&lying, &all, QUARTERS[turn], (Pixel_8888){ 0 }, kvImageNoFlags)
        && (!MIRRORED[turn] || !vImageHorizontalReflect_ARGB8888(&all, &all, kvImageNoFlags));
    let_go(room), let_go(whole);
    if (turn > 1) let_go(lying);
    return there;
}

// The pixels of `image`, upright, or of `drawn`, in that size and as Blood wants them.
static NSData *pixels_of(CGImageRef image, int turn, NSImage *drawn, size_t w, size_t h) {
    vImage_Buffer all = room_for(w, h);
    if (!all.data) return nil;
    NSData *pixels = [[NSData alloc] initWithBytesNoCopy:all.data length:w * h * 4 deallocator:^(void *at, NSUInteger n) { munmap(at, n); }];
    CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef to = drawn ? CGBitmapContextCreate(all.data, w, h, 8, w * 4, srgb, (CGBitmapInfo)kCGImageAlphaPremultipliedLast) : NULL;
    bool there = to != NULL;
    if (to) {
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:to flipped:NO];
        [drawn drawInRect:NSMakeRect(0, 0, w, h)];
        NSGraphicsContext.currentContext = nil;
    } else if (image) there = put(image, turn, srgb, all);
    // Blood wants the colours as they are without their alpha.
    if (there) vImageUnpremultiplyData_RGBA8888(&all, &all, kvImageNoFlags);
    CGContextRelease(to), CGColorSpaceRelease(srgb);
    return there ? pixels : nil;
}

// Gives `p` the pixels of one of the two, `image`, which lies as `turn` says, or `drawn`. Its size is the image's when it has none yet.
static void paint(ShellPicture *p, CGImageRef image, int turn, NSImage *drawn, double most_w, double most_h) {
    if (drawn) {
        double by = fit(drawn.size.width, drawn.size.height, most_w, most_h);
        p.w = (size_t)fmax(1, floor(drawn.size.width * by)), p.h = (size_t)fmax(1, floor(drawn.size.height * by));
    } else if (!p.w) p.w = CGImageGetWidth(image), p.h = CGImageGetHeight(image);
    p.pixels = pixels_of(image, turn, drawn, p.w, p.h);
}

// One of the pictures in a file that moves, upright and at most `side` pixels wide and high.
static CGImageRef small(CGImageSourceRef source, size_t i, double side) {
    return CGImageSourceCreateThumbnailAtIndex(source, i, (__bridge CFDictionaryRef)@{ (id)kCGImageSourceCreateThumbnailFromImageAlways: @YES,
        (id)kCGImageSourceCreateThumbnailWithTransform: @YES, (id)kCGImageSourceThumbnailMaxPixelSize: @(side), (id)kCGImageSourceShouldCache: @NO });
}

// The first picture in a file as it lies. macOS keeps what `small` gives, but not this. A JPEG is read in half its
// size, a quarter or an eighth where that is still enough for `by`, which takes a tenth of the time for a phone's.
static CGImageRef whole(CGImageSourceRef source, double by) {
    int part = 1;
    if ([(__bridge NSString *)CGImageSourceGetType(source) isEqual:@"public.jpeg"]) while (part < 8 && by * part * 2 <= 1) part *= 2;
    return CGImageSourceCreateImageAtIndex(source, 0, (__bridge CFDictionaryRef)@{ (id)kCGImageSourceShouldCache: @NO, (id)kCGImageSourceSubsampleFactor: @(part) });
}

static double pixels(NSDictionary *is) { return [is[(id)kCGImagePropertyPixelWidth] doubleValue] * [is[(id)kCGImagePropertyPixelHeight] doubleValue]; }

// How long a picture of an animated one stays, in seconds. Next to no time means a tenth, as in browsers.
static double stays(NSDictionary *is) {
    NSDictionary *gif = is[(id)kCGImagePropertyGIFDictionary], *webp = is[(id)kCGImagePropertyWebPDictionary], *png = is[(id)kCGImagePropertyPNGDictionary];
    NSNumber *time = gif[(id)kCGImagePropertyGIFUnclampedDelayTime] ?: webp[(id)kCGImagePropertyWebPUnclampedDelayTime] ?: png[(id)kCGImagePropertyAPNGUnclampedDelayTime];
    double s = time.doubleValue;
    return s >= 0.02 && s <= 3600 ? s : 0.1;
}

// Decodes all pictures of an animated one. It has none after this if one is larger than the first, or `of` was dropped meanwhile.
static void decode_frames(ShellPicture *p, ShellPicture *of) {
    CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)p.file, NULL);
    p.file = nil;
    if (!source) return;
    NSMutableArray<NSData *> *frames = [NSMutableArray new];
    NSMutableArray<NSNumber *> *ends = [NSMutableArray new];
    size_t n = CGImageSourceGetCount(source);
    double first = 0;
    for (size_t i = 0; i < n && !of.dropped; i++) @autoreleasepool {
        NSDictionary *is = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, i, NULL));
        // `decode` counted with the first one's size.
        if (!i) first = pixels(is);
        if (pixels(is) > first) break;
        CGImageRef image = small(source, i, fmax(p.w, p.h));
        NSData *one = image ? pixels_of(image, 1, nil, p.w, p.h) : nil;
        CGImageRelease(image);
        if (!one) break;
        [frames addObject:one], [ends addObject:@(stays(is))];
    }
    CFRelease(source);
    if (frames.count == n) p.frames = frames, p.ends = ends;
}

// Leaves `p` without pixels when there is nothing to show.
static void decode(ShellPicture *p, NSData *file, bool svg, double most_w, double most_h) {
    CGImageSourceRef source = file.length ? CGImageSourceCreateWithData((__bridge CFDataRef)file, NULL) : NULL;
    if (!source) return;
    NSDictionary *is = is_shown(source) ? CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL)) : nil;
    double w = [is[(id)kCGImagePropertyPixelWidth] doubleValue], h = [is[(id)kCGImagePropertyPixelHeight] doubleValue];
    int turn = [is[(id)kCGImagePropertyOrientation] intValue];
    if (turn < 1 || turn > 8) turn = 1;
    CGImageRef image = NULL;
    size_t count = p.moves && is && may_move(source) ? CGImageSourceGetCount(source) : 1;
    if (count > 1 && count <= MOST_FRAMES && w * h * count <= MOST_WORK) p.file = file, most_w = fmin(most_w, MOVING_SIDE), most_h = fmin(most_h, MOVING_SIDE);
    if (w >= 1 && h >= 1 && w * h <= MOST_PIXELS) {
        // From 5 on, the camera lay on its side.
        if (turn >= 5) { double was = w; w = h, h = was; }
        double by = fmax(1, floor(fmax(w, h) * fit(w, h, most_w, most_h))) / fmax(w, h);
        image = whole(source, by), p.w = (size_t)fmax(1, round(w * by)), p.h = (size_t)fmax(1, round(h * by));
    }
    CFRelease(source);
    NSImage *drawn = !image && svg ? drawing(file) : nil;
    if (image || drawn) paint(p, image, turn, drawn, most_w, most_h);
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
void shell_picture_ask(uint64_t host, uint64_t number, const uint8_t *path, size_t n, uint64_t most_w, uint64_t most_h, uint64_t moves) {
    // A video takes macOS longer, so no picture waits for one.
    static dispatch_queue_t queue, films;
    if (!queue) {
        dispatch_queue_attr_t one = dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_DEFAULT, 0);
        queue = dispatch_queue_create("pictures", one), films = dispatch_queue_create("films", one);
        g_all = [NSMutableArray new], g_done = [NSMutableArray new], g_room = dispatch_semaphore_create(WAITING);
    }
    for (ShellPicture *old in g_all.copy) if (old.host == host && old.number == number && !old.image) drop(old);
    ShellPicture *p = [ShellPicture new];
    p.host = host, p.number = number, p.moves = moves == 1;
    [g_all addObject:p];
    NSString *at = shell_text(path, n);
    if ([at hasPrefix:@"~/"]) at = [NSHomeDirectory() stringByAppendingString:[at substringFromIndex:1]];
    double w = fmin(most_w, MOST_SIDE), h = fmin(most_h, MOST_SIDE);
    bool is_film = [[UTType typeWithFilenameExtension:at.pathExtension] conformsToType:UTTypeMovie];
    // What was scrolled away before its turn came isn't read at all.
    dispatch_async(is_film ? films : queue, ^{
        @autoreleasepool {
            CGImageRef still = is_film && !p.dropped ? film(p, at, w, h) : NULL;
            dispatch_semaphore_wait(g_room, DISPATCH_TIME_FOREVER);
            if (still) paint(p, still, 1, nil, w, h);
            else if (!is_film && !p.dropped) decode(p, contents(at), [at.pathExtension.lowercaseString isEqual:@"svg"], w, h);
            CGImageRelease(still);
        }
        @synchronized(g_room) { [g_done addObject:p]; }
        shell_wake();
    });
}

// What the pictures of all animated ones take, for the main thread.
static size_t moving_bytes(void) {
    size_t all = 0;
    for (ShellPicture *p in g_all) all += p.frames.count * p.w * p.h * 4;
    return all;
}

// The first picture of `p` shows already. The others follow when they are decoded, which holds up no other picture.
static void move_later(ShellPicture *p) {
    static dispatch_queue_t queue;
    if (!queue) queue = dispatch_queue_create("moving pictures", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    dispatch_async(queue, ^{
        ShellPicture *all = [ShellPicture new];
        all.w = p.w, all.h = p.h, all.file = p.file;
        @autoreleasepool { if (!p.dropped) decode_frames(all, p); }
        dispatch_async(dispatch_get_main_queue(), ^{
            p.file = nil;
            if (p.dropped || moving_bytes() + all.frames.count * p.w * p.h * 4 > MOST_MOVING) return;
            p.ends = all.ends, p.frames = all.frames;
            shell_wake();
        });
    });
}

// Moves on the pictures in that window whose time is over. 1 when one of them changed; `next` is when the next one is due, 0 for never. After
// a while out of sight each goes on where it was.
uint64_t shell_pictures_step(uint64_t host, uint64_t now, uint64_t *next, size_t cap) {
    uint64_t changed = 0, soon = 0;
    for (ShellPicture *p in g_all) {
        if (p.host != host || !p.image || p.frames.count < 2) continue;
        if (p.until && p.until <= now) {
            NSUInteger at = (p.at + 1) % p.frames.count;
            // Under its own number it takes the place of the last one. Without room for it, it stands still.
            if (blood_ui_image(host, p.image, p.frames[at].bytes, p.frames[at].length, p.w, p.h) != p.image) { p.frames = nil; continue; }
            p.at = at, p.until = 0, changed = 1;
        }
        if (!p.until) p.until = now + (uint64_t)(p.ends[p.at].doubleValue * 1e9);
        if (!soon || p.until < soon) soon = p.until;
    }
    if (cap) next[0] = soon;
    return changed;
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
        if (image && p.file) move_later(p);
        out[0] = p.host, out[1] = p.number, out[2] = image, out[3] = p.w, out[4] = p.h, out[5] = p.ms;
        return 1;
    }
    return 0;
}
