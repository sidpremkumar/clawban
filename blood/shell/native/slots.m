// Native views in slots of a Blood window. The loop calls shell_slots_place between laying a frame out and showing it, and
// Blood puts both in one transaction, so a view never trails what is drawn around it.
#import "shell.h"

typedef struct { uint32_t slot, shown; float x, y, w, h, clip_x, clip_y, clip_w, clip_h, radius; } SlotAt;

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

void shell_slots_place(uint64_t host, const SlotAt *at, size_t count) {
    NSView *content = shell_window(host).contentView;
    if (!content) return;
    [CATransaction setDisableActions:YES];
    bool taken[count + 1];
    memset(taken, 0, sizeof taken);
    // What moves shares slot numbers with all of its kind, so every view takes the first place that is still free.
    for (NSView *view in content.subviews.copy) {
        ShellSlot *box = slot_in(view);
        if (!box) continue;
        size_t i = 0;
        while (i < count && (taken[i] || at[i].slot != box.slot)) i++;
        if (i < count) taken[i] = true, place(box, &at[i]);
        else if (box.slot >= MOVING_SLOTS || !box.subviews.count) [box removeFromSuperview];
        else if (!box.hidden) box.hidden = YES;
    }
    for (size_t i = 0; i < count; i++) {
        if (taken[i]) continue;
        ShellSlot *box = add(content, at[i].slot);
        if (box.slot >= MOVING_SLOTS) [box addSubview:[[ShellMoving alloc] initWithSlot:at[i].slot]];
        place(box, &at[i]);
    }
}

void shell_moving_run(uint64_t host, uint64_t run) {
    for (NSView *view in shell_window(host).contentView.subviews) {
        NSView *inner = slot_in(view).subviews.firstObject;
        if ([inner isKindOfClass:ShellMoving.class]) [(ShellMoving *)inner run:run != 0];
    }
}
