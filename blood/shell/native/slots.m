// Native views in slots of a Blood window. The loop calls shell_slots_place between laying a frame out and showing it, and
// Blood puts both in one transaction, so a view never trails what is drawn around it.
#import "shell.h"

// Cuts its view off where the slot's surroundings do, such as a scrolling list's edge.
@interface NSView (ShellDrag)
- (NSView *)_hitTest:(NSPoint *)point dragTypes:(NSSet *)types;
@end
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
@end
@implementation ShellSlot
- (BOOL)isFlipped { return YES; }
// Blood gets the clicks on whatever here doesn't want them.
- (NSView *)hitTest:(NSPoint)point {
    bool blood = self.under || NSPointInRect([self convertPoint:point fromView:self.superview], self.cut);
    NSView *hit = blood ? nil : [super hitTest:point];
    return hit == self || [hit isKindOfClass:ShellMoving.class] ? nil : hit;
}
- (NSView *)_hitTest:(NSPoint *)point dragTypes:(NSSet *)types {
    if (!point || self.hidden || self.under || NSPointInRect([self convertPoint:*point fromView:self.superview], self.cut)) return nil;
    return [super _hitTest:point dragTypes:types];
}
- (void)setCut:(NSRect)cut {
    _cut = cut;
    CAShapeLayer *mask = NSIsEmptyRect(cut) ? nil : [CAShapeLayer layer];
    NSBezierPath *path = [NSBezierPath bezierPathWithRect:self.bounds];
    [path appendBezierPathWithRect:cut];
    mask.frame = self.bounds, mask.path = path.CGPath, mask.fillRule = kCAFillRuleEvenOdd;
    self.layer.mask = mask;
}
- (NSArray *)accessibilityChildren { return self.under ? @[] : [super accessibilityChildren]; }
@end

static ShellSlot *slot_in(NSView *view) { return [view isKindOfClass:ShellSlot.class] ? (ShellSlot *)view : nil; }
// Whether the slot that the view lies in, however deep, is covered.
bool shell_slot_covered(NSView *view) {
    while (view && !slot_in(view)) view = view.superview;
    return slot_in(view).under;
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
- (NSView *)_hitTest:(NSPoint *)point dragTypes:(NSSet *)types {
    if (!point || self.hidden) return nil;
    NSPoint at = [self convertPoint:*point fromView:self.superview];
    for (NSView *view in self.subviews.reverseObjectEnumerator) {
        NSPoint p = at;
        NSView *hit = [view _hitTest:&p dragTypes:types];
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
    while (over && content.subviews.lastObject != over) [content addSubview:content.subviews.lastObject positioned:NSWindowBelow relativeTo:over];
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
    [content addSubview:box];
    return box;
}

// Apart from the next function, so that a test can do it without a window.
void shell_slot_fill(NSView *content, uint32_t slot, NSView *view) {
    ShellSlot *box = find(content, slot);
    if (!content || (box && view.superview == box)) return;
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

static void place(ShellSlot *box, const SlotAt *at) {
    box.under = at->under;
    if (at->under || !at->shown) give_up_keys(box);
    if (box.hidden == (bool)at->shown) box.hidden = !at->shown;
    if (!at->shown) return;
    ShellMoving *moving = [box.subviews.firstObject isKindOfClass:ShellMoving.class] ? box.subviews.firstObject : nil;
    CGFloat out = moving.reach;
    NSRect all = NSInsetRect(NSMakeRect(at->x, at->y, at->w, at->h), -out, -out);
    NSRect clip = NSMakeRect(at->clip_x, at->clip_y, at->clip_w, at->clip_h);
    // A clip of nothing at all is Blood's word for no clip.
    NSRect part = NSIsEmptyRect(clip) ? all : NSIntersectionRect(all, clip);
    NSView *content = box.superview;
    move(box, content.isFlipped ? part : NSMakeRect(NSMinX(part), NSHeight(content.bounds) - NSMaxY(part), NSWidth(part), NSHeight(part)));
    box.inner = NSOffsetRect(all, -NSMinX(part), -NSMinY(part));
    if (box.subviews.count) move(box.subviews.firstObject, box.inner);
    [moving drawWithRadius:at->radius];
    NSRect cut = NSOffsetRect(NSMakeRect(at->cut_x, at->cut_y, at->cut_w, at->cut_h), -NSMinX(part), -NSMinY(part));
    if (!NSIsEmptyRect(cut) || !NSIsEmptyRect(box.cut)) box.cut = cut;
    if (box.alphaValue != at->light) box.alphaValue = at->light;
}

// Apart from the next function for the same reason.
void shell_slots_lay(NSView *content, const SlotAt *at, size_t count) {
    if (!content) return;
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
            NSView *in = at[i].over ? over : content;
            if (box.superview != in) [in addSubview:box];
            taken[i] = true, place(box, &at[i]);
        } else if (box.slot >= MOVING_SLOTS || !box.subviews.count) [box removeFromSuperview];
        else if (!box.hidden) give_up_keys(box), box.hidden = YES;
    }
    for (size_t i = 0; i < count; i++) {
        if (taken[i]) continue;
        ShellSlot *box = add(at[i].over ? over : content, at[i].slot);
        if (box.slot >= MOVING_SLOTS) [box addSubview:[[ShellMoving alloc] initWithSlot:at[i].slot]];
        place(box, &at[i]);
    }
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
