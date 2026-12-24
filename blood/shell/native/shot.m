// Pictures of web pages. A page to be drawn is in no window at all, not even a hidden one: nobody sees it, and it takes no key and no
// click. It is one of page.m's, under the host SHELL_APART. shots.blood says what is done when, and hears by shell_shot_next what came of it.
#import "shell.h"
#import <ImageIO/ImageIO.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <WebKit/WebKit.h>
#import <fcntl.h>
#import <sys/stat.h>

// As in shots.blood.
enum { MEASURED = 1, LATE, DREW };
static NSMutableArray<NSArray<NSNumber *> *> *g_news;

// Nothing comes of a page that was closed since.
static void tell(WKWebView *page, uint32_t slot, int kind, NSArray<NSNumber *> *more) {
    if (!page || page != shell_page_view(SHELL_APART, slot)) return;
    if (!g_news) g_news = [NSMutableArray new];
    [g_news addObject:[@[@(kind), @(slot)] arrayByAddingObjectsFromArray:more]];
    shell_wake();
}

// Fills `is` with the oldest of them, its kind, slot and numbers, and lets go of it. Gives how many there are, 0 for none.
uint64_t shell_shot_next(double *is, size_t count) {
    NSArray<NSNumber *> *news = g_news.firstObject;
    if (!news) return 0;
    [g_news removeObjectAtIndex:0];
    size_t n = MIN(count, news.count);
    for (size_t i = 0; i < n; i++) is[i] = news[i].doubleValue;
    return n;
}

// How many answers it waits for, how high it is, and where the part is, if one was asked for. `scrollHeight` is never less than the
// view's own height, so of a page that is no higher the end of its body counts. What moves is put where it ends, as nothing moves in a
// page that nobody sees: something that fades in would be missing. What moves for ever stays where it begins.
static NSString *const MEASURE = @"for (const one of document.getAnimations()) try { one.finish(); } catch (_) {}"
    "const root = document.documentElement, body = document.body;"
    "const height = root.scrollHeight > innerHeight || !body ? root.scrollHeight : body.getBoundingClientRect().bottom + scrollY;"
    "const all = [window.__clawbanBusy ? window.__clawbanBusy() : 0, Math.ceil(height)];"
    "if (part) try {"
    "  const r = document.querySelector(part).getBoundingClientRect();"
    "  all.push(r.left + scrollX, r.top + scrollY, r.width, r.height);"
    "} catch (_) {}"
    "return all;";

static WKWebView *view_of(uint32_t slot) { return (WKWebView *)shell_page_view(SHELL_APART, slot); }

static void after(double seconds, dispatch_block_t act) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(seconds * NSEC_PER_SEC)), dispatch_get_main_queue(), act);
}

void shell_shot_size(uint32_t slot, double w, double h) { [view_of(slot) setFrameSize:NSMakeSize(w, h)]; }

// Says LATE with these seconds once they are over, if the page is still there.
void shell_shot_late(uint32_t slot, uint64_t seconds) {
    __weak WKWebView *page = view_of(slot);
    after(seconds, ^{ tell(page, slot, LATE, @[@(seconds)]); });
}

// Says MEASURED with the numbers of MEASURE, or with none when the page gave something else. `part` is an agent's text, so it goes in as a
// value and never as a part of the script.
void shell_shot_measure(uint32_t slot, const uint8_t *part, size_t len, double seconds) {
    __weak WKWebView *page = view_of(slot);
    NSString *of = [[NSString alloc] initWithBytes:part length:len encoding:NSUTF8StringEncoding] ?: @"";
    after(seconds, ^{
        [page callAsyncJavaScript:MEASURE arguments:@{ @"part": of } inFrame:nil inContentWorld:WKContentWorld.pageWorld
            completionHandler:^(id all, NSError *error) {
                (void)error;
                bool fits = [all isKindOfClass:NSArray.class] && [all count] <= 6;
                if (fits) for (id one in all) fits &= [one isKindOfClass:NSNumber.class] && isfinite([one doubleValue]);
                tell(page, slot, MEASURED, fits ? all : @[]);
            }];
    });
}

// The picture as a PNG of exactly `w` by `h` pixels, on the page's own colour: nothing of it is see-through.
static NSData *png_of(CGImageRef image, size_t w, size_t h, const double *back) {
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef into = CGBitmapContextCreate(NULL, w, h, 8, 0, space, (CGBitmapInfo)kCGImageAlphaNoneSkipLast);
    CGColorSpaceRelease(space);
    if (!into) return nil;
    CGRect all = CGRectMake(0, 0, w, h);
    CGContextSetRGBFillColor(into, back[0], back[1], back[2], 1);
    CGContextFillRect(into, all);
    CGContextSetInterpolationQuality(into, kCGInterpolationHigh);
    CGContextDrawImage(into, all, image);
    CGImageRef drawn = CGBitmapContextCreateImage(into);
    CGContextRelease(into);
    NSMutableData *png = [NSMutableData new];
    CGImageDestinationRef to = drawn ? CGImageDestinationCreateWithData((__bridge CFMutableDataRef)png, (__bridge CFStringRef)UTTypePNG.identifier, 1, NULL) : NULL;
    if (to) CGImageDestinationAddImage(to, drawn, NULL);
    bool done = to && CGImageDestinationFinalize(to);
    if (to) CFRelease(to);
    CGImageRelease(drawn);
    return done ? png : nil;
}

// Only a new file, for the user alone, and none that is cut off.
static bool save(NSData *png, NSString *path) {
    int file = open(path.fileSystemRepresentation, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, S_IRUSR | S_IWUSR);
    if (file < 0) return false;
    const uint8_t *at = png.bytes;
    size_t left = png.length;
    while (left) {
        ssize_t did = write(file, at, left);
        if (did < 0 && errno == EINTR) continue;
        if (did <= 0) break;
        at += did, left -= (size_t)did;
    }
    if (close(file) || left) return unlink(path.fileSystemRepresentation), false;
    return true;
}

// Draws what is in `is`: x, y, width and height in the page's own points, how many pixels to one of them, and red, green and blue of what
// is behind. The file is made beside the main thread. Says DREW with 0, 1 when macOS gave no picture, or 2 when there is no file.
void shell_shot_take(uint32_t slot, const double *is, size_t count, const uint8_t *path, size_t len) {
    __weak WKWebView *page = view_of(slot);
    if (!page || count < 8) return;
    NSString *to = [[NSString alloc] initWithBytes:path length:len encoding:NSUTF8StringEncoding] ?: @"";
    double w = is[2] * is[4], h = is[3] * is[4];
    NSData *back = [NSData dataWithBytes:is + 5 length:3 * sizeof(double)];
    WKSnapshotConfiguration *how = [WKSnapshotConfiguration new];
    how.rect = NSMakeRect(is[0], is[1], is[2], is[3]);
    // Drawn as large as the picture will be, so that its words are sharp. Without a window WebKit goes by the main screen.
    how.snapshotWidth = @(w / fmax(NSScreen.mainScreen.backingScaleFactor, 1));
    [page takeSnapshotWithConfiguration:how completionHandler:^(NSImage *image, NSError *error) {
        (void)error;
        CGImageRef drawn = CGImageRetain([image CGImageForProposedRect:NULL context:nil hints:nil]);
        if (!drawn) return tell(page, slot, DREW, @[@1]);
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            NSData *png = png_of(drawn, (size_t)w, (size_t)h, back.bytes);
            CGImageRelease(drawn);
            int trouble = !png ? 1 : save(png, to) ? 0 : 2;
            dispatch_async(dispatch_get_main_queue(), ^{ tell(page, slot, DREW, @[@(trouble)]); });
        });
    }];
}
