// Test only: what eyes.swift answers, answered inside the app. Behind the locked screen macOS shows no window to another process: not its
// tree and not its picture. drive.m asks this with `play.sh --locked`, and only then.
//
// The tree comes from the methods that macOS itself calls for VoiceOver. The picture is put together from the
// last frame that the app sent to its Metal layer, AppKit's own drawing of the buttons, texts and moving signs, and WebKit's pictures of its pages. So it shows neither the
// window's round corners nor what macOS's own compositor makes of it: a picture for a PR's design is still best taken by eyes.
#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#import <Vision/Vision.h>
#import <WebKit/WebKit.h>

NSString *inside(NSString *what, NSString *name, NSString *path, NSWindow *window);
void inside_frame(CAMetalLayer *layer, id<CAMetalDrawable> frame);

// The last frame of every layer.
static NSMapTable<CAMetalLayer *, id<MTLTexture>> *g_frames;

void inside_frame(CAMetalLayer *layer, id<CAMetalDrawable> frame) {
    @synchronized(CAMetalLayer.class) {
        if (!g_frames) g_frames = [NSMapTable weakToStrongObjectsMapTable];
        if (frame) [g_frames setObject:frame.texture forKey:layer];
    }
}

// WebKit draws in another process, so only it has a picture of a page: asked for before the window's, off the main thread.
static NSMapTable<NSView *, NSImage *> *g_pages;

static void find_pages(NSView *v, NSMutableArray<WKWebView *> *out) {
    if (v.hidden) return;
    if ([v isKindOfClass:NSClassFromString(@"WKWebView")]) [out addObject:(WKWebView *)v];
    else for (NSView *below in v.subviews) find_pages(below, out);
}

static void take_pages(NSWindow *w) {
    enum { WAIT_SECONDS = 2 };
    dispatch_group_t all = dispatch_group_create();
    dispatch_sync(dispatch_get_main_queue(), ^{
        g_pages = [NSMapTable weakToStrongObjectsMapTable];
        NSMutableArray<WKWebView *> *pages = [NSMutableArray new];
        find_pages(w.contentView, pages);
        for (WKWebView *page in pages) {
            dispatch_group_enter(all);
            [page takeSnapshotWithConfiguration:nil completionHandler:^(NSImage *image, NSError *no) {
                (void)no;
                if (image) [g_pages setObject:image forKey:page];
                dispatch_group_leave(all);
            }];
        }
    });
    dispatch_group_wait(all, dispatch_time(DISPATCH_TIME_NOW, WAIT_SECONDS * NSEC_PER_SEC));
}

// MARK: The tree

static NSString *text(id e, SEL name) {
    id said = [e respondsToSelector:name] ? ((id (*)(id, SEL))[e methodForSelector:name])(e, name) : nil;
    return [said isKindOfClass:NSAttributedString.class] ? [said string] : [said description] ?: @"";
}

static void walk(id e, NSUInteger depth, void (^visit)(id, NSUInteger)) {
    visit(e, depth);
    if (![e respondsToSelector:@selector(accessibilityChildren)]) return;
    for (id child in NSAccessibilityUnignoredChildren([e accessibilityChildren] ?: @[])) walk(child, depth + 1, visit);
}

static void walk_all(void (^visit)(id, NSUInteger)) {
    for (NSWindow *w in NSApp.windows) if (w.isVisible) walk(w, 0, visit);
}

// What eyes calls Role, Title, Description and Value of an element.
static NSArray<NSString *> *four(id e) {
    return @[text(e, @selector(accessibilityRole)), text(e, @selector(accessibilityTitle)), text(e, @selector(accessibilityLabel)), text(e, @selector(accessibilityValue))];
}

static NSString *tree(void) {
    NSMutableString *out = [NSMutableString new];
    walk_all(^(id e, NSUInteger depth) {
        [out appendString:[@"" stringByPaddingToLength:depth * 2 withString:@" " startingAtIndex:0]];
        [four(e) enumerateObjectsUsingBlock:^(NSString *said, NSUInteger i, BOOL *stop) {
            (void)stop;
            if (said.length) [out appendFormat:@"%@%@=%@", i ? @" " : @"", @[@"Role", @"Title", @"Description", @"Value"][i], said];
        }];
        [out appendString:@"\n"];
    });
    return out;
}

static NSArray<NSString *> *texts(void) {
    NSMutableArray *out = [NSMutableArray new];
    walk_all(^(id e, NSUInteger depth) { (void)depth, [out addObjectsFromArray:[four(e) subarrayWithRange:NSMakeRange(1, 3)]]; });
    return [out filteredArrayUsingPredicate:[NSPredicate predicateWithFormat:@"length > 0"]];
}

static bool press(NSString *label) {
    __block id hit = nil;
    walk_all(^(id e, NSUInteger depth) {
        (void)depth;
        if (!hit && [[four(e)[1] length] ? four(e)[1] : four(e)[2] isEqual:label]) hit = e;
    });
    // An alert's button does it and says no all the same.
    return [hit respondsToSelector:@selector(accessibilityPerformPress)] && ([hit accessibilityPerformPress] || [hit isKindOfClass:NSCell.class]);
}

// MARK: The picture

static void draw_frame(CGContextRef c, CAMetalLayer *layer, CGRect at) {
    id<MTLTexture> t;
    @synchronized(CAMetalLayer.class) { t = [g_frames objectForKey:layer]; }
    if (!t || (t.pixelFormat != MTLPixelFormatBGRA8Unorm && t.pixelFormat != MTLPixelFormatBGRA8Unorm_sRGB)) return;
    NSUInteger row = t.width * 4;
    id<MTLBuffer> bytes = [t.device newBufferWithLength:row * t.height options:MTLResourceStorageModeShared];
    id<MTLCommandBuffer> work = [[t.device newCommandQueue] commandBuffer];
    id<MTLBlitCommandEncoder> copy = [work blitCommandEncoder];
    [copy copyFromTexture:t sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(t.width, t.height, 1)
                 toBuffer:bytes destinationOffset:0 destinationBytesPerRow:row destinationBytesPerImage:row * t.height];
    [copy endEncoding], [work commit], [work waitUntilCompleted];
    CGContextRef from = CGBitmapContextCreate(bytes.contents, t.width, t.height, 8, row, layer.colorspace ?: CGBitmapContextGetColorSpace(c),
                                              (CGBitmapInfo)kCGImageAlphaPremultipliedFirst | kCGBitmapByteOrder32Little);
    CGImageRef image = CGBitmapContextCreateImage(from);
    CGContextDrawImage(c, at, image);
    CGImageRelease(image), CGContextRelease(from);
}

// Where a part of a view is in the picture, which counts from below.
static CGRect place(NSView *v, NSRect part, NSView *all) {
    NSRect r = [v convertRect:part toView:all];
    if (all.isFlipped) r.origin.y = NSHeight(all.bounds) - NSMaxY(r);
    return r;
}

// The shadow of shell/native/slots.m under an app that flies to its other size, and the light on its upper edge.
static void draw_lift(CGContextRef c, CALayer *now, CGRect at) {
    // Core Graphics counts both in pixels, and its blur is twice Core Animation's radius.
    enum { PIXELS = 2, BLUR = 2 };
    CGColorRef dark = CGColorCreateCopyWithAlpha(now.shadowColor, now.shadowOpacity);
    CGContextSaveGState(c);
    CGContextSetShadowWithColor(c, CGSizeMake(0, -fabs(now.shadowOffset.height) * PIXELS), now.shadowRadius * BLUR * PIXELS, dark);
    CGContextFillRect(c, at);
    CGContextRestoreGState(c);
    CGColorRelease(dark);
    CALayer *edge = now.sublayers.firstObject;
    if (!edge) return;
    CGContextSetAlpha(c, edge.opacity), CGContextSetFillColorWithColor(c, edge.backgroundColor);
    CGContextFillRect(c, CGRectMake(at.origin.x, CGRectGetMaxY(at), edge.bounds.size.width, 1));
}

// As the window server would: from the back, cut off, dimmed and with the holes of shell/native/slots.m.
static void draw(CGContextRef c, NSView *v, NSView *all) {
    if (v.hidden) return;
    CGRect at = place(v, v.bounds, all), goal = at;
    // On a flight Core Animation has it elsewhere than AppKit says, and what is in it along with it.
    CALayer *now = [v.layer animationForKey:@"fly"] ? v.layer.presentationLayer : nil;
    if (now) at = place(v.superview, now.frame, all);
    CGContextSaveGState(c);
    if ([v isMemberOfClass:NSClassFromString(@"ShellLift")]) { if (now) draw_lift(c, now, at); CGContextRestoreGState(c); return; }
    if (v.clipsToBounds || v.layer.masksToBounds) CGContextClipToRect(c, at);
    // A page of Compare that comes out from beneath the one beside it shows only so much of it.
    CALayer *bare = [v.layer.mask animationForKey:@"fly"] ? v.layer.mask.presentationLayer : nil;
    if (bare) CGContextClipToRect(c, CGRectMake(at.origin.x + bare.frame.origin.x, at.origin.y, bare.frame.size.width, at.size.height));
    if (v.alphaValue < 1) CGContextSetAlpha(c, v.alphaValue);
    NSRect cut = [v isKindOfClass:NSClassFromString(@"ShellSlot")] ? [[v valueForKey:@"cut"] rectValue] : NSZeroRect;
    if (!NSIsEmptyRect(cut)) CGContextAddRect(c, at), CGContextAddRect(c, place(v, cut, all)), CGContextEOClip(c);
    if (now && v.layer.backgroundColor) CGContextSetFillColorWithColor(c, v.layer.backgroundColor), CGContextFillRect(c, at);
    if ([v.layer isKindOfClass:CAMetalLayer.class]) draw_frame(c, (CAMetalLayer *)v.layer, at);
    NSImage *page = [g_pages objectForKey:v];
    if (page) CGContextDrawImage(c, at, [page CGImageForProposedRect:NULL context:nil hints:nil]);
    else if (([v isKindOfClass:NSControl.class] || [v isKindOfClass:NSTextView.class]) && !NSIsEmptyRect(v.bounds)) {
        NSBitmapImageRep *rep = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
        [v cacheDisplayInRect:v.bounds toBitmapImageRep:rep];
        CGContextDrawImage(c, at, rep.CGImage);
    } else if ([v isKindOfClass:NSClassFromString(@"ShellMoving")] || [v isKindOfClass:NSClassFromString(@"ShellSeam")] || [v isKindOfClass:NSClassFromString(@"ShellRecess")]) {
        // Core Animation moves it and AppKit draws nothing of it, so its layers as they stand now.
        CGContextTranslateCTM(c, at.origin.x, at.origin.y);
        if (v.layer.contentsAreFlipped) CGContextTranslateCTM(c, 0, at.size.height), CGContextScaleCTM(c, 1, -1);
        [v.layer.presentationLayer ?: v.layer renderInContext:c];
    } else {
        CGContextTranslateCTM(c, at.origin.x - goal.origin.x, CGRectGetMaxY(at) - CGRectGetMaxY(goal));
        NSSortDescriptor *height = [NSSortDescriptor sortDescriptorWithKey:@"layer.zPosition" ascending:YES];
        for (NSView *below in [v.subviews sortedArrayUsingDescriptors:@[height]]) draw(c, below, all);
    }
    CGContextRestoreGState(c);
}

static NSBitmapImageRep *picture(NSWindow *w) {
    enum { SCALE = 2, DRAWN = 20000 };
    // The frame of this turn may still be on its way through the GPU.
    usleep(DRAWN);
    NSView *all = w.contentView.superview;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef c = CGBitmapContextCreate(NULL, (size_t)NSWidth(all.bounds) * SCALE, (size_t)NSHeight(all.bounds) * SCALE, 8, 0, space, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGContextScaleCTM(c, SCALE, SCALE);
    // An alert leaves its background to the compositor, and says white where it shows dark.
    [w.effectiveAppearance performAsCurrentDrawingAppearance:^{ CGContextSetFillColorWithColor(c, NSColor.windowBackgroundColor.CGColor); }];
    CGContextFillRect(c, all.bounds), draw(c, all, all);
    CGImageRef image = CGBitmapContextCreateImage(c);
    NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:image];
    CGImageRelease(image), CGContextRelease(c), CGColorSpaceRelease(space);
    return rep;
}

static NSArray<NSString *> *read_picture(NSBitmapImageRep *rep) {
    VNRecognizeTextRequest *words = [VNRecognizeTextRequest new];
    [[[VNImageRequestHandler alloc] initWithCGImage:rep.CGImage options:@{}] performRequests:@[words] error:NULL];
    NSMutableArray *out = [NSMutableArray new];
    for (VNRecognizedTextObservation *one in words.results) if ([one topCandidates:1].count) [out addObject:[one topCandidates:1][0].string];
    return out;
}

static NSString *colour(NSBitmapImageRep *rep, NSArray<NSString *> *at, bool *same) {
    NSColor *c = [rep colorAtX:at[0].integerValue * 2 y:at[1].integerValue * 2];
    long want = strtol(at[2].UTF8String, NULL, 16), has[] = { lround(c.redComponent * 255), lround(c.greenComponent * 255), lround(c.blueComponent * 255) };
    *same = c && labs(has[0] - (want >> 16)) <= 12 && labs(has[1] - (want >> 8 & 255)) <= 12 && labs(has[2] - (want & 255)) <= 12;
    return [NSString stringWithFormat:@"%02lx%02lx%02lx", has[0], has[1], has[2]];
}

// MARK: The questions

// Called off the main thread, so that the app goes on drawing between two looks. Nil when it is so, else why not.
NSString *inside(NSString *what, NSString *name, NSString *path, NSWindow *window) {
    // eyes takes about this long to start, and the cases count on it: what the line before did is drawn by then.
    enum { START = 150000, AGAIN = 100000, PATIENCE = 3 };
    bool (^is)(NSString *) = ^bool(NSString *one) { return [what isEqual:one]; };
    NSDate *end = [NSDate dateWithTimeIntervalSinceNow:PATIENCE];
    __block NSString *why = nil;
    usleep(START);
    do {
        __block NSArray<NSString *> *seen = nil;
        __block NSBitmapImageRep *rep = nil;
        __block bool so = false;
        if (is(@"shot") || is(@"see") || is(@"pixel")) take_pages(window);
        dispatch_sync(dispatch_get_main_queue(), ^{
            if (is(@"press")) so = press(name);
            else if (is(@"ax")) so = [tree() writeToFile:path atomically:YES encoding:NSUTF8StringEncoding error:NULL];
            else if (is(@"expect") || is(@"gone")) seen = texts();
            else rep = picture(window);
        });
        if (is(@"shot")) so = [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path atomically:YES];
        else if (is(@"pixel")) seen = @[colour(rep, [name componentsSeparatedByString:@" "], &so)];
        else if (rep) seen = read_picture(rep);
        if (seen.count && !is(@"pixel")) so = ([seen indexOfObjectPassingTest:^BOOL(NSString *one, NSUInteger i, BOOL *stop) { (void)i, (void)stop; return [one containsString:name]; }] == NSNotFound) == is(@"gone");
        if (so) return nil;
        why = seen ? [@"only: " stringByAppendingString:[seen componentsJoinedByString:@" | "]] : @"there is none, or it can't be done";
        usleep(AGAIN);
    } while (end.timeIntervalSinceNow > 0);
    return why;
}
