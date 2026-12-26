// Home's lines as "Caught up" is pressed and taken back (screens/home/recess.blood). Blood draws the lines as they are to be at once. Over
// that lies the backing of each line that went, which sinks where the line stood, or of each that is back, which comes up. macOS's window
// server moves it, Blood draws nothing for it, and nothing of it is left at rest.
#import "shell.h"

static const CFTimeInterval SINKS = 0.135, LIFTS = 0.145;
// How far down it goes, and how much of its upper edge lies in the shade of what is above.
static const CGFloat DOWN = 2, LIP = 4;

@interface ShellRecess : NSView
@end
@implementation ShellRecess
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
@end

static CABasicAnimation *from(NSString *key, double value) {
    CABasicAnimation *part = [CABasicAnimation animationWithKeyPath:key];
    part.fromValue = @(value);
    return part;
}

static CALayer *backing(const RecessAt *row, bool lifts, bool dark, uint32_t face) {
    CALayer *plate = [CALayer layer];
    CAGradientLayer *lip = [CAGradientLayer layer];
    plate.anchorPoint = CGPointZero, plate.bounds = CGRectMake(0, 0, row->w, row->h);
    plate.cornerRadius = row->radius, plate.masksToBounds = YES;
    // The words of a line that comes up are there already, and nothing may lie on them.
    if (!lifts) {
        CGColorRef color = shell_tint_color(face, 1);
        plate.backgroundColor = color;
        CGColorRelease(color);
    }
    NSColor *shade = dark ? [NSColor colorWithSRGBRed:0 green:0 blue:0 alpha:0.7] : [NSColor colorWithSRGBRed:0.35 green:0.4 blue:0.48 alpha:0.32];
    lip.colors = @[(id)shade.CGColor, (id)[shade colorWithAlphaComponent:0].CGColor];
    lip.frame = CGRectMake(0, 0, row->w, LIP);
    [plate addSublayer:lip];
    return plate;
}

void shell_recess(uint64_t host, uint64_t lifts, const RecessAt *rows, size_t count, uint32_t face) {
    NSView *content = shell_window(host).contentView;
    [CATransaction begin], [CATransaction setDisableActions:YES];
    for (NSView *old in content.subviews.copy) if ([old isKindOfClass:ShellRecess.class]) [old removeFromSuperview];
    if (content && count && !content.window.inLiveResize && !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        ShellRecess *all = [[ShellRecess alloc] initWithFrame:content.bounds];
        all.wantsLayer = YES, all.accessibilityElement = NO;
        [content addSubview:all];
        bool dark = [[all.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
        __weak ShellRecess *mine = all;
        CATransaction.completionBlock = ^{ [mine removeFromSuperview]; };
        for (size_t i = 0; i < count; i++) {
            const RecessAt *row = &rows[i];
            CALayer *part = [CALayer layer], *plate = backing(row, lifts, dark, face);
            part.masksToBounds = YES, part.frame = CGRectMake(row->part_x, row->part_y, row->part_w, row->part_h);
            [part addSublayer:plate], [all.layer addSublayer:part];
            CGFloat x = row->x - row->part_x, y = row->y - row->part_y;
            plate.position = CGPointMake(x, lifts ? y : y + DOWN), plate.opacity = 0;
            CAAnimationGroup *way = [CAAnimationGroup animation];
            way.animations = @[from(@"position.y", lifts ? y + DOWN : y), from(@"opacity", 1)];
            way.duration = lifts ? LIFTS : SINKS;
            way.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseOut];
            way.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
            [plate addAnimation:way forKey:@"fly"];
        }
    }
    [CATransaction commit];
}
