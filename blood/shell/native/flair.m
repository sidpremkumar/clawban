// What a theme may have besides colours (kit/theme/traits.blood), as layers: some stand still, some are moved by macOS's own window server
// and some play once. moving.m has the view they are in, and says when nobody can see it.
#import "shell.h"
#import <CoreText/CoreText.h>

typedef enum { DROP = FLAIR_MOTIONS, GROUND, RAIN, SPARKLES, HALFTONE, GLOW, INK, FOCUS, SWEEP, STAMP, CREATURE } Flair;
// `Theme.hand` in traits.blood: on paper, in pink, or glowing.
typedef enum { PAPER, PINK, GLOWS } Hand;
// The numbers of kit.Tone.
enum { CANVAS = 0, CARD = 10, ON_ACCENT = 19 };

bool shell_flair_under(uint32_t motion) { return motion >= GROUND && motion <= SPARKLES; }

// The same numbers every time, from 0 to 1, so that nothing jumps when it is drawn anew.
static CGFloat chance(uint32_t of, uint32_t which) {
    uint32_t n = of * 374761393u + which * 668265263u;
    n = (n ^ (n >> 13)) * 1274126177u;
    return (CGFloat)((n ^ (n >> 16)) & 0xffff) / 65535;
}

static void fill(CAShapeLayer *shape, uint32_t tone, CGFloat alpha) {
    CGColorRef ink = shell_tint_color(tone, alpha);
    shape.fillColor = ink;
    CGColorRelease(ink);
}
static void stroke(CAShapeLayer *shape, uint32_t tone, CGFloat alpha, CGFloat wide) {
    CGColorRef ink = shell_tint_color(tone, alpha);
    shape.strokeColor = ink;
    shape.lineWidth = wide;
    CGColorRelease(ink);
}
// Kept as a picture by the window server, as a shadow is dear to draw.
static void shine(CALayer *layer, uint32_t tone, CGFloat alpha, CGFloat wide) {
    CGColorRef ink = shell_tint_color(tone, 1);
    layer.shadowColor = ink;
    CGColorRelease(ink);
    layer.shadowOpacity = (float)alpha, layer.shadowRadius = wide, layer.shadowOffset = CGSizeZero;
    layer.shouldRasterize = YES, layer.rasterizationScale = layer.contentsScale;
}

// A drop with its tip up, in a box this wide. `bend` moves the tip to the side.
static CGPathRef drop_path(CGRect in, CGFloat bend) CF_RETURNS_RETAINED {
    CGFloat w = CGRectGetWidth(in), h = CGRectGetHeight(in), x = CGRectGetMidX(in), top = CGRectGetMinY(in), low = CGRectGetMaxY(in);
    CGFloat r = w / 2, mid = low - r;
    CGMutablePathRef path = CGPathCreateMutable();
    CGPathMoveToPoint(path, NULL, x + bend * w, top);
    CGPathAddCurveToPoint(path, NULL, x + bend * w * 0.6 + w * 0.06, top + h * 0.2, x + r, mid - r * 0.75, x + r, mid);
    CGPathAddCurveToPoint(path, NULL, x + r, mid + r * 0.56, x + r * 0.56, low, x, low);
    CGPathAddCurveToPoint(path, NULL, x - r * 0.56, low, x - r, mid + r * 0.56, x - r, mid);
    CGPathAddCurveToPoint(path, NULL, x - r, mid - r * 0.75, x + bend * w * 0.6 - w * 0.12, top + h * 0.24, x + bend * w, top);
    CGPathCloseSubpath(path);
    return path;
}

static CGPathRef star_path(CGPoint at, CGFloat r) CF_RETURNS_RETAINED {
    CGMutablePathRef path = CGPathCreateMutable();
    CGPathMoveToPoint(path, NULL, at.x, at.y - r);
    CGPoint tips[] = { { r, 0 }, { 0, r }, { -r, 0 }, { 0, -r } };
    for (int i = 0; i < 4; i++) CGPathAddQuadCurveToPoint(path, NULL, at.x, at.y, at.x + tips[i].x, at.y + tips[i].y);
    CGPathCloseSubpath(path);
    return path;
}

static CAKeyframeAnimation *steps(NSString *key, NSArray *values, NSArray<NSNumber *> *times) {
    CAKeyframeAnimation *a = [CAKeyframeAnimation animationWithKeyPath:key];
    a.values = values, a.keyTimes = times;
    return a;
}
// Every one that goes on: 30 pictures a second are enough for all of them.
static void repeat(CALayer *layer, CAAnimation *a, CFTimeInterval seconds, CFTimeInterval offset) {
    a.duration = seconds, a.beginTime = 1 - offset, a.repeatCount = HUGE_VALF, a.removedOnCompletion = NO;
    a.preferredFrameRateRange = CAFrameRateRangeMake(20, 30, 30);
    [layer addAnimation:a forKey:@"move"];
}
static void once(CALayer *layer, CAAnimation *a, CFTimeInterval seconds) {
    a.duration = seconds;
    a.fillMode = kCAFillModeForwards, a.removedOnCompletion = NO;
    [layer addAnimation:a forKey:@"once"];
}

@implementation ShellFlair {
    Flair _is;
    uint32_t _tone;
    __weak NSView *_view;
    NSSize _size;
    CGFloat _number;
    bool _runs, _calm;
    CALayer *_mover, *_sky, *_face;
    NSMutableArray<CALayer *> *_eyes;
    NSTimer *_blinks;
    id _pointer;
    uint32_t _rains;
    bool _played;
}

- (instancetype)initWithMotion:(uint32_t)motion tone:(uint32_t)tone in:(NSView *)view {
    self = [super init];
    _is = (Flair)motion, _tone = tone, _view = view, _eyes = [NSMutableArray new];
    if (_is == RAIN || _is == SPARKLES || _is == CREATURE) for (NSNotificationName name in @[NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification])
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(go) name:name object:nil];
    return self;
}
- (void)dealloc { [self rest]; }

- (CGFloat)reach {
    switch (_is) { case GLOW: case FOCUS: return 12; case INK: return 11; case STAMP: return 4; default: return 0; }
}
- (CGFloat)scale { return _view.window.backingScaleFactor ?: 2; }

- (CAShapeLayer *)shape:(CGPathRef)path {
    CAShapeLayer *shape = [CAShapeLayer layer];
    shape.frame = CGRectMake(0, 0, _size.width, _size.height);
    shape.path = path, shape.fillColor = NULL, shape.contentsScale = self.scale;
    CGPathRelease(path);
    return shape;
}

// `number` alone may change while it goes on: how many work.
- (void)draw:(NSSize)size number:(CGFloat)number fresh:(bool)fresh {
    bool same = !fresh && NSEqualSizes(size, _size);
    _size = size, _number = number;
    if (same && (_is == RAIN || _is == SPARKLES)) return [self go];
    CALayer *in = _view.layer;
    in.sublayers = nil, in.mask = nil;
    _mover = _face = _sky = nil, _rains = 0;
    [_eyes removeAllObjects];
    switch (_is) {
        case DROP: [self drawDrop:in]; break;
        case GROUND: [self drawGround:in]; break;
        case RAIN: case SPARKLES:
            _sky = [CALayer layer];
            _sky.frame = in.bounds, _sky.opacity = 0;
            [in addSublayer:_sky];
            in.masksToBounds = YES;
            break;
        case HALFTONE: [self drawHalftone:in]; break;
        case GLOW: case FOCUS: [self drawGlow:in]; break;
        case INK: [self drawInk:in]; break;
        case SWEEP: [self drawSweep:in]; break;
        case STAMP: [self drawStamp:in]; break;
        case CREATURE: [self drawCreature:in]; break;
    }
    [self go];
}

- (void)run:(bool)run calm:(bool)calm { _runs = run, _calm = calm; [self go]; }

- (void)rest {
    [_blinks invalidate], _blinks = nil;
    if (_pointer) [NSEvent removeMonitor:_pointer], _pointer = nil;
}

// Starts and stops what moves, as things are now.
- (void)go {
    bool front = NSApp.isActive;
    switch (_is) {
        case DROP:
            if (_runs && !_calm) [self fills]; else [_mover removeAllAnimations];
            break;
        case RAIN: case SPARKLES: [self pour:_runs && front && !_calm ? (uint32_t)_number : 0 fades:_runs]; break;
        // Once, and not before there is something drawn to move.
        case SWEEP: case STAMP: if (_runs && _mover && !_played) _played = true, [self play]; break;
        case CREATURE: {
            [self rest];
            if (!_runs || !front || _calm || !_face) break;
            __weak ShellFlair *me = self;
            // Not a repeating animation: the window server would draw every picture of that, also while nothing changes.
            _blinks = [NSTimer timerWithTimeInterval:5.3 repeats:YES block:^(NSTimer *timer) { (void)timer; [me blink]; }];
            _blinks.tolerance = 1.5;
            [NSRunLoop.mainRunLoop addTimer:_blinks forMode:NSRunLoopCommonModes];
            _pointer = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskMouseMoved handler:^NSEvent *(NSEvent *e) { [me looks:e]; return e; }];
            break;
        }
        default: break;
    }
}

// A drop that fills and starts over. Standing still it is half full.
- (void)drawDrop:(CALayer *)in {
    CGFloat u = MIN(_size.width, _size.height) / 24;
    CGRect box = CGRectMake(4.4 * u, 1.4 * u, 15.2 * u, 21 * u);
    CAShapeLayer *line = [self shape:drop_path(box, 0)], *mask = [self shape:drop_path(CGRectInset(box, 1.2 * u, 1.6 * u), 0)];
    stroke(line, _tone, 1, 1.9 * u);
    line.lineJoin = kCALineJoinRound;
    mask.fillColor = NSColor.blackColor.CGColor;
    CGMutablePathRef wave = CGPathCreateMutable();
    CGPathMoveToPoint(wave, NULL, 0, 1.6 * u);
    CGPathAddCurveToPoint(wave, NULL, 8 * u, -1.6 * u, 16 * u, 4.4 * u, 24 * u, 1.2 * u);
    CGPathAddLineToPoint(wave, NULL, 24 * u, 26 * u), CGPathAddLineToPoint(wave, NULL, 0, 26 * u);
    CGPathCloseSubpath(wave);
    CAShapeLayer *level = [self shape:wave];
    fill(level, _tone, 1);
    CALayer *inside = [CALayer layer];
    inside.frame = in.bounds, inside.mask = mask;
    level.anchorPoint = CGPointZero, level.position = CGPointMake(0, 12.5 * u);
    [inside addSublayer:level];
    [in addSublayer:inside], [in addSublayer:line];
    _mover = level;
}
- (void)fills {
    CGFloat u = MIN(_size.width, _size.height) / 24;
    CAAnimationGroup *all = [CAAnimationGroup animation];
    CAKeyframeAnimation *rises = steps(@"position.y", @[@(23 * u), @(3 * u), @(3 * u)], @[@0, @0.72, @1]);
    rises.timingFunctions = @[[CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseInEaseOut], [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionLinear]];
    all.animations = @[rises, steps(@"opacity", @[@1, @1, @0], @[@0, @0.82, @1])];
    for (CAAnimation *a in all.animations) a.duration = 2.6;
    repeat(_mover, all, 2.6, 0);
}

- (void)drawGround:(CALayer *)in {
    CGColorRef plain = shell_tint_color(CANVAS, 1);
    in.backgroundColor = plain;
    CGColorRelease(plain);
    CAGradientLayer *pool = [CAGradientLayer layer];
    pool.type = kCAGradientLayerRadial;
    pool.frame = in.bounds;
    pool.startPoint = CGPointMake(0.5, 0.46), pool.endPoint = CGPointMake(1.02, 1.12);
    NSMutableArray *colors = [NSMutableArray new], *stops = [NSMutableArray new];
    // As a soft light falls off. Two colours alone would show where it ends.
    for (int i = 0; i <= 8; i++) {
        CGFloat at = i / 8.0, much = pow(cos(at * M_PI_2), 2);
        [colors addObject:CFBridgingRelease(shell_tint_color(_tone, much * _number / 100))], [stops addObject:@(at)];
    }
    pool.colors = colors, pool.locations = stops;
    [in addSublayer:pool];
}

// Red streaks that all fall the same way, or sparkles that come and go in their places. More of it only adds to what is there.
- (void)pour:(uint32_t)level fades:(bool)fades {
    uint32_t many = level == 0 ? 0 : _is == RAIN ? 8 + 7 * level : 5 + 3 * level;
    bool on = many > 0;
    if (on) while (_rains > many) [_sky.sublayers.lastObject removeFromSuperlayer], _rains--;
    while (_rains < many) [_sky addSublayer:_is == RAIN ? [self streak:_rains] : [self sparkle:_rains]], _rains++;
    if (_sky.opacity == (on ? 1 : 0)) { if (!on && !fades) [self dry]; return; }
    CGFloat was = _sky.presentationLayer.opacity;
    [_sky removeAnimationForKey:@"fade"];
    _sky.opacity = on;
    if (!fades) { if (!on) [self dry]; return; }
    __weak ShellFlair *me = self;
    [CATransaction begin];
    [CATransaction setCompletionBlock:^{ [me dryUnlessOn]; }];
    CABasicAnimation *a = [CABasicAnimation animationWithKeyPath:@"opacity"];
    a.fromValue = @(was), a.duration = 1.6;
    [_sky addAnimation:a forKey:@"fade"];
    [CATransaction commit];
}
- (void)dry { _sky.sublayers = nil, _rains = 0; }
- (void)dryUnlessOn { if (_sky.opacity == 0 && ![_sky animationForKey:@"fade"]) [self dry]; }

- (CALayer *)streak:(uint32_t)i {
    // Near ones are longer, brighter and faster.
    CGFloat near = chance(i, 1), h = 26 + 44 * near, w = 1 + 0.6 * near, slant = 0.24;
    CAGradientLayer *streak = [CAGradientLayer layer];
    CGColorRef head = shell_tint_color(_tone, 0.20 + 0.34 * near), tail = shell_tint_color(_tone, 0);
    streak.colors = @[(__bridge id)tail, (__bridge id)head];
    CGColorRelease(head), CGColorRelease(tail);
    streak.bounds = CGRectMake(0, 0, w, h), streak.cornerRadius = w / 2;
    streak.contentsScale = self.scale;
    streak.transform = CATransform3DMakeRotation(atan(slant), 0, 0, 1);
    CGFloat way = _size.height + 2 * h, x = chance(i, 2) * (_size.width + slant * way);
    streak.position = CGPointMake(x, -h);
    CABasicAnimation *falls = [CABasicAnimation animationWithKeyPath:@"position"];
    falls.fromValue = @(CGPointMake(x, -h)), falls.toValue = @(CGPointMake(x - slant * way, _size.height + h));
    CFTimeInterval seconds = way / (300 + 330 * near);
    repeat(streak, falls, seconds, chance(i, 3) * seconds);
    return streak;
}

- (CALayer *)sparkle:(uint32_t)i {
    CGFloat r = 4 + 5 * chance(i, 1);
    CAShapeLayer *star = [CAShapeLayer layer];
    CGPathRef path = star_path(CGPointMake(r, r), r);
    star.path = path;
    CGPathRelease(path);
    star.bounds = CGRectMake(0, 0, 2 * r, 2 * r), star.contentsScale = self.scale;
    star.position = CGPointMake(chance(i, 2) * _size.width, chance(i, 3) * _size.height);
    fill(star, _tone, 0.4), star.opacity = 0;
    CAAnimationGroup *all = [CAAnimationGroup animation];
    all.animations = @[steps(@"opacity", @[@0, @1, @0, @0], @[@0, @0.25, @0.5, @1]), steps(@"transform.scale", @[@0.5, @1, @0.5, @0.5], @[@0, @0.25, @0.5, @1])];
    CFTimeInterval seconds = 4 + 3 * chance(i, 4);
    for (CAAnimation *a in all.animations) a.duration = seconds;
    repeat(star, all, seconds, chance(i, 5) * seconds);
    return star;
}

// Dots on a slanted grid, larger towards the foot, under a slow wave.
- (void)drawHalftone:(CALayer *)in {
    CGFloat w = _size.width, h = _size.height, high = MIN(h * 0.42, 260), step = 7;
    CGMutablePathRef dots = CGPathCreateMutable();
    for (int row = 0; row * step / 2 < high; row++) {
        CGFloat y = h - 4 - row * step / 2;
        for (CGFloat x = row % 2 ? step : step / 2; x < w; x += step) {
            CGFloat top = high * (0.62 + 0.3 * sin(x / w * 5.2 + 0.8)), much = 1 - (h - y) / top, r = much * 2.9;
            if (r > 0.35) CGPathAddEllipseInRect(dots, NULL, CGRectMake(x - r, y - r, 2 * r, 2 * r));
        }
    }
    CAShapeLayer *shape = [self shape:dots];
    fill(shape, _tone, 0.42);
    CAShapeLayer *mask = [self shape:CGPathCreateWithRoundedRect(CGRectInset(in.bounds, 1, 1), MIN(_number, w / 2), MIN(_number, h / 2), NULL)];
    mask.fillColor = NSColor.blackColor.CGColor;
    in.mask = mask;
    shape.shouldRasterize = YES, shape.rasterizationScale = self.scale;
    [in addSublayer:shape];
}

- (void)drawGlow:(CALayer *)in {
    CGRect box = CGRectInset(in.bounds, self.reach + 0.5, self.reach + 0.5);
    if (CGRectIsNull(box)) return;
    CGFloat r = MIN(_number, MIN(CGRectGetWidth(box), CGRectGetHeight(box)) / 2);
    for (int i = 0; i < 2; i++) {
        CAShapeLayer *line = [self shape:CGPathCreateWithRoundedRect(box, r, r, NULL)];
        stroke(line, _tone, 1, 1.1);
        shine(line, _tone, i ? 0.9 : 0.75, i ? 2.2 : 6.5);
        [in addSublayer:line];
    }
}

// Ink that ran past the edge of its block, and a little of it beside that. `_number` is 1 where it glows.
- (void)drawInk:(CALayer *)in {
    CGRect box = CGRectInset(in.bounds, self.reach, self.reach);
    CGFloat w = CGRectGetWidth(box), h = CGRectGetHeight(box), r = MIN(5, h / 2), step = 2.4;
    CGMutablePathRef path = CGPathCreateMutable();
    uint32_t n = 0;
    struct { CGPoint from, along, out; CGFloat length; } sides[] = {
        { { CGRectGetMinX(box) + r, CGRectGetMinY(box) }, { 1, 0 }, { 0, -1 }, w - 2 * r }, { { CGRectGetMaxX(box), CGRectGetMinY(box) + r }, { 0, 1 }, { 1, 0 }, h - 2 * r },
        { { CGRectGetMaxX(box) - r, CGRectGetMaxY(box) }, { -1, 0 }, { 0, 1 }, w - 2 * r }, { { CGRectGetMinX(box), CGRectGetMaxY(box) - r }, { 0, -1 }, { -1, 0 }, h - 2 * r },
    };
    for (int side = 0; side < 4; side++) {
        CGPoint from = sides[side].from, along = sides[side].along, out = sides[side].out;
        for (CGFloat at = 0; at <= sides[side].length; at += step, n++) {
            CGFloat rough = chance(n, 1), far = rough > 0.86 ? 1.2 + 1.6 * chance(n, 2) : 0.9 * rough;
            CGPoint p = CGPointMake(from.x + along.x * at + out.x * far, from.y + along.y * at + out.y * far);
            if (n) CGPathAddLineToPoint(path, NULL, p.x, p.y); else CGPathMoveToPoint(path, NULL, p.x, p.y);
        }
        // The corner, cut a little short.
        CGPoint mid = CGPointMake(from.x + along.x * (sides[side].length + r * 0.72), from.y + along.y * (sides[side].length + r * 0.72));
        CGPathAddLineToPoint(path, NULL, mid.x - out.x * r * 0.24, mid.y - out.y * r * 0.24);
    }
    CGPathCloseSubpath(path);
    CGPathAddRoundedRect(path, NULL, CGRectInset(box, 1.5, 1.5), 4, 4);
    for (uint32_t i = 0; i < 5; i++) {
        CGFloat big = 0.4 + 0.7 * chance(i, 7), x = CGRectGetMinX(box) + w * chance(i, 8), off = 2.6 + 1.8 * chance(i, 9);
        CGFloat y = i % 2 ? CGRectGetMinY(box) - off : CGRectGetMaxY(box) + off;
        CGPathAddEllipseInRect(path, NULL, CGRectMake(x - big, y - big, 2 * big, 2 * big));
    }
    CAShapeLayer *shape = [self shape:path];
    shape.fillRule = kCAFillRuleEvenOdd;
    fill(shape, _tone, 1);
    if (_number > 0) shine(shape, _tone, 0.85, 5);
    [in addSublayer:shape];
}

- (void)drawSweep:(CALayer *)in {
    CAShapeLayer *mask = [self shape:CGPathCreateWithRoundedRect(in.bounds, MIN(_number, _size.width / 2), MIN(_number, _size.height / 2), NULL)];
    mask.fillColor = NSColor.blackColor.CGColor;
    in.mask = mask;
    CGFloat wide = 110;
    CAGradientLayer *light = [CAGradientLayer layer];
    light.frame = CGRectMake(0, 0, wide, _size.height);
    light.startPoint = CGPointMake(0, 0.5), light.endPoint = CGPointMake(1, 0.5);
    light.colors = @[CFBridgingRelease(shell_tint_color(_tone, 0)), CFBridgingRelease(shell_tint_color(_tone, 0.34)), CFBridgingRelease(shell_tint_color(_tone, 0))];
    light.locations = @[@0, @0.97, @1];
    CALayer *line = [CALayer layer];
    line.frame = CGRectMake(wide - 4, 0, 2, _size.height);
    CGColorRef ink = shell_tint_color(_tone, 1);
    line.backgroundColor = ink;
    CGColorRelease(ink);
    [light addSublayer:line];
    light.position = CGPointMake(-wide, _size.height / 2);
    [in addSublayer:_mover = light];
}

// The outlines of the letters, with their middle at 0. Capitals stand a little apart.
static CGPathRef letters(NSString *words, NSString *font, CGFloat size) CF_RETURNS_RETAINED {
    CTFontRef face = CTFontCreateWithName((__bridge CFStringRef)font, size, NULL);
    CGMutablePathRef path = CGPathCreateMutable();
    CGFloat x = 0;
    for (NSUInteger i = 0; i < words.length; i++) {
        unichar letter = [words characterAtIndex:i];
        CGGlyph glyph = 0;
        CGSize step = CGSizeZero;
        if (!CTFontGetGlyphsForCharacters(face, &letter, &glyph, 1)) continue;
        CTFontGetAdvancesForGlyphs(face, kCTFontOrientationHorizontal, &glyph, &step, 1);
        CGAffineTransform at = CGAffineTransformMake(1, 0, 0, -1, x, 0);
        CGPathRef one = CTFontCreatePathForGlyph(face, glyph, &at);
        if (one) CGPathAddPath(path, NULL, one), CGPathRelease(one);
        x += step.width + size * 0.06;
    }
    CFRelease(face);
    CGRect box = CGPathGetPathBoundingBox(path);
    CGAffineTransform middle = CGAffineTransformMakeTranslation(-CGRectGetMidX(box), -CGRectGetMidY(box));
    CGPathRef out = CGPathCreateCopyByTransformingPath(path, &middle);
    CGPathRelease(path);
    return out;
}

- (void)drawStamp:(CALayer *)in {
    Hand hand = (Hand)_number;
    CGPathRef words = letters(hand == PINK ? @"Done!" : @"DONE", hand == PINK ? @"ArialRoundedMTBold" : @"Didot-Bold", hand == PINK ? 17 : 23);
    CGRect box = CGRectInset(CGPathGetPathBoundingBox(words), hand == PINK ? -13 : -10, hand == PINK ? -9 : -7);
    CALayer *stamp = [CALayer layer];
    stamp.position = CGPointMake(MAX(_size.width - CGRectGetWidth(box) / 2 - 22, _size.width / 2), _size.height / 2);
    CGFloat round = hand == PINK ? CGRectGetHeight(box) / 2 : 2;
    CAShapeLayer *block = [CAShapeLayer layer], *text = [CAShapeLayer layer];
    CGPathRef edge = CGPathCreateWithRoundedRect(box, round, round, NULL);
    block.path = edge, text.path = words;
    CGPathRelease(edge), CGPathRelease(words);
    block.contentsScale = text.contentsScale = self.scale;
    if (hand == PAPER) {
        fill(block, CARD, 0.94), stroke(block, _tone, 1, 1.8), fill(text, _tone, 1);
        CAShapeLayer *second = [CAShapeLayer layer];
        CGPathRef inner = CGPathCreateWithRect(CGRectInset(box, 3, 3), NULL);
        second.path = inner, second.fillColor = NULL, second.contentsScale = self.scale;
        CGPathRelease(inner);
        stroke(second, _tone, 1, 0.7);
        [block addSublayer:second];
    } else {
        fill(block, _tone, 1), fill(text, ON_ACCENT, 1);
        CGColorRef ink = shell_tint_color(_tone, 1);
        block.shadowColor = ink, block.shadowOpacity = hand == GLOWS ? 0.8f : 0, block.shadowRadius = 5, block.shadowOffset = CGSizeZero;
        CGColorRelease(ink);
    }
    [stamp addSublayer:block], [stamp addSublayer:text];
    stamp.transform = CATransform3DMakeRotation(-0.13, 0, 0, 1);
    [in addSublayer:_mover = stamp];
}

// board/moments.blood takes them away after 1.4 seconds. Standing still, the light is a line at the foot of the card.
- (void)play {
    if (_is == SWEEP) {
        if (_calm) { _mover.frame = CGRectMake(0, _size.height - 2, _size.width, 2), ((CAGradientLayer *)_mover).locations = @[@0, @0.5, @1]; return; }
        CABasicAnimation *goes = [CABasicAnimation animationWithKeyPath:@"position.x"];
        goes.fromValue = @(-55), goes.toValue = @(_size.width + 60);
        goes.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseInEaseOut];
        return once(_mover, goes, 1);
    }
    if (_calm) return;
    CAAnimationGroup *all = [CAAnimationGroup animation];
    all.animations = @[steps(@"transform.scale", @[@1.7, @0.94, @1, @1], @[@0, @0.11, @0.17, @1]), steps(@"opacity", @[@0, @1, @1, @0], @[@0, @0.09, @0.84, @1])];
    for (CAAnimation *a in all.animations) a.duration = 1.35;
    once(_mover, all, 1.35);
}

// The pink one is as pink by day, where the accent is too dark for it.
static void flesh(CAShapeLayer *shape, Hand hand, uint32_t tone) { if (hand == PINK) shape.fillColor = [NSColor colorWithSRGBRed:1 green:0.56 blue:0.69 alpha:1].CGColor; else fill(shape, tone, 1); }
static NSColor *features(Hand hand) { return hand == PINK ? [NSColor colorWithSRGBRed:0.2 green:0.09 blue:0.2 alpha:1] : [NSColor colorWithCGColor:(__bridge CGColorRef)CFBridgingRelease(shell_tint_color(ON_ACCENT, 1))]; }

// Our own: a drop with a tip that falls to the side, two eyes, a brow that doubts, and feet.
- (void)drawCreature:(CALayer *)in {
    Hand hand = (Hand)_number;
    CGFloat u = MIN(_size.width, _size.height) / 64;
    CGRect box = CGRectMake(12 * u, 7 * u, 40 * u, 49 * u);
    CGMutablePathRef feet = CGPathCreateMutable();
    for (int side = -1; side <= 1; side += 2) CGPathAddRoundedRect(feet, NULL, CGRectMake((32 + side * 8.5 - 5) * u, 52 * u, 10 * u, 7.5 * u), 3.7 * u, 3.7 * u);
    CAShapeLayer *stands = [self shape:feet], *body = [self shape:drop_path(box, 0.16)];
    flesh(stands, hand, _tone), flesh(body, hand, _tone);
    stands.opacity = 0.72f;
    if (hand == GLOWS) shine(body, _tone, 0.75, 7 * u);
    [in addSublayer:stands], [in addSublayer:body];
    // Light from the upper left.
    CGMutablePathRef shines = CGPathCreateMutable();
    CGPathAddArc(shines, NULL, 32 * u, 36 * u, 15 * u, M_PI * 0.98, M_PI * 1.24, false);
    CAShapeLayer *gleam = [self shape:shines];
    gleam.strokeColor = NSColor.whiteColor.CGColor, gleam.lineWidth = 2.6 * u, gleam.lineCap = kCALineCapRound, gleam.opacity = hand == PINK ? 0.75f : 0.45f;
    [in addSublayer:gleam];
    CALayer *face = [CALayer layer];
    face.frame = in.bounds;
    for (int side = -1; side <= 1; side += 2) {
        CGFloat r = (hand == PINK ? 3.4 : 2.7) * u, x = (33 + side * 7) * u, y = 37 * u;
        CAShapeLayer *eye = [CAShapeLayer layer];
        CGPathRef round = CGPathCreateWithEllipseInRect(CGRectMake(0, 0, 2 * r, 2 * r), NULL);
        eye.path = round, eye.contentsScale = self.scale;
        CGPathRelease(round);
        eye.bounds = CGRectMake(0, 0, 2 * r, 2 * r), eye.position = CGPointMake(x, y);
        eye.fillColor = features(hand).CGColor;
        [face addSublayer:eye], [_eyes addObject:eye];
        if (hand != PINK) continue;
        CAShapeLayer *blush = [self shape:CGPathCreateWithEllipseInRect(CGRectMake(x + side * 4.6 * u - 3 * u, y + 4 * u, 6 * u, 3.4 * u), NULL)];
        blush.fillColor = [NSColor colorWithSRGBRed:0.9 green:0.18 blue:0.38 alpha:0.42].CGColor;
        [face addSublayer:blush];
    }
    CGMutablePathRef looks = CGPathCreateMutable();
    if (hand == PINK) CGPathAddArc(looks, NULL, 33 * u, 40.4 * u, 2.6 * u, M_PI * 0.12, M_PI * 0.88, false);
    else CGPathMoveToPoint(looks, NULL, 36.6 * u, 31.4 * u), CGPathAddLineToPoint(looks, NULL, 43.4 * u, 29.4 * u);
    CAShapeLayer *mood = [self shape:looks];
    mood.strokeColor = features(hand).CGColor, mood.lineWidth = 1.7 * u, mood.lineCap = kCALineCapRound;
    [face addSublayer:mood];
    [in addSublayer:_face = face];
    if (hand == PINK) {
        CAShapeLayer *star = [self shape:star_path(CGPointMake(55 * u, 15 * u), 6 * u)];
        fill(star, _tone, 0.9);
        [in addSublayer:star];
    }
}

- (void)blink {
    for (CALayer *eye in _eyes) {
        CAKeyframeAnimation *shuts = steps(@"transform.scale.y", @[@1, @0.08, @1], @[@0, @0.45, @1]);
        shuts.duration = 0.19;
        [eye addAnimation:shuts forKey:@"blink"];
    }
}

- (void)looks:(NSEvent *)e {
    if (e.window != _view.window) return;
    NSPoint at = [_view convertPoint:e.locationInWindow fromView:nil];
    CGFloat dx = at.x - _size.width / 2, dy = at.y - _size.height / 2, far = hypot(dx, dy), most = _size.width * 0.055;
    CGFloat much = far < 260 && far > 1 ? MIN(far / 50, 1) * most / far : 0;
    CATransform3D to = CATransform3DMakeTranslation(round(dx * much * 4) / 4, round(dy * much * 4) / 4, 0);
    if (CATransform3DEqualToTransform(to, _face.transform)) return;
    [CATransaction begin];
    [CATransaction setDisableActions:NO];
    [CATransaction setAnimationDuration:0.16];
    _face.transform = to;
    [CATransaction commit];
}
@end
