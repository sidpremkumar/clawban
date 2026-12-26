// The tab of the Time Strip's playhead (screens/workshop/timestrip.blood). Blood's frame places it, so it is as exact as the line under it;
// macOS's window server only lifts and seats it, and nothing runs at rest.
#import "shell.h"

static const CFTimeInterval LIFTS = 0.075, SEATS = 0.105;
static const CGFloat UP = 3, ROOM = 20, ROUND = 5, UNDER = 4;

@interface ShellTab : ShellMoving
- (void)say:(NSString *)text up:(bool)up;
- (void)tonesOfFace:(uint32_t)face edge:(uint32_t)edge words:(uint32_t)words;
@end

@implementation ShellTab {
    CALayer *_card, *_face, *_bevel;
    CAGradientLayer *_shade;
    CATextLayer *_words;
    uint32_t _faceTone, _edgeTone, _wordsTone;
    bool _up;
    // Where it was seen when it was let go, and until when the frame that seats it is awaited.
    CGFloat _from;
    CFTimeInterval _until;
}

- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithSlot:slot];
    _card = [CALayer layer], _face = [CALayer layer], _bevel = [CALayer layer], _shade = [CAGradientLayer layer], _words = [CATextLayer layer];
    _face.cornerRadius = ROUND, _face.borderWidth = 1;
    _face.name = @"face", _bevel.name = @"bevel", _shade.name = @"shade";
    _shade.cornerRadius = ROUND, _shade.maskedCorners = kCALayerMinXMaxYCorner | kCALayerMaxXMaxYCorner;
    _bevel.opacity = _shade.opacity = 0;
    _words.alignmentMode = kCAAlignmentCenter, _words.truncationMode = kCATruncationEnd;
    _words.font = (__bridge CFTypeRef)[NSFont monospacedDigitSystemFontOfSize:11 weight:NSFontWeightMedium], _words.fontSize = 11;
    for (CALayer *one in @[_shade, _face, _bevel, _words]) [_card addSublayer:one];
    [self.layer addSublayer:_card];
    [self redraw];
    return self;
}
// So far it slides, rises and throws its shade past the place that the frame has for it.
- (CGFloat)reach { return ROOM; }
- (void)viewDidChangeEffectiveAppearance { [super viewDidChangeEffectiveAppearance]; [self redraw]; }

- (bool)dark { return [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua]; }

static CGColorRef tinted(uint32_t tone) CF_RETURNS_RETAINED {
    static CGColorSpaceRef linear;
    if (!linear) linear = CGColorSpaceCreateWithName(kCGColorSpaceLinearSRGB);
    CGFloat part[4];
    shell_tint(tone, part);
    return CGColorCreate(linear, part);
}

- (void)tonesOfFace:(uint32_t)face edge:(uint32_t)edge words:(uint32_t)words {
    if (face == _faceTone && edge == _edgeTone && words == _wordsTone) return;
    _faceTone = face, _edgeTone = edge, _wordsTone = words;
    [self redraw];
}

// Also when the theme changes (moving.m).
- (void)redraw {
    if (!_card) return;
    bool dark = self.dark;
    [CATransaction begin], [CATransaction setDisableActions:YES];
    CGColorRef face = tinted(_faceTone), edge = tinted(_edgeTone), said = tinted(_wordsTone);
    _face.backgroundColor = face, _face.borderColor = edge, _words.foregroundColor = said;
    CGColorRelease(face), CGColorRelease(edge), CGColorRelease(said);
    _bevel.backgroundColor = [NSColor colorWithWhite:1 alpha:0.9].CGColor;
    NSColor *graphite = [NSColor colorWithSRGBRed:0.2 green:0.22 blue:0.26 alpha:0.42];
    _shade.colors = @[(id)graphite.CGColor, (id)[graphite colorWithAlphaComponent:0].CGColor];
    _words.contentsScale = self.window.backingScaleFactor ?: 2;
    _bevel.opacity = _up && dark, _shade.opacity = _up && !dark;
    [CATransaction commit];
}

static double shift(CALayer *layer, NSString *key) { return [[(layer.presentationLayer ?: layer) valueForKeyPath:key] doubleValue]; }

// It has its last value at once, and is seen on its way there from where it is seen now.
static void go(CALayer *layer, NSString *key, NSString *name, double was, double to, CFTimeInterval seconds) {
    [layer removeAnimationForKey:name];
    [layer setValue:@(to) forKeyPath:key];
    if (was == to || seconds <= 0) return;
    CABasicAnimation *a = [CABasicAnimation animationWithKeyPath:key];
    a.fromValue = @(was), a.toValue = @(to), a.duration = seconds;
    a.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseOut];
    a.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
    // One that was turned round ends too, and must leave the one that took its place.
    static uint64_t many;
    NSNumber *nth = @(++many);
    [a setValue:nth forKey:@"nth"];
    // Without a block that waits for it, Core Animation can leave one that has ended on its layer.
    __weak CALayer *mine = layer;
    [CATransaction begin];
    CATransaction.completionBlock = ^{ if ([[[mine animationForKey:name] valueForKey:@"nth"] isEqual:nth]) [mine removeAnimationForKey:name]; };
    [layer addAnimation:a forKey:name];
    [CATransaction commit];
}

- (CGFloat)at { return NSMinX(self.superview.frame) + NSMinX(self.frame); }

- (void)say:(NSString *)text up:(bool)up {
    [CATransaction begin], [CATransaction setDisableActions:YES];
    if (![_words.string isEqual:text]) _words.string = text;
    if (up != _up) {
        bool dark = self.dark;
        CFTimeInterval seconds = NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion ? 0 : up ? LIFTS : SEATS;
        _from = self.at + shift(_card, @"transform.translation.x"), _until = up || seconds == 0 ? 0 : CACurrentMediaTime() + seconds;
        _up = up;
        // From here on it is at the pointer.
        if (up) [_card removeAnimationForKey:@"slide"];
        go(_card, @"transform.translation.y", @"lift", shift(_card, @"transform.translation.y"), up ? -UP : 0, seconds);
        go(_bevel, @"opacity", @"lift", shift(_bevel, @"opacity"), up && dark, seconds);
        go(_shade, @"opacity", @"lift", shift(_shade, @"opacity"), up && !dark, seconds);
    }
    [CATransaction commit];
}

// After each frame that places it, in the same transaction.
- (void)drawWithRadius:(CGFloat)radius {
    (void)radius;
    CGRect place = CGRectInset(self.bounds, ROOM, ROOM);
    if (CGRectIsNull(place) || !_card) return;
    CGFloat wide = CGRectGetWidth(place), high = CGRectGetHeight(place), line = ceil(_words.fontSize * 1.25);
    // Not its frame, which a layer that is moved by its transform doesn't have.
    _card.bounds = CGRectMake(0, 0, wide, high), _card.position = CGPointMake(CGRectGetMidX(place), CGRectGetMidY(place));
    _face.frame = _card.bounds;
    _bevel.frame = CGRectMake(ROUND, 0, MAX(0, wide - 2 * ROUND), 1);
    _shade.frame = CGRectMake(1, high - ROUND, MAX(0, wide - 2), ROUND + UNDER);
    _shade.locations = @[@(ROUND / (ROUND + UNDER)), @1];
    _words.frame = CGRectMake(3, floor((high - line) / 2), MAX(0, wide - 6), line);
    if (_until == 0) return;
    // A start that is farther away is no place to slide to: it is there at once.
    CGFloat far = _from - self.at;
    if (CACurrentMediaTime() < _until && fabs(far) <= ROOM) go(_card, @"transform.translation.x", @"slide", far, 0, SEATS);
    _until = 0;
}
@end

// What the tab in that slot says, and whether the user holds it up. The next frame places it.
void shell_playhead(uint64_t host, uint32_t slot, const uint8_t *text, size_t len, uint64_t up, uint32_t face, uint32_t edge, uint32_t words) {
    static ShellTab *tab;
    if (!tab) tab = [[ShellTab alloc] initWithSlot:MOVING_SLOTS];
    shell_slot_put(host, slot, tab);
    [tab tonesOfFace:face edge:edge words:words];
    [tab say:[[NSString alloc] initWithBytes:text length:len encoding:NSUTF8StringEncoding] ?: @"" up:up != 0];
}
