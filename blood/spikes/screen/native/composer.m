// The text input Blood 0.0.19 doesn't have: an ordinary NSTextView, laid over the slot Blood keeps free for it. macOS
// does the caret, selection, undo, spelling, dead keys and input methods.
#import "screen.h"

@interface ScreenDraft : NSTextView
@property bool wantsSend;
@property int64_t go;
@end

@implementation ScreenDraft
- (bool)isSend:(NSEvent *)e {
    enum { RETURN = 36, ENTER = 76 };
    return (e.keyCode == RETURN || e.keyCode == ENTER) && (e.modifierFlags & NSEventModifierFlagCommand);
}
- (void)keyDown:(NSEvent *)e {
    if (![self isSend:e]) return [super keyDown:e];
    self.wantsSend = true;
    screen_wake();
}
- (BOOL)performKeyEquivalent:(NSEvent *)e {
    if (self.window.firstResponder != self || ![self isSend:e]) return [super performKeyEquivalent:e];
    self.wantsSend = true;
    screen_wake();
    return YES;
}
// The composer always has the keyboard, so the keys that scroll the talk come here first.
- (void)goTo:(int64_t)where {
    self.go = where;
    screen_wake();
}
- (void)scrollPageUp:(id)sender { (void)sender; [self goTo:-1]; }
- (void)scrollPageDown:(id)sender { (void)sender; [self goTo:1]; }
- (void)scrollToBeginningOfDocument:(id)sender { (void)sender; [self goTo:-2]; }
- (void)scrollToEndOfDocument:(id)sender { (void)sender; [self goTo:2]; }
- (void)didChangeText {
    [super didChangeText];
    self.needsDisplay = YES;
    screen_wake();
}
- (void)drawRect:(NSRect)r {
    [super drawRect:r];
    if (self.string.length > 0 || self.hasMarkedText) return;
    [self.accessibilityPlaceholderValue drawAtPoint:NSMakePoint(self.textContainer.lineFragmentPadding, 0)
        withAttributes:@{ NSFontAttributeName: self.font, NSForegroundColorAttributeName: NSColor.placeholderTextColor }];
}
@end

static ScreenDraft *g_draft;
static NSScrollView *g_scroll;

NSTextView *screen_draft(void) { return g_draft; }

void screen_composer_open(uint64_t host) {
    NSWindow *window = (__bridge NSWindow *)blood_mac_nswindow(host);
    if (g_draft || !window) return;
    g_scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, 100, 24)];
    g_scroll.drawsBackground = NO;
    g_scroll.hasVerticalScroller = YES;
    g_scroll.autohidesScrollers = YES;
    g_scroll.hidden = YES;
    // While the user resizes the window Blood's loop stands still; AppKit keeps the view on its card.
    g_scroll.autoresizingMask = NSViewWidthSizable | NSViewMaxYMargin;
    ScreenDraft *d = g_draft = [[ScreenDraft alloc] initWithFrame:g_scroll.bounds];
    d.verticallyResizable = YES;
    d.autoresizingMask = NSViewWidthSizable;
    d.maxSize = NSMakeSize(CGFLOAT_MAX, CGFLOAT_MAX);
    d.textContainer.widthTracksTextView = YES;
    d.textContainer.lineFragmentPadding = 0;
    d.textContainerInset = NSZeroSize;
    d.drawsBackground = NO;
    d.richText = NO;
    d.allowsUndo = YES;
    d.usesFindBar = NO;
    d.automaticQuoteSubstitutionEnabled = NO;
    d.automaticDashSubstitutionEnabled = NO;
    d.accessibilityLabel = @"Message";
    d.accessibilityPlaceholderValue = @"Message the captain";
    g_scroll.documentView = d;
    [window.contentView addSubview:g_scroll];
    [window makeFirstResponder:d];
}

// `x y w h` from the content's top left.
void screen_composer_place(float x, float y, float w, float h) {
    NSView *content = g_scroll.superview;
    if (!content) return;
    NSRect to = NSMakeRect(x, content.isFlipped ? y : NSHeight(content.bounds) - y - h, w, h);
    if (g_scroll.hidden) g_scroll.hidden = NO;
    if (!NSEqualRects(to, g_scroll.frame)) g_scroll.frame = to;
}

void screen_composer_look(uint64_t dark, uint64_t contrast, float scale) {
    NSString *name = contrast ? (dark ? NSAppearanceNameAccessibilityHighContrastDarkAqua : NSAppearanceNameAccessibilityHighContrastAqua)
        : (dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua);
    g_scroll.appearance = [NSAppearance appearanceNamed:name];
    g_draft.font = [NSFont systemFontOfSize:14 * scale];
    g_draft.textColor = NSColor.textColor;
    g_draft.needsDisplay = YES;
}

// How high all of the text is, at least a line.
float screen_composer_height(void) {
    if (!g_draft) return 24;
    NSLayoutManager *layout = g_draft.layoutManager;
    [layout ensureLayoutForTextContainer:g_draft.textContainer];
    double line = [layout defaultLineHeightForFont:g_draft.font];
    return (float)ceil(fmax(line, NSHeight([layout usedRectForTextContainer:g_draft.textContainer])) + 2);
}

uint64_t screen_composer_len(void) { return [g_draft.string lengthOfBytesUsingEncoding:NSUTF8StringEncoding]; }

// Moves the text into `out` and answers its length in bytes. A half-typed input method word is finished first.
uint64_t screen_composer_take(uint8_t *out, size_t cap) {
    if (g_draft.hasMarkedText) [g_draft unmarkText];
    NSData *text = [g_draft.string dataUsingEncoding:NSUTF8StringEncoding];
    if (text.length > cap) return 0;
    memcpy(out, text.bytes, text.length);
    g_draft.string = @"";
    [g_draft.undoManager removeAllActions];
    [g_draft didChangeText];
    [g_draft.window makeFirstResponder:g_draft];
    return text.length;
}

uint64_t screen_composer_wants_send(void) {
    bool wants = g_draft.wantsSend;
    g_draft.wantsSend = false;
    return wants;
}

// Which way a key asked to scroll the talk: a page up or down is -1 or 1, its start or end -2 or 2, and 0 is none.
int64_t screen_composer_go(void) {
    int64_t go = g_draft.go;
    g_draft.go = 0;
    return go;
}

// A click on a button drawn by Blood gives Blood's view the keyboard. This gives it back.
void screen_composer_focus(void) {
    if (g_draft.window.firstResponder != g_draft) [g_draft.window makeFirstResponder:g_draft];
}
