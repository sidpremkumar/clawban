// The box a message is written in: an NSTextView in a slot, because Blood 0.0.19's own editor of several lines can't be typed
// in. macOS does the caret, undo, spelling, dead keys and input methods; kit/composer says what a new line does, what gets a
// look of its own and which links are pills. Places are bytes of UTF-8, as everywhere in Blood.
#import "shell.h"
#include <sys/stat.h>

// What happened in a box, numbered as composer.blood reads it, and the looks of kit/composer.
enum { TEXT = 1, RETURN, STEER, LINE, PASTE, UP, DOWN, TAB, ESCAPE, FOCUS, BLUR, COMING, PICTURE, SUBMIT, FILES, PROMISED, OVER, AWAY, WRITTEN };
enum { MARKER, CODE, BLOCK, FENCE, BOX };
// Room round a code block's own box, which the view has more than the text on both sides: `BLOCK_ROOM` in kit/composer.
static CGFloat const ROOM = 6;

static NSAttributedStringKey const LINK = @"ClawbanLink";

bool shell_keys_to_blood(NSWindow *window) {
    NSMutableArray<NSView *> *views = [NSMutableArray arrayWithObject:window.contentView];
    for (NSUInteger i = 0; i < views.count; i++) {
        if ([NSStringFromClass(views[i].class) isEqual:@"UiMetalView"]) return [window makeFirstResponder:views[i]];
        [views addObjectsFromArray:views[i].subviews];
    }
    static bool said;
    if (!said) fprintf(stderr, "shell: Blood has no view of the class UiMetalView, so a box to write in can't give up the keyboard\n");
    said = true;
    return false;
}

// A mention: a rounded label that is one character to the caret.
@interface ComposerPill : NSTextAttachmentCell
@property NSColor *ink, *back, *ring;
// How much of the label is an issue number, such as PLA-1.
@property NSUInteger number;
@end
@implementation ComposerPill
- (NSAttributedString *)label {
    NSMutableAttributedString *s = [[NSMutableAttributedString alloc] initWithString:self.stringValue attributes:@{ NSFontAttributeName: self.font, NSForegroundColorAttributeName: self.ink }];
    NSRange number = NSMakeRange(0, MIN(self.number, s.length));
    [s addAttribute:NSFontAttributeName value:[NSFont monospacedSystemFontOfSize:self.font.pointSize * 0.94 weight:NSFontWeightSemibold] range:number];
    return s;
}
- (void)dressIn:(NSFont *)font ink:(NSColor *)ink accent:(NSColor *)accent {
    self.font = font, self.ink = ink, self.back = [accent colorWithAlphaComponent:0.2], self.ring = [accent colorWithAlphaComponent:0.5];
}
- (NSSize)cellSize {
    NSSize s = self.label.size;
    return NSMakeSize(ceil(s.width) + 14, ceil(s.height) + 2);
}
- (NSPoint)cellBaselineOffset { return NSMakePoint(0, self.font.descender - 1); }
- (void)drawWithFrame:(NSRect)r inView:(NSView *)view {
    (void)view;
    NSBezierPath *path = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(r, 1.5, 0.5) xRadius:4 yRadius:4];
    [self.back setFill], [path fill];
    [self.ring setStroke], [path stroke];
    [self.label drawAtPoint:NSMakePoint(NSMinX(r) + 7, NSMinY(r) + 1)];
}
@end

// A pasted picture, as the PNG that another thread may still be making of it. Without one once that is done, it can't be kept.
@interface Pasted : NSObject
@property (atomic) NSData *png;
@property (atomic) bool done;
// Blood knows that it is coming.
@property bool told;
@end
@implementation Pasted
@end

@interface Composer : NSTextView
@property NSMutableArray<NSNumber *> *events;
@property NSString *pasted;
// Pasted ones that Blood doesn't have yet, and the last that it was told is there.
@property NSMutableArray<Pasted *> *pictures;
@property NSData *picture;
// The paths of files that were pasted, dropped or written, with a NUL behind each: those of each FILES and WRITTEN in `events`, and the last
// that Blood was told of. Bit 1 is a drag over the box, bit 2 over its DropZone.
@property NSMutableArray<NSData *> *drops;
@property NSData *files;
@property uint8_t overMask;
@property bool listOpen;
// The last edit it was given.
@property uint64_t edit;
// What plain text is written in. Not `font`: that is the first letter's, so in a draft that begins with code it is the code's.
@property (nonatomic) NSFont *letters;
@property NSColor *ink, *faint, *accent, *codeBack, *blockBack;
@property NSArray<NSValue *> *blocks;
@property NSUndoManager *undoes;
@end

static NSDictionary *files_only(void) { return @{ NSPasteboardURLReadingFileURLsOnlyKey: @YES }; }
static bool has_files(NSPasteboard *board) { return [board canReadObjectForClasses:@[NSURL.class] options:files_only()]; }
// Another app will only write them once somebody says where: `takePromised`.
static bool has_promised(NSPasteboard *board) { return [board canReadObjectForClasses:@[NSFilePromiseReceiver.class] options:nil]; }

// What is pasted or promised, this app's alone, and in it a new folder for one drop. Only the user can read either.
static NSString *pasted_folder(void) {
    NSString *name = [NSBundle.mainBundle.bundleIdentifier ?: @"clawban" stringByAppendingString:@".pasted"];
    return [NSTemporaryDirectory() stringByAppendingPathComponent:name];
}
static NSURL *drop_folder(void) {
    NSDictionary *only_user = @{ NSFilePosixPermissions: @0700 };
    NSString *all = pasted_folder(), *own = [all stringByAppendingPathComponent:[NSUUID.UUID.UUIDString stringByReplacingOccurrencesOfString:@"-" withString:@""]];
    NSFileManager *files = NSFileManager.defaultManager;
    bool made = [files createDirectoryAtPath:all withIntermediateDirectories:YES attributes:only_user error:NULL] && [files createDirectoryAtPath:own withIntermediateDirectories:NO attributes:only_user error:NULL];
    return made ? [NSURL fileURLWithPath:own isDirectory:YES] : nil;
}

@implementation Composer
// Its own, not the window's, which a box beside it would share.
- (NSUndoManager *)undoManager { return self.undoes; }
// The Edit menu would ask the window, which has another one.
- (void)undo:(id)sender { (void)sender, [self.undoes undo]; }
- (void)redo:(id)sender { (void)sender, [self.undoes redo]; }
- (BOOL)validateUserInterfaceItem:(id<NSValidatedUserInterfaceItem>)item {
    if (item.action == @selector(undo:)) return self.undoes.canUndo;
    if (item.action == @selector(redo:)) return self.undoes.canRedo;
    if (item.action == @selector(paste:)) return has_files(NSPasteboard.generalPasteboard) || [NSPasteboard.generalPasteboard availableTypeFromArray:@[NSPasteboardTypeString, NSPasteboardTypePNG, NSPasteboardTypeTIFF]] != nil;
    return [super validateUserInterfaceItem:item];
}
// Blood answers a key that isn't text with an edit, or sends what is there. What was typed behind it has to come after that.
- (void)tell:(uint64_t)what {
    [self.events addObject:@(what)];
    if (what != TEXT && what != FOCUS && what != BLUR) shell_hold();
    shell_wake();
}

- (void)keyDown:(NSEvent *)e {
    if (self.hasMarkedText || ![self take:e]) [super keyDown:e];
}

// Command-Return comes here before it becomes a key press.
- (BOOL)performKeyEquivalent:(NSEvent *)e {
    bool mine = self.window.firstResponder == self && !self.hasMarkedText && (e.keyCode == 36 || e.keyCode == 76);
    return (mine && [self take:e]) || [super performKeyEquivalent:e];
}

// A key that means something else here than in any text box. An input method's word is finished before any of this.
- (bool)take:(NSEvent *)e {
    enum { RETURN_KEY = 36, ENTER_KEY = 76, TAB_KEY = 48, ESCAPE_KEY = 53, DOWN_KEY = 125, UP_KEY = 126 };
    NSEventModifierFlags held = e.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagShift | NSEventModifierFlagOption | NSEventModifierFlagControl);
    bool shift = held & NSEventModifierFlagShift, command = held & NSEventModifierFlagCommand, option = held & NSEventModifierFlagOption;
    switch (e.keyCode) {
        case RETURN_KEY: case ENTER_KEY:
            if (command && shift && !option) [self tell:STEER];
            else if (shift || option) [self tell:LINE];
            else if (command) { if (!e.isARepeat) [self tell:SUBMIT]; }
            else [self tell:RETURN];
            return true;
        case TAB_KEY:
            if (held & ~NSEventModifierFlagShift) return false;
            if (self.listOpen && !shift) [self tell:TAB];
            else [self leave:e];
            return true;
        case ESCAPE_KEY: [self tell:ESCAPE]; return true;
        case UP_KEY: case DOWN_KEY:
            if (!self.listOpen || held) return false;
            [self tell:e.keyCode == UP_KEY ? UP : DOWN];
            return true;
    }
    return false;
}

// Blood's own focus waits at this box (`stop_id` in kit/composer), so the Tab that leaves it moves on from there.
- (void)leave:(NSEvent *)e {
    // Blood reads keys off the queue. This one goes back to its front, before those that were typed behind it.
    if (shell_keys_to_blood(self.window)) [NSApp postEvent:e atStart:YES];
}

- (void)paste:(id)sender {
    (void)sender;
    NSPasteboard *board = NSPasteboard.generalPasteboard;
    // The Finder brings their names along as text.
    if ([self takeFiles:board]) return;
    NSString *text = [board stringForType:NSPasteboardTypeString];
    // A cell of a table or a part of a web page brings a picture of itself along with its text.
    if (text.length) {
        self.pasted = text;
        [self tell:PASTE];
        return;
    }
    NSData *png = [board dataForType:NSPasteboardTypePNG], *tiff = png ? nil : [board dataForType:NSPasteboardTypeTIFF];
    if (!png && !tiff) return;
    Pasted *p = [Pasted new];
    p.png = png, p.done = png != nil;
    [self.pictures addObject:p];
    [self tell:COMING];
    if (tiff) dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        @autoreleasepool { p.png = [[NSBitmapImageRep imageRepWithData:tiff] representationUsingType:NSBitmapImageFileTypePNG properties:@{}]; }
        p.done = true;
        shell_wake();
    });
}
- (bool)takeFiles:(NSPasteboard *)board {
    if (!has_files(board)) return false;
    [self.drops addObject:shell_paths([board readObjectsForClasses:@[NSURL.class] options:files_only()])];
    [self tell:FILES];
    return true;
}
// Has another app write what it promised into a folder of this drop's own. PROMISED says so at once and WRITTEN gives the files, each with the
// drop's number above its lowest byte. An app that takes too long gets no more time, and what it still brings goes.
- (void)takePromised:(NSPasteboard *)board {
    static uint64_t const PATIENCE = 120 * NSEC_PER_SEC;
    static uint64_t drops;
    uint64_t number = ++drops << 8;
    NSArray<NSFilePromiseReceiver *> *all = [board readObjectsForClasses:@[NSFilePromiseReceiver.class] options:nil];
    NSURL *folder = all.count ? drop_folder() : nil;
    NSMutableArray<NSURL *> *written = [NSMutableArray new];
    __block NSUInteger answers = 0;
    __block bool over = false;
    __weak Composer *box = self;
    [self tell:PROMISED | number];
    void (^end)(void) = ^{
        if (over) return;
        over = true;
        Composer *c = box;
        // Blood removes what it is told of. Without a file there, or a box, nobody would.
        if (folder && (!c.window || !written.count)) [NSFileManager.defaultManager removeItemAtURL:folder error:NULL];
        if (!c.window) return;
        [c.drops addObject:shell_paths(written)];
        [c tell:WRITTEN | number];
    };
    if (!folder) {
        end();
        return;
    }
    NSOperationQueue *queue = [NSOperationQueue new];
    void (^came)(NSURL *, NSError *, NSUInteger) = ^(NSURL *file, NSError *error, NSUInteger count) {
        // Only what lies in the folder counts, whatever the app says, and no link or folder.
        NSString *name = file.lastPathComponent;
        NSURL *at = error || !name.length || [name hasPrefix:@"."] || [name containsString:@"/"] ? nil : [folder URLByAppendingPathComponent:name isDirectory:NO];
        struct stat is;
        char at_path[PATH_MAX];
        bool there = [at getFileSystemRepresentation:at_path maxLength:sizeof at_path] && !lstat(at_path, &is) && S_ISREG(is.st_mode);
        dispatch_async(dispatch_get_main_queue(), ^{
            if (over) {
                if (there) [NSFileManager.defaultManager removeItemAtURL:at error:NULL];
                // Only an empty one goes.
                char folder_path[PATH_MAX];
                if ([folder getFileSystemRepresentation:folder_path maxLength:sizeof folder_path]) rmdir(folder_path);
                return;
            }
            if (there) [written addObject:at];
            NSUInteger wanted = 0;
            for (NSFilePromiseReceiver *r in all) wanted += MAX(r.fileNames.count, 1u);
            answers += count;
            if (answers >= wanted) end();
        });
    };
    for (NSFilePromiseReceiver *one in all) {
        // macOS raises when it won't ask the other app. Then none of these files come, and the user hears of it as of any that didn't.
        @try { [one receivePromisedFilesAtDestination:folder options:@{} operationQueue:queue reader:^(NSURL *file, NSError *error) { came(file, error, 1); }]; }
        @catch (NSException *why) { NSLog(@"macOS refuses a promised file: %@", why.name), came(nil, nil, MAX(one.fileNames.count, 1u)); }
    }
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)PATIENCE), dispatch_get_main_queue(), end);
}

// Files that are dropped on it go to Blood, and never as text into the message.
- (void)viewDidMoveToWindow {
    [super viewDidMoveToWindow];
    if (self.window) [self updateDragTypeRegistration];
}
- (NSArray<NSPasteboardType> *)acceptableDragTypes {
    return [[super.acceptableDragTypes arrayByAddingObject:NSPasteboardTypeFileURL] arrayByAddingObjectsFromArray:NSFilePromiseReceiver.readableDraggedTypes];
}
- (void)over:(bool)is from:(uint8_t)who {
    bool was = self.overMask != 0;
    if (is) self.overMask |= who; else self.overMask &= (uint8_t)~who;
    if (was != (self.overMask != 0)) [self tell:self.overMask ? OVER : AWAY];
}
// A drag that began in this app has a source. A page in it, which an agent wrote, may give one the address of any file, so none of its files
// is taken, nor its address as text.
static bool is_ours(id<NSDraggingInfo> drag) { return drag.draggingSource && (has_files(drag.draggingPasteboard) || has_promised(drag.draggingPasteboard)); }
static bool brings_files(id<NSDraggingInfo> drag) { return has_files(drag.draggingPasteboard) || has_promised(drag.draggingPasteboard); }
// Nor is anything taken behind a dialog or once the box is gone. What was over it until then no longer is.
- (bool)refuses:(id<NSDraggingInfo>)drag {
    bool no = is_ours(drag) || !shell_slot_takes(self, drag.draggingLocation);
    if (no) [self over:false from:3];
    return no;
}
- (BOOL)drops:(id<NSDraggingInfo>)drag {
    [self over:false from:3];
    if (![self takeFiles:drag.draggingPasteboard]) [self takePromised:drag.draggingPasteboard];
    return YES;
}
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)drag { return [self refuses:drag] ? NSDragOperationNone : brings_files(drag) ? [self draggingUpdated:drag] : [super draggingEntered:drag]; }
// Files are asked about anew each time: a dialog may have closed since they came.
- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)drag {
    if ([self refuses:drag]) return NSDragOperationNone;
    if (!brings_files(drag)) return [super draggingUpdated:drag];
    [self over:true from:1];
    return NSDragOperationCopy;
}
- (void)draggingExited:(id<NSDraggingInfo>)drag { brings_files(drag) ? [self over:false from:1] : [super draggingExited:drag]; }
- (BOOL)prepareForDragOperation:(id<NSDraggingInfo>)drag { return ![self refuses:drag] && (brings_files(drag) || [super prepareForDragOperation:drag]); }
- (BOOL)performDragOperation:(id<NSDraggingInfo>)drag { return ![self refuses:drag] && (brings_files(drag) ? [self drops:drag] : [super performDragOperation:drag]); }
- (void)concludeDragOperation:(id<NSDraggingInfo>)drag { if (!brings_files(drag)) [super concludeDragOperation:drag]; }

// What is dropped, dictated or typed. Signs that mean something to Blood (`cleaned` in kit/composer) aren't for a message.
- (void)insertText:(id)text replacementRange:(NSRange)r {
    static NSCharacterSet *signs;
    if (!signs) signs = [NSCharacterSet characterSetWithCharactersInString:@"\x1e\x1f\ufffc"];
    NSString *plain = [text isKindOfClass:NSAttributedString.class] ? [text string] : text;
    if ([plain rangeOfCharacterFromSet:signs].length) text = [[plain componentsSeparatedByCharactersInSet:signs] componentsJoinedByString:@""];
    [super insertText:text replacementRange:r];
}
// AppKit takes dropped words only by the older name of the two.
- (NSArray<NSPasteboardType> *)readablePasteboardTypes { return @[NSPasteboardTypeString, @"NSStringPboardType"]; }
- (BOOL)readSelectionFromPasteboard:(NSPasteboard *)board type:(NSPasteboardType)type {
    NSString *text = [board stringForType:type];
    if (text) [self insertText:text replacementRange:self.rangeForUserTextChange];
    return text != nil;
}
- (void)pasteAsPlainText:(id)sender { [self paste:sender]; }
- (void)pasteAsRichText:(id)sender { [self paste:sender]; }

// What is copied has the links of its pills.
- (BOOL)writeSelectionToPasteboard:(NSPasteboard *)board type:(NSPasteboardType)type {
    if (![type isEqual:NSPasteboardTypeString]) return NO;
    NSMutableString *out = [NSMutableString new];
    [self.textStorage enumerateAttribute:LINK inRange:self.selectedRange options:0 usingBlock:^(NSString *link, NSRange r, BOOL *stop) {
        (void)stop;
        [out appendString:link ?: [self.string substringWithRange:r]];
    }];
    return [board setString:out forType:type];
}
- (NSArray<NSPasteboardType> *)writablePasteboardTypes { return @[NSPasteboardTypeString]; }

@synthesize letters = _letters;
- (NSFont *)letters { return _letters ?: self.font; }
- (void)setLetters:(NSFont *)font { _letters = font, self.font = font; }
- (NSDictionary<NSAttributedStringKey, id> *)plain { return @{ NSFontAttributeName: self.letters, NSForegroundColorAttributeName: self.ink ?: NSColor.textColor }; }

- (void)didChangeText {
    [super didChangeText];
    self.typingAttributes = self.plain;
    self.needsDisplay = YES;
    [self tell:TEXT];
}
- (void)setSelectedRanges:(NSArray<NSValue *> *)ranges affinity:(NSSelectionAffinity)affinity stillSelecting:(BOOL)still {
    [super setSelectedRanges:ranges affinity:affinity stillSelecting:still];
    // Behind a pill or code the next letter is plain again.
    self.typingAttributes = self.plain;
    if (self.events) [self tell:TEXT];
}
- (BOOL)becomeFirstResponder {
    [self tell:FOCUS];
    return [super becomeFirstResponder];
}
- (BOOL)resignFirstResponder {
    [self tell:BLUR];
    return [super resignFirstResponder];
}
- (void)setFrameSize:(NSSize)size {
    bool wider = size.width != self.frame.size.width;
    [super setFrameSize:size];
    if (wider && self.events) [self tell:TEXT];
}
- (void)drawViewBackgroundInRect:(NSRect)r {
    [super drawViewBackgroundInRect:r];
    [self.blockBack setFill];
    for (NSValue *block in self.blocks) {
        if (NSMaxRange(block.rangeValue) > self.string.length) continue;
        NSRange glyphs = [self.layoutManager glyphRangeForCharacterRange:block.rangeValue actualCharacterRange:NULL];
        NSRect at = [self.layoutManager boundingRectForGlyphRange:glyphs inTextContainer:self.textContainer];
        [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(0, NSMinY(at) - 1, NSWidth(self.bounds), NSHeight(at) + 2) xRadius:6 yRadius:6] fill];
    }
}
- (void)drawRect:(NSRect)r {
    [super drawRect:r];
    if (self.string.length > 0 || self.hasMarkedText) return;
    [self.accessibilityPlaceholderValue drawAtPoint:NSMakePoint(ROOM, 0) withAttributes:@{ NSFontAttributeName: self.letters, NSForegroundColorAttributeName: self.faint ?: NSColor.placeholderTextColor }];
}
// A screen reader hears the pills' labels, not a sign for "something".
- (NSString *)accessibilityValue {
    NSMutableString *out = [NSMutableString new];
    [self.textStorage enumerateAttribute:NSAttachmentAttributeName inRange:NSMakeRange(0, self.string.length) options:0 usingBlock:^(NSTextAttachment *a, NSRange r, BOOL *stop) {
        (void)stop;
        [out appendString:a ? ((NSCell *)a.attachmentCell).stringValue : [self.string substringWithRange:r]];
    }];
    return out;
}
@end

// What is dropped anywhere on a chat goes to its box. The app draws the chat over a slot of its own for this; clicks and the wheel
// pass through it, while AppKit finds it for a drag all the same. In a dialog it takes what is for the box itself too (slots.m).
@interface DropZone : NSView <ShellZone>
@property (weak) Composer *box;
// Whether it is for text too, and whether some is over its box.
@property bool text, within;
@end
@implementation DropZone
- (NSView *)hitTest:(NSPoint)point { (void)point; return nil; }
- (BOOL)isAccessibilityElement { return NO; }
- (void)takesText:(bool)is {
    NSArray *files = [@[NSPasteboardTypeFileURL] arrayByAddingObjectsFromArray:NSFilePromiseReceiver.readableDraggedTypes];
    if (is == self.text && self.registeredDraggedTypes.count) return;
    self.text = is;
    [self unregisterDraggedTypes], [self registerForDraggedTypes:is ? self.box.acceptableDragTypes ?: files : files];
}
// Text only goes to the box itself.
- (bool)takes:(id<NSDraggingInfo>)drag {
    NSView *box = brings_files(drag) ? self : self.box.enclosingScrollView;
    return self.box && ![self.box refuses:drag] && shell_slot_takes(self, drag.draggingLocation) && NSPointInRect([box convertPoint:drag.draggingLocation fromView:nil], box.bounds);
}
- (NSDragOperation)draggingEntered:(id<NSDraggingInfo>)drag { return self.within = false, [self draggingUpdated:drag]; }
- (NSDragOperation)draggingUpdated:(id<NSDraggingInfo>)drag {
    if (![self takes:drag]) return [self draggingExited:drag], NSDragOperationNone;
    if (brings_files(drag)) return [self.box over:true from:2], NSDragOperationCopy;
    bool was = self.within;
    self.within = true;
    return was ? [self.box draggingUpdated:drag] : [self.box draggingEntered:drag];
}
- (void)draggingExited:(id<NSDraggingInfo>)drag {
    if (self.within) [self.box draggingExited:drag];
    self.within = false;
    [self.box over:false from:2];
}
- (BOOL)prepareForDragOperation:(id<NSDraggingInfo>)drag { return [self takes:drag] && [self.box prepareForDragOperation:drag]; }
- (BOOL)performDragOperation:(id<NSDraggingInfo>)drag { return [self takes:drag] && [self.box performDragOperation:drag]; }
- (void)concludeDragOperation:(id<NSDraggingInfo>)drag { self.within = false, [self.box concludeDragOperation:drag]; }
@end

// MARK: Boxes by window and slot

static NSMapTable<NSWindow *, NSMutableDictionary<NSNumber *, Composer *> *> *g_boxes;

static Composer *box(uint64_t host, uint32_t slot) {
    NSWindow *w = shell_window(host);
    return w ? [g_boxes objectForKey:w][@(slot)] : nil;
}

static uint64_t copy_out(NSString *s, uint8_t *out, size_t cap) { return shell_copy([s dataUsingEncoding:NSUTF8StringEncoding], out, cap); }

static uint64_t bytes_before(NSString *s, NSUInteger at) { return [[s substringToIndex:at] lengthOfBytesUsingEncoding:NSUTF8StringEncoding]; }

// The place in `s` of `byte`, looked for from `*at` on, which is `*done` bytes in: both move along for the next one.
static NSUInteger walk(NSString *s, uint64_t byte, NSUInteger *at, uint64_t *done) {
    while (*at < s.length && *done < byte) {
        unichar c = [s characterAtIndex:*at];
        bool pair = CFStringIsSurrogateHighCharacter(c) && *at + 1 < s.length;
        *done += pair ? 4 : c < 0x80 ? 1 : c < 0x800 ? 2 : 3;
        *at += pair ? 2 : 1;
    }
    return *at;
}

static NSRange range(NSString *s, uint64_t from, uint64_t to) {
    NSUInteger at = 0;
    uint64_t done = 0;
    NSUInteger start = walk(s, from, &at, &done);
    return NSMakeRange(start, walk(s, to, &at, &done) - start);
}

void shell_composer_open(uint64_t host, uint32_t slot) {
    NSWindow *w = shell_window(host);
    if (!w || box(host, slot)) return;
    if (!g_boxes) g_boxes = [NSMapTable weakToStrongObjectsMapTable];
    if (![g_boxes objectForKey:w]) [g_boxes setObject:[NSMutableDictionary new] forKey:w];
    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, 200, 24)];
    scroll.drawsBackground = NO;
    scroll.hasVerticalScroller = YES;
    scroll.autohidesScrollers = YES;
    // The first storage, container and layout manager are the older kind, which knows attachment cells and line heights.
    Composer *c = [Composer textViewUsingTextLayoutManager:NO];
    c.frame = scroll.bounds;
    c.events = [NSMutableArray new];
    c.pictures = [NSMutableArray new];
    c.drops = [NSMutableArray new];
    c.undoes = [NSUndoManager new];
    c.verticallyResizable = YES;
    // Else it stays as high as it was made, and a box of one line shows a scroll bar.
    c.minSize = NSZeroSize;
    c.autoresizingMask = NSViewWidthSizable;
    c.maxSize = NSMakeSize(CGFLOAT_MAX, CGFLOAT_MAX);
    c.textContainer.widthTracksTextView = YES;
    c.textContainer.lineFragmentPadding = 0;
    c.textContainerInset = NSMakeSize(ROOM, 0);
    c.drawsBackground = NO;
    c.richText = YES; // For the looks; pasting always gives plain text.
    c.importsGraphics = NO;
    c.usesFontPanel = NO;
    c.allowsUndo = YES;
    c.automaticQuoteSubstitutionEnabled = NO;
    c.automaticDashSubstitutionEnabled = NO;
    c.automaticLinkDetectionEnabled = NO;
    c.letters = [NSFont systemFontOfSize:12.5];
    scroll.documentView = c;
    [g_boxes objectForKey:w][@(slot)] = c;
    shell_slot_put(host, slot, scroll);
    DropZone *zone = [DropZone new];
    zone.box = c;
    [zone takesText:false];
    shell_slot_put(host, slot | DROP_SLOTS, zone);
}

void shell_composer_close(uint64_t host, uint32_t slot) {
    Composer *c = box(host, slot);
    if (!c) return;
    // Else the window itself has the keyboard, and nothing that Blood draws hears a key.
    if (c.window && c.window.firstResponder == c) shell_keys_to_blood(c.window);
    shell_slot_put(host, slot, nil), shell_slot_put(host, slot | DROP_SLOTS, nil);
    [[g_boxes objectForKey:shell_window(host)] removeObjectForKey:@(slot)];
}

// Red, green, blue and alpha, as sRGB, of the text, the placeholder, the accent and what is behind code and code blocks.
void shell_composer_look(uint64_t host, uint32_t slot, float points, const float *colors, size_t count) {
    Composer *c = box(host, slot);
    if (!c || count < 20) return;
    NSColor *(^color)(int) = ^(int i) { return [NSColor colorWithSRGBRed:colors[i * 4] green:colors[i * 4 + 1] blue:colors[i * 4 + 2] alpha:colors[i * 4 + 3]]; };
    c.ink = color(0), c.faint = color(1), c.accent = color(2), c.codeBack = color(3), c.blockBack = color(4);
    c.letters = [NSFont systemFontOfSize:points];
    c.insertionPointColor = c.accent;
    c.selectedTextAttributes = @{ NSBackgroundColorAttributeName: [c.accent colorWithAlphaComponent:0.35] };
    c.typingAttributes = c.plain;
    [c.textStorage enumerateAttribute:NSAttachmentAttributeName inRange:NSMakeRange(0, c.string.length) options:0 usingBlock:^(NSTextAttachment *a, NSRange r, BOOL *stop) {
        (void)r, (void)stop;
        [(ComposerPill *)a.attachmentCell dressIn:c.letters ink:c.ink accent:c.accent];
    }];
    c.needsDisplay = YES;
    // Its height is another one now. The letters that are there get their colours with the looks, which come next.
    [c tell:TEXT];
}

void shell_composer_name(uint64_t host, uint32_t slot, const uint8_t *label, size_t n, const uint8_t *hint, size_t m) {
    Composer *c = box(host, slot);
    c.accessibilityLabel = shell_text(label, n);
    c.accessibilityPlaceholderValue = shell_text(hint, m);
    c.needsDisplay = YES;
}

static NSAttributedString *pill(Composer *c, NSString *label, NSUInteger number, NSString *link) {
    ComposerPill *cell = [[ComposerPill alloc] initTextCell:label];
    cell.number = number;
    [cell dressIn:c.letters ink:c.ink ?: NSColor.textColor accent:c.accent ?: NSColor.controlAccentColor];
    NSTextAttachment *a = [NSTextAttachment new];
    a.attachmentCell = cell;
    NSMutableAttributedString *s = [[NSAttributedString attributedStringWithAttachment:a] mutableCopy];
    [s addAttributes:c.plain range:NSMakeRange(0, s.length)];
    [s addAttribute:LINK value:link range:NSMakeRange(0, s.length)];
    return s;
}

// Edit number `edit`: puts `parts` in the place of `from..to` and the caret at `caret`. A part is its text, U+001F, how long the
// issue number is that it starts with, U+001F, its link and U+001E. It is one step to undo, unless `fresh`: then there is
// nothing to undo any more.
void shell_composer_edit(uint64_t host, uint32_t slot, uint64_t edit, uint64_t from, uint64_t to, const uint8_t *parts, size_t n, uint64_t caret, uint64_t fresh) {
    Composer *c = box(host, slot);
    if (!c) return;
    c.edit = edit;
    if (c.hasMarkedText) [c unmarkText];
    NSMutableAttributedString *in = [NSMutableAttributedString new];
    for (NSString *part in [shell_text(parts, n) componentsSeparatedByString:@"\x1e"]) {
        NSArray<NSString *> *is = [part componentsSeparatedByString:@"\x1f"];
        if (is.count != 3) continue;
        if (is[2].length) [in appendAttributedString:pill(c, is[0], (NSUInteger)is[1].integerValue, is[2])];
        else [in appendAttributedString:[[NSAttributedString alloc] initWithString:is[0] attributes:c.plain]];
    }
    NSRange r = range(c.string, from, to);
    [c breakUndoCoalescing];
    if ((r.length || in.length) && [c shouldChangeTextInRange:r replacementString:in.string]) {
        [c.textStorage replaceCharactersInRange:r withAttributedString:in];
        [c didChangeText];
    }
    [c breakUndoCoalescing];
    [c setSelectedRange:NSMakeRange(range(c.string, 0, caret).length, 0)];
    [c scrollRangeToVisible:c.selectedRange];
    if (fresh) [c.undoes removeAllActions];
}

// Triples of where a look begins and ends and which it is, boxes first. Everything else is plain.
void shell_composer_looks(uint64_t host, uint32_t slot, const uint32_t *looks, size_t count) {
    Composer *c = box(host, slot);
    // An input method's own underlining stays while a word is being put together.
    if (!c || c.hasMarkedText) return;
    NSTextStorage *s = c.textStorage;
    NSFont *mono = [NSFont monospacedSystemFontOfSize:c.letters.pointSize * 0.94 weight:NSFontWeightRegular];
    [s beginEditing];
    NSRange all = NSMakeRange(0, s.length);
    [s addAttributes:c.plain range:all];
    [s removeAttribute:NSBackgroundColorAttributeName range:all];
    NSUInteger at = 0;
    uint64_t done = 0;
    NSMutableArray<NSValue *> *blocks = [NSMutableArray new];
    size_t i = 0;
    for (; i + 2 < count && looks[i + 2] == BOX; i += 3) [blocks addObject:[NSValue valueWithRange:range(s.string, looks[i], looks[i + 1])]];
    c.blocks = blocks;
    c.needsDisplay = YES;
    for (; i + 2 < count; i += 3) {
        NSUInteger start = walk(s.string, looks[i], &at, &done);
        NSRange r = NSMakeRange(start, walk(s.string, looks[i + 1], &at, &done) - start);
        if (looks[i + 2] == MARKER) {
            [s addAttributes:@{ NSFontAttributeName: [NSFont boldSystemFontOfSize:c.letters.pointSize], NSForegroundColorAttributeName: c.accent } range:r];
            continue;
        }
        [s addAttribute:NSFontAttributeName value:mono range:r];
        if (looks[i + 2] == CODE) [s addAttribute:NSBackgroundColorAttributeName value:c.codeBack range:r];
        if (looks[i + 2] == FENCE) [s addAttribute:NSForegroundColorAttributeName value:c.faint range:r];
    }
    [s endEditing];
}

// Each of these copies text to `out` if it fits, and answers how long it is.
uint64_t shell_composer_text(uint64_t host, uint32_t slot, uint8_t *out, size_t cap) { return copy_out(box(host, slot).string ?: @"", out, cap); }
uint64_t shell_composer_pasted(uint64_t host, uint32_t slot, uint8_t *out, size_t cap) { return copy_out(box(host, slot).pasted ?: @"", out, cap); }

uint64_t shell_composer_files(uint64_t host, uint32_t slot, uint8_t *out, size_t cap) {
    Composer *c = box(host, slot);
    uint64_t n = shell_copy(c.files, out, cap);
    if (n <= cap) c.files = nil;
    return n;
}

// The PNG that was pasted last, let go of once it is copied.
uint64_t shell_composer_picture(uint64_t host, uint32_t slot, uint8_t *out, size_t cap) {
    Composer *c = box(host, slot);
    uint64_t n = shell_copy(c.picture, out, cap);
    if (n <= cap) c.picture = nil;
    return n;
}
uint64_t shell_composer_folder(uint8_t *out, size_t cap) { return copy_out(pasted_folder(), out, cap); }

// The pills' links in their order, each with U+001E behind it.
uint64_t shell_composer_links(uint64_t host, uint32_t slot, uint8_t *out, size_t cap) {
    NSMutableString *all = [NSMutableString new];
    NSTextStorage *s = box(host, slot).textStorage;
    for (NSUInteger i = 0; i < s.length; i++) {
        NSString *link = [s.string characterAtIndex:i] == 0xfffc ? [s attribute:LINK atIndex:i effectiveRange:NULL] : nil;
        if (link) [all appendFormat:@"%@\x1e", link];
    }
    return copy_out(all, out, cap);
}

// What is selected: where it begins in the upper half, and where it ends in the lower.
uint64_t shell_composer_selected(uint64_t host, uint32_t slot) {
    Composer *c = box(host, slot);
    if (!c) return 0;
    NSRange r = c.selectedRange;
    return bytes_before(c.string, r.location) << 32 | bytes_before(c.string, NSMaxRange(r));
}

// The last edit that `text` has in it.
uint64_t shell_composer_edited(uint64_t host, uint32_t slot) { return box(host, slot).edit; }

// How high all of the text is, at least a line.
float shell_composer_height(uint64_t host, uint32_t slot) {
    Composer *c = box(host, slot);
    if (!c) return 0;
    [c.layoutManager ensureLayoutForTextContainer:c.textContainer];
    return (float)ceil(fmax([c.layoutManager defaultLineHeightForFont:c.letters], NSHeight([c.layoutManager usedRectForTextContainer:c.textContainer])) + 2);
}

// Every box of a window by its slot, U+001E behind each.
uint64_t shell_composer_slots(uint64_t host, uint8_t *out, size_t cap) {
    NSMutableString *all = [NSMutableString new];
    NSWindow *w = shell_window(host);
    if (w) for (NSNumber *slot in [g_boxes objectForKey:w]) [all appendFormat:@"%@\x1e", slot];
    return copy_out(all, out, cap);
}

// The oldest thing that happened and wasn't told yet; 0 is nothing.
uint64_t shell_composer_heard(uint64_t host, uint32_t slot) {
    Composer *c = box(host, slot);
    Pasted *p = c.pictures.firstObject;
    // One that is there already comes right behind its paste, so Return after that sends it. Nothing waits for another.
    if (p.told && p.done) {
        c.picture = p.png;
        [c.pictures removeObjectAtIndex:0];
        return PICTURE;
    }
    if (!c.events.count) return 0;
    uint64_t what = c.events.firstObject.unsignedLongLongValue;
    if (what == COMING) for (Pasted *one in c.pictures) if (!one.told) { one.told = true; break; }
    [c.events removeObjectAtIndex:0];
    if ((what & 0xff) == FILES || (what & 0xff) == WRITTEN) {
        c.files = c.drops.firstObject;
        [c.drops removeObjectAtIndex:0];
    }
    // Many changes in a row are one: the text is read as it is now.
    if (what == TEXT && c.events.firstObject.intValue == TEXT) return shell_composer_heard(host, slot);
    return what;
}

// Whether a list is open over the box that wants the arrows and Tab.
void shell_composer_list(uint64_t host, uint32_t slot, uint64_t open) { box(host, slot).listOpen = open; }

void shell_composer_select_all(uint64_t host, uint32_t slot) { [box(host, slot) selectAll:nil]; }

void shell_composer_focus(uint64_t host, uint32_t slot) {
    Composer *c = box(host, slot);
    if (c.window.firstResponder != c) [c.window makeFirstResponder:c];
}
