// Native views in slots of a Blood window. The loop calls shell_slots_place between laying a frame out and showing it, and
// Blood puts both in one transaction, so a view never trails what is drawn around it.
#import "shell.h"

// How long the running app takes to grow to the whole window, and to go back to its place on the page.
static const CFTimeInterval GROWS = 0.21, SETTLES = 0.155;
static NSString *const FLY = @"fly";
// How long a page takes to come out from beneath the one beside it, and how wide the shadow on it is at first and at last.
static const CFTimeInterval UNCOVERS = 0.175;
static const CGFloat SHADE = 4, HAIRLINE = 1;
enum { FROM_LEFT = 1, FROM_RIGHT = 2 };

// Lies under a box while that flies: the shadow it throws on the page and, in the dark, the light on its upper edge.
@interface ShellLift : NSView
@end
@implementation ShellLift
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
@end

// Lies on a page that comes out from beneath the one beside it, at that edge: the shadow which that one throws on it.
@interface ShellSeam : ShellLift
@property bool right;
@end
@implementation ShellSeam
@end

// Cuts its view off where the slot's surroundings do, such as a scrolling list's edge.
@interface ShellSlot : NSView
@property uint32_t slot;
// Where its view goes in it.
@property NSRect inner;
// Whether a dialog or the like lies over it: then it gets no clicks, keys or VoiceOver.
@property bool under;
// The piece of it that Blood draws something over.
@property (nonatomic) NSRect cut;
// What had the keyboard in it as that came, and gets it back.
@property (weak) NSResponder *waits;
// How long the way to its next place takes, 0 to be there at once, and what lies under it on that way.
@property CFTimeInterval flight;
@property ShellLift *lift;
// The edge that its page comes out from in the next frame that has it, and what lies at that edge meanwhile.
@property uint64_t edge;
@property ShellSeam *seam;
- (void)land;
- (void)uncovered;
// Whether it is the drop zone of the dialog in front.
@property bool lifted;
@end
@implementation ShellSlot
- (BOOL)isFlipped { return YES; }
// Blood gets the clicks on whatever here doesn't want them.
- (NSView *)hitTest:(NSPoint)point {
    bool blood = self.under || NSPointInRect([self convertPoint:point fromView:self.superview], self.cut);
    NSView *hit = blood ? nil : [super hitTest:point];
    // The app is to be where it is seen as it gets a click or the wheel.
    NSEventMask does = NSEventMaskLeftMouseDown | NSEventMaskRightMouseDown | NSEventMaskOtherMouseDown | NSEventMaskScrollWheel | NSEventMaskMagnify;
    if (hit && (self.lift || self.seam) && (does & NSEventMaskFromType(NSApp.currentEvent.type))) [self land];
    return hit == self || [hit isKindOfClass:ShellMoving.class] ? nil : hit;
}
- (void)setCut:(NSRect)cut {
    _cut = cut;
    CAShapeLayer *mask = NSIsEmptyRect(cut) ? nil : [CAShapeLayer layer];
    NSBezierPath *path = [NSBezierPath bezierPathWithRect:self.bounds];
    [path appendBezierPathWithRect:cut];
    mask.frame = self.bounds, mask.path = path.CGPath, mask.fillRule = kCAFillRuleEvenOdd;
    self.layer.mask = mask;
}
// Ends its flight, if it is on one: it is at the end of it already, and only looked as if it weren't.
- (void)land {
    [self uncovered];
    if (!self.lift) return;
    [self.layer removeAnimationForKey:FLY];
    [self.subviews.firstObject.layer removeAnimationForKey:FLY];
    [self.lift removeFromSuperview];
    self.lift = nil;
    self.layer.backgroundColor = NULL;
}
// All of its page shows.
- (void)uncovered {
    if (!self.seam) return;
    self.subviews.firstObject.layer.mask = nil;
    [self.seam removeFromSuperview];
    self.seam = nil;
}
- (NSArray *)accessibilityChildren { return self.under ? @[] : [super accessibilityChildren]; }
@end

static ShellSlot *slot_in(NSView *view) { return [view isKindOfClass:ShellSlot.class] ? (ShellSlot *)view : nil; }
// The slot that the view lies in, however deep.
static ShellSlot *slot_of(NSView *view) {
    while (view && !slot_in(view)) view = view.superview;
    return slot_in(view);
}
bool shell_slot_covered(NSView *view) { return slot_of(view).under; }
bool shell_slot_takes(NSView *view, NSPoint at) {
    ShellSlot *box = slot_of(view);
    return view.window && !view.hiddenOrHasHiddenAncestor && !box.under && !NSPointInRect([box convertPoint:at fromView:nil], box.cut);
}

// Holds the slots in dialogs, popovers and the like. Blood draws those in a view of its own, which a frame puts above all others
// in the window; this one is drawn above that by its layer's place, and `shell_slots_raise` has it asked first for clicks.
// It has no size, and what is in it lies past its edge: Blood keeps keys from a view that a dialog covers all of, and never
// counts one without a size as covered.
@interface ShellFront : NSView
@end
@implementation ShellFront
- (BOOL)isFlipped { return YES; }
- (NSView *)hitTest:(NSPoint)point {
    NSPoint at = [self convertPoint:point fromView:self.superview];
    for (NSView *view in self.subviews.reverseObjectEnumerator) {
        NSView *hit = [view hitTest:at];
        if (hit) return hit;
    }
    return nil;
}
@end

static NSView *front(NSView *content) {
    for (NSView *view in content.subviews) if ([view isKindOfClass:ShellFront.class]) return view;
    return nil;
}

static NSView *add_front(NSView *content) {
    NSView *view = [[ShellFront alloc] initWithFrame:NSZeroRect];
    view.wantsLayer = YES;
    view.clipsToBounds = NO;
    view.layer.zPosition = 1;
    [content addSubview:view];
    return view;
}

// Before each event: moves what a frame put above the front view under it again, in the same order.
void shell_slots_raise(NSWindow *window) {
    NSView *content = window.contentView, *over = front(content);
    while (over && content.subviews.lastObject != over) [content addSubview:content.subviews[[content.subviews indexOfObject:over] + 1] positioned:NSWindowBelow relativeTo:over];
}

static NSArray<ShellSlot *> *boxes(NSView *content) {
    NSMutableArray<ShellSlot *> *all = [NSMutableArray new];
    for (NSView *view in content.subviews) if (slot_in(view)) [all addObject:slot_in(view)];
    for (NSView *view in front(content).subviews) if (slot_in(view)) [all addObject:slot_in(view)];
    return all;
}

static ShellSlot *find(NSView *content, uint32_t slot) {
    for (ShellSlot *box in boxes(content)) if (box.slot == slot) return box;
    return nil;
}

static ShellSlot *add(NSView *content, uint32_t slot) {
    ShellSlot *box = [[ShellSlot alloc] initWithFrame:NSZeroRect];
    box.slot = slot;
    box.wantsLayer = YES;
    box.layer.masksToBounds = YES;
    box.hidden = YES;
    box.accessibilityElement = NO;
    // Straight under the view of Blood's own, over what already lies there. The ground is the first of them.
    NSView *blood = nil;
    if (slot >= MOVING_SLOTS && shell_flair_under((slot - MOVING_SLOTS) / MOVING_TONES)) for (NSView *view in content.subviews)
        if ([view.className hasPrefix:@"Ui"]) { blood = view; break; }
    if (blood) [content addSubview:box positioned:NSWindowBelow relativeTo:blood]; else [content addSubview:box];
    return box;
}

// Apart from the next function, so that a test can do it without a window.
void shell_slot_fill(NSView *content, uint32_t slot, NSView *view) {
    ShellSlot *box = find(content, slot);
    if (!content || slot >= MOVING_SLOTS || (box && view.superview == box)) return;
    [box land];
    for (NSView *old in box.subviews.copy) [old removeFromSuperview];
    if (!view) return;
    // A slot that is on screen already has its box in place, so the view shows without another frame.
    if (!box) box = add(content, slot);
    view.autoresizingMask = NSViewNotSizable;
    view.frame = box.inner;
    [box addSubview:view];
}

void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) { shell_slot_fill(shell_window(host).contentView, slot, view); }

static void move(NSView *view, NSRect to) { if (!NSEqualRects(view.frame, to)) view.frame = to; }

static bool has_keys(ShellSlot *box) {
    NSResponder *who = box.window.firstResponder;
    return [who isKindOfClass:NSView.class] && [(NSView *)who isDescendantOf:box];
}

bool shell_slot_typed(NSWindow *window) {
    for (ShellSlot *box in boxes(window.contentView)) if (has_keys(box)) return true;
    return false;
}

// Before a box is hidden, as AppKit would then give the keyboard to whichever view comes next.
static void give_up_keys(ShellSlot *box) {
    if (!has_keys(box)) return;
    if (box.under) box.waits = box.window.firstResponder;
    shell_keys_to_blood(box.window);
}

// Where a layer is seen right now, which on a flight isn't where it is.
typedef struct { CGPoint at; CGSize size; float shadow; } Seen;
static Seen seen(CALayer *layer) {
    CALayer *now = layer.presentationLayer ?: layer;
    return (Seen){ now.position, now.bounds.size, now.shadowOpacity };
}

static void fly(CALayer *layer, CFTimeInterval seconds, NSArray<CAAnimation *> *parts) {
    CAAnimationGroup *all = [CAAnimationGroup animation];
    all.animations = parts, all.duration = seconds;
    all.timingFunction = [CAMediaTimingFunction functionWithControlPoints:0.2f :0.8f :0.3f :1];
    // Every frame that the display has: it is short, and the whole window moves.
    all.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
    [layer addAnimation:all forKey:FLY];
}
static CABasicAnimation *from(NSString *key, id value) {
    CABasicAnimation *part = [CABasicAnimation animationWithKeyPath:key];
    part.fromValue = value;
    return part;
}
// From what there is to `most` on the way, and to nothing where it lands.
static CAKeyframeAnimation *swells(NSString *key, float now, float most) {
    CAKeyframeAnimation *part = [CAKeyframeAnimation animationWithKeyPath:key];
    part.values = @[@(now), @(most), @0], part.keyTimes = @[@0, @0.4, @1];
    return part;
}

// Has a box that is in its new place look as if it came there from `was`, and its view from `inner`. macOS's window server moves it, and
// Blood draws nothing for it. The view keeps its size on the way, so what shows of a larger box beside it has the page's own colour.
static void take_off(ShellSlot *box, Seen was, Seen inner, CFTimeInterval seconds) {
    NSView *view = box.subviews.firstObject;
    bool dark = [[box.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
    Seen shade = box.lift ? seen(box.lift.layer) : (Seen){ 0 };
    float rim = box.lift.layer.sublayers.firstObject.presentationLayer.opacity;
    // A new one each time, so that the end of a flight that was turned round finds itself gone.
    [box land];
    ShellLift *lift = box.lift = [[ShellLift alloc] initWithFrame:box.frame];
    lift.wantsLayer = YES, lift.accessibilityElement = NO;
    [box.superview addSubview:lift positioned:NSWindowBelow relativeTo:box];
    CALayer *under = lift.layer, *edge = [CALayer layer];
    under.masksToBounds = NO;
    under.shadowColor = [NSColor colorWithSRGBRed:0.09 green:0.1 blue:0.12 alpha:1].CGColor;
    if (dark) under.shadowColor = NSColor.blackColor.CGColor;
    under.shadowRadius = 9, under.shadowOpacity = 0;
    under.shadowOffset = CGSizeMake(0, under.contentsAreFlipped ? 3 : -3);
    CGPathRef small = CGPathCreateWithRect((CGRect){ .size = was.size }, NULL), large = CGPathCreateWithRect(under.bounds, NULL);
    under.shadowPath = large;
    edge.anchorPoint = CGPointZero, edge.bounds = CGRectMake(0, 0, NSWidth(lift.bounds), 1), edge.position = CGPointMake(0, -1);
    edge.backgroundColor = [NSColor colorWithSRGBRed:0.8 green:0.83 blue:0.87 alpha:1].CGColor, edge.opacity = 0;
    if (dark) [under addSublayer:edge];
    if ([view respondsToSelector:@selector(underPageBackgroundColor)]) box.layer.backgroundColor = ((WKWebView *)view).underPageBackgroundColor.CGColor;
    __weak ShellSlot *weak = box;
    __weak ShellLift *mine = lift;
    [CATransaction begin];
    CATransaction.completionBlock = ^{ if (mine && weak.lift == mine) [weak land]; };
    CABasicAnimation *at = from(@"position", @(was.at)), *size = from(@"bounds.size", @(was.size));
    fly(box.layer, seconds, @[at, size]);
    fly(view.layer, seconds, @[from(@"position", @(inner.at))]);
    fly(under, seconds, @[at, size, from(@"shadowPath", (__bridge id)small), swells(@"shadowOpacity", shade.shadow, dark ? 0.6f : 0.3f)]);
    fly(edge, seconds, @[from(@"bounds.size.width", @(was.size.width)), swells(@"opacity", rim, 0.45f)]);
    [CATransaction commit];
    CGPathRelease(small), CGPathRelease(large);
}

void shell_slot_fly(uint64_t host, uint32_t slot, uint64_t grows) { find(shell_window(host).contentView, slot).flight = grows ? GROWS : SETTLES; }

// Has the mask and the shadow of a page that comes out where the page is now. Both animations end at whatever these are.
static void fit_seam(ShellSlot *box) {
    ShellSeam *seam = box.seam;
    if (!seam) return;
    NSRect page = box.subviews.firstObject.frame;
    CALayer *mask = box.subviews.firstObject.layer.mask, *shade = seam.layer.sublayers.firstObject;
    mask.bounds = CGRectMake(0, 0, NSWidth(page), NSHeight(page)), mask.position = CGPointMake(seam.right ? NSWidth(page) : 0, 0);
    seam.frame = NSMakeRect(seam.right ? NSMaxX(page) - SHADE : NSMinX(page), NSMinY(page), SHADE, NSHeight(page));
    shade.bounds = CGRectMake(0, 0, HAIRLINE, NSHeight(page)), shade.position = CGPointMake(seam.right ? SHADE : 0, 0);
}

// Has the page look as if it came out from beneath what lies at that edge of it. The page has its place and size at once and stays flat;
// what Blood draws under it shows until then, and Blood draws nothing for it.
static void uncover(ShellSlot *box, uint64_t edge) {
    NSView *view = box.subviews.firstObject;
    [box uncovered];
    if (!view || !edge || box.window.inLiveResize || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) return;
    bool dark = [[box.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
    ShellSeam *seam = box.seam = [[ShellSeam alloc] initWithFrame:NSZeroRect];
    seam.right = edge == FROM_RIGHT, seam.wantsLayer = YES, seam.accessibilityElement = NO;
    [box addSubview:seam];
    CALayer *mask = [CALayer layer];
    CAGradientLayer *shade = [CAGradientLayer layer];
    mask.backgroundColor = NSColor.blackColor.CGColor;
    mask.anchorPoint = shade.anchorPoint = CGPointMake(seam.right, 0);
    // A pale rim in the dark, where a shadow wouldn't show, and a cool gray in light.
    NSColor *tone = dark ? [NSColor colorWithSRGBRed:0.8 green:0.83 blue:0.87 alpha:0.6] : [NSColor colorWithSRGBRed:0.35 green:0.4 blue:0.48 alpha:0.6];
    shade.colors = @[(id)tone.CGColor, (id)[tone colorWithAlphaComponent:0].CGColor];
    shade.startPoint = CGPointMake(seam.right, 0.5), shade.endPoint = CGPointMake(!seam.right, 0.5);
    [seam.layer addSublayer:shade];
    view.layer.mask = mask;
    fit_seam(box);
    // It goes into the hairline that Blood draws around the pane.
    shade.opacity = 0;
    CAKeyframeAnimation *fades = [CAKeyframeAnimation animationWithKeyPath:@"opacity"];
    fades.values = @[@1, @1, @0], fades.keyTimes = @[@0, @0.7, @1];
    __weak ShellSlot *weak = box;
    __weak ShellSeam *mine = seam;
    [CATransaction begin];
    CATransaction.completionBlock = ^{ if (mine && weak.seam == mine) [weak uncovered]; };
    fly(mask, UNCOVERS, @[from(@"bounds.size.width", @0)]);
    fly(shade, UNCOVERS, @[from(@"bounds.size.width", @(SHADE)), fades]);
    [CATransaction commit];
}

// In the frame that shows the slot, or at once where it is on screen already and gets no other.
void shell_slot_uncover(uint64_t host, uint32_t slot, uint64_t edge) {
    ShellSlot *box = find(shell_window(host).contentView, slot);
    box.edge = edge;
    if (!box || box.hidden) return;
    [CATransaction setDisableActions:YES];
    box.edge = 0, uncover(box, edge);
}

static bool is_zone(uint32_t slot) { return slot >= DROP_SLOTS && slot < MOVING_SLOTS; }

// AppKit doesn't look for what takes a drag in the front view, which has no size. A drop zone draws nothing and gets no clicks, so that of a
// dialog lies in the window's content too, above the page's slots.
static void lift(NSView *content) {
    for (ShellSlot *zone in boxes(content)) {
        if (!zone.lifted) continue;
        NSView *last = nil;
        for (NSView *view in content.subviews) if (slot_in(view) && !slot_in(view).lifted && slot_in(view).slot < MOVING_SLOTS) last = view;
        if (last && [content.subviews indexOfObject:zone] < [content.subviews indexOfObject:last]) [content addSubview:zone positioned:NSWindowAbove relativeTo:last];
    }
}

static void place(ShellSlot *box, const SlotAt *at) {
    CFTimeInterval flight = box.hidden || box.window.inLiveResize || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion ? 0 : box.flight;
    uint64_t edge = box.edge;
    box.flight = 0, box.edge = 0;
    if (!at->shown) [box land];
    box.under = at->under;
    box.lifted = is_zone(at->slot) && at->over && at->shown && !at->under;
    if (is_zone(at->slot)) [(id<ShellZone>)box.subviews.firstObject takesText:at->over];
    if (at->under || !at->shown) give_up_keys(box);
    if (box.hidden == (bool)at->shown) box.hidden = !at->shown;
    if (!at->shown) return;
    ShellMoving *moving = [box.subviews.firstObject isKindOfClass:ShellMoving.class] ? box.subviews.firstObject : nil;
    CGFloat out = moving.reach;
    NSRect all = NSInsetRect(NSMakeRect(at->x, at->y, at->w, at->h), -out, -out);
    NSRect clip = NSMakeRect(at->clip_x, at->clip_y, at->clip_w, at->clip_h);
    // A clip of nothing at all is Blood's word for no clip.
    NSRect part = NSIsEmptyRect(clip) ? all : NSIntersectionRect(all, clip);
    NSView *content = box.superview, *view = box.subviews.firstObject;
    Seen was = seen(box.layer), inner = seen(view.layer);
    NSRect before = box.frame, within = view.frame;
    move(box, content.isFlipped ? part : NSMakeRect(NSMinX(part), NSHeight(content.bounds) - NSMaxY(part), NSWidth(part), NSHeight(part)));
    box.inner = NSOffsetRect(all, -NSMinX(part), -NSMinY(part));
    if (view) move(view, box.inner);
    // Any other change of its place, such as the window's size, is one that it has to follow at once.
    if (view && !(NSEqualRects(before, box.frame) && NSEqualRects(within, view.frame))) { if (flight > 0) take_off(box, was, inner, flight); else if (box.lift) [box land]; fit_seam(box); }
    if (edge) uncover(box, edge);
    [moving drawWithRadius:at->radius];
    NSRect cut = NSOffsetRect(NSMakeRect(at->cut_x, at->cut_y, at->cut_w, at->cut_h), -NSMinX(part), -NSMinY(part));
    if (!NSIsEmptyRect(cut) || !NSIsEmptyRect(box.cut)) box.cut = cut;
    if (box.alphaValue != at->light) box.alphaValue = at->light;
}

// Apart from the next function for the same reason.
void shell_slots_lay(NSView *content, const SlotAt *is, size_t count) {
    if (!content) return;
    // A box in a dialog that has no drop zone drawn for it has one of its own size.
    SlotAt at[count * 2 + 1];
    if (count) memcpy(at, is, count * sizeof *is);
    for (size_t i = 0, n = count; i < n; i++) {
        uint32_t zone = at[i].slot | DROP_SLOTS;
        if (!at[i].over || at[i].slot >= DROP_SLOTS || !find(content, zone).subviews.count) continue;
        size_t drawn = 0;
        while (drawn < n && at[drawn].slot != zone) drawn++;
        if (drawn == n) at[count] = at[i], at[count++].slot = zone;
    }
    [CATransaction setDisableActions:YES];
    bool taken[count + 1];
    memset(taken, 0, sizeof taken);
    bool any_over = false;
    for (size_t i = 0; i < count; i++) any_over |= at[i].over;
    NSView *over = front(content) ?: any_over ? add_front(content) : nil;
    [over setFrameOrigin:NSMakePoint(0, content.isFlipped ? 0 : NSHeight(content.bounds))];
    // What moves shares slot numbers with all of its kind, so every view takes the first place that is still free.
    for (ShellSlot *box in boxes(content)) {
        size_t i = 0;
        while (i < count && (taken[i] || at[i].slot != box.slot || (box.slot >= MOVING_SLOTS && at[i].over != (box.superview == over)))) i++;
        if (i < count) {
            NSView *in = at[i].over && !is_zone(box.slot) ? over : content;
            if (box.superview != in) [in addSubview:box];
            taken[i] = true, place(box, &at[i]);
        } else if (box.slot >= MOVING_SLOTS || !box.subviews.count) [box removeFromSuperview];
        else if (box.edge = 0, !box.hidden) [box land], give_up_keys(box), box.hidden = YES, box.lifted = false;
    }
    for (size_t i = 0; i < count; i++) {
        if (taken[i]) continue;
        ShellSlot *box = add(at[i].over && !is_zone(at[i].slot) ? over : content, at[i].slot);
        if (box.slot >= MOVING_SLOTS) [box addSubview:[ShellMoving forSlot:at[i].slot]];
        place(box, &at[i]);
    }
    lift(content);
    // Blood has a second view drawn while this one is there, so it goes when it is empty.
    if (!any_over && !over.subviews.count) [over removeFromSuperview];
    bool used = false;
    for (ShellSlot *box in boxes(content)) used |= has_keys(box);
    for (ShellSlot *box in boxes(content)) {
        if (!box.waits || box.under || box.hidden) continue;
        if (!used) [box.window makeFirstResponder:box.waits];
        box.waits = nil;
    }
}

void shell_slots_place(uint64_t host, const SlotAt *at, size_t count) { shell_slots_lay(shell_window(host).contentView, at, count); }

void shell_moving_run(uint64_t host, uint64_t run) {
    for (ShellSlot *box in boxes(shell_window(host).contentView)) {
        NSView *inner = box.subviews.firstObject;
        if ([inner isKindOfClass:ShellMoving.class]) [(ShellMoving *)inner run:run != 0];
    }
}
