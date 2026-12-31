// Between UIKit and Blood. Blood ends a call that hits a bug early, answers nothing and says so afterwards, so every call goes through
// `ran`. No tap may be lost: the view answers whenever it can be touched, and neither a layout nor a dropped frame lets go of a finger.
#import "PhoneView.h"
#import "PageView.h"
#import "BloodApp.h"
#import "ClawbanPhone-Swift.h"
#import "mac/ui_abi.h"
#import <QuartzCore/QuartzCore.h>

// Events as Blood's `ui` package numbers them; places are in sixteenths of a point.
enum { Tick = 1, Resize = 2, Move = 3, Down = 4, Up = 5, Scroll = 6 };
// ios/host.blood: what an event answers, the steps of a card in hand, and what phone_field writes.
enum { WantsFrame = 1, Holds = 2, Types = 4, Secret = 8, Link = 16, Other = 32, Tells = 64, Shares = 128, NewScreen = 256, Menu = 512, Deeper = 1024, WentBack = 2048, Elsewhere = 4096, Sends = 8192 };
enum { Marked = 0, Words = 1, WordsThatWereMarked = 2, Return = 3, Delete = 4, Closed = 5 };
enum { Began = 0, There = 1, LetGo = 2, TakenAway = 3 };
enum { CopySelected = 0, SelectAll = 1, CopyMessage = 2 };
typedef struct { float x, y, h; } End;
typedef struct { End from, to; float x, y, w, h; } Chosen;
_Static_assert(sizeof(Chosen) == 10 * sizeof(float), "CHOSEN_FLOATS in ios/host.blood");
typedef struct { float x, y, w, h, shown, size, high; } Field;
_Static_assert(sizeof(Field) == 7 * sizeof(float), "FIELD_FLOATS in ios/host.blood");
typedef struct { float x, y, w, h, clipX, clipY, clipW, clipH, red, green, blue, alpha; } Spin;
_Static_assert(sizeof(Spin) == 12 * sizeof(float), "SPIN_FLOATS in ios/host.blood");
enum { MostSpins = 32 };
typedef struct { float slot, version, zoom, clear, scrolls, shows, x, y, w, h, clipX, clipY, clipW, clipH; } Page;
_Static_assert(sizeof(Page) == 14 * sizeof(float), "PAGE_FLOATS in ios/host.blood");
// The Inbox has six at most, and the canvas is one more.
enum { MostPages = 8, CanvasSlot = 2 };

static const UIEdgeInsets inBox = { 11, 14, 11, 14 };

static int32_t sixteenths(CGFloat points) { return (int32_t)lround(points * 16); }
static uint64_t now(void) { return (uint64_t)(CACurrentMediaTime() * 1e9); }

BOOL asked(NSString *option) {
#if DEBUG
    return [NSProcessInfo.processInfo.arguments containsObject:option];
#else
    (void)option;
    return NO;
#endif
}

@interface PhoneView () <UITextViewDelegate, UITextFieldDelegate, UIGestureRecognizerDelegate, UIEditMenuInteractionDelegate>
@property(nonatomic, readonly) UiMetal *metal;
- (BOOL)ran:(void (^)(uint64_t handle))call;
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length;
- (uint64_t)painted:(uint64_t (^)(UiMetal *metal))paint;
- (BOOL)act:(uint32_t)what on:(uint64_t)node;
- (NSArray<NSString *> *)movesOf:(uint64_t)node;
- (NSString *)wordsFor:(BOOL)hint;
- (BOOL)move:(uint64_t)node to:(NSString *)column at:(NSUInteger)place;
- (BOOL)copies:(uint64_t)node;
- (BOOL)copy:(uint64_t)node;
@end

/// Something Blood drew, as VoiceOver sees it.
@interface Drawn : UIAccessibilityElement
@property(nonatomic) uint64_t node;
/// What a double tap does, as Blood numbers it, or 0.
@property(nonatomic) uint32_t does;
@end
@implementation Drawn
- (PhoneView *)view { return (PhoneView *)self.accessibilityContainer; }
- (BOOL)accessibilityActivate { return self.does && [self.view act:self.does on:self.node]; }
/// A card goes to another column without a finger that drags it, and a message is copied without one that rests on it.
- (NSArray<UIAccessibilityCustomAction *> *)accessibilityCustomActions {
    if (!self.does && [self.view copies:self.node])
        return @[[[UIAccessibilityCustomAction alloc] initWithName:@"Copy Message"
                                                     actionHandler:^BOOL(UIAccessibilityCustomAction *action) { (void)action; return [self.view copy:self.node]; }]];
    if (self.does != UI_A11Y_ACT_PRESS) return nil;
    NSMutableArray *all = [NSMutableArray array];
    for (NSString *column in [self.view movesOf:self.node]) {
        NSUInteger place = all.count;
        [all addObject:[[UIAccessibilityCustomAction alloc] initWithName:[@"Move to " stringByAppendingString:column]
                                                           actionHandler:^BOOL(UIAccessibilityCustomAction *action) { (void)action; return [self.view move:self.node to:column at:place]; }]];
    }
    return all;
}
@end

/// Gets the keyboard while one of Blood's own fields has the focus, and hands on what is typed. It is empty but for what an input
/// method hasn't finished: Blood has the text, so nothing of it stays here.
@interface Keys : UITextField
@property(nonatomic, copy) void (^onDelete)(void);
@end
@implementation Keys
- (void)deleteBackward {
    if (self.hasText) [super deleteBackward]; else self.onDelete();
}
// What was emptied here doesn't come back with a shake or three fingers, a secret above all.
- (NSUndoManager *)undoManager { return nil; }
- (UIEditingInteractionConfiguration)editingInteractionConfiguration { return UIEditingInteractionConfigurationNone; }
// Blood has the caret and what is marked, so there is nothing to copy or to look up here.
- (BOOL)canPerformAction:(SEL)action withSender:(id)sender { return action == @selector(paste:) && [super canPerformAction:action withSender:sender]; }
@end

/// The handle at one end of the selected text. It is larger than it looks, up to the middle of its line, where that of the other end may begin.
@interface Grip : UIView
@property(nonatomic) BOOL start;
/// The end of the text it stands at, and what a finger does to it: a step of a card in hand, and where the end goes.
@property(nonatomic) End end;
@property(nonatomic, copy) void (^moved)(uint32_t step, CGPoint at);
/// Where the finger is, while there is one.
@property(nonatomic) UITouch *finger;
@end
@implementation Grip {
    CGSize _off;
}
static const CGFloat knob = 11, reach = 22;
- (void)setEnd:(End)end {
    if (!memcmp(&end, &_end, sizeof end)) return;
    _end = end;
    // It isn't taken away: a finger may have it while its end is out of sight.
    self.alpha = end.h > 0;
    if (!(end.h > 0)) return;
    CGFloat half = end.h / 2;
    self.frame = CGRectMake(end.x - reach, _start ? end.y - reach : end.y + half, reach * 2, reach + half);
    [self setNeedsDisplay];
}
- (void)drawRect:(CGRect)rect {
    (void)rect;
    [self.tintColor setFill];
    CGFloat high = self.bounds.size.height, half = _end.h / 2;
    [[UIBezierPath bezierPathWithRect:CGRectMake(reach - 1, _start ? high - half : 0, 2, half)] fill];
    [[UIBezierPath bezierPathWithOvalInRect:CGRectMake(reach - knob / 2, _start ? high - half - knob + 1 : half - 1, knob, knob)] fill];
}
- (CGPoint)place {
    CGPoint at = [_finger locationInView:self.superview];
    return CGPointMake(at.x + _off.width, at.y + _off.height);
}
- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (_finger) return;
    _finger = touches.anyObject;
    CGPoint at = [_finger locationInView:self.superview];
    _off = CGSizeMake(_end.x - at.x, _end.y + _end.h / 2 - at.y);
    self.moved(Began, self.place);
}
- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)touches, (void)event; } // Every frame looks where it is.
- (void)done:(NSSet<UITouch *> *)touches step:(uint32_t)step {
    if (!_finger || ![touches containsObject:_finger]) return;
    CGPoint at = self.place;
    _finger = nil;
    if (step == LetGo) self.moved(There, at);
    self.moved(step, at);
}
- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)event; [self done:touches step:LetGo]; }
- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event { (void)event; [self done:touches step:TakenAway]; }
@end

/// The text box. What it is for can change under what is typed in it, so it is asked for when it is read.
@interface Box : UITextView
@end
@implementation Box
- (NSString *)accessibilityLabel { return [(PhoneView *)self.superview wordsFor:YES]; }
@end

// MARK: What Blood calls while it draws. Only the view whose call is running answers.

static __unsafe_unretained PhoneView *drawing;
static uint64_t drawingHandle;
static PhoneView *viewOf(uint64_t handle) { return handle && handle == drawingHandle ? drawing : nil; }

static NSString *words(const uint8_t *text, uint64_t all, uint64_t start, uint64_t length) {
    if (!length || start > all || length > all - start) return nil;
    return [[NSString alloc] initWithBytes:text + start length:length encoding:NSUTF8StringEncoding];
}

float blood_ui_measure_text(uint64_t host, const uint8_t *text, uint64_t length, float size, uint64_t weight, const uint8_t *family, uint64_t familyLength) {
    PhoneView *view = viewOf(host);
    return view ? ui_metal_measure_text(view.metal, text, length, size, (uint32_t)weight, family, familyLength) : 0;
}

uint64_t blood_ui_font_metrics(uint64_t host, float size, uint64_t face, float *out, uint64_t room) {
    PhoneView *view = viewOf(host);
    return view && out && room >= 4 && face <= UINT32_MAX && ui_metal_font_metrics(view.metal, size, (uint32_t)face, out) ? 4 : 0;
}

/// Where in a text each of `bytes` stands, so that a finger finds the link under it.
uint64_t blood_ui_field_offsets(uint64_t host, const uint8_t *text, uint64_t length, float size, uint64_t face, const uint64_t *bytes, uint64_t count, float *out, uint64_t room) {
    PhoneView *view = viewOf(host);
    return view ? ui_metal_field_offsets(view.metal, text, length, size, face, bytes, count, out, room) : 0;
}

uint64_t blood_ui_clipboard_write(uint64_t host, const uint8_t *text, uint64_t length) {
    NSString *copied = viewOf(host) ? words(text, length, 0, length) : nil;
    if (copied) UIPasteboard.generalPasteboard.string = copied;
    return copied != nil;
}

uint64_t blood_ui_toggle_fullscreen(uint64_t host) { (void)host; return 0; }
// Nothing of UIKit's goes by it: the window has the look already.
uint64_t blood_ui_set_theme(uint64_t host, uint64_t light) { (void)host, (void)light; return 0; }

uint64_t blood_ui_present_frame(uint64_t host, const QuadInst *quads, uint64_t quadCount, const TriInst *tris, uint64_t triCount,
                                const IconRun *icons, uint64_t iconCount, const TextRun *runs, uint64_t runCount, const uint8_t *text, uint64_t textLength,
                                const StrokeInst *strokes, uint64_t strokeCount, const ImageInst *images, uint64_t imageCount,
                                const ClipRect *clips, uint64_t clipCount, uint64_t flags, uint64_t sidebar) {
    (void)flags, (void)sidebar;
    return [viewOf(host) painted:^(UiMetal *metal) {
        return ui_metal_render_frame(metal, quads, (uint32_t)quadCount, tris, (uint32_t)triCount, icons, (uint32_t)iconCount, runs, (uint32_t)runCount,
                                     text, textLength, strokes, (uint32_t)strokeCount, images, (uint32_t)imageCount, clips, (uint32_t)clipCount, 0, 0);
    }];
}

uint64_t blood_ui_a11y_update(uint64_t host, const UiA11yNode *nodes, uint64_t count, const uint64_t *removed, uint64_t removedCount,
                              const uint8_t *text, uint64_t length, uint64_t focus, uint64_t focusChanged) {
    (void)removed, (void)removedCount, (void)focus;
    PhoneView *view = viewOf(host);
    if (focusChanged != 2) return view != nil; // Blood's own list. That of `spoken` in host.blood comes right after it and has more.
    [view describe:nodes count:count text:text length:length];
    return view != nil;
}

uint64_t blood_ui_a11y_announce(uint64_t host, const uint8_t *text, uint64_t length, uint64_t polite) {
    (void)polite;
    if (!viewOf(host) || !length) return 0;
    UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification, words(text, length, 0, length));
    return 1;
}

/// The only way into Blood. False when Blood failed in the call: then its answer is no use.
static BOOL called(void (^call)(void)) {
    call();
    if (!blood_last_trap_code()) return YES;
    NSLog(@"Clawban: Blood stopped: %s", blood_last_trap_msg());
    return NO;
}

/// Lies where a bar at the right edge has its room, and says when that is another.
@interface Beside : UIView
@property(nonatomic, copy) void (^moved)(void);
@end
@implementation Beside
- (void)layoutSubviews { [super layoutSubviews]; self.moved(); }
@end

#if __IPHONE_OS_VERSION_MAX_ALLOWED < 270100
// UIKit has it since iOS 27.1, and the SDK of an older Xcode doesn't say so.
@interface UIViewLayoutRegion (Bars)
+ (UIViewLayoutRegion *)layoutRegionForBarOnEdge:(UIRectEdge)edge extent:(CGFloat)extent;
@end
#endif

@implementation PhoneView {
    uint64_t _handle;
    CADisplayLink *_link;
    CGSize _size;
    /// How large the user wants text, and the setting that was asked for it.
    float _textSize;
    UIContentSizeCategory _textOf;
    /// A picture of the screen from before the event that is under way, and of each page that lies under this one, for the way back.
    UIView *_before;
    NSMutableArray<UIView *> *_under;
    /// A finger from the edge moves the page. What UIKit says of the safe area then goes by where the page is, so the last from before counts.
    BOOL _drags;
    UIEdgeInsets _safe;
    UIView *_dim;
    uint32_t _looks;
    /// In the background, where nothing may draw; the last frame had no room in Metal; Blood failed this view.
    BOOL _asleep, _again, _failed;

    UITouch *_finger;
    UIPanGestureRecognizer *_pan;
    UILongPressGestureRecognizer *_rest;
    /// From the left edge, one step back.
    UIScreenEdgePanGestureRecognizer *_edge;
    BOOL _holds;
    /// Whether a scroll goes across, where it was, and its speed once the finger is off, in points a second.
    BOOL _across;
    CGPoint _from;
    CGFloat _was, _speed;
    /// How far the finger went since the last frame, which takes it all at once: the screen shows no more than one place a frame.
    CGFloat _owes;
    /// When the frame before this one began.
    CFTimeInterval _frameAt;
    /// The board's columns go on to where one of them is at the edge, and have so far to go.
    BOOL _lands;
    CGFloat _left;

    /// What is selected in the chat: its handles, the one at the start first, its menu, and what the menu mustn't cover.
    NSArray<Grip *> *_grips;
    UIEditMenuInteraction *_menu;
    CGRect _seen;

    UITextView *_text;
    uint32_t _refills;
    Keys *_keys;
    /// What stands in `_keys` was marked; the keyboard is being changed or put away by this view itself.
    BOOL _marked, _changesKeys;
    /// Sits on the keyboard, or without one on the home indicator.
    UIView *_dock;
    CFTimeInterval _dockMoves;
    /// From iOS 27.1 on. The clock over it takes more room while something runs in the Dynamic Island.
    Beside *_beside;
#if DEBUG
    /// Something runs in the island, for the UI tests.
    BOOL _island;
#endif

    /// What turns while something works, each in a layer that cuts it off where its list ends.
    UIView *_spins;
    /// The web pages by their slots, and what they did while the app slept.
    NSMutableDictionary<NSNumber *, PageView *> *_pages;
    NSMutableArray<NSArray *> *_missed;
    /// Runs while nothing is drawn, for the times on screen.
    NSTimer *_clock;

    NSData *_nodes, *_nodeText;
    NSArray *_elements;
    NSDictionary<NSNumber *, Drawn *> *_byNode;
}

+ (Class)layerClass { return CAMetalLayer.class; }

- (instancetype)initWithFrame:(CGRect)frame {
    if (!(self = [super initWithFrame:frame])) return nil;
    _pan = [[UIPanGestureRecognizer alloc] initWithTarget:self action:@selector(panned)];
    _pan.maximumNumberOfTouches = 1;
    _rest = [[UILongPressGestureRecognizer alloc] initWithTarget:self action:@selector(rested)];
    _rest.minimumPressDuration = 0.35;
    // A press goes on under a resting finger unless a card is picked up.
    _rest.cancelsTouchesInView = NO;
    _edge = [[UIScreenEdgePanGestureRecognizer alloc] initWithTarget:self action:@selector(edged)];
    _edge.edges = UIRectEdgeLeft;
    for (UIGestureRecognizer *one in @[_pan, _rest, _edge]) {
        one.delegate = self;
        one.delaysTouchesEnded = NO;
        [self addGestureRecognizer:one];
    }
    _pages = [NSMutableDictionary dictionary];
    _under = [NSMutableArray array];
    _missed = [NSMutableArray array];
    _spins = [UIView new];
    _spins.userInteractionEnabled = NO;
    [self addSubview:_spins];

    _text = [Box new];
    _text.delegate = self;
    _text.hidden = YES;
    _text.backgroundColor = UIColor.clearColor;
    _text.textColor = [UIColor colorWithDynamicProvider:^UIColor *(UITraitCollection *t) { return [UIColor colorWithWhite:t.userInterfaceStyle == UIUserInterfaceStyleLight ? 0.13 : 0.93 alpha:1]; }];
    _text.textContainerInset = inBox;
    _text.textContainer.lineFragmentPadding = 0;
    [self addSubview:_text];

    __weak PhoneView *view = self;
    NSMutableArray *grips = [NSMutableArray array];
    for (int i = 0; i < 2; i++) {
        Grip *grip = [Grip new];
        grip.start = i == 0;
        grip.alpha = 0;
        grip.backgroundColor = UIColor.clearColor;
        grip.moved = ^(uint32_t step, CGPoint at) { [view grip:step start:i == 0 at:at]; };
        [self insertSubview:grip belowSubview:_text];
        [grips addObject:grip];
    }
    _grips = grips;
    _menu = [[UIEditMenuInteraction alloc] initWithDelegate:self];
    [self addInteraction:_menu];

    _keys = [Keys new];
    _keys.delegate = self;
    _keys.isAccessibilityElement = NO;
    _keys.alpha = 0.02; // Hidden, it wouldn't get the keyboard.
    _keys.tintColor = _keys.textColor = UIColor.clearColor;
    _keys.autocorrectionType = UITextAutocorrectionTypeNo;
    _keys.spellCheckingType = UITextSpellCheckingTypeNo;
    _keys.smartQuotesType = UITextSmartQuotesTypeNo;
    _keys.smartDashesType = UITextSmartDashesTypeNo;
    _keys.smartInsertDeleteType = UITextSmartInsertDeleteTypeNo;
    _keys.inlinePredictionType = UITextInlinePredictionTypeNo;
    _keys.onDelete = ^{ [view key:Delete text:@""]; };
    [_keys addTarget:self action:@selector(keysChanged) forControlEvents:UIControlEventEditingChanged];
    [self addSubview:_keys];

    _dock = [UIView new];
    _dock.hidden = YES;
    _dock.translatesAutoresizingMaskIntoConstraints = NO;
    [self addSubview:_dock];
    [NSLayoutConstraint activateConstraints:@[
        [_dock.leadingAnchor constraintEqualToAnchor:self.leadingAnchor], [_dock.widthAnchor constraintEqualToConstant:1],
        [_dock.heightAnchor constraintEqualToConstant:1], [_dock.topAnchor constraintEqualToAnchor:self.keyboardLayoutGuide.topAnchor],
    ]];
    [self findBeside];

    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(sleep) name:UIApplicationDidEnterBackgroundNotification object:nil];
    [center addObserver:self selector:@selector(wake) name:UIApplicationWillEnterForegroundNotification object:nil];
    [center addObserver:self selector:@selector(keyboardMoves:) name:UIKeyboardWillChangeFrameNotification object:nil];
    [self registerForTraitChanges:@[UITraitPreferredContentSizeCategory.class] withTarget:self action:@selector(setNeedsLayout)];
    [self registerForTraitChanges:@[UITraitUserInterfaceStyle.class] withTarget:self action:@selector(dressed)];
    return self;
}

/// UIKit moves its guide for such a bar with the clock and the island.
- (void)findBeside {
    if (@available(iOS 27.1, *)) {
        if (![UIViewLayoutRegion respondsToSelector:@selector(layoutRegionForBarOnEdge:extent:)]) return;
        UILayoutGuide *guide = [self layoutGuideForLayoutRegion:[UIViewLayoutRegion layoutRegionForBarOnEdge:UIRectEdgeRight extent:64]];
        _beside = [Beside new];
        _beside.userInteractionEnabled = NO;
        _beside.translatesAutoresizingMaskIntoConstraints = NO;
        __weak PhoneView *view = self;
        _beside.moved = ^{ [view setNeedsLayout]; };
        [self insertSubview:_beside atIndex:0];
        [NSLayoutConstraint activateConstraints:@[
            [_beside.leadingAnchor constraintEqualToAnchor:guide.leadingAnchor], [_beside.trailingAnchor constraintEqualToAnchor:guide.trailingAnchor],
            [_beside.topAnchor constraintEqualToAnchor:guide.topAnchor], [_beside.bottomAnchor constraintEqualToAnchor:guide.bottomAnchor],
        ]];
    }
}

- (void)dealloc {
    uint64_t handle = _handle;
    // It may fail too, but nothing comes after it.
    for (PageView *page in _pages.allValues) [page close];
    [_clock invalidate];
    if (handle) called(^{ phone_close(handle); });
    if (_metal) ui_metal_destroy(_metal);
}

// MARK: Calls into Blood

/// A call for this view, which draws only while one runs. When Blood fails in it, that was the last, and the app gets another view.
- (BOOL)ran:(void (^)(uint64_t handle))call {
    if (_failed || _asleep || drawing) return NO;
    drawing = self;
    drawingHandle = _handle;
    BOOL went = called(^{ call(self->_handle); });
    drawing = nil;
    drawingHandle = 0;
    if (went) return YES;
    _failed = YES;
    _link.paused = YES;
    // Not here: UIKit may be in the middle of something with this view.
    dispatch_async(dispatch_get_main_queue(), ^{ phoneFailed(self); });
    return NO;
}

/// Tells Blood what the phone takes of the screen, lets it have its turn, and puts the text view where it left room.
- (void)turn:(uint32_t (^)(uint64_t handle))turn {
    if (!_handle) return;
    UIEdgeInsets safe = _drags ? _safe : self.safeAreaInsets;
    BOOL light = self.traitCollection.userInterfaceStyle == UIUserInterfaceStyleLight;
    if (_textOf != self.traitCollection.preferredContentSizeCategory) {
        _textOf = self.traitCollection.preferredContentSizeCategory;
        _textSize = (float)([[UIFontMetrics defaultMetrics] scaledValueForValue:17 compatibleWithTraitCollection:self.traitCollection] / 17);
    }
    float text = _textSize;
    // While the keyboard moves, what is drawn goes with it.
    BOOL moves = CACurrentMediaTime() < _dockMoves;
    CALayer *dock = moves ? _dock.layer.presentationLayer ?: _dock.layer : _dock.layer;
    float bottom = (float)MAX(safe.bottom, self.bounds.size.height - dock.frame.origin.y);
    BOOL typing = bottom > safe.bottom + 1;
    float clock = 0, foot = 0;
    if (_beside.frame.size.height > 0) {
        clock = (float)CGRectGetMinY(_beside.frame);
        foot = (float)(self.bounds.size.height - CGRectGetMaxY(_beside.frame));
    }
#if DEBUG
    // A column for the clock at the right, on phones that have none.
    if (asked(@"-beside")) {
        safe.right = 84;
        clock = _island ? 215 : 174;
    }
#endif
    int32_t zone = (int32_t)NSTimeZone.localTimeZone.secondsFromGMT;
    if (![self ran:^(uint64_t h) { phone_room(h, text, (float)safe.left, (float)safe.top, (float)safe.right, bottom, (typing ? 1u : 0) | (light ? 2u : 0), zone, clock, foot); }]) return;
    __block uint32_t wants = 0, refills = 0;
    __block Field field = { 0 };
    if (![self ran:^(uint64_t h) { wants = turn(h); }]) return;
    if (![self ran:^(uint64_t h) { refills = phone_field(h, (float *)&field, sizeof field / sizeof(float)); }]) return;
    _holds = (wants & Holds) != 0;
    if (![self placeGrips:(wants & Menu) != 0]) return;
    [UIView performWithoutAnimation:^{ [self place:field refills:refills]; }];
    // The keyboard waits for the finger: it may only scroll.
    if (!_finger || _keys.isFirstResponder) [self type:(wants & Types) != 0 secret:(wants & Secret) != 0 other:(wants & Other) != 0];
    if (![self placePages] || ![self placeSpins]) return;
    [self went:wants];
    [self wears];
    if (wants & Link) [self openLinks];
    if (wants & Sends) [self tellMac];
    if (wants & Tells) [self tellPages];
    if (wants & Shares) [self share];
    if (wants & NewScreen && UIAccessibilityIsVoiceOverRunning()) UIAccessibilityPostNotification(UIAccessibilityScreenChangedNotification, nil);
    _link.paused = _failed || !(_again || _holds || _speed || self.pans || moves || (wants & WantsFrame) || (_finger && asked(@"-layouts")) || self.gripped);
    [self wind];
}

/// Once nothing has moved for a while, the next web page is made ahead, so that no scroll waits for one.
- (void)rests { if (_link.paused && !_asleep && !_failed && !_finger) [PageView prepareIn:self]; }

/// With nothing to draw, the times on screen still go on.
- (void)wind {
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(rests) object:nil];
    if (_link.paused) [self performSelector:@selector(rests) withObject:nil afterDelay:0.4];
    [_clock invalidate];
    _clock = nil;
    __block int64_t due = -1;
    if (!_link.paused || ![self ran:^(uint64_t h) { due = phone_due(h); }] || due < 0) return;
    __weak PhoneView *view = self;
    _clock = [NSTimer scheduledTimerWithTimeInterval:(double)due / 1000 + 0.02 repeats:NO block:^(NSTimer *timer) {
        (void)timer;
        PhoneView *now = view;
        if (now) [now send:Tick at:CGPointMake(now->_size.width, now->_size.height)];
    }];
}

- (void)send:(uint32_t)kind mods:(uint32_t)mods a:(int32_t)a b:(int32_t)b {
    [self turn:^uint32_t(uint64_t h) { return phone_event(h, kind, mods, a, b, now(), UIAccessibilityIsReduceMotionEnabled()); }];
}
- (void)send:(uint32_t)kind at:(CGPoint)at { [self send:kind mods:0 a:sixteenths(at.x) b:sixteenths(at.y)]; }

- (void)hold:(uint32_t)step {
    CGPoint at = [_rest locationInView:self];
    [self turn:^uint32_t(uint64_t h) { return phone_hold(h, step, (float)at.x, (float)at.y, now()); }];
}

// MARK: Frames

- (void)didMoveToWindow {
    [super didMoveToWindow];
    [_link invalidate];
    _link = nil;
    if (!self.window) return;
    _link = [CADisplayLink displayLinkWithTarget:self selector:@selector(tick)];
    // Without a range, iOS holds an app that draws itself at 60 on a screen that can do 120.
    _link.preferredFrameRateRange = CAFrameRateRangeMake(80, 120, 120);
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}

- (void)layoutSubviews {
    [super layoutSubviews];
    CGSize size = CGSizeMake(floor(self.bounds.size.width), floor(self.bounds.size.height));
    float scale = (float)self.traitCollection.displayScale;
    if (_failed || !self.window || size.width < 1 || size.height < 1 || scale <= 0) return;
    if (!_metal) {
        _metal = ui_metal_create((__bridge void *)self.layer, (uint32_t)size.width, (uint32_t)size.height, scale, false);
        NSData *folder = [[PhoneView folder] dataUsingEncoding:NSUTF8StringEncoding];
        if (![self ran:^(uint64_t h) { (void)h; self->_handle = phone_open(folder.bytes, folder.length, phoneFaults()); }]) return;
        _looks = PhoneView.looks == UIUserInterfaceStyleUnspecified ? 0 : PhoneView.looks == UIUserInterfaceStyleLight ? 1 : 2;
        if (![self ran:^(uint64_t h) { phone_dress(h, self->_looks); }]) return;
        [self meetsMac];
    } else if (!CGSizeEqualToSize(_size, size)) {
        ui_metal_resize(_metal, (uint32_t)size.width, (uint32_t)size.height, scale);
        [self forgets:0]; // They have another shape.
    }
    _size = size;
    // Of the size it has already, Blood only draws again.
    [self send:Resize at:CGPointMake(size.width, size.height)];
}

/// Where Blood keeps the words that weren't sent: readable only while the phone is unlocked, and in no backup.
+ (NSString *)folder {
    NSFileManager *files = NSFileManager.defaultManager;
    NSURL *folder = [[files URLsForDirectory:NSApplicationSupportDirectory inDomains:NSUserDomainMask].firstObject URLByAppendingPathComponent:@"Unsent"];
    // A UI test begins without what the one before it left.
    static BOOL emptied;
    if (!emptied && asked(@"-fresh")) [files removeItemAtURL:folder error:nil];
    emptied = YES;
    [files createDirectoryAtURL:folder withIntermediateDirectories:YES
                     attributes:@{ NSFilePosixPermissions: @0700, NSFileProtectionKey: NSFileProtectionComplete } error:nil];
    [folder setResourceValue:@YES forKey:NSURLIsExcludedFromBackupKey error:nil];
    return folder.path;
}

- (void)safeAreaInsetsDidChange { [super safeAreaInsetsDidChange]; if (!_drags) [self setNeedsLayout]; }

- (void)sleep {
    // A card in hand goes back: no finger is on it when the app returns.
    if (_holds) [self hold:TakenAway];
    if (self.gripped) { BOOL start = self.gripped.start; self.gripped.finger = nil; [self grip:TakenAway start:start at:CGPointZero]; }
    // And a press is none. Blood hears nothing any more once it sleeps.
    if (_finger) [self letGo];
    [self ran:^(uint64_t h) { phone_saves(h); }];
    // Marked words are finished now: iOS wouldn't have them any more when the app returns.
    [self unmark];
    [self forget];
    _speed = 0;
    _asleep = YES;
    [MacConnection.shared sleep];
    _link.paused = YES;
    [_clock invalidate];
}
- (void)wake {
    // Also said at the start.
    if (!_asleep) return;
    _asleep = NO;
    [self setNeedsLayout];
    [MacConnection.shared wake];
    dispatch_async(dispatch_get_main_queue(), ^{ [self hearMac]; });
    NSArray *missed = _missed;
    _missed = [NSMutableArray array];
    for (NSArray *one in missed) [self page:[one[0] unsignedIntValue] did:[one[1] intValue] text:one[2]];
#if DEBUG
    if (asked(@"-fault")) [self ran:^(uint64_t h) { phone_typed(h, NULL, 1, 0); }];
    _island = !_island;
    if (asked(@"-resizes")) {
        // Large text, and the normal size the next time.
        static BOOL large;
        large = !large;
        self.traitOverrides.preferredContentSizeCategory = large ? UIContentSizeCategoryAccessibilityLarge : UIContentSizeCategoryLarge;
    }
#endif
}

- (void)keyboardMoves:(NSNotification *)note {
    _dockMoves = CACurrentMediaTime() + [note.userInfo[UIKeyboardAnimationDurationUserInfoKey] doubleValue] + 0.1;
    _link.paused = _asleep || _failed;
}

#if DEBUG
/// With -paces: scrolls what is in the middle of Captain, the Inbox and the Board up and down, and says how long the frames of each took.
- (BOOL)paces {
    enum { Each = 300 };
    static double took[Each], sorted[Each];
    static int n;
    NSArray<NSString *> *places = @[@"Captain", @"Inbox", @"Board"];
    if (!asked(@"-paces") || n >= Each * (int)places.count) return NO;
    // As a user would, after the app is there and has had a moment.
    static CFTimeInterval began;
    if (!began) { began = CACurrentMediaTime(); [self performSelector:@selector(tick) withObject:nil afterDelay:1.2]; return NO; }
    if (CACurrentMediaTime() < began + 1.2) return NO;
    int at = n % Each;
    NSString *place = places[(NSUInteger)(n / Each)];
    if (!at) {
        for (id one in self.accessibilityElements) if ([one isKindOfClass:Drawn.class] && [[one accessibilityLabel] hasPrefix:place]) { [one accessibilityActivate]; break; }
        [self send:Move at:CGPointMake(_size.width / 2, _size.height / 2)];
    }
    uint64_t from = now();
    [self scroll:n++ / 75 % 2 ? 14 : -14];
    took[at] = sorted[at] = (double)(now() - from) / 1e6;
    if (at < Each - 1) return YES;
    qsort_b(sorted, Each, sizeof *sorted, ^int(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return x < y ? -1 : x > y; });
    NSMutableString *slow = [NSMutableString string];
    for (int i = 0; i < Each; i++) if (took[i] > 8) [slow appendFormat:@" %d:%.0f", i, took[i]];
    NSLog(@"Clawban paces %@: half %.2f ms, 95%% %.2f, 99%% %.2f, over 8 ms:%@", place, sorted[Each / 2], sorted[Each * 95 / 100], sorted[Each * 99 / 100], slow.length ? slow : @" none");
    return YES;
}
#endif

- (void)tick {
#if DEBUG
    if (self.paces) { _link.paused = NO; return; }
#endif
    // By the screen's own beat: the time at which this runs is a little off each time, and what glides would tremble.
    CFTimeInterval gone = MIN(MAX(_link.timestamp - _frameAt, 0), 0.1);
    _frameAt = _link.timestamp;
    if (_finger && asked(@"-layouts")) [self setNeedsLayout];
    if (_speed) [self glide:gone];
    if (_holds) { [self hold:There]; return; }
    if (self.gripped) { [self grip:There start:self.gripped.start at:self.gripped.place]; return; }
    // A scroll brings the time along, so it is a frame by itself.
    if (!_again && [self scrolls]) return;
    [self send:_again ? Resize : Tick at:CGPointMake(_size.width, _size.height)];
}

- (uint64_t)painted:(uint64_t (^)(UiMetal *))paint {
    uint64_t before = ui_metal_dropped_frames(_metal), took = paint(_metal);
    _again = ui_metal_dropped_frames(_metal) != before || (_finger && asked(@"-drops"));
    return took;
}

// MARK: Fingers

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (_finger) return;
    _from = [touches.anyObject locationInView:self];
    if (_speed) {
        // A tap on a list that still moves stops it, and presses nothing. Beside it every tap counts.
        // Columns on their way to the edge get there, unless a finger moves them.
        // Under a point a frame it looks still, or it is at its end already: then the tap is meant for what is under it.
        BOOL looksStill = !_lands && fabs(_speed) < 60;
        if (!_lands) _speed = 0;
        __block BOOL stops = !looksStill;
        if (stops) [self ran:^(uint64_t h) { stops = phone_stops(h, (float)self->_from.x, (float)self->_from.y); }];
        if (stops) return;
    }
    // What an input method has marked belongs to the field it was typed in, not to the one under the finger.
    if (_marked) [self unmark];
    _finger = touches.anyObject;
    [self send:Down at:_from];
    if (asked(@"-sleeps")) {
        static BOOL slept;
        if (!slept) { slept = YES; [self sleep]; [self wake]; }
    }
}
- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (!_finger || ![touches containsObject:_finger]) return;
    CGPoint at = [_finger locationInView:self];
    _finger = nil;
    [self pictures];
    [self send:Up at:at];
    _before = nil;
}
- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (_finger && [touches containsObject:_finger]) [self letGo];
}
/// The press under the finger is none.
- (void)letGo {
    _finger = nil;
    [self send:UI_EV_BLUR mods:0 a:0 b:0];
}

- (BOOL)gestureRecognizerShouldBegin:(UIGestureRecognizer *)one {
    if (one != _edge) return one != _pan || !_holds;
    __block BOOL goes = NO;
    if (!_holds) [self ran:^(uint64_t h) { goes = phone_has_edge(h); }];
    return goes;
}
/// Lists and web pages wait for it. It is none at once, unless the finger starts at the edge.
- (BOOL)gestureRecognizer:(UIGestureRecognizer *)one shouldBeRequiredToFailByGestureRecognizer:(UIGestureRecognizer *)other { return one == _edge && other != _rest; }
- (BOOL)gestureRecognizer:(UIGestureRecognizer *)one shouldRecognizeSimultaneouslyWithGestureRecognizer:(UIGestureRecognizer *)other {
    return (one == _pan && other == _rest) || (one == _rest && other == _pan);
}
- (BOOL)gestureRecognizer:(UIGestureRecognizer *)one shouldReceiveTouch:(UITouch *)touch {
    if (one == _edge) return ![touch.view isKindOfClass:Grip.class];
    if ([touch.view isDescendantOfView:_text] || [touch.view isKindOfClass:Grip.class]) return NO;
    for (PageView *page in _pages.allValues) {
        if (![touch.view isDescendantOfView:page]) continue;
        // One that doesn't scroll itself moves with the list it stands in, wherever the finger is. The view hears of no touch in it.
        if (page.scrolls || one != _pan) return NO;
        _speed = 0;
        _from = [touch locationInView:self];
    }
    return YES;
}

- (void)rested {
    switch (_rest.state) {
        case UIGestureRecognizerStateBegan:
            if (_pan.state == UIGestureRecognizerStateBegan || _pan.state == UIGestureRecognizerStateChanged) return;
            [self hold:Began];
            if (!_holds) return;
            if (_finger) [self letGo];
            [[[UIImpactFeedbackGenerator alloc] initWithStyle:UIImpactFeedbackStyleMedium] impactOccurred];
            break;
        case UIGestureRecognizerStateChanged: break; // Every frame looks where the finger is.
        case UIGestureRecognizerStateEnded: if (_holds) { [self hold:There]; [self hold:LetGo]; } break;
        default: if (_holds) [self hold:TakenAway];
    }
}

- (void)edged {
    if (_drags || (_edge.state == UIGestureRecognizerStateBegan && [self lifts])) { [self drags]; return; }
    if (_edge.state != UIGestureRecognizerStateChanged || [_edge translationInView:self].x < 50) return;
    // Once for each finger.
    _edge.enabled = NO;
    _edge.enabled = YES;
    _speed = 0;
    [self pictures];
    [self turn:^uint32_t(uint64_t h) { return phone_edge(h, now()); }];
    _before = nil;
}

- (BOOL)pans { return _pan.state == UIGestureRecognizerStateBegan || _pan.state == UIGestureRecognizerStateChanged; }

- (void)panned {
    CGPoint gone = [_pan translationInView:self], speed = [_pan velocityInView:self];
    if (_pan.state == UIGestureRecognizerStateBegan) {
        // UIKit counts from here, where the finger has already gone a little.
        CGPoint at = [_pan locationInView:self];
        _across = fabs(at.x - _from.x) > fabs(at.y - _from.y);
        _was = _speed = _owes = 0;
        if (!_across && at.y > _from.y) { [_text resignFirstResponder]; [_keys resignFirstResponder]; }
        // Blood scrolls what is under the place it last heard of.
        [self send:Move at:_from];
    }
    CGFloat to = _across ? gone.x : gone.y;
    _owes += to - _was;
    _was = to;
    _link.paused = _failed || _asleep;
    if (self.pans) return;
    BOOL ended = _pan.state == UIGestureRecognizerStateEnded;
    if (!_across) {
        // A sheet under the finger goes on by itself.
        [self scrolls];
        __block BOOL sheet = NO;
        [self ran:^(uint64_t h) { sheet = phone_lets_go(h, ended ? (float)speed.y : 0); }];
        if (sheet) { _speed = _owes = 0; _link.paused = _failed || _asleep; return; }
    }
    if (!ended) return;
    // Where the columns land is asked of where they are.
    [self scrolls];
    _speed = _across ? speed.x : speed.y;
    if (fabs(_speed) < 60) _speed = 0;
    _lands = NO;
    if (_across) {
        __block float left = NAN;
        CGFloat gone = _speed;
        [self ran:^(uint64_t h) { left = phone_lands(h, (float)gone); }];
        if (!isnan(left)) { _lands = YES; _left = left; _speed = left; }
    }
    _frameAt = _link.timestamp;
    // The last piece of the way had a turn, which may have stopped it.
    if (_speed) _link.paused = _failed || _asleep;
}
/// Hands Blood what is owed, in the sixteenths it counts in; the rest waits for the next frame. False when there is nothing.
- (BOOL)scrolls {
    int32_t by = sixteenths(_owes);
    if (!by) return NO;
    _owes -= by / 16.0;
    [self send:Scroll mods:UI_WHEEL_PRECISE a:_across ? by : 0 b:_across ? 0 : by];
    return YES;
}
- (void)scroll:(CGFloat)by { _owes += by; [self scrolls]; }

/// After the finger is off: slower by the rate of a UIScrollView. `gone` is how long the frame was.
- (void)glide:(CFTimeInterval)gone {
    if (_lands) {
        CGFloat part = fabs(_left) < 0.5 ? _left : _left * (1 - exp(-12 * gone));
        _left -= part;
        if (!_left) _speed = 0;
        _owes += part;
        return;
    }
    // How far it goes while it slows down, and not at the speed it began with: the way is the same at 60 frames and at 120.
    double slows = log(UIScrollViewDecelerationRateNormal) * 1000, left = exp(slows * gone);
    _owes += _speed * (left - 1) / slows;
    _speed *= left;
    if (fabs(_speed) < 8) _speed = 0;
}

// MARK: From page to page

/// The pages themselves are moved by Core Animation, which draws nothing anew for it, so they go at the screen's full rate whatever is on them.

+ (UIColor *)ground {
    return [UIColor colorWithDynamicProvider:^UIColor *(UITraitCollection *t) {
        return t.userInterfaceStyle == UIUserInterfaceStyleLight ? [UIColor colorWithRed:0xF5 / 255.0 green:0xF5 / 255.0 blue:0xF8 / 255.0 alpha:1] : [UIColor colorWithRed:0x0E / 255.0 green:0x0E / 255.0 blue:0x11 / 255.0 alpha:1];
    }];
}

+ (UIUserInterfaceStyle)looks {
    if (asked(@"-fresh")) return UIUserInterfaceStyleUnspecified;
    NSInteger looks = [NSUserDefaults.standardUserDefaults integerForKey:@"looks"];
    return looks == 1 ? UIUserInterfaceStyleLight : looks == 2 ? UIUserInterfaceStyleDark : UIUserInterfaceStyleUnspecified;
}

/// The user picked another look in Settings.
- (void)wears {
    __block uint32_t looks = 0;
    if (![self ran:^(uint64_t h) { looks = phone_looks(h); }] || looks == _looks) return;
    _looks = looks;
    if (!asked(@"-fresh")) [NSUserDefaults.standardUserDefaults setInteger:looks forKey:@"looks"];
    UIWindow *window = self.window;
    // Not in the middle of a turn, which the new look needs another of.
    dispatch_async(dispatch_get_main_queue(), ^{ window.overrideUserInterfaceStyle = looks == 1 ? UIUserInterfaceStyleLight : looks == 2 ? UIUserInterfaceStyleDark : UIUserInterfaceStyleUnspecified; });
}

/// The phone has another look now. One goes over into the other.
- (void)dressed {
    [self forgets:0];
    if (!_metal || _asleep) return;
    [self pictures];
    UIView *old = _before;
    _before = nil;
    [self send:Resize at:CGPointMake(_size.width, _size.height)];
    if (old) [self fades:old for:0.25];
}

- (void)pictures {
    if (!self.superview || _asleep || _drags) { _before = nil; return; }
    _before = [self snapshotViewAfterScreenUpdates:NO];
    _before.userInteractionEnabled = NO;
    _before.accessibilityElementsHidden = YES;
}

static CAAnimation *slide(CGFloat from, CGFloat to) {
    CASpringAnimation *all = [[CASpringAnimation alloc] initWithPerceptualDuration:0.36 bounce:0];
    all.keyPath = @"transform.translation.x";
    all.fromValue = @(from);
    all.toValue = @(to);
    all.duration = all.settlingDuration;
    all.preferredFrameRateRange = CAFrameRateRangeMake(80, 120, 120);
    return all;
}

- (void)fades:(UIView *)old for:(NSTimeInterval)seconds {
    old.frame = self.frame;
    [self.superview insertSubview:old aboveSubview:self];
    [UIView animateWithDuration:seconds delay:0 options:UIViewAnimationOptionCurveEaseOut | UIViewAnimationOptionAllowUserInteraction animations:^{ old.alpha = 0; } completion:^(BOOL done) {
        (void)done;
        [old removeFromSuperview];
        old.alpha = 1;
    }];
}

/// What is under the page in front is a little darker, the more so the further in front that is.
- (UIView *)dimBelow:(UIView *)front {
    UIView *dim = [[UIView alloc] initWithFrame:self.superview.bounds];
    dim.backgroundColor = UIColor.blackColor;
    dim.userInteractionEnabled = NO;
    [self.superview insertSubview:dim belowSubview:front];
    return dim;
}
- (CGFloat)dark { return self.traitCollection.userInterfaceStyle == UIUserInterfaceStyleLight ? 0.10 : 0.35; }

/// Lets go of the pictures of pages before, all but the first `from`.
- (void)forgets:(NSUInteger)from {
    while (_under.count > from) {
        [_under.lastObject removeFromSuperview];
        [_under removeLastObject];
    }
}
/// After a turn that went somewhere: the new page comes over the old one, or the old one goes and shows what was under it.
- (void)went:(uint32_t)wants {
    if (!(wants & (Deeper | WentBack | Elsewhere))) return;
    UIView *old = _before, *front = nil;
    _before = nil;
    if (wants & Deeper) [_under addObject:old ?: [UIView new]];
    else if (wants & WentBack && _under.count) [self forgets:_under.count - 1];
    else {
        __block uint32_t deep = 0;
        [self ran:^(uint64_t h) { deep = phone_deep(h); }];
        if (!deep) [self forgets:0];
    }
    if (!old || _drags) return;
    if (wants & Elsewhere) [[UISelectionFeedbackGenerator new] selectionChanged];
    if (wants & Elsewhere || UIAccessibilityIsReduceMotionEnabled()) { [self fades:old for:0.15]; return; }
    CGFloat wide = self.bounds.size.width, far = wide * 0.3, dark = self.dark;
    BOOL deeper = (wants & Deeper) != 0;
    old.frame = self.frame;
    if (deeper) [self.superview insertSubview:old belowSubview:self];
    else [self.superview insertSubview:old aboveSubview:self];
    front = deeper ? self : old;
    UIView *dim = [self dimBelow:front];
    [CATransaction begin];
    [CATransaction setCompletionBlock:^{
        // The page before stays right under this one, which hides it: out of the window a picture of a Metal layer loses what it shows.
        if (![self->_under containsObject:old]) [old removeFromSuperview];
        [old.layer removeAllAnimations];
        [dim removeFromSuperview];
    }];
    // The view stays where it is for UIKit, and with it its safe area.
    [self.layer addAnimation:slide(deeper ? wide : -far, 0) forKey:@"page"];
    CAAnimation *goes = slide(0, deeper ? -far : wide);
    goes.fillMode = kCAFillModeForwards;
    goes.removedOnCompletion = NO;
    [old.layer addAnimation:goes forKey:@"page"];
    CABasicAnimation *dims = [CABasicAnimation animationWithKeyPath:@"opacity"];
    dims.fromValue = @(deeper ? 0 : dark);
    dims.toValue = @(deeper ? dark : 0);
    dims.duration = 0.36;
    dims.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionEaseOut];
    dims.fillMode = kCAFillModeForwards;
    dims.removedOnCompletion = NO;
    [dim.layer addAnimation:dims forKey:@"page"];
    [CATransaction commit];
}

/// A finger from the edge takes the page in front along, if there is a picture of the one under it.
- (BOOL)lifts {
    __block uint32_t deep = 0;
    [self ran:^(uint64_t h) { deep = phone_deep(h); }];
    if (!deep || !_under.count || !self.superview || UIAccessibilityIsReduceMotionEnabled()) return NO;
    _speed = _owes = 0;
    [_text resignFirstResponder];
    [_keys resignFirstResponder];
    _safe = self.safeAreaInsets;
    _drags = YES;
    UIView *under = _under.lastObject;
    under.frame = self.superview.bounds;
    [self.superview insertSubview:under belowSubview:self];
    _dim = [self dimBelow:self];
    return YES;
}
- (void)leans:(CGFloat)x {
    CGFloat wide = self.bounds.size.width, part = wide > 0 ? MIN(MAX(x / wide, 0), 1) : 0;
    self.transform = CGAffineTransformMakeTranslation(MAX(x, 0), 0);
    _under.lastObject.transform = CGAffineTransformMakeTranslation(-0.3 * wide * (1 - part), 0);
    _dim.alpha = self.dark * (1 - part);
}
- (void)drags {
    CGFloat x = [_edge translationInView:self.superview].x, speed = [_edge velocityInView:self.superview].x, wide = self.bounds.size.width;
    if (_edge.state == UIGestureRecognizerStateBegan || _edge.state == UIGestureRecognizerStateChanged) { [self leans:x]; return; }
    BOOL goes = _edge.state == UIGestureRecognizerStateEnded && x + speed * 0.2 > wide / 2;
    CGFloat way = (goes ? wide : 0) - MAX(x, 0);
    _edge.enabled = NO;
    [UIView animateWithDuration:0.34 delay:0 usingSpringWithDamping:1 initialSpringVelocity:fabs(way) > 1 ? speed / way : 0 options:UIViewAnimationOptionAllowUserInteraction
                     animations:^{ [self leans:goes ? wide : 0]; } completion:^(BOOL done) { (void)done; [self lands:goes]; }];
}
- (void)lands:(BOOL)goes {
    UIView *under = _under.lastObject;
    // Blood draws the page before, behind its picture, which then goes.
    if (goes) [self turn:^uint32_t(uint64_t h) { return phone_edge(h, now()); }];
    self.transform = CGAffineTransformIdentity;
    under.transform = CGAffineTransformIdentity;
    [_dim removeFromSuperview];
    _dim = nil;
    _drags = NO;
    _edge.enabled = YES;
    if (goes && under) [self fades:under for:0.12];
    [self setNeedsLayout];
}

// MARK: Selected text

- (Grip *)gripped { for (Grip *one in _grips) if (one.finger) return one; return nil; }
- (void)grip:(uint32_t)step start:(BOOL)start at:(CGPoint)at {
    if (step == Began) { [_menu dismissMenu]; _speed = 0; }
    [self turn:^uint32_t(uint64_t h) { return phone_grip(h, step, start, (float)at.x, (float)at.y, now()); }];
}

/// Puts the handles where Blood has the ends of the selection now, and opens the menu. False once Blood failed.
- (BOOL)placeGrips:(BOOL)opens {
    __block Chosen all = { 0 };
    if (![self ran:^(uint64_t h) { phone_chosen(h, (float *)&all, sizeof all / sizeof(float)); }]) return NO;
    // When a finger drags one end past the other, the two handles change places under it, and Blood still moves the same end.
    [UIView performWithoutAnimation:^{ self->_grips[0].end = all.from; self->_grips[1].end = all.to; }];
    CGRect seen = CGRectMake(all.x, all.y, all.w, all.h);
    BOOL moved = !CGRectEqualToRect(seen, _seen);
    _seen = seen;
    if (opens) {
        // The menu that was picked in goes first.
        __weak PhoneView *view = self;
        dispatch_async(dispatch_get_main_queue(), ^{ [view openMenu]; });
    } else if (moved) {
        if (CGRectIsEmpty(seen)) [_menu dismissMenu]; else [_menu updateVisibleMenuPositionAnimated:NO];
    }
    return YES;
}
- (void)openMenu {
    if (_failed || _asleep || CGRectIsEmpty(_seen)) return;
    [_menu presentEditMenuWithConfiguration:[UIEditMenuConfiguration configurationWithIdentifier:nil sourcePoint:CGPointMake(CGRectGetMidX(_seen), CGRectGetMinY(_seen))]];
}
- (CGRect)editMenuInteraction:(UIEditMenuInteraction *)menu targetRectForConfiguration:(UIEditMenuConfiguration *)configuration {
    (void)menu, (void)configuration;
    return CGRectInset(_seen, 0, -knob);
}
/// Only our own: what iOS suggests is for the box, if that has the keyboard.
- (UIMenu *)editMenuInteraction:(UIEditMenuInteraction *)menu menuForConfiguration:(UIEditMenuConfiguration *)configuration suggestedActions:(NSArray<UIMenuElement *> *)suggested {
    (void)menu, (void)configuration, (void)suggested;
    __weak PhoneView *view = self;
    NSMutableArray *all = [NSMutableArray array];
    [@[@"Copy", @"Select All", @"Copy Message"] enumerateObjectsUsingBlock:^(NSString *name, NSUInteger what, BOOL *stop) {
        (void)stop;
        [all addObject:[UIAction actionWithTitle:name image:nil identifier:nil handler:^(UIAction *action) { (void)action; [view choose:(uint32_t)what]; }]];
    }];
    return [UIMenu menuWithChildren:all];
}
- (void)choose:(uint32_t)what { [self turn:^uint32_t(uint64_t h) { return phone_choose(h, what, now()); }]; }

// MARK: The text box

- (void)place:(Field)field refills:(uint32_t)refills {
    BOOL shown = field.shown != 0;
    if (_text.font.pointSize != field.size) _text.font = [UIFont systemFontOfSize:field.size];
    // Setting it lays a text view out anew, also when it stays where it is.
    CGRect at = CGRectMake(field.x, field.y, field.w, field.h);
    if (shown && !CGRectEqualToRect(_text.frame, at)) _text.frame = at;
    if (!shown && _text.isFirstResponder) [_text resignFirstResponder];
    if (_text.hidden == shown) _elements = nil;
    _text.hidden = !shown;
    if (_text.scrollEnabled != (field.h >= field.high)) _text.scrollEnabled = field.h >= field.high;
    if (refills == _refills) return;
    _text.text = [self wordsFor:NO];
    _refills = refills;
    if (_text.text.length) [self textViewDidChange:_text];
}

/// What is in the box, or what it is for.
- (NSString *)wordsFor:(BOOL)hint {
    return [self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_words(h, hint, out, room); }] ?: @"";
}

- (void)textViewDidChange:(UITextView *)view {
    NSData *text = [view.text dataUsingEncoding:NSUTF8StringEncoding];
    float high = (float)ceil([view sizeThatFits:CGSizeMake(view.bounds.size.width, CGFLOAT_MAX)].height);
    if ([self ran:^(uint64_t h) { phone_typed(h, text.bytes, text.length, high); }]) [self send:Tick at:CGPointMake(_size.width, _size.height)];
}

// MARK: Blood's own fields

/// The keyboard comes and goes with the focus of a field that Blood draws. The one for a secret learns, suggests and keeps nothing.
- (void)type:(BOOL)on secret:(BOOL)secret other:(BOOL)other {
    if (!on && !_keys.isFirstResponder) return;
#if DEBUG
    // For the UI tests: any field stands for one with a secret. And what was typed is with Blood, and no longer here.
    secret |= asked(@"-secret");
    NSAssert(_keys.markedTextRange || !_keys.hasText, @"typed words stayed in the hidden field");
#endif
    _changesKeys = YES;
    // What was marked in another field mustn't go into this one. Blood dropped it there as the focus went.
    if (other) [self forget];
    if (on && secret != _keys.secureTextEntry) {
        [self forget];
        _keys.secureTextEntry = secret;
        // Without a type of its own, iOS offers saved passwords for a secure field and to save this one. A code from Messages is all that
        // this type may offer, and only a tap on it types it.
        _keys.textContentType = secret ? UITextContentTypeOneTimeCode : nil;
        _keys.autocapitalizationType = secret ? UITextAutocapitalizationTypeNone : UITextAutocapitalizationTypeSentences;
        if (_keys.isFirstResponder) [_keys reloadInputViews];
    }
    if (on && !_keys.isFirstResponder) [_keys becomeFirstResponder];
    if (!on) { [self forget]; [_keys resignFirstResponder]; }
#if DEBUG
    // For the UI tests: words as an input method marks them, once.
    static BOOL marks;
    if (on && !marks && asked(@"-marks")) {
        marks = YES;
        dispatch_async(dispatch_get_main_queue(), ^{
            [self->_keys setMarkedText:@"ni" selectedRange:NSMakeRange(2, 0)];
            if (!self->_marked) [self keysChanged];
        });
    }
#endif
    _changesKeys = NO;
}
/// Nothing that was typed stays in UIKit's field.
- (void)forget {
    _marked = NO;
    if (_keys.hasText) _keys.text = @"";
}
- (void)key:(uint32_t)step text:(NSString *)text {
    NSData *all = [text dataUsingEncoding:NSUTF8StringEncoding];
    [self turn:^uint32_t(uint64_t h) { return phone_keyed(h, step, all.bytes, all.length, now()); }];
}
- (void)keysChanged {
    NSString *text = _keys.text ?: @"";
    if (_keys.markedTextRange) {
        _marked = YES;
        [self key:Marked text:text];
        return;
    }
    BOOL was = _marked;
    [self forget];
    // Marked words that were all deleted end with none.
    if (text.length || was) [self key:was ? WordsThatWereMarked : Words text:text];
}
- (BOOL)textFieldShouldReturn:(UITextField *)field {
    // Return first takes what an input method has marked, as on the Mac.
    if (field.markedTextRange) [self unmark]; else [self key:Return text:@""];
    return NO;
}
- (void)unmark {
    [_keys unmarkText];
    if (_marked) [self keysChanged];
}
/// The keyboard was put away by a finger or by iOS: the field in Blood loses the focus, or the keyboard would come again.
- (void)textFieldDidEndEditing:(UITextField *)field {
    (void)field;
    [self forget];
    if (!_changesKeys && !_asleep) [self key:Closed text:@""];
}

/// What Blood hands out as text: first how long it is, then the text itself.
- (NSString *)text:(uint64_t (^)(uint64_t handle, uint8_t *out, uint64_t room))from {
    __block uint64_t length = 0;
    if (![self ran:^(uint64_t h) { length = from(h, NULL, 0); }] || !length) return nil;
    NSMutableData *all = [NSMutableData dataWithLength:length];
    if (![self ran:^(uint64_t h) { from(h, all.mutableBytes, all.length); }]) return nil;
    return [[NSString alloc] initWithData:all encoding:NSUTF8StringEncoding];
}

// MARK: The Mac

/// The boards are those of the user's Mac if there is one, and else made up.
- (void)meetsMac {
    MacConnection *mac = MacConnection.shared;
    if (mac.isPaired) {
        NSData *copy = [mac.copyFolder dataUsingEncoding:NSUTF8StringEncoding];
        if (![self ran:^(uint64_t h) { phone_pair(h, copy.bytes, copy.length); }]) return;
    }
    __weak PhoneView *view = self;
    mac.changed = ^{ [view hearMac]; };
    mac.heard = ^(NSData *line) { [view turn:^uint32_t(uint64_t h) { return phone_in(h, line.bytes, line.length, now()); }]; };
    // Not here, while the first frame is still to come.
    dispatch_async(dispatch_get_main_queue(), ^{ [view hearMac]; [mac wake]; });
}

- (void)hearMac {
    NSData *state = MacConnection.shared.state;
    [self turn:^uint32_t(uint64_t h) { return phone_mac(h, state.bytes, state.length, now()); }];
}

- (void)tellMac {
    // What is wanted may end this very screen, so it comes once the turn is over.
    for (NSString *line; (line = [self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_wants(h, out, room); }]);)
        dispatch_async(dispatch_get_main_queue(), ^{ [MacConnection.shared wants:line]; });
    for (NSString *line; (line = [self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_out(h, out, room); }]);)
        [MacConnection.shared send:[line dataUsingEncoding:NSUTF8StringEncoding]];
}

- (void)openLinks {
    NSURL *url = [NSURL URLWithString:[self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_link(h, out, room); }] ?: @""];
    if (asked(@"-links")) { self.window.accessibilityLabel = url.absoluteString; return; }
    if (url) [UIApplication.sharedApplication openURL:url options:@{} completionHandler:nil];
}

// MARK: Web pages

/// Opens, loads, moves and closes them as Blood has them now, over what Blood draws and under the text box. False once Blood failed.
/// The same arc at the same pace as the Mac's, in shell/native/moving.m.
- (CALayer *)spin {
    CAShapeLayer *arc = [CAShapeLayer layer];
    arc.fillColor = nil;
    arc.lineWidth = 1.5;
    arc.lineCap = kCALineCapRound;
    arc.contentsScale = self.traitCollection.displayScale;
    CABasicAnimation *turn = [CABasicAnimation animationWithKeyPath:@"transform.rotation.z"];
    turn.fromValue = @0;
    turn.toValue = @(2 * M_PI);
    turn.duration = 0.9;
    turn.repeatCount = HUGE_VALF;
    // It goes on after the app was in the background.
    turn.removedOnCompletion = NO;
    [arc addAnimation:turn forKey:@"turn"];
    CALayer *cut = [CALayer layer];
    cut.masksToBounds = YES;
    [cut addSublayer:arc];
    return cut;
}
- (BOOL)placeSpins {
    Spin all[MostSpins], *into = all;
    __block uint32_t count = 0;
    if (![self ran:^(uint64_t h) { count = phone_spins(h, (float *)into, sizeof all / (sizeof(float))); }]) return NO;
    [CATransaction begin];
    CATransaction.disableActions = YES;
    while (_spins.layer.sublayers.count > count) [_spins.layer.sublayers.lastObject removeFromSuperlayer];
    while (_spins.layer.sublayers.count < count) [_spins.layer addSublayer:[self spin]];
    for (uint32_t i = 0; i < count; i++) {
        Spin at = all[i];
        CALayer *cut = _spins.layer.sublayers[i];
        CAShapeLayer *arc = (CAShapeLayer *)cut.sublayers[0];
        cut.frame = CGRectMake(at.clipX, at.clipY, at.clipW, at.clipH);
        CGRect box = CGRectMake(0, 0, at.w, at.h);
        if (!CGRectEqualToRect(arc.bounds, box)) {
            arc.bounds = box;
            arc.path = [UIBezierPath bezierPathWithArcCenter:CGPointMake(at.w / 2, at.h / 2) radius:MAX(MIN(at.w, at.h) - arc.lineWidth, 0) / 2 startAngle:0.24 * M_PI endAngle:1.56 * M_PI clockwise:YES].CGPath;
        }
        arc.position = CGPointMake(at.x + at.w / 2 - at.clipX, at.y + at.h / 2 - at.clipY);
        arc.strokeColor = [UIColor colorWithRed:at.red green:at.green blue:at.blue alpha:at.alpha].CGColor;
    }
    [CATransaction commit];
    return YES;
}

- (BOOL)placePages {
    Page all[MostPages];
    Page *into = all;
    __block uint32_t count = 0;
    if (![self ran:^(uint64_t h) { count = phone_pages(h, (float *)into, sizeof all / (sizeof(float))); }]) return NO;
    NSMutableSet *gone = [NSMutableSet setWithArray:_pages.allKeys];
    for (uint32_t i = 0; i < count; i++) {
        Page at = all[i];
        uint32_t slot = (uint32_t)at.slot;
        [gone removeObject:@(slot)];
        PageView *page = _pages[@(slot)];
        if (!page) {
            __weak PhoneView *view = self;
            page = [PageView pageWithScrolls:at.scrolls != 0 did:^(PageDid what, NSString *text) { [view page:slot did:what text:text]; }];
            page.hidden = YES;
            [self insertSubview:page belowSubview:_text];
            _pages[@(slot)] = page;
        }
        BOOL hides = at.shows == 0;
        if (page.hidden != hides) { page.hidden = hides; _elements = nil; }
        // Until it has its place nobody knows how wide it is, and so how high.
        if (at.w < 1) continue;
        [page place:CGRectMake(at.x, at.y, at.w, at.h) clip:CGRectMake(at.clipX, at.clipY, at.clipW, at.clipH) zoom:at.zoom];
        if (page.version == (uint64_t)at.version) continue;
        NSString *html = [self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_page_html(h, slot, out, room); }];
        if (_failed) return NO;
        [page show:html ?: @"" version:(uint64_t)at.version clear:at.clear != 0];
    }
    for (NSNumber *slot in gone) { [_pages[slot] close]; [_pages removeObjectForKey:slot]; _elements = nil; }
    return YES;
}

- (void)page:(uint32_t)slot did:(PageDid)what text:(NSString *)text {
    if (_asleep) { [_missed addObject:@[@(slot), @(what), text]]; return; }
    NSData *all = [text dataUsingEncoding:NSUTF8StringEncoding];
    [self turn:^uint32_t(uint64_t h) { return phone_page_did(h, slot, what, all.bytes, all.length, now()); }];
}

- (void)tellPages {
    for (;;) {
        NSString *all = [self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_tell(h, out, room); }];
        // The JSON is the rest, whatever is in it.
        NSArray<NSString *> *parts = [all componentsSeparatedByString:@"\n"];
        if (parts.count < 3) return;
        NSString *json = [[parts subarrayWithRange:NSMakeRange(2, parts.count - 2)] componentsJoinedByString:@"\n"];
        [_pages[@(parts[0].intValue)] tell:parts[1] json:json];
    }
}

/// Hands the canvas to another app as a PDF, from a file that is gone afterwards.
- (void)share {
    __weak PhoneView *view = self;
    [_pages[@(CanvasSlot)] asPDF:^(NSData *pdf) {
        UIViewController *from = view.window.rootViewController;
        NSURL *folder = [NSURL fileURLWithPath:[NSTemporaryDirectory() stringByAppendingPathComponent:NSUUID.UUID.UUIDString] isDirectory:YES];
        NSURL *file = [folder URLByAppendingPathComponent:@"Canvas.pdf"];
        if (!pdf || !from || from.presentedViewController) return;
        [NSFileManager.defaultManager createDirectoryAtURL:folder withIntermediateDirectories:YES attributes:nil error:nil];
        if (![pdf writeToURL:file options:NSDataWritingAtomic | NSDataWritingFileProtectionComplete error:nil]) return;
        UIActivityViewController *sheet = [[UIActivityViewController alloc] initWithActivityItems:@[file] applicationActivities:nil];
        sheet.completionWithItemsHandler = ^(UIActivityType type, BOOL done, NSArray *items, NSError *error) {
            (void)done, (void)items, (void)error;
            // With a type but not done, the sheet is still open.
            if (!type || done) [NSFileManager.defaultManager removeItemAtURL:folder error:nil];
        };
        [from presentViewController:sheet animated:YES completion:nil];
    }];
}

// MARK: Accessibility

/// Keeps what Blood says it drew. The elements are made when something asks, so that scrolling doesn't pay for them.
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length {
    BOOL other = _nodes.length != count * sizeof *nodes;
    _nodes = [NSData dataWithBytes:nodes length:count * sizeof *nodes];
    _nodeText = [NSData dataWithBytes:text length:length];
    _elements = nil;
    if (other && UIAccessibilityIsVoiceOverRunning()) UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, nil);
}

static BOOL holds(uint8_t role) { return role <= UI_A11Y_ROLE_LIST_ITEM || role == UI_A11Y_ROLE_DIALOG; }

- (NSArray *)accessibilityElements {
    if (_elements) return _elements;
    const UiA11yNode *nodes = _nodes.bytes;
    NSUInteger count = _nodes.length / sizeof *nodes;
    // Parents stand before what is in them. Which have something in them, and something to press, to type in or to read row by row; and the
    // sheet, if there is one: then nothing under it is for the user.
    NSMutableDictionary<NSNumber *, NSNumber *> *places = [NSMutableDictionary dictionary];
    NSMutableIndexSet *full = [NSMutableIndexSet indexSet], *active = [NSMutableIndexSet indexSet], *inside = [NSMutableIndexSet indexSet], *said = [NSMutableIndexSet indexSet];
    NSUInteger sheet = NSNotFound;
    for (NSUInteger i = 0; i < count; i++) {
        places[@(nodes[i].id)] = @(i);
        NSNumber *in = places[@(nodes[i].parent)];
        if (in) [full addIndex:in.unsignedIntegerValue];
        if (nodes[i].role == UI_A11Y_ROLE_DIALOG) sheet = i;
        if (nodes[i].role == UI_A11Y_ROLE_LIST || (!holds(nodes[i].role) && nodes[i].role != UI_A11Y_ROLE_LABEL && nodes[i].role != UI_A11Y_ROLE_HEADING))
            for (; in && ![active containsIndex:in.unsignedIntegerValue]; in = places[@(nodes[in.unsignedIntegerValue].parent)]) [active addIndex:in.unsignedIntegerValue];
    }
    NSMutableArray *all = [NSMutableArray array];
    NSMutableDictionary *kept = [NSMutableDictionary dictionary];
    NSMutableArray<UIView *> *views = [NSMutableArray array];
    for (PageView *page in _pages.allValues) if (!page.hidden) [views addObject:page];
    if (!_text.hidden) [views addObject:_text];
    for (NSUInteger i = 0; i < count; i++) {
        const UiA11yNode *node = nodes + i;
        NSNumber *in = places[@(node->parent)];
        if (i == sheet || (in && [inside containsIndex:in.unsignedIntegerValue])) [inside addIndex:i];
        if (in && [said containsIndex:in.unsignedIntegerValue]) { [said addIndex:i]; continue; }
        if (sheet != NSNotFound && ![inside containsIndex:i]) continue;
        NSString *label = words(_nodeText.bytes, _nodeText.length, node->label_at, node->label_len);
        NSString *value = words(_nodeText.bytes, _nodeText.length, node->value_at, node->value_len);
        CGRect at = CGRectMake(node->x, node->y, node->w, node->h);
        if (node->role == UI_A11Y_ROLE_EMBED) {
            // UIKit's own views stand where Blood left room for them.
            for (UIView *one in views) if (![all containsObject:one] && CGRectIntersectsRect(CGRectInset(one.frame, 1, 1), at)) { [all addObject:one]; break; }
            continue;
        }
        if (holds(node->role) && [full containsIndex:i]) {
            // What a group says of itself is said in place of the texts in it. With something to press in it, that has to be found.
            if (node->role == UI_A11Y_ROLE_DIALOG || node->role == UI_A11Y_ROLE_SCROLL_VIEW || !value.length || [value isEqual:@"busy"] || [active containsIndex:i]) continue;
            [said addIndex:i];
        }
        if (!label.length && !value.length) continue;
        Drawn *one = _byNode[@(node->id)] ?: [[Drawn alloc] initWithAccessibilityContainer:self];
        UIAccessibilityTraits traits = UIAccessibilityTraitStaticText;
        BOOL on = node->flags & (UI_A11Y_FLAG_SELECTED | UI_A11Y_FLAG_CHECKED);
        one.does = 0;
        switch (node->role) {
            case UI_A11Y_ROLE_BUTTON: traits = UIAccessibilityTraitButton; one.does = UI_A11Y_ACT_PRESS; break;
            case UI_A11Y_ROLE_SWITCH: traits = UIAccessibilityTraitToggleButton | UIAccessibilityTraitButton; one.does = UI_A11Y_ACT_PRESS; value = on ? @"1" : @"0"; on = NO; break;
            case UI_A11Y_ROLE_TEXT_FIELD: traits = UIAccessibilityTraitNone; one.does = UI_A11Y_ACT_FOCUS; break;
            case UI_A11Y_ROLE_HEADING: traits = UIAccessibilityTraitHeader; break;
        }
        if (node->flags & UI_A11Y_FLAG_DISABLED) { traits |= UIAccessibilityTraitNotEnabled; one.does = 0; }
        if (on) traits |= UIAccessibilityTraitSelected;
        one.node = node->id;
        one.accessibilityTraits = traits;
        one.accessibilityLabel = label.length ? label : value;
        one.accessibilityValue = label.length ? value : nil;
        one.accessibilityHint = one.does == UI_A11Y_ACT_FOCUS ? @"Double-tap to edit" : nil;
        one.accessibilityFrameInContainerSpace = at;
        kept[@(node->id)] = one;
        [all addObject:one];
    }
    _byNode = kept;
    if (sheet == NSNotFound) for (UIView *one in views) if (![all containsObject:one]) [all addObject:one];
    return _elements = all;
}

/// VoiceOver's double tap: presses a control, or goes into a field.
- (BOOL)act:(uint32_t)what on:(uint64_t)node {
    [self unmark]; // As a finger does.
    [self send:UI_EV_A11Y_ACTION mods:what a:(int32_t)node b:(int32_t)(node >> 32)];
    return !_failed;
}

- (NSArray<NSString *> *)movesOf:(uint64_t)node {
    NSString *all = [self text:^(uint64_t h, uint8_t *out, uint64_t room) { return phone_moves(h, (int32_t)node, (int32_t)(node >> 32), out, room); }];
    return all.length ? [all componentsSeparatedByString:@"\n"] : @[];
}
- (BOOL)move:(uint64_t)node to:(NSString *)column at:(NSUInteger)place {
    NSData *name = [column dataUsingEncoding:NSUTF8StringEncoding];
    [self turn:^uint32_t(uint64_t h) { return phone_move(h, (int32_t)node, (int32_t)(node >> 32), (uint32_t)place, name.bytes, name.length, now()); }];
    return !_failed;
}

- (BOOL)copies:(uint64_t)node {
    __block BOOL can = NO;
    [self ran:^(uint64_t h) { can = phone_copies(h, (int32_t)node, (int32_t)(node >> 32)); }];
    return can;
}
- (BOOL)copy:(uint64_t)node {
    [self turn:^uint32_t(uint64_t h) { return phone_copy(h, (int32_t)node, (int32_t)(node >> 32), now()); }];
    return !_failed;
}

/// Two fingers that draw a Z go back, as in every app.
- (BOOL)accessibilityPerformEscape {
    [self pictures];
    [self turn:^uint32_t(uint64_t h) { return phone_back(h, now()); }];
    _before = nil;
    return !_failed;
}

- (BOOL)accessibilityScroll:(UIAccessibilityScrollDirection)direction {
    BOOL down = direction == UIAccessibilityScrollDirectionDown, right = direction == UIAccessibilityScrollDirectionRight;
    _across = right || direction == UIAccessibilityScrollDirectionLeft;
    if (!_across && !down && direction != UIAccessibilityScrollDirectionUp) return NO;
    [self send:Move at:CGPointMake(_size.width / 2, _size.height / 2)];
    [self scroll:(_across ? _size.width * 0.8 : _size.height / 2) * (down || right ? -1 : 1)];
    UIAccessibilityPostNotification(UIAccessibilityPageScrolledNotification, nil);
    return YES;
}
@end
