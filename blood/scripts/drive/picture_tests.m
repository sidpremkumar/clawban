// Pictures from good and bad files, with Blood played here: no window, no GPU. scripts/drive/box_tests.sh builds and runs it.
#import "../../shell/native/shell.h"
#import <AVFoundation/AVFoundation.h>
#import <ImageIO/ImageIO.h>
#include <errno.h>
#include <fcntl.h>
#include <mach/mach.h>
#include <netinet/in.h>
#include <sys/mount.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <stdatomic.h>
#include <zlib.h>

void shell_picture_ask(uint64_t, uint64_t, const uint8_t *, size_t, uint64_t, uint64_t, uint64_t), shell_picture_drop(uint64_t, uint64_t), shell_pictures_drop(uint64_t);
uint64_t shell_picture_next(uint64_t *, size_t), shell_pictures_step(uint64_t, uint64_t, uint64_t *, size_t);

// Blood's pictures: which are held, and the first pixel and a sum of all of the newest.
static NSMutableIndexSet *g_held;
static uint8_t g_pixel[4];
static NSData *g_all;
static uint64_t g_sum;
static bool g_full;
static uint64_t g_moves;
static int g_failed, g_late;
uint64_t blood_ui_image(uint64_t host, uint64_t image, const uint8_t *rgba, size_t len, uint64_t w, uint64_t h) {
    (void)host;
    if (g_full || len != w * h * 4 || (image && ![g_held containsIndex:image])) return 0;
    memcpy(g_pixel, rgba, 4), g_all = [NSData dataWithBytes:rgba length:len], g_sum = crc32(0, rgba, (uInt)len);
    if (image) return image;
    static uint64_t last;
    [g_held addIndex:++last];
    return last;
}
uint64_t blood_ui_image_release(uint64_t host, uint64_t image) { (void)host; [g_held removeIndex:image]; return 1; }
void shell_wake(void) {}

static void check(const char *name, NSString *have, NSString *want) {
    bool ok = [have isEqual:want];
    g_failed += !ok;
    printf("%s %s%s\n", ok ? "ok  " : "FAIL", name, ok ? "" : [NSString stringWithFormat:@": %@, wanted %@", have, want].UTF8String);
}

static NSString *g_dir;
static NSString *at(NSString *name) { return [g_dir stringByAppendingPathComponent:name]; }
static void ask(uint64_t number, NSString *path, uint64_t w, uint64_t h) {
    NSData *d = [path dataUsingEncoding:NSUTF8StringEncoding];
    shell_picture_ask(1, number, d.bytes, d.length, w, h, g_moves);
}
// Pictures with these sides in one file, red, green and blue by turns, each for `seconds` if they can follow each other.
static NSData *several(NSString *type, NSArray<NSNumber *> *sides, double seconds) {
    CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    NSMutableData *out = [NSMutableData new];
    CGImageDestinationRef to = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)out, (__bridge CFStringRef)type, sides.count, NULL);
    for (size_t i = 0; i < sides.count; i++) {
        size_t side = sides[i].unsignedLongValue;
        CGContextRef c = CGBitmapContextCreate(NULL, side, side, 8, 0, srgb, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
        CGContextSetRGBFillColor(c, i % 3 == 0, i % 3 == 1, i % 3 == 2, 1), CGContextFillRect(c, CGRectMake(0, 0, side, side));
        CGImageRef image = CGBitmapContextCreateImage(c);
        CGImageDestinationAddImage(to, image, (__bridge CFDictionaryRef)@{ (id)kCGImagePropertyGIFDictionary: @{ (id)kCGImagePropertyGIFUnclampedDelayTime: @(seconds) },
            (id)kCGImagePropertyPNGDictionary: @{ (id)kCGImagePropertyAPNGUnclampedDelayTime: @(seconds) } });
        CGImageRelease(image), CGContextRelease(c);
    }
    CGImageDestinationFinalize(to), CFRelease(to), CGColorSpaceRelease(srgb);
    return out;
}
static NSData *moving(size_t n, size_t side, double seconds) {
    NSMutableArray<NSNumber *> *sides = [NSMutableArray new];
    while (sides.count < n) [sides addObject:@(side)];
    return several(@"com.compuserve.gif", sides, seconds);
}
static size_t count_in(NSData *file) {
    CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)file, NULL);
    size_t n = source ? CGImageSourceGetCount(source) : 0;
    if (source) CFRelease(source);
    return n;
}
static const char *colour(void) { return g_pixel[0] > 200 ? "red" : g_pixel[1] > 200 ? "green" : g_pixel[2] > 200 ? "blue" : "none"; }
// What shows at these moments, in milliseconds, with a `+` where it changed, and when the last says it is due next.
static NSString *steps(NSArray<NSNumber *> *at) {
    NSMutableString *out = [NSMutableString new];
    uint64_t next = 0;
    for (NSNumber *ms in at) { uint64_t is = shell_pictures_step(1, ms.unsignedLongLongValue * 1000000, &next, 1); [out appendFormat:@"%s%s ", is ? "+" : "", colour()]; }
    return [out stringByAppendingFormat:@"%llu", next / 1000000];
}
// Lets what is decoded beside the main thread come in.
static void settle(double most) {
    uint64_t next = 0;
    for (double end = CACurrentMediaTime() + most; CACurrentMediaTime() < end && !next;) {
        [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.005]];
        shell_pictures_step(1, 0, &next, 1);
    }
}
// The real disks and one more: `server`, which is somebody else's.
#undef getmntinfo_r_np
int getmntinfo_r_np(struct statfs **, int) __DARWIN_INODE64(getmntinfo_r_np);
int disks(struct statfs **all, int flags) {
    int n = getmntinfo_r_np(all, flags);
    *all = realloc(*all, (size_t)(n + 1) * sizeof **all), (*all)[n] = (struct statfs){};
    strlcpy((*all)[n].f_mntonname, [@"/private" stringByAppendingString:at(@"server")].UTF8String, sizeof (*all)->f_mntonname);
    return n + 1;
}
// Called as a file was opened and is looked at. With `g_next`, that lies in the file's place from then on.
static NSString *g_next, *g_place;
#undef fstatfs
int fstatfs(int, struct statfs *) __DARWIN_INODE64(fstatfs);
int looked(int file, struct statfs *is) {
    if (g_next) rename(g_next.UTF8String, g_place.UTF8String), g_next = nil;
    return fstatfs(file, is);
}
static uint64_t g_ms;
// The next answer within 5 seconds, as "number width x height", with "-" for a picture that can't be shown.
static NSString *answer(double seconds) {
    uint64_t is[6];
    for (double end = CACurrentMediaTime() + seconds; CACurrentMediaTime() < end; usleep(1000))
        if (shell_picture_next(is, 6)) return g_ms = is[5], is[2] ? [NSString stringWithFormat:@"%llu %llux%llu", is[1], is[3], is[4]] : [NSString stringWithFormat:@"%llu -", is[1]];
    return @"nothing";
}

// A half see-through red picture; `turned` as a phone writes one that it held upright.
static NSData *kind(NSString *type, size_t w, size_t h, bool turned) {
    CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, w, h, 8, 0, srgb, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGContextSetRGBFillColor(c, 1, 0, 0, 0.5), CGContextFillRect(c, CGRectMake(0, 0, w, h));
    CGImageRef image = CGBitmapContextCreateImage(c);
    NSMutableData *out = [NSMutableData new];
    CGImageDestinationRef to = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)out, (__bridge CFStringRef)type, 1, NULL);
    CGImageDestinationAddImage(to, image, (__bridge CFDictionaryRef)@{ (id)kCGImagePropertyOrientation: turned ? @6 : @1 });
    CGImageDestinationFinalize(to);
    CFRelease(to), CGImageRelease(image), CGContextRelease(c), CGColorSpaceRelease(srgb);
    return out;
}
static NSData *picture(size_t w, size_t h, bool turned) { return kind(@"public.png", w, h, turned); }

// A red one of 80 by 40 whose upper left quarter is blue, lying as `turn` says in EXIF.
static NSData *lying(int turn) {
    CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, 80, 40, 8, 0, srgb, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGContextSetRGBFillColor(c, 1, 0, 0, 1), CGContextFillRect(c, CGRectMake(0, 0, 80, 40));
    CGContextSetRGBFillColor(c, 0, 0, 1, 1), CGContextFillRect(c, CGRectMake(0, 20, 40, 20));
    CGImageRef image = CGBitmapContextCreateImage(c);
    NSMutableData *out = [NSMutableData new];
    CGImageDestinationRef to = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)out, CFSTR("public.png"), 1, NULL);
    CGImageDestinationAddImage(to, image, (__bridge CFDictionaryRef)@{ (id)kCGImagePropertyOrientation: @(turn) });
    CGImageDestinationFinalize(to);
    CFRelease(to), CGImageRelease(image), CGContextRelease(c), CGColorSpaceRelease(srgb);
    return out;
}
// In which corner of the picture that was given last blue is.
static NSString *blue_corner(size_t w, size_t h) {
    uint8_t const *all = g_all.bytes;
    if (g_all.length != w * h * 4) return @"another size";
    NSMutableArray *in = [NSMutableArray new];
    for (size_t i = 0; i < 4; i++) {
        uint8_t const *one = all + ((i / 2 ? h - 3 : 2) * w + (i % 2 ? w - 3 : 2)) * 4;
        if (one[2] > 200 && one[0] < 50) [in addObject:@[@"upper left", @"upper right", @"lower left", @"lower right"][i]];
    }
    return [in componentsJoinedByString:@", "];
}

// A real picture whose file has this many bytes: noise, which hardly gets smaller, and one more of the parts that a PNG may have.
static NSData *heavy(size_t bytes) {
    enum { W = 3600, H = 1800, HEAD = 33 };
    CGColorSpaceRef srgb = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, W, H, 8, W * 4, srgb, (CGBitmapInfo)kCGImageAlphaNoneSkipLast);
    arc4random_buf(CGBitmapContextGetData(c), W * H * 4);
    CGImageRef image = CGBitmapContextCreateImage(c);
    NSMutableData *out = [NSMutableData new];
    CGImageDestinationRef to = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)out, CFSTR("public.png"), 1, NULL);
    CGImageDestinationAddImage(to, image, NULL), CGImageDestinationFinalize(to);
    CFRelease(to), CGImageRelease(image), CGContextRelease(c), CGColorSpaceRelease(srgb);
    if (out.length + 12 > bytes) return nil;
    // Its length, its kind, what is in it and a sum of the last two, right after the PNG's head.
    NSMutableData *part = [NSMutableData dataWithLength:bytes - out.length];
    uint8_t *at = part.mutableBytes;
    uint32_t n = htonl((uint32_t)part.length - 12);
    memcpy(at, &n, 4), memcpy(at + 4, "maDe", 4);
    uint32_t sum = htonl((uint32_t)crc32(0, at + 4, (uInt)part.length - 8));
    memcpy(at + part.length - 4, &sum, 4);
    [out replaceBytesInRange:NSMakeRange(HEAD, 0) withBytes:at length:part.length];
    return out;
}

// A video of `seconds`, ten pictures each. `turned` as a phone writes one that it held upright.
static void film(NSString *path, int w, int h, int seconds, bool turned) {
    AVAssetWriter *to = [AVAssetWriter assetWriterWithURL:[NSURL fileURLWithPath:path] fileType:AVFileTypeQuickTimeMovie error:NULL];
    AVAssetWriterInput *in = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:@{ AVVideoCodecKey: AVVideoCodecTypeJPEG, AVVideoWidthKey: @(w), AVVideoHeightKey: @(h) }];
    if (turned) in.transform = CGAffineTransformMakeRotation(M_PI_2);
    AVAssetWriterInputPixelBufferAdaptor *pixels = [AVAssetWriterInputPixelBufferAdaptor assetWriterInputPixelBufferAdaptorWithAssetWriterInput:in sourcePixelBufferAttributes:nil];
    [to addInput:in], [to startWriting], [to startSessionAtSourceTime:kCMTimeZero];
    for (int i = 0; i < seconds * 10; i++) {
        CVPixelBufferRef one;
        CVPixelBufferCreate(NULL, (size_t)w, (size_t)h, kCVPixelFormatType_32BGRA, NULL, &one);
        CVPixelBufferLockBaseAddress(one, 0);
        // The first is black, and the others are green.
        uint32_t *at = CVPixelBufferGetBaseAddress(one), all = (uint32_t)(CVPixelBufferGetDataSize(one) / 4);
        for (uint32_t k = 0; k < all; k++) at[k] = i ? 0xff00ff00 : 0xff000000;
        CVPixelBufferUnlockBaseAddress(one, 0);
        while (!in.readyForMoreMediaData) usleep(1000);
        [pixels appendPixelBuffer:one withPresentationTime:CMTimeMake(i, 10)], CVPixelBufferRelease(one);
    }
    [in markAsFinished], [to endSessionAtSourceTime:CMTimeMake(seconds, 1)];
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [to finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
}

static NSData *box(const char *kind, NSData *in) {
    uint32_t n = htonl((uint32_t)in.length + 8);
    NSMutableData *out = [NSMutableData dataWithBytes:&n length:4];
    [out appendBytes:kind length:4], [out appendData:in];
    return out;
}
static NSData *address(const char *before, size_t n, NSString *url) {
    NSMutableData *out = [NSMutableData dataWithBytes:before length:n];
    [out appendData:[url dataUsingEncoding:NSUTF8StringEncoding]], [out increaseLengthBy:1];
    return out;
}
// A video without any media: it only says where another one is.
static NSData *pointer(NSString *url) {
    char before[12] = "\0\0\0\0url ";
    uint32_t n = htonl((uint32_t)url.length + 1);
    memcpy(before + 8, &n, 4);
    return box("moov", box("rmra", box("rmda", box("rdrf", address(before, 12, url)))));
}
// The boxes of a video, with an address in place of the word that its media lies in the file itself.
static NSData *elsewhere(NSData *in, NSString *url) {
    NSMutableData *out = [NSMutableData new];
    const uint8_t *all = in.bytes;
    for (size_t i = 0, n; i + 8 <= in.length; i += n) {
        const char *kind = (const char *)all + i + 4;
        // A box can begin at any byte.
        uint32_t size;
        memcpy(&size, all + i, 4), n = ntohl(size);
        if (n < 8 || i + n > in.length) { [out appendBytes:all + i length:in.length - i]; break; }
        NSData *inner = [in subdataWithRange:NSMakeRange(i + 8, n - 8)];
        if (!memcmp(kind, "url ", 4) || !memcmp(kind, "alis", 4)) inner = address("\0\0\0\0", 4, url), kind = "url ";
        else if (!memcmp(kind, "dref", 4)) { NSMutableData *list = [[inner subdataWithRange:NSMakeRange(0, 8)] mutableCopy]; [list appendData:elsewhere([inner subdataWithRange:NSMakeRange(8, inner.length - 8)], url)], inner = list; }
        else for (int k = 0; k < 5; k++) if (!memcmp(kind, (const char *[]){ "moov", "trak", "mdia", "minf", "dinf" }[k], 4)) inner = elsewhere(inner, url);
        [out appendData:box((char[]){ kind[0], kind[1], kind[2], kind[3], 0 }, inner)];
    }
    return out;
}

// How many asked the server since the last time, after a moment.
static int asked_of(int web) {
    [NSRunLoop.mainRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.2]];
    int n = 0;
    for (int one; (one = accept(web, NULL, NULL)) >= 0; close(one)) n++;
    return n;
}

// What the process has in memory, as Activity Monitor counts it.
static double megabytes(void) {
    task_vm_info_data_t is;
    mach_msg_type_number_t n = TASK_VM_INFO_COUNT;
    return task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&is, &n) ? NAN : is.phys_footprint / 1048576.0;
}

int main(void) {
    @autoreleasepool {
        g_held = [NSMutableIndexSet new];
        g_dir = [NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString];
        [NSFileManager.defaultManager createDirectoryAtPath:g_dir withIntermediateDirectories:YES attributes:nil error:NULL];
        NSData *good = picture(400, 200, false);
        // It says 60,000 by 60,000 in its first lines, and has almost nothing after them.
        NSMutableData *huge = [good mutableCopy];
        uint32_t side = htonl(60000), sum;
        [huge replaceBytesInRange:NSMakeRange(16, 4) withBytes:&side], [huge replaceBytesInRange:NSMakeRange(20, 4) withBytes:&side];
        sum = htonl((uint32_t)crc32(0, (const Bytef *)huge.bytes + 12, 17)), [huge replaceBytesInRange:NSMakeRange(29, 4) withBytes:&sum];
        NSDictionary<NSString *, NSData *> *files = @{ @"good": good, @"turned": picture(400, 200, true), @"line": picture(5000, 1, false), @"huge": huge, @"empty": NSData.data,
            @"text": [@"not a picture" dataUsingEncoding:NSUTF8StringEncoding], @"head": [good subdataWithRange:NSMakeRange(0, 40)] };
        for (NSString *name in files) [files[name] writeToFile:at(name) atomically:NO];
        mkfifo(at(@"pipe").UTF8String, 0600);
        // By what is in it, whatever its name says.
        for (NSString *type in @[@"public.jpeg", @"com.compuserve.gif", @"com.microsoft.bmp", @"com.microsoft.ico", @"com.apple.icns", @"public.tiff", @"com.adobe.pdf"])
            [kind(type, 32, 32, false) writeToFile:at(type.pathExtension) atomically:NO];
        [[[NSData alloc] initWithBase64EncodedString:@"UklGRiIAAABXRUJQVlA4IBYAAAAwAQCdASoBAAEADsD+JaQAA3AAAAAA" options:0] writeToFile:at(@"webp") atomically:NO];
        // As much as is allowed, and a byte more. Then one that lies on a server, there by its name and by a link.
        for (NSString *name in @[@"most", @"more"]) check("a real picture as large as is asked", [heavy((20 << 20) + [name isEqual:@"more"]) writeToFile:at(name) atomically:NO] ? @"made" : @"not made", @"made");
        mkdir(at(@"server").UTF8String, 0700), [good writeToFile:at(@"server/good") atomically:NO];
        symlink("server/../server", at(@"link").UTF8String), symlink("good", at(@"near").UTF8String), symlink("round", at(@"round").UTF8String);
        truncate(at(@"big").UTF8String, 0), [NSData.data writeToFile:at(@"big") atomically:NO], truncate(at(@"big").UTF8String, 1ll << 40);

        struct { NSString *name; uint64_t w, h; NSString *want; } cases[] = {
            { @"good", 100, 100, @"7 100x50" }, { @"good", 1000, 50, @"7 100x50" }, { @"good", 1000, 1000, @"7 400x200" }, { @"good", 0, 0, @"7 1x1" },
            { @"turned", 100, 100, @"7 50x100" }, { @"line", UINT32_MAX, UINT32_MAX, @"7 4096x1" }, { @"huge", 100, 100, @"7 -" }, { @"empty", 9, 9, @"7 -" }, { @"text", 9, 9, @"7 -" },
            { @"head", 9, 9, @"7 -" }, { @"pipe", 9, 9, @"7 -" }, { @"big", 9, 9, @"7 -" }, { @"missing", 9, 9, @"7 -" }, { @".", 9, 9, @"7 -" }, { @"/dev/zero", 9, 9, @"7 -" },
            { @"jpeg", 99, 99, @"7 32x32" }, { @"gif", 99, 99, @"7 32x32" }, { @"bmp", 99, 99, @"7 32x32" }, { @"ico", 99, 99, @"7 32x32" }, { @"icns", 99, 99, @"7 32x32" },
            { @"webp", 9, 9, @"7 1x1" }, { @"tiff", 9, 9, @"7 -" }, { @"pdf", 9, 9, @"7 -" }, { @"most", 50, 50, @"7 50x25" }, { @"more", 9, 9, @"7 -" },
            { @"near", 50, 50, @"7 50x25" }, { @"round", 9, 9, @"7 -" }, { @"server/good", 9, 9, @"7 -" }, { @"SERVER/good", 9, 9, @"7 -" }, { @"link/good", 9, 9, @"7 -" },
        };
        for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
            // What scripts/not-on-27.txt has isn't run there, and is named.
            if ([[@(getenv("LEFT_OUT") ?: "") componentsSeparatedByString:@"\n"] containsObject:cases[i].name]) { printf("left  %s: not run on macOS 27\n", cases[i].name.UTF8String); continue; }
            ask(7, [cases[i].name hasPrefix:@"/"] ? cases[i].name : at(cases[i].name), cases[i].w, cases[i].h);
            NSString *got = answer(5);
            // Each takes the place of the one before, and a failure leaves none.
            check(cases[i].name.UTF8String, [NSString stringWithFormat:@"%@, %lu held", got, g_held.count], [NSString stringWithFormat:@"%@, %d held", cases[i].want, ![cases[i].want hasSuffix:@"-"]]);
        }
        // Upright, whichever way the camera was held. From 5 on it lay on its side.
        NSString *corners[] = { @"upper left", @"upper right", @"lower right", @"lower left", @"upper left", @"upper right", @"lower right", @"lower left" };
        for (int turn = 1; turn <= 8; turn++) {
            [lying(turn) writeToFile:at(@"lying") atomically:NO];
            ask(7, at(@"lying"), 40, 40), answer(5);
            check([NSString stringWithFormat:@"one that lies as %d stands upright", turn].UTF8String, blue_corner(turn > 4 ? 20 : 40, turn > 4 ? 40 : 20), corners[turn - 1]);
        }
        shell_picture_drop(1, 7);
        ask(1, at(@"good"), 50, 50), answer(5);
        check("the colour is told without its alpha", [NSString stringWithFormat:@"%d %d %d", g_pixel[0] > 250, g_pixel[1] < 5, abs(g_pixel[3] - 128) < 3], @"1 1 1");
        shell_picture_drop(1, 1);
        g_full = true, ask(1, at(@"good"), 50, 50);
        check("Blood has no room for another", answer(5), @"1 -");
        g_full = false;

        // Animated ones. Those that aren't to move, are too long or too much, or are gone, never change.
        [moving(3, 200, 0.05) writeToFile:at(@"moving") atomically:NO], [moving(2, 40, 0.001) writeToFile:at(@"quick") atomically:NO], [moving(301, 8, 0.05) writeToFile:at(@"long") atomically:NO];
        g_moves = 1, ask(6, at(@"moving"), 192, 192);
        check("an animated picture shows its first one, small", answer(5), @"6 96x96");
        settle(5);
        // Moment 0 was the first it was shown at, in `settle`.
        check("and then each for its time, round and round", steps(@[@40, @50, @99, @100, @149, @150]), @"red +green green +blue blue +red 200");
        check("after a while out of sight it goes on where it was", steps(@[@9000, @9010]), @"+green green 9050");
        g_full = true;
        check("without room for the next one it stands still", steps(@[@9050, @9999]), @"green green 0");
        g_full = false, shell_picture_drop(1, 6);
        ask(6, at(@"quick"), 192, 192), answer(5), settle(5);
        check("one with no time to speak of stays a tenth of a second", steps(@[@99, @100]), @"red +green 200");
        shell_picture_drop(1, 6);
        check("a dropped one moves no more", steps(@[@300]), @"green 0");
        ask(6, at(@"long"), 192, 192), answer(5), settle(0.3);
        check("one of 301 pictures stands still", steps(@[@1000, @2000]), @"red red 0");
        g_moves = 0, ask(6, at(@"moving"), 192, 192);
        check("one that isn't to move is as large as asked", answer(5), @"6 192x192");
        settle(0.3), check("and stands still", steps(@[@1000, @2000]), @"red red 0");
        shell_picture_drop(1, 6);
        // The same as a PNG moves too. An icon file has one icon in several sizes: it shows what it shows when nothing is to move, and
        // stays so.
        for (NSArray *one in @[@[@"public.png", @[@40, @40, @40]], @[@"com.microsoft.ico", @[@16, @32, @48]], @[@"com.apple.icns", @[@16, @32, @128]]]) {
            NSData *file = several(one[0], one[1], 0.05);
            [file writeToFile:at(@"several") atomically:NO];
            g_moves = 0, ask(6, at(@"several"), 192, 192);
            NSString *was = answer(5);
            uint64_t sum = g_sum;
            shell_picture_drop(1, 6);
            g_moves = 1, ask(6, at(@"several"), 192, 192);
            NSString *is = answer(5);
            bool same = [is isEqual:was] && g_sum == sum;
            settle([one[0] isEqual:@"public.png"] ? 5 : 0.3);  // Over as soon as the pictures of the one that moves are there.
            NSString *then = steps(@[@50, @100, @1000]);
            bool still = ![then containsString:@"+"] && [then hasSuffix:@" 0"], moves = [one[0] isEqual:@"public.png"];
            check([NSString stringWithFormat:@"%@ with %zu pictures %s", one[0], count_in(file), moves ? "moves" : "stands still"].UTF8String,
                [NSString stringWithFormat:@"%d %d", same, still], moves ? @"1 0" : @"1 1");
            check("  and has more than one", count_in(file) > 1 ? @"yes" : @"no", @"yes");
            shell_picture_drop(1, 6);
        }
        g_moves = 0;
        [NSFileManager.defaultManager removeItemAtPath:at(@"several") error:NULL];
        [NSFileManager.defaultManager removeItemAtPath:at(@"long") error:NULL];

        // SVG. Where a picture can't be loaded AppKit draws a mark, the same as for one without an address. One within the file is drawn.
        NSData *red = picture(9, 9, false);
        [red writeToFile:at(@"red.png") atomically:NO];
        int web = socket(AF_INET, SOCK_STREAM, 0);
        struct sockaddr_in here = { .sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK) };
        socklen_t size = sizeof here;
        bind(web, (struct sockaddr *)&here, size), listen(web, 9), getsockname(web, (struct sockaddr *)&here, &size), fcntl(web, F_SETFL, O_NONBLOCK);
        NSString *own = @"<svg xmlns='http://www.w3.org/2000/svg' width='400' height='200'>";
        NSString *(^from)(NSString *) = ^(NSString *place) { return [NSString stringWithFormat:@"%@<style>@import url('%@');</style><image href='%@' width='400' height='200'/></svg>", own, place, place]; };
        NSArray<NSArray<NSString *> *> *drawings = @[ @[@"no address", from(@""), @"5 100x50, mark"],
            @[@"a picture within", from([@"data:image/png;base64," stringByAppendingString:[red base64EncodedStringWithOptions:0]]), @"5 100x50, other"],
            @[@"a file beside it", from(@"red.png"), @"5 100x50, mark"], @[@"a whole path", from(at(@"red.png")), @"5 100x50, mark"],
            @[@"a file's address", from([NSURL fileURLWithPath:at(@"red.png")].absoluteString), @"5 100x50, mark"],
            @[@"the web", from([NSString stringWithFormat:@"http://127.0.0.1:%d/red.png", ntohs(here.sin_port)]), @"5 100x50, mark"],
            @[@"a broken one", @"<svg", @"5 -"], @[@"not a drawing", @"words", @"5 -"], @[@"a vast one", @"<svg xmlns='http://www.w3.org/2000/svg' width='90000' height='90000'/>", @"5 -"] ];
        uint64_t mark = 0;
        for (NSArray<NSString *> *d in drawings) {
            [d[1] writeToFile:at(@"a.svg") atomically:NO encoding:NSUTF8StringEncoding error:NULL];
            ask(5, at(@"a.svg"), 100, 100);
            NSString *got = answer(5);
            if (!mark) mark = g_sum;
            check([@"SVG: " stringByAppendingString:d[0]].UTF8String, [got hasSuffix:@"-"] ? got : [NSString stringWithFormat:@"%@, %@", got, g_sum == mark ? @"mark" : @"other"], d[2]);
        }
        [[own stringByAppendingString:@"<rect width='400' height='200' fill='#0f0'/></svg>"] writeToFile:at(@"a.svg") atomically:NO encoding:NSUTF8StringEncoding error:NULL];
        ask(5, at(@"a.svg"), 100, 100), answer(5);
        check("SVG: its colour", [NSString stringWithFormat:@"%d %d %d", g_pixel[0] < 90, g_pixel[1] > 200, g_pixel[3]], @"1 1 255");
        check("no SVG asked the web", accept(web, NULL, NULL) < 0 && errno == EAGAIN ? @"none" : @"asked", @"none");
        close(web), shell_picture_drop(1, 5);

        // Videos. One that lies on a server isn't touched, and one that is none leaves its name.
        film(at(@"tide.mov"), 320, 160, 4, false), film(at(@"up.mov"), 320, 160, 2, true);
        [good writeToFile:at(@"picture.mov") atomically:NO], [NSData.data writeToFile:at(@"none.mov") atomically:NO], mkfifo(at(@"pipe.mov").UTF8String, 0600);
        [NSFileManager.defaultManager copyItemAtPath:at(@"tide.mov") toPath:at(@"server/tide.mov") error:NULL];
        for (NSArray<NSString *> *c in @[ @[@"tide.mov", @"6 100x50, 4000"], @[@"up.mov", @"6 50x100, 2000"], @[@"picture.mov", @"6 -, 0"], @[@"none.mov", @"6 -, 0"], @[@"pipe.mov", @"6 -, 0"],
                 @[@"gone.mov", @"6 -, 0"], @[@"server/tide.mov", @"6 -, 0"], @[@"link/tide.mov", @"6 -, 0"] ]) {
            ask(6, at(c[0]), 100, 100);
            NSString *got = answer(25);
            check([@"video: " stringByAppendingString:c[0]].UTF8String, [NSString stringWithFormat:@"%@, %llu", got, g_ms], c[1]);
        }
        ask(6, at(@"tide.mov"), 100, 100), answer(25);
        check("a video's still isn't its black start", [NSString stringWithFormat:@"%d", g_pixel[1] > 150], @"1");
        // The file that was looked at is the one that is shown, whatever takes its place then.
        film(at(@"other.mov"), 100, 100, 1, false), [NSFileManager.defaultManager copyItemAtPath:at(@"tide.mov") toPath:at(@"swapped.mov") error:NULL];
        g_next = at(@"other.mov"), g_place = at(@"swapped.mov"), ask(6, g_place, 100, 100);
        check("a video whose file is replaced after the look", [NSString stringWithFormat:@"%@, %llu, %d", answer(25), g_ms, g_next == nil], @"6 100x50, 4000, 1");

        // None gets macOS to ask a server, whether it is a web playlist by another name or a video whose media lies there.
        web = socket(AF_INET, SOCK_STREAM, 0), here.sin_port = 0, size = sizeof here;
        bind(web, (struct sockaddr *)&here, size), listen(web, 99), getsockname(web, (struct sockaddr *)&here, &size), fcntl(web, F_SETFL, O_NONBLOCK);
        NSString *server = [NSString stringWithFormat:@"http://127.0.0.1:%d", ntohs(here.sin_port)], *beside = [NSURL fileURLWithPath:at(@"tide.mov")].absoluteString;
        NSString *list = [NSString stringWithFormat:@"#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:4\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXTINF:4.0,\n%@/a.ts\n#EXT-X-ENDLIST\n", server];
        NSString *lists = [NSString stringWithFormat:@"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=99999,RESOLUTION=320x160\n%@/a.m3u8\n", server];
        NSData *tide = [NSData dataWithContentsOfFile:at(@"tide.mov")];
        NSDictionary<NSString *, NSData *> *outside = @{ @"list": [list dataUsingEncoding:NSUTF8StringEncoding], @"list of lists": [lists dataUsingEncoding:NSUTF8StringEncoding],
            @"marked list": [[@"\ufeff" stringByAppendingString:list] dataUsingEncoding:NSUTF8StringEncoding], @"media there": elsewhere(tide, [server stringByAppendingString:@"/tide.mov"]),
            @"pointer there": pointer([server stringByAppendingString:@"/tide.mov"]), @"media beside it": elsewhere(tide, beside), @"pointer beside it": pointer(beside) };
        for (NSString *name in [outside.allKeys sortedArrayUsingSelector:@selector(compare:)]) for (NSString *end in @[@"mov", @"mp4", @"m4v"]) {
            NSString *path = at([name stringByAppendingPathExtension:end]);
            [outside[name] writeToFile:path atomically:NO], ask(6, path, 100, 100);
            NSString *got = answer(25);
            check([@"video: " stringByAppendingString:path.lastPathComponent].UTF8String, [NSString stringWithFormat:@"%@, %d asked", got, asked_of(web)], @"6 -, 0 asked");
        }
        // The two prove something: macOS asks that server when it is given the address itself, and it follows both kinds of video when nothing forbids it.
        [[AVURLAsset URLAssetWithURL:[NSURL URLWithString:[server stringByAppendingString:@"/tide.mov"]] options:nil] loadValuesAsynchronouslyForKeys:@[@"playable"] completionHandler:^{}];
        int heard = 0;
        for (int i = 0; i < 25 && !heard; i++) heard = asked_of(web);
        check("  the server hears macOS", heard ? @"yes" : @"no", @"yes");
        for (NSString *name in @[@"media beside it.mov", @"pointer beside it.mov"]) {
            dispatch_semaphore_t drawn = dispatch_semaphore_create(0);
            __block bool follows = false;
            AVURLAsset *free = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:at(name)] options:nil];
            [[AVAssetImageGenerator assetImageGeneratorWithAsset:free] generateCGImageAsynchronouslyForTime:kCMTimeZero completionHandler:^(CGImageRef image, CMTime when, NSError *why) {
                (void)when, (void)why, follows = image != NULL, dispatch_semaphore_signal(drawn);
            }];
            dispatch_semaphore_wait(drawn, DISPATCH_TIME_FOREVER);
            check([NSString stringWithFormat:@"  macOS alone follows %@", name].UTF8String, follows ? @"yes" : @"no", @"yes");
        }
        close(web), shell_picture_drop(1, 6);

        // A file that gets shorter and longer all the while.
        __block atomic_bool stop = false;
        dispatch_semaphore_t ended = dispatch_semaphore_create(0);
        dispatch_async(dispatch_get_global_queue(0, 0), ^{
            while (!stop) truncate(at(@"good").UTF8String, 30), [good writeToFile:at(@"good") atomically:NO];
            dispatch_semaphore_signal(ended);
        });
        int answers = 0;
        for (int i = 0; i < 300; i++) ask(3, at(@"good"), 90, 90), answers += ![answer(5) isEqual:@"nothing"];
        stop = true, dispatch_semaphore_wait(ended, DISPATCH_TIME_FOREVER);
        check("a file that changes meanwhile", [NSString stringWithFormat:@"%d", answers], @"300");
        shell_picture_drop(1, 3);

        double began = CACurrentMediaTime();
        for (uint64_t i = 0; i < 500; i++) ask(i, at(@"turned"), 90, 90);
        double took = CACurrentMediaTime() - began;
        if (took >= 0.5) g_late++, printf("FAIL 500 at once held up the main thread for %.2f s\n", took);
        for (uint64_t i = 0; i < 500; i += 2) shell_picture_drop(1, i);
        ask(1, at(@"turned"), 40, 40);
        int got = 0;
        while (![answer(got < 250 ? 5 : 0.05) isEqual:@"nothing"]) got++;
        check("of 500 at once those dropped or asked again meanwhile aren't answered", [NSString stringWithFormat:@"%d %lu", got, g_held.count], @"250 250");
        shell_pictures_drop(1);
        check("a window that closes drops its own", [NSString stringWithFormat:@"%lu", g_held.count], @"0");

        // Each is 11 MB decoded. Through malloc, 16 of them stayed for good.
        [picture(2000, 1400, false) writeToFile:at(@"large") atomically:NO];
        double before = megabytes();
        for (int i = 0; i < 20; i++) @autoreleasepool { ask(1, at(@"large"), 2000, 1400), answer(5), shell_picture_drop(1, 1); }
        double more = megabytes() - before;
        check("20 large pictures, each dropped, leave less than 60 MB", more < 60 ? @"less" : [NSString stringWithFormat:@"%.0f MB", more], @"less");
        [NSFileManager.defaultManager removeItemAtPath:g_dir error:NULL];
    }
    if (g_failed) printf("%d failed\n", g_failed);
    return g_failed ? 1 : g_late ? 75 : 0;
}
