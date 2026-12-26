// The tab of the Time Strip's playhead (shell/native/playhead.m): a press lifts it by 3 points in 75 ms, a drag moves it with the frame and
// with nothing between, a release seats it in 105 ms, and nothing is left of that at rest. No window is shown. scripts/drive/box_tests.sh
// builds and runs it.
#import "../../shell/native/shell.h"
#import <objc/runtime.h>

static NSWindow *g_win;
static CGFloat g_scale = 2;
void *blood_mac_nswindow(uint64_t host) { (void)host; return (__bridge void *)g_win; }
uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b) { (void)host, (void)kind, (void)mods, (void)a, (void)b; return 0; }
void shell_start(void), shell_watch(uint64_t), shell_tints(const float *parts, size_t count);

enum { HOST = 1, TAB = 1900000, WIDE = 85, HIGH = 18 };
static int g_failed;
static void see(bool ok, NSString *what, NSString *is) { g_failed += !ok, printf("%s %s%s\n", ok ? "ok  " : "FAIL", what.UTF8String, ok ? "" : [@": " stringByAppendingString:is].UTF8String); }
static void run(double seconds) { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, false); }

// As the loop does: what the frame has, and all of it in one transaction.
static void lay(double x) {
    SlotAt at = { .slot = TAB, .shown = 1, .light = 1, .x = (float)x, .y = 100, .w = WIDE, .h = HIGH };
    shell_slots_place(HOST, &at, 1), [CATransaction flush];
}
static void say(NSString *text, bool up) { NSData *all = [text dataUsingEncoding:NSUTF8StringEncoding]; shell_playhead(HOST, TAB, all.bytes, all.length, up, 1, 2, 3); }
// A theme whose tones 1 to 3, the face, the edge and the words, are red, green and blue of this strength.
static void theme(float strong) { shell_tints((float[16]){ [4] = strong, [7] = 1, [9] = strong, [11] = 0.5f, [14] = strong, [15] = 1 }, 16); }
static bool is_tint(CGColorRef color, int part, float strong, float alpha) {
    CGColorSpaceRef linear = CGColorSpaceCreateWithName(kCGColorSpaceLinearSRGB);
    CGColorRef same = color ? CGColorCreateCopyByMatchingToColorSpace(linear, kCGRenderingIntentDefault, color, NULL) : NULL;
    bool ok = same != NULL;
    for (int i = 0; ok && i < 4; i++) ok = fabs(CGColorGetComponents(same)[i] - (i == 3 ? alpha : i == part ? strong : 0)) < 0.01;
    CGColorRelease(same), CGColorSpaceRelease(linear);
    return ok;
}

static NSView *tab(void) { return g_win.contentView.subviews.firstObject.subviews.firstObject; }
static CALayer *card(void) { return tab().layer.sublayers.firstObject; }
static double seen(NSString *key) { return [[card().presentationLayer ?: card() valueForKeyPath:[@"transform.translation." stringByAppendingString:key]] doubleValue]; }
static double set(NSString *key) { return [[card() valueForKeyPath:[@"transform.translation." stringByAppendingString:key]] doubleValue]; }
// Where its left edge is seen in the window.
static double left(void) { return NSMinX(tab().superview.frame) + NSMinX(tab().frame) + card().position.x - card().bounds.size.width * card().anchorPoint.x + seen(@"x"); }
static int moving(CALayer *layer) {
    int many = (int)layer.animationKeys.count;
    for (CALayer *one in layer.sublayers) many += moving(one);
    return many;
}
static bool rests(void) { return moving(g_win.contentView.layer) == 0; }
static bool settles(void) {
    for (double end = CACurrentMediaTime() + 2; !rests() && CACurrentMediaTime() < end;) run(0.005);
    return rests();
}
static NSString *much(double is) { return [NSString stringWithFormat:@"%.2f", is]; }
static CATextLayer *words(CALayer *in) {
    for (CALayer *one in in.sublayers) if ([one isKindOfClass:CATextLayer.class]) return (CATextLayer *)one;
    return nil;
}

int main(void) {
    @autoreleasepool {
        shell_start();
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        __block BOOL calm = NO;
        method_setImplementation(class_getInstanceMethod(NSWorkspace.class, @selector(accessibilityDisplayShouldReduceMotion)), imp_implementationWithBlock(^BOOL(id me) { (void)me; return calm; }));
        method_setImplementation(class_getInstanceMethod(NSWindow.class, @selector(backingScaleFactor)), imp_implementationWithBlock(^CGFloat(id me) { (void)me; return g_scale; }));
        g_win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 800, 400) styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
        g_win.releasedWhenClosed = NO, g_win.contentView.wantsLayer = YES;
        shell_watch(HOST);

        say(@"100.00 ms", false), lay(200);
        see(settles() && left() == 200 && set(@"y") == 0, @"it is seated where the frame has it", much(left()));
        see([words(card()).string isEqual:@"100.00 ms"], @"and says what it was told", [words(card()).string description] ?: @"nothing");
        see(![tab() hitTest:NSMakePoint(30, 30)] || ![tab().superview hitTest:NSMakePoint(230, 290)], @"it takes no clicks", @"it does");

        say(@"300.25 ms", true), lay(300);
        CAAnimation *lift = [card() animationForKey:@"lift"];
        see(lift.duration == 0.075 && set(@"y") == -3, @"a press lifts it by 3 points in 75 ms", lift.description ?: @"no animation");
        see(left() == 300 && [words(card()).string isEqual:@"300.25 ms"], @"at the pointer from the first frame on", much(left()));
        see(settles() && fabs(seen(@"y") + 3) < 0.01, @"it stays up, and nothing goes on", much(seen(@"y")));

        double off = 0;
        int went = 0;
        for (int i = 0; i < 40; i++) {
            double x = i % 2 ? 100 + i : 600 - i;
            say(i % 3 ? @"No sample" : @"100.00 ms", true), lay(x);
            off = MAX(off, fabs(left() - x)), went += moving(g_win.contentView.layer);
        }
        see(off == 0 && went == 0, @"it is where the pointer is in every frame of a drag that turns round 40 times, with no animation", [NSString stringWithFormat:@"%.2f off, %d animations", off, went]);

        lay(400), say(@"300.25 ms", false), lay(391);
        CAAnimation *seat = [card() animationForKey:@"lift"], *slide = [card() animationForKey:@"slide"];
        see(seat.duration == 0.105 && slide.duration == 0.105 && set(@"y") == 0 && set(@"x") == 0, @"a release seats it in 105 ms, on the start that it is near", [NSString stringWithFormat:@"%@ %@", seat, slide]);
        see(left() > 391 && left() <= 400, @"which it slides to from the pointer", much(left()));
        see(settles() && left() == 391 && seen(@"y") == 0, @"and there it rests exactly", much(left()));

        lay(400);
        see(rests() && left() == 400, @"a window that changes its size takes it along at once", much(left()));
        say(@"300.25 ms", true), lay(400), settles(), say(@"100.00 ms", false), lay(200);
        see(![card() animationForKey:@"slide"] && left() == 200, @"it doesn't fly across the strip to a start that is far away", much(left()));
        settles();

        say(@"100.00 ms", true), lay(200), run(0.03), say(@"100.00 ms", false), lay(200), run(0.015);
        see([card() animationForKey:@"lift"].duration == 0.105, @"the end of a lift that was turned round doesn't end the way back", @"it did");
        settles();

        double jump = 0;
        for (int i = 0; i < 20; i++) {
            double was = seen(@"y");
            say(@"100.00 ms", i % 2 == 0), lay(200);
            jump = MAX(jump, fabs(seen(@"y") - was)), run(0.02);
        }
        see(jump < 1.2, @"20 quick presses and releases go on from where it is seen", much(jump));
        see(settles() && set(@"y") == 0 && fabs(seen(@"y")) < 0.01, @"and end seated", [NSString stringWithFormat:@"%g, %d animations", seen(@"y"), moving(g_win.contentView.layer)]);

        for (int scale = 1; scale <= 2; scale++) {
            g_scale = scale, [tab() viewDidChangeBackingProperties];
            CGRect at = card().frame;
            see(words(card()).contentsScale == scale && at.origin.x == floor(at.origin.x) && at.origin.y == floor(at.origin.y), [NSString stringWithFormat:@"at %dx its words are sharp and its edges on whole points", scale], NSStringFromRect(at));
        }
        for (NSAppearanceName name in @[NSAppearanceNameDarkAqua, NSAppearanceNameAqua]) {
            g_win.appearance = [NSAppearance appearanceNamed:name], run(0.02);
            say(@"100.00 ms", true), lay(200), settles();
            bool dark = name == NSAppearanceNameDarkAqua;
            float bevel = 0, shade = 0;
            for (CALayer *one in card().sublayers) { if ([one.name isEqual:@"bevel"]) bevel = one.opacity; if ([one.name isEqual:@"shade"]) shade = one.opacity; }
            see(dark ? bevel == 1 && shade == 0 : bevel == 0 && shade == 1, dark ? @"in the dark its upper edge is white" : @"in light it has a graphite underside", [NSString stringWithFormat:@"%.1f %.1f", bevel, shade]);
            say(@"100.00 ms", false), lay(200), settles();
        }

        for (float strong = 1; strong > 0.3f; strong -= 0.5f) {
            theme(strong);
            CALayer *face = nil;
            for (CALayer *one in card().sublayers) if ([one.name isEqual:@"face"]) face = one;
            see(is_tint(face.backgroundColor, 0, strong, 1) && is_tint(face.borderColor, 1, strong, 0.5f) && is_tint(words(card()).foregroundColor, 2, strong, 1),
                strong == 1 ? @"its face, edge and words have the theme's colours" : @"and get another theme's at once", [NSString stringWithFormat:@"%@ %@", face.backgroundColor, face.borderColor]);
        }

        calm = YES;
        say(@"300.25 ms", true), lay(300);
        see(rests() && seen(@"y") == -3 && left() == 300, @"with Reduce Motion it is up at once", much(seen(@"y")));
        say(@"300.25 ms", false), lay(291);
        see(rests() && seen(@"y") == 0 && left() == 291, @"and seated at once, on the same start", much(left()));
        shell_slots_place(HOST, NULL, 0);
        see(rests() && g_win.contentView.subviews.firstObject.hidden, @"it goes with the strip", g_win.contentView.subviews.description);
    }
    return g_failed > 0;
}
