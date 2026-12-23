// A small spinner that Core Animation turns, so that Blood draws no frames for it.
#import "screen.h"
#import <QuartzCore/QuartzCore.h>

// `x y side` from the content's top left. Called for each frame Blood shows; the turning needs no more calls.
void screen_spinner_place(uint64_t host, float x, float y, float side, uint64_t dark) {
    static CAShapeLayer *arc;
    static NSView *view;
    if (!view) {
        NSView *content = ((__bridge NSWindow *)blood_mac_nswindow(host)).contentView;
        if (!content) return;
        view = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, side, side)];
        view.wantsLayer = YES;
        view.accessibilityElement = NO;
        arc = [CAShapeLayer layer];
        arc.frame = view.bounds;
        CGMutablePathRef path = CGPathCreateMutable();
        CGPathAddArc(path, NULL, side / 2, side / 2, (side - 1.5) / 2, -0.12 * 2 * M_PI, -0.78 * 2 * M_PI, true);
        arc.path = path;
        CGPathRelease(path);
        arc.fillColor = NULL;
        arc.lineWidth = 1.5;
        arc.lineCap = kCALineCapRound;
        arc.contentsScale = content.window.backingScaleFactor;
        [view.layer addSublayer:arc];
        [content addSubview:view];
        CABasicAnimation *turn = [CABasicAnimation animationWithKeyPath:@"transform.rotation.z"];
        turn.byValue = @(-2 * M_PI);
        turn.duration = 0.9;
        turn.repeatCount = HUGE_VALF;
        turn.removedOnCompletion = NO;
        turn.preferredFrameRateRange = CAFrameRateRangeMake(30, 30, 30);
        [arc addAnimation:turn forKey:@"turn"];
    }
    NSView *content = view.superview;
    NSRect to = NSMakeRect(x, content.isFlipped ? y : NSHeight(content.bounds) - y - side, side, side);
    if (!NSEqualRects(to, view.frame)) view.frame = to;
    CGColorRef ink = (dark ? [NSColor colorWithSRGBRed:0x6c / 255.0 green:0xab / 255.0 blue:1 alpha:1]
        : [NSColor colorWithSRGBRed:0x0a / 255.0 green:0x63 / 255.0 blue:0xd6 / 255.0 alpha:1]).CGColor;
    if (!CGColorEqualToColor(ink, arc.strokeColor)) arc.strokeColor = ink;
}
