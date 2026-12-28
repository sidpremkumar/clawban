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

// Home's transition into "Nothing needs you" (parting split panes or sinking cards + radial optical pulse from the Forge Mark)
// and "Caught up" horizon light sweep. Non-blocking, pointer-transparent, respects Reduce Motion and live resize, and removes itself at rest.
@interface ShellClear : NSView
@end
@implementation ShellClear
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
@end

static CAMediaTimingFunction *ease_clear(void) { return [CAMediaTimingFunction functionWithControlPoints:0.22f :1.0f :0.36f :1.0f]; }
static CAMediaTimingFunction *ease_pulse(void) { return [CAMediaTimingFunction functionWithControlPoints:0.16f :1.0f :0.30f :1.0f]; }

static CABasicAnimation *anim_from_to(NSString *key, double a, double b) {
    CABasicAnimation *part = [CABasicAnimation animationWithKeyPath:key];
    part.fromValue = @(a), part.toValue = @(b);
    return part;
}

static void add_focal_pulse(CALayer *root, CGPoint at, bool dark, uint32_t accent, uint32_t spark, CGFloat scale) {
    if (at.x <= 0 || at.y <= 0) return;
    // 1. Soft radial optical bloom expanding behind the parting surfaces.
    CGFloat halo_side = 240;
    CAGradientLayer *halo = [CAGradientLayer layer];
    halo.type = kCAGradientLayerRadial;
    halo.bounds = CGRectMake(0, 0, halo_side, halo_side);
    halo.position = at;
    halo.startPoint = CGPointMake(0.5, 0.5), halo.endPoint = CGPointMake(1.0, 1.0);
    halo.colors = @[
        CFBridgingRelease(shell_tint_color(spark, dark ? 0.24 : 0.16)),
        CFBridgingRelease(shell_tint_color(accent, dark ? 0.10 : 0.06)),
        CFBridgingRelease(shell_tint_color(accent, 0)),
    ];
    halo.locations = @[@0, @0.48, @1];
    halo.opacity = 0;
    halo.contentsScale = scale;
    [root addSublayer:halo];

    CAAnimationGroup *halo_anim = [CAAnimationGroup animation];
    halo_anim.animations = @[anim_from_to(@"transform.scale", 0.32, 2.45), anim_from_to(@"opacity", 0.95, 0)];
    halo_anim.duration = 0.58;
    halo_anim.timingFunction = ease_pulse();
    halo_anim.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
    [halo addAnimation:halo_anim forKey:@"pulse"];

    // 2. Crisp expanding hairline horizon ring.
    CGFloat ring_side = 128;
    CAShapeLayer *ring = [CAShapeLayer layer];
    ring.bounds = CGRectMake(0, 0, ring_side, ring_side);
    ring.position = at;
    CGPathRef circle = CGPathCreateWithEllipseInRect(CGRectInset(ring.bounds, 2, 2), NULL);
    ring.path = circle;
    CGPathRelease(circle);
    ring.fillColor = NULL;
    CGColorRef rim = shell_tint_color(spark, dark ? 0.55 : 0.42);
    ring.strokeColor = rim;
    CGColorRelease(rim);
    ring.lineWidth = 1.4;
    ring.opacity = 0;
    ring.contentsScale = scale;
    [root addSublayer:ring];

    CAAnimationGroup *ring_anim = [CAAnimationGroup animation];
    ring_anim.animations = @[anim_from_to(@"transform.scale", 0.52, 2.65), anim_from_to(@"opacity", 0.9, 0), anim_from_to(@"lineWidth", 1.8, 0.3)];
    ring_anim.duration = 0.54;
    ring_anim.timingFunction = ease_pulse();
    ring_anim.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
    [ring addAnimation:ring_anim forKey:@"ring"];
}

static void add_horizon_sweep(CALayer *root, CGRect area, bool dark, uint32_t accent, uint32_t spark, CGFloat scale) {
    if (area.size.width <= 1 || area.size.height <= 1) return;
    CALayer *clip = [CALayer layer];
    clip.frame = area, clip.masksToBounds = YES;
    [root addSublayer:clip];

    CGFloat band_h = MIN(MAX(area.size.height * 0.28, 72), 180);
    CAGradientLayer *band = [CAGradientLayer layer];
    band.bounds = CGRectMake(0, 0, area.size.width, band_h);
    band.position = CGPointMake(area.size.width * 0.5, area.size.height + band_h * 0.5);
    band.startPoint = CGPointMake(0.5, 0), band.endPoint = CGPointMake(0.5, 1);
    band.colors = @[
        CFBridgingRelease(shell_tint_color(accent, 0)),
        CFBridgingRelease(shell_tint_color(spark, dark ? 0.14 : 0.10)),
        CFBridgingRelease(shell_tint_color(accent, dark ? 0.06 : 0.04)),
        CFBridgingRelease(shell_tint_color(accent, 0)),
    ];
    band.locations = @[@0, @0.58, @0.82, @1];
    band.opacity = 0;
    band.contentsScale = scale;
    [clip addSublayer:band];

    CAKeyframeAnimation *fade = [CAKeyframeAnimation animationWithKeyPath:@"opacity"];
    fade.values = @[@0, @1, @0.85, @0];
    fade.keyTimes = @[@0, @0.16, @0.65, @1];
    CAAnimationGroup *sweep = [CAAnimationGroup animation];
    sweep.animations = @[anim_from_to(@"position.y", -band_h * 0.35, area.size.height + band_h * 0.35), fade];
    sweep.duration = 0.44;
    sweep.timingFunction = ease_clear();
    sweep.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
    [band addAnimation:sweep forKey:@"sweep"];
}

void shell_home_clear(uint64_t host, uint32_t kind, const ClearPart *parts, size_t count, float focus_x, float focus_y, uint32_t card, uint32_t column, uint32_t border, uint32_t accent, uint32_t spark) {
    NSView *content = shell_window(host).contentView;
    [CATransaction begin], [CATransaction setDisableActions:YES];
    for (NSView *old in content.subviews.copy) if ([old isKindOfClass:ShellClear.class]) [old removeFromSuperview];
    if (content && kind != 0 && (count > 0 || (focus_x > 0 && focus_y > 0)) && !content.window.inLiveResize && !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        ShellClear *all = [[ShellClear alloc] initWithFrame:content.bounds];
        all.wantsLayer = YES, all.accessibilityElement = NO;
        [content addSubview:all];
        bool dark = [[all.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
        CGFloat scale = content.window.backingScaleFactor ?: 2;
        __weak ShellClear *mine = all;
        CATransaction.completionBlock = ^{ [mine removeFromSuperview]; };

        add_focal_pulse(all.layer, CGPointMake(focus_x, focus_y), dark, accent, spark, scale);

        size_t card_index = 0;
        for (size_t i = 0; i < count; i++) {
            const ClearPart *p = &parts[i];
            if (p->w <= 0 || p->h <= 0) continue;
            CGRect frame = CGRectMake(p->x, p->y, p->w, p->h);
            if (p->role == 4) {
                add_horizon_sweep(all.layer, frame, dark, accent, spark, scale);
                continue;
            }
            if (p->role == 1) {
                // Vertical split divider collapses symmetrically toward its midpoint.
                CALayer *line = [CALayer layer];
                line.bounds = CGRectMake(0, 0, MAX(p->w, 1.5f), p->h);
                line.position = CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame));
                CGColorRef rim = shell_tint_color(border, 1);
                line.backgroundColor = rim;
                CGColorRelease(rim);
                line.opacity = 0;
                line.contentsScale = scale;
                [all.layer addSublayer:line];

                CAAnimationGroup *collapse = [CAAnimationGroup animation];
                collapse.animations = @[anim_from_to(@"transform.scale.y", 1.0, 0.0), anim_from_to(@"opacity", 0.9, 0)];
                collapse.duration = 0.24;
                collapse.timingFunction = ease_clear();
                collapse.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
                [line addAnimation:collapse forKey:@"collapse"];
                continue;
            }

            // Departing pane (0 = left queue, 2 = right desk) or narrow card (3).
            CALayer *ghost = [CALayer layer];
            ghost.bounds = CGRectMake(0, 0, p->w, p->h);
            ghost.position = CGPointMake(CGRectGetMidX(frame), CGRectGetMidY(frame));
            ghost.cornerRadius = p->radius;
            ghost.masksToBounds = YES;
            CGColorRef fill = shell_tint_color(p->role == 3 ? card : column, p->role == 2 ? (dark ? 0.80 : 0.72) : (dark ? 0.72 : 0.65));
            CGColorRef edge = shell_tint_color(border, dark ? 0.55 : 0.45);
            ghost.backgroundColor = fill;
            ghost.borderColor = edge;
            ghost.borderWidth = p->role == 3 ? 1.0 : 0.5;
            CGColorRelease(fill);
            CGColorRelease(edge);
            ghost.opacity = 0;
            ghost.contentsScale = scale;

            // Subtle top specular lip for depth as the panel dissolves.
            CAGradientLayer *lip = [CAGradientLayer layer];
            lip.frame = CGRectMake(0, 0, p->w, p->role == 3 ? 6 : 16);
            NSColor *tint = dark ? [NSColor colorWithSRGBRed:1 green:1 blue:1 alpha:0.06] : [NSColor colorWithSRGBRed:0.25 green:0.30 blue:0.38 alpha:0.08];
            lip.colors = @[(id)tint.CGColor, (id)[tint colorWithAlphaComponent:0].CGColor];
            [ghost addSublayer:lip];
            [all.layer addSublayer:ghost];

            CGFloat dx = p->role == 0 ? -16 : p->role == 2 ? 22 : 0;
            CGFloat dy = p->role == 3 ? 14 : 10;
            double end_scale = p->role == 3 ? 0.96 : 0.968;
            CFTimeInterval dur = p->role == 2 ? 0.36 : p->role == 0 ? 0.32 : 0.28;
            CFTimeInterval delay = p->role == 3 ? MIN(card_index * 0.028, 0.14) : 0;
            if (p->role == 3) card_index++;

            CAAnimationGroup *away = [CAAnimationGroup animation];
            away.animations = @[
                anim_from_to(@"position.x", ghost.position.x, ghost.position.x + dx),
                anim_from_to(@"position.y", ghost.position.y, ghost.position.y + dy),
                anim_from_to(@"transform.scale", 1.0, end_scale),
                anim_from_to(@"opacity", 0.92, 0),
            ];
            away.duration = dur;
            if (delay > 0) {
                away.beginTime = CACurrentMediaTime() + delay;
                away.fillMode = kCAFillModeBackwards;
            }
            away.timingFunction = ease_clear();
            away.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
            [ghost addAnimation:away forKey:@"away"];
        }
    }
    [CATransaction commit];
}
