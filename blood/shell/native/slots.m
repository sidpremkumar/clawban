// Native views in slots of a Blood window. The loop calls shell_slots_place between laying a frame out and showing it, and
// Blood puts both in one transaction, so a view never trails what is drawn around it.
#import "shell.h"

typedef struct { uint32_t slot, shown; float x, y, w, h, clip_x, clip_y, clip_w, clip_h, radius; uint32_t over; } SlotAt;

// Cuts its view off where the slot's surroundings do, such as a scrolling list's edge.
@interface ShellSlot : NSView
@property uint32_t slot;
// Where its view goes in it.
@property NSRect inner;
@end
@implementation ShellSlot
- (BOOL)isFlipped { return YES; }
// Blood gets the clicks on whatever here doesn't want them.
- (NSView *)hitTest:(NSPoint)point {
    NSView *hit = [super hitTest:point];
    return hit == self || [hit isKindOfClass:ShellMoving.class] ? nil : hit;
}
@end

static ShellSlot *slot_in(NSView *view) { return [view isKindOfClass:ShellSlot.class] ? (ShellSlot *)view : nil; }

// Blood draws dialogs, popovers and the like in a view of its own, which every frame puts above all others in the window. What
// moves in them has to lie in that view. It is there only while such a thing is drawn and the window has native views at all.
// Its class is Blood's own business: AGENTS.md says to check it at every Blood update.
static NSView *front(NSView *content) {
    for (NSView *view in content.subviews) if ([NSStringFromClass(view.class) isEqual:@"UiOverlayMetalView"]) return view;
    return nil;
}

// An empty view for Blood to count, so that it doesn't take its front view away again when nothing else is in the window.
@interface ShellAnchor : NSView
@end
@implementation ShellAnchor
@end

static void anchor(NSView *content, bool wanted) {
    NSView *has = nil;
    for (NSView *view in content.subviews) if ([view isKindOfClass:ShellAnchor.class]) has = view;
    if (wanted && !has) [content addSubview:[[ShellAnchor alloc] initWithFrame:NSZeroRect]];
    if (!wanted) [has removeFromSuperview];
}

// Only for what moves: Blood keeps all clicks on its front view for itself, so an app's own view would be no use there.
static bool is_over(const SlotAt *at) { return at->over && at->slot >= MOVING_SLOTS; }

static NSArray<ShellSlot *> *boxes(NSView *content) {
    NSMutableArray<ShellSlot *> *all = [NSMutableArray new];
    for (NSView *view in content.subviews) if (slot_in(view)) [all addObject:slot_in(view)];
    for (NSView *view in front(content).subviews) if (slot_in(view)) [all addObject:slot_in(view)];
    return all;
}

static ShellSlot *find(NSView *content, uint32_t slot) {
    for (NSView *view in content.subviews) if (slot_in(view).slot == slot && slot_in(view)) return slot_in(view);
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

void shell_slot_put(uint64_t host, uint32_t slot, NSView *view) {
    NSView *content = shell_window(host).contentView;
    ShellSlot *box = find(content, slot);
    if (!content || (view && view.superview == box)) return;
    for (NSView *old in box.subviews.copy) [old removeFromSuperview];
    if (!view) return;
    // A slot that is on screen already has its box in place, so the view shows without another frame.
    if (!box) box = add(content, slot);
    view.autoresizingMask = NSViewNotSizable;
    view.frame = box.inner;
    [box addSubview:view];
}

static void move(NSView *view, NSRect to) { if (!NSEqualRects(view.frame, to)) view.frame = to; }

static void place(ShellSlot *box, const SlotAt *at) {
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
}

// Without Blood's front view, what moves in a dialog goes with everything else, where the dialog may hide it.
static void miss_front(void) {
    static bool said;
    if (!said) fprintf(stderr, "shell: Blood has no front view, so what moves in a dialog may be hidden\n");
    said = true;
}

// `after` is 1 once the frame is on screen. Until then Blood may not have made its front view yet.
void shell_slots_place(uint64_t host, const SlotAt *at, size_t count, uint64_t after) {
    NSView *content = shell_window(host).contentView;
    if (!content) return;
    [CATransaction setDisableActions:YES];
    bool taken[count + 1];
    memset(taken, 0, sizeof taken);
    bool any_over = false, any_shown = false;
    for (size_t i = 0; i < count; i++) any_over |= is_over(&at[i]), any_shown |= is_over(&at[i]) && at[i].shown;
    anchor(content, any_over);
    NSView *above = front(content);
    if (after && any_shown && !above) miss_front();
    // What moves shares slot numbers with all of its kind, so every view takes the first place that is still free.
    for (ShellSlot *box in boxes(content)) {
        size_t i = 0;
        while (i < count && (taken[i] || at[i].slot != box.slot || (above && is_over(&at[i])) != (above && box.superview == above))) i++;
        if (i < count) taken[i] = true, place(box, &at[i]);
        else if (box.slot >= MOVING_SLOTS || !box.subviews.count) [box removeFromSuperview];
        else if (!box.hidden) box.hidden = YES;
    }
    for (size_t i = 0; i < count; i++) {
        if (taken[i] || (is_over(&at[i]) && !above && !after)) continue;
        ShellSlot *box = add(above && is_over(&at[i]) ? above : content, at[i].slot);
        if (box.slot >= MOVING_SLOTS) [box addSubview:[[ShellMoving alloc] initWithSlot:at[i].slot]];
        place(box, &at[i]);
    }
}

void shell_moving_run(uint64_t host, uint64_t run) {
    for (ShellSlot *box in boxes(shell_window(host).contentView)) {
        NSView *inner = box.subviews.firstObject;
        if ([inner isKindOfClass:ShellMoving.class]) [(ShellMoving *)inner run:run != 0];
    }
}
