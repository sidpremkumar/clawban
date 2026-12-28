// What moves as long as something lasts (kit/moving.blood), as layers that macOS's own window server animates. The app does
// nothing for them, and takes them off while nobody can see the window.
#import "shell.h"

typedef enum { SPINNER, PULSE, COMET, LOADING, SHIMMER, CLAW } Motion;
enum { TONES = MOVING_TONES };
static CGFloat g_tints[TONES][4];
static size_t g_tint_count;
NSString *const SHELL_TINTED = @"ShellTinted";

// Linear red, green, blue and alpha of each kit.Tone, whenever the theme changes.
void shell_tints(const float *parts, size_t count) {
    g_tint_count = MIN(count / 4, (size_t)TONES);
    for (size_t i = 0; i < g_tint_count * 4; i++) g_tints[i / 4][i % 4] = parts[i];
    [NSNotificationCenter.defaultCenter postNotificationName:SHELL_TINTED object:nil];
}

void shell_tint(uint32_t tone, CGFloat part[4]) {
    memset(part, 0, 4 * sizeof *part);
    if (tone < g_tint_count) memcpy(part, g_tints[tone], 4 * sizeof *part);
}

CGColorRef shell_tint_color(uint32_t tone, CGFloat alpha) {
    static CGColorSpaceRef linear;
    if (!linear) linear = CGColorSpaceCreateWithName(kCGColorSpaceLinearSRGB);
    CGFloat part[4];
    shell_tint(tone, part);
    part[3] *= alpha;
    return CGColorCreate(linear, part);
}

// A sweeping band: how wide it is beside what it crosses, how strong its middle, and how long one crossing takes.
static const struct { CGFloat part, peak; CFTimeInterval seconds; } BANDS[] = { [LOADING] = { 0.35, 1, 1.2 }, [SHIMMER] = { 0.6, 0.09, 1.4 } };

@implementation ShellMoving {
    Motion _motion;
    ShellFlair *_flair; // It draws the rest of them.
    uint32_t _tone;
    CALayer *_mover;
    CALayer *_other; // The claw's left arm. `_mover` is its right one.
    NSSize _size;
    CGFloat _radius;
    bool _drawn, _stopped;
}

+ (ShellMoving *)forSlot:(uint32_t)slot {
    uint32_t motion = (slot - MOVING_SLOTS) / TONES;
    Class class = motion == AVATAR ? ShellAvatar.class : motion == CREW ? ShellCrew.class : motion == MEDALLION || motion == MEDALLION_WORKS ? ShellMedallion.class : motion == FORGE || motion == FORGE_LIVE ? ShellForge.class : motion >= WAVE_LISTENS && motion <= WAVE_LANDS ? ShellWave.class : ShellMoving.class;
    return [[class alloc] initWithSlot:slot];
}
- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithFrame:NSZeroRect];
    _motion = (slot - MOVING_SLOTS) / TONES;
    _tone = slot % TONES;
    if (_motion >= FLAIR_MOTIONS && _motion < AVATAR) _flair = [[ShellFlair alloc] initWithMotion:_motion tone:_tone in:self];
    self.wantsLayer = YES;
    self.accessibilityElement = NO;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(redraw) name:SHELL_TINTED object:nil];
    [NSWorkspace.sharedWorkspace.notificationCenter addObserver:self selector:@selector(redraw)
        name:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil];
    return self;
}
- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
    [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:self];
}
- (BOOL)isFlipped { return YES; }
- (CGFloat)reach { return _flair ? _flair.reach : _motion == PULSE ? 5 : 0; }
- (void)viewDidChangeBackingProperties { [super viewDidChangeBackingProperties]; [self redraw]; }
- (void)redraw { _drawn = false; [self drawWithRadius:_radius]; }

- (void)drawWithRadius:(CGFloat)radius {
    NSSize size = self.bounds.size;
    if (_drawn && radius == _radius && NSEqualSizes(size, _size)) return;
    bool fresh = !_drawn;
    _drawn = true, _radius = radius, _size = size;
    if (_flair) {
        if (MIN(size.width, size.height) <= 2 * self.reach) { self.layer.sublayers = nil; return; }
        [_flair run:!_stopped calm:NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion];
        return [_flair draw:size number:radius fresh:fresh];
    }
    self.layer.sublayers = nil;
    self.layer.mask = nil;
    _mover = _other = nil;
    if (MIN(size.width, size.height) <= 2 * self.reach) return;
    switch (_motion) {
        case SPINNER: [self drawSpinner]; break;
        case PULSE: [self drawPulse]; break;
        case COMET: [self drawComet]; break;
        case LOADING: case SHIMMER: [self drawBand]; break;
        case CLAW: [self drawClaw]; break;
    }
    _mover.contentsScale = self.window.backingScaleFactor ?: 2;
    [self start];
}

- (CAShapeLayer *)shape:(CGPathRef)path {
    CAShapeLayer *shape = [CAShapeLayer layer];
    shape.frame = self.layer.bounds;
    shape.path = path;
    shape.fillColor = NULL;
    shape.contentsScale = self.window.backingScaleFactor ?: 2;
    return shape;
}

- (void)drawSpinner {
    CGFloat line = 1.5, w = _size.width, h = _size.height;
    CGMutablePathRef arc = CGPathCreateMutable();
    CGPathAddArc(arc, NULL, w / 2, h / 2, MAX(MIN(w, h) - line, 0) / 2, 0.12 * 2 * M_PI, 0.78 * 2 * M_PI, false);
    CAShapeLayer *shape = [self shape:arc];
    CGPathRelease(arc);
    CGColorRef ink = shell_tint_color(_tone, 1);
    shape.strokeColor = ink;
    CGColorRelease(ink);
    shape.lineWidth = line;
    shape.lineCap = kCALineCapRound;
    [self.layer addSublayer:_mover = shape];
}

- (void)drawPulse {
    CGRect dot = CGRectInset(self.layer.bounds, self.reach, self.reach);
    CGPathRef round = CGPathCreateWithEllipseInRect(dot, NULL);
    CGColorRef ink = shell_tint_color(_tone, 1), pale = shell_tint_color(_tone, 0.28);
    CAShapeLayer *ring = [self shape:round], *still = [self shape:round];
    ring.fillColor = pale;
    still.fillColor = ink;
    CGPathRelease(round);
    CGColorRelease(ink);
    CGColorRelease(pale);
    [self.layer addSublayer:_mover = ring];
    [self.layer addSublayer:still];
}

- (CAGradientLayer *)gradient:(CGRect)frame alphas:(const CGFloat *)alphas stops:(NSArray<NSNumber *> *)stops {
    CAGradientLayer *light = [CAGradientLayer layer];
    NSMutableArray *colors = [NSMutableArray new];
    for (NSUInteger i = 0; i < stops.count; i++) [colors addObject:CFBridgingRelease(shell_tint_color(_tone, alphas[i]))];
    light.frame = frame;
    light.colors = colors;
    light.locations = stops;
    return light;
}

// A round gradient, turning behind a mask that leaves only the card's edge.
- (void)drawComet {
    CGRect all = self.layer.bounds;
    CGFloat edge = 1.6, side = hypot(_size.width, _size.height), inner = MAX(_radius - edge, 0);
    CAGradientLayer *light = [self gradient:CGRectMake((_size.width - side) / 2, (_size.height - side) / 2, side, side)
        alphas:(CGFloat[]){ 0.28, 0.28, 1, 0.28 } stops:@[@0, @0.62, @0.92, @1]];
    light.type = kCAGradientLayerConic;
    light.startPoint = CGPointMake(0.5, 0.5);
    light.endPoint = CGPointMake(0.5, 0);
    CGMutablePathRef ring = CGPathCreateMutable();
    CGPathAddRoundedRect(ring, NULL, all, MIN(_radius, CGRectGetWidth(all) / 2), MIN(_radius, CGRectGetHeight(all) / 2));
    CGRect hole = CGRectInset(all, edge, edge);
    if (!CGRectIsNull(hole)) CGPathAddRoundedRect(ring, NULL, hole, MIN(inner, CGRectGetWidth(hole) / 2), MIN(inner, CGRectGetHeight(hole) / 2));
    CAShapeLayer *mask = [self shape:ring];
    CGPathRelease(ring);
    mask.fillColor = NSColor.blackColor.CGColor;
    mask.fillRule = kCAFillRuleEvenOdd;
    self.layer.mask = mask;
    [self.layer addSublayer:_mover = light];
}

// The claw of board/claw.blood, in the same box of 24, closed. Its arms turn about their shoulders.
- (void)drawClaw {
    CGFloat u = _size.width / 24;
    CGColorRef ink = shell_tint_color(_tone, 1);
    CGMutablePathRef head = CGPathCreateMutable();
    CGPathAddRect(head, NULL, CGRectMake(10.9 * u, 0, 2.2 * u, 4 * u));
    CGPathAddRoundedRect(head, NULL, CGRectMake(7.5 * u, 3 * u, 9 * u, 6.4 * u), 2.6 * u, 2.6 * u);
    CAShapeLayer *top = [self shape:head];
    CGPathRelease(head);
    top.fillColor = ink;
    [self.layer addSublayer:top];
    for (int side = -1; side <= 1; side += 2) {
        CGFloat x = (12 + side * 3) * u, y = 9 * u;
        CGMutablePathRef path = CGPathCreateMutable();
        CGPathMoveToPoint(path, NULL, x, y);
        CGPathAddLineToPoint(path, NULL, x + side * 4.2 * u, y + 4.6 * u);
        CGPathAddLineToPoint(path, NULL, x + side * 0.6 * u, y + 12 * u);
        CAShapeLayer *arm = [self shape:path];
        CGPathRelease(path);
        arm.strokeColor = ink;
        arm.lineWidth = 2.6 * u;
        arm.lineCap = kCALineCapRound;
        arm.lineJoin = kCALineJoinRound;
        arm.anchorPoint = CGPointMake(x / _size.width, y / _size.height);
        arm.frame = self.layer.bounds;
        [self.layer addSublayer:arm];
        if (side < 0) _other = arm; else _mover = arm;
    }
    CGColorRelease(ink);
}

- (void)drawBand {
    CAGradientLayer *light = [self gradient:CGRectMake(0, 0, _size.width * BANDS[_motion].part, _size.height)
        alphas:(CGFloat[]){ 0, BANDS[_motion].peak, 0 } stops:@[@0, @0.5, @1]];
    light.startPoint = CGPointMake(0, 0.5);
    light.endPoint = CGPointMake(1, 0.5);
    CGPathRef round = CGPathCreateWithRoundedRect(self.layer.bounds, MIN(_radius, _size.width / 2), MIN(_radius, _size.height / 2), NULL);
    CAShapeLayer *mask = [self shape:round];
    CGPathRelease(round);
    mask.fillColor = NSColor.blackColor.CGColor;
    self.layer.mask = mask;
    light.position = CGPointMake(-CGRectGetWidth(light.bounds) / 2, _size.height / 2);
    [self.layer addSublayer:_mover = light];
}

- (void)run:(bool)run {
    if (run != _stopped) return;
    _stopped = !run;
    if (_flair) return [_flair run:run calm:NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion];
    if (run) [self start]; else [_mover removeAllAnimations], [_other removeAllAnimations];
}

static CABasicAnimation *change(NSString *key, double from, double to) {
    CABasicAnimation *a = [CABasicAnimation animationWithKeyPath:key];
    a.fromValue = @(from);
    a.toValue = @(to);
    return a;
}

- (void)start {
    bool calm = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    // Without its motion a spinner or a band would read as stuck. The others say as much standing still.
    if (!_mover || _stopped || (calm && (_motion == PULSE || _motion == COMET || _motion == CLAW))) return;
    CAAnimationGroup *all = [CAAnimationGroup animation];
    switch (_motion) {
        case SPINNER: all.duration = 0.9, all.animations = @[change(@"transform.rotation.z", 0, 2 * M_PI)]; break;
        case COMET: all.duration = 2.4, all.animations = @[change(@"transform.rotation.z", 0, 2 * M_PI)]; break;
        case PULSE: {
            CGFloat grown = (_size.width - 2 * self.reach + 8.4) / (_size.width - 2 * self.reach);
            all.duration = 1.2, all.animations = @[change(@"transform.scale", 1, grown), change(@"opacity", 1, 0)];
            all.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseOut];
            break;
        }
        case LOADING: case SHIMMER: {
            CGFloat half = CGRectGetWidth(_mover.bounds) / 2;
            all.duration = BANDS[_motion].seconds, all.animations = @[change(@"position.x", -half, _size.width + half)];
            break;
        }
        // To 0.42 to the side and back, as SPREAD in board/claw.blood.
        case CLAW: all.duration = 0.75, all.animations = @[change(@"transform.rotation.z", 0, -0.42)]; break;
    }
    for (CAAnimation *a in all.animations) a.duration = all.duration;
    // From one moment for all, so that they move in step and a view can take another's place unnoticed.
    all.beginTime = 1;
    all.repeatCount = HUGE_VALF;
    all.removedOnCompletion = NO;
    all.preferredFrameRateRange = CAFrameRateRangeMake(30, 30, 30);
    if (_motion == CLAW) {
        all.autoreverses = YES;
        all.animations[0].timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseInEaseOut];
        CAAnimationGroup *left = [all copy];
        left.animations = @[change(@"transform.rotation.z", 0, 0.42)];
        left.animations[0].duration = all.duration;
        left.animations[0].timingFunction = all.animations[0].timingFunction;
        [_other addAnimation:left forKey:@"move"];
    }
    [_mover addAnimation:all forKey:@"move"];
}
@end
