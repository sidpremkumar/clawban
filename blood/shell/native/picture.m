// Pictures from files: decoded on a thread of their own, small enough for where they are shown, and then given to Blood for one
// window.
#import "shell.h"
#import <Accelerate/Accelerate.h>
#import <ImageIO/ImageIO.h>
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

// Exported by Blood 0.0.19: a new picture's number, or 0; and its end, on the GPU too once no frame needs it.
uint64_t blood_ui_image(uint64_t host, uint64_t image, const uint8_t *rgba, size_t len, uint64_t w, uint64_t h);
uint64_t blood_ui_image_release(uint64_t host, uint64_t image);

// A file or a picture over these isn't opened: one of 50 million pixels takes 200 MB while it is decoded. A phone's have 49.
static off_t const MOST_BYTES = 64 << 20;
static double const MOST_PIXELS = 50e6;
static uint64_t const MOST_SIDE = 4096;
// How many may lie decoded until the loop takes them.
enum { WAITING = 2 };

@interface ShellPicture : NSObject
@property uint64_t host, number;
@property size_t w, h;
@property NSData *pixels;
// Blood's number, once it is shown.
@property uint64_t image;
@property (atomic) bool dropped;
@end
@implementation ShellPicture
@end

// Copied, not mapped: a mapped file that gets shorter meanwhile ends the app. A pipe or a device never gets to `read`.
static NSData *contents(const char *path) {
    int file = open(path, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
    struct stat is;
    if (file < 0) return nil;
    NSMutableData *all = nil;
    if (!fstat(file, &is) && S_ISREG(is.st_mode) && is.st_size > 0 && is.st_size <= MOST_BYTES) {
        all = [NSMutableData dataWithLength:(NSUInteger)is.st_size];
        size_t got = 0;
        for (ssize_t n; got < all.length && (n = read(file, (char *)all.mutableBytes + got, all.length - got)) > 0;) got += (size_t)n;
        all.length = got;
    }
    close(file);
    return all;
}

// What a picture's sides are multiplied with, so that it fits.
static double fit(double w, double h, double most_w, double most_h) { return fmin(1, fmin(most_w / w, most_h / h)); }

// ImageIO doesn't know SVG, but AppKit does. Given as data, it has no folder in which it could look for other files.
static NSImage *drawing(NSData *file) {
    NSData *mark = [@"<svg" dataUsingEncoding:NSASCIIStringEncoding];
    NSImage *is = file && [file rangeOfData:mark options:0 range:NSMakeRange(0, file.length)].length ? [[NSImage alloc] initWithData:file] : nil;
    return is.size.width >= 1 && is.size.height >= 1 && is.size.width * is.size.height <= MOST_PIXELS ? is : nil;
}

// Leaves `p` without pixels when there is nothing to show.
static void decode(ShellPicture *p, NSData *file, bool svg, double most_w, double most_h) {
    CGImageSourceRef source = file.length ? CGImageSourceCreateWithData((__bridge CFDataRef)file, NULL) : NULL;
    if (!source) return;
    NSDictionary *is = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, NULL));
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
    if (!image && !drawn) return;
    double by = drawn ? fit(drawn.size.width, drawn.size.height, most_w, most_h) : 0;
    p.w = drawn ? (size_t)fmax(1, floor(drawn.size.width * by)) : CGImageGetWidth(image);
    p.h = drawn ? (size_t)fmax(1, floor(drawn.size.height * by)) : CGImageGetHeight(image);
    size_t size = p.w * p.h * 4;
    // Straight from the system: malloc keeps 16 blocks of this size after they are freed, about 90 MB, and never gives them back.
    void *at = mmap(NULL, size, PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    if (at == MAP_FAILED) { CGImageRelease(image); return; }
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
    CGContextRelease(to), CGColorSpaceRelease(srgb), CGImageRelease(image);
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

// Which paths a message may name is checked before this, by the screen: see `Ask.Picture`.
// Asked again under the same number, the new one takes the place of the old, which stays until then.
void shell_picture_ask(uint64_t host, uint64_t number, const uint8_t *path, size_t n, uint64_t most_w, uint64_t most_h) {
    static dispatch_queue_t queue;
    if (!queue) {
        queue = dispatch_queue_create("pictures", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_DEFAULT, 0));
        g_all = [NSMutableArray new], g_done = [NSMutableArray new], g_room = dispatch_semaphore_create(WAITING);
    }
    for (ShellPicture *old in g_all.copy) if (old.host == host && old.number == number && !old.image) drop(old);
    ShellPicture *p = [ShellPicture new];
    p.host = host, p.number = number;
    [g_all addObject:p];
    NSString *at = [[NSString alloc] initWithBytes:path length:n encoding:NSUTF8StringEncoding] ?: @"";
    if ([at hasPrefix:@"~/"]) at = [NSHomeDirectory() stringByAppendingString:[at substringFromIndex:1]];
    dispatch_async(queue, ^{
        dispatch_semaphore_wait(g_room, DISPATCH_TIME_FOREVER);
        // What was scrolled away before its turn came isn't read at all.
        @autoreleasepool { if (!p.dropped) decode(p, contents(at.UTF8String), [at.pathExtension.lowercaseString isEqual:@"svg"], fmin(most_w, MOST_SIDE), fmin(most_h, MOST_SIDE)); }
        @synchronized(g_room) { [g_done addObject:p]; }
        shell_wake();
    });
}

// Gives Blood the next decoded picture and says which it is: host, number, Blood's number (0: it can't be shown), width and
// height in pixels. 0 when there is none.
uint64_t shell_picture_next(uint64_t *out, size_t cap) {
    while (g_room && cap >= 5) {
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
        out[0] = p.host, out[1] = p.number, out[2] = image, out[3] = p.w, out[4] = p.h;
        return 1;
    }
    return 0;
}
