// Between UIKit and Blood. Blood ends a call that hits a bug early, answers nothing and says so afterwards, so every call goes through
// `ran`. No tap may be lost: the view answers whenever it can be touched, and neither a layout nor a dropped frame lets go of a finger.
#import "PhoneView.h"
#import "BloodApp.h"
#import "mac/ui_abi.h"
#import <QuartzCore/QuartzCore.h>

// Events as Blood's `ui` package numbers them; places are in sixteenths of a point.
enum { Tick = 1, Resize = 2, Move = 3, Down = 4, Up = 5, Scroll = 6 };
// ios/host.blood: what an event answers, the steps of a card in hand, and what phone_field writes.
enum { WantsFrame = 1, Holds = 2, Types = 4, Secret = 8, Link = 16, Other = 32 };
enum { Marked = 0, Words = 1, WordsThatWereMarked = 2, Return = 3, Delete = 4, Closed = 5 };
enum { Began = 0, There = 1, LetGo = 2, TakenAway = 3 };
typedef struct { float x, y, w, h, shown, size, high; } Field;
_Static_assert(sizeof(Field) == 7 * sizeof(float), "FIELD_FLOATS in ios/host.blood");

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

@interface PhoneView () <UITextViewDelegate, UITextFieldDelegate, UIGestureRecognizerDelegate>
@property(nonatomic, readonly) UiMetal *metal;
- (BOOL)ran:(void (^)(uint64_t handle))call;
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length;
- (uint64_t)painted:(uint64_t (^)(UiMetal *metal))paint;
- (BOOL)press:(uint64_t)node;
@end

/// Something Blood drew, as VoiceOver sees it.
@interface Drawn : UIAccessibilityElement
@property(nonatomic) uint64_t node;
@end
@implementation Drawn
- (BOOL)accessibilityActivate {
    BOOL can = (self.accessibilityTraits & UIAccessibilityTraitButton) && !(self.accessibilityTraits & UIAccessibilityTraitNotEnabled);
    return can && [(PhoneView *)self.accessibilityContainer press:self.node];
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
    (void)removed, (void)removedCount, (void)focus, (void)focusChanged;
    PhoneView *view = viewOf(host);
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

@implementation PhoneView {
    uint64_t _handle;
    CADisplayLink *_link;
    CGSize _size;
    /// In the background, where nothing may draw; the last frame had no room in Metal; Blood failed this view.
    BOOL _asleep, _again, _failed;

    UITouch *_finger;
    UIPanGestureRecognizer *_pan;
    UILongPressGestureRecognizer *_rest;
    BOOL _holds;
    /// Whether a scroll goes across, where it was, and its speed once the finger is off, in points a second.
    BOOL _across;
    CGPoint _from;
    CGFloat _was, _speed;
    CFTimeInterval _wentAt;

    UITextView *_text;
    uint32_t _refills;
    Keys *_keys;
    /// What stands in `_keys` was marked; the keyboard is being changed or put away by this view itself.
    BOOL _marked, _changesKeys;
    /// Sits on the keyboard, or without one on the home indicator.
    UIView *_dock;
    CFTimeInterval _dockMoves;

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
    for (UIGestureRecognizer *one in @[_pan, _rest]) {
        one.delegate = self;
        one.delaysTouchesEnded = NO;
        [self addGestureRecognizer:one];
    }

    _text = [UITextView new];
    _text.delegate = self;
    _text.hidden = YES;
    _text.backgroundColor = UIColor.clearColor;
    _text.textColor = [UIColor colorWithWhite:0.93 alpha:1];
    _text.textContainerInset = inBox;
    _text.textContainer.lineFragmentPadding = 0;
    [self addSubview:_text];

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
    __weak PhoneView *view = self;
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

    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(sleep) name:UIApplicationDidEnterBackgroundNotification object:nil];
    [center addObserver:self selector:@selector(wake) name:UIApplicationWillEnterForegroundNotification object:nil];
    [center addObserver:self selector:@selector(keyboardMoves:) name:UIKeyboardWillChangeFrameNotification object:nil];
    [self registerForTraitChanges:@[UITraitPreferredContentSizeCategory.class] withTarget:self action:@selector(setNeedsLayout)];
    return self;
}

- (void)dealloc {
    uint64_t handle = _handle;
    // It may fail too, but nothing comes after it.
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
    UIEdgeInsets safe = self.safeAreaInsets;
    float text = (float)([[UIFontMetrics defaultMetrics] scaledValueForValue:17 compatibleWithTraitCollection:self.traitCollection] / 17);
    // While the keyboard moves, what is drawn goes with it.
    BOOL moves = CACurrentMediaTime() < _dockMoves;
    CALayer *dock = moves ? _dock.layer.presentationLayer ?: _dock.layer : _dock.layer;
    float bottom = (float)MAX(safe.bottom, self.bounds.size.height - dock.frame.origin.y);
    BOOL typing = bottom > safe.bottom + 1;
    if (![self ran:^(uint64_t h) { phone_room(h, text, (float)safe.left, (float)safe.top, (float)safe.right, bottom, typing); }]) return;
    __block uint32_t wants = 0, refills = 0;
    __block Field field = { 0 };
    if (![self ran:^(uint64_t h) { wants = turn(h); }]) return;
    if (![self ran:^(uint64_t h) { refills = phone_field(h, (float *)&field, sizeof field / sizeof(float)); }]) return;
    _holds = (wants & Holds) != 0;
    [UIView performWithoutAnimation:^{ [self place:field refills:refills]; }];
    [self type:(wants & Types) != 0 secret:(wants & Secret) != 0 other:(wants & Other) != 0];
    if (wants & Link) [self openLinks];
    _link.paused = _failed || !(_again || _holds || _speed || moves || (wants & WantsFrame) || (_finger && asked(@"-layouts")));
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
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}

- (void)layoutSubviews {
    [super layoutSubviews];
    CGSize size = CGSizeMake(floor(self.bounds.size.width), floor(self.bounds.size.height));
    float scale = (float)self.traitCollection.displayScale;
    if (_failed || !self.window || size.width < 1 || size.height < 1 || scale <= 0) return;
    if (!_metal) {
        _metal = ui_metal_create((__bridge void *)self.layer, (uint32_t)size.width, (uint32_t)size.height, scale, false);
        if (![self ran:^(uint64_t h) { (void)h; self->_handle = phone_open(); }]) return;
    } else if (!CGSizeEqualToSize(_size, size)) {
        ui_metal_resize(_metal, (uint32_t)size.width, (uint32_t)size.height, scale);
    }
    _size = size;
    // Of the size it has already, Blood only draws again.
    [self send:Resize at:CGPointMake(size.width, size.height)];
}

- (void)safeAreaInsetsDidChange { [super safeAreaInsetsDidChange]; [self setNeedsLayout]; }

- (void)sleep {
    // A card in hand goes back: no finger is on it when the app returns.
    if (_holds) [self hold:TakenAway];
    // And a press is none. Blood hears nothing any more once it sleeps.
    if (_finger) [self letGo];
    // Marked words are finished now: iOS wouldn't have them any more when the app returns.
    [self unmark];
    [self forget];
    _speed = 0;
    _asleep = YES;
    _link.paused = YES;
}
- (void)wake {
    // Also said at the start.
    if (!_asleep) return;
    _asleep = NO;
    [self setNeedsLayout];
#if DEBUG
    if (asked(@"-fault")) [self ran:^(uint64_t h) { phone_typed(h, NULL, 1, 0); }];
#endif
}

- (void)keyboardMoves:(NSNotification *)note {
    _dockMoves = CACurrentMediaTime() + [note.userInfo[UIKeyboardAnimationDurationUserInfoKey] doubleValue] + 0.1;
    _link.paused = _asleep || _failed;
}

- (void)tick {
    if (_finger && asked(@"-layouts")) [self setNeedsLayout];
    if (_speed) [self glide];
    if (_holds) [self hold:There];
    else [self send:_again ? Resize : Tick at:CGPointMake(_size.width, _size.height)];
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
        // A tap on something that still moves stops it, and presses nothing.
        _speed = 0;
        return;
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
    [self send:Up at:at];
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

- (BOOL)gestureRecognizerShouldBegin:(UIGestureRecognizer *)one { return one != _pan || !_holds; }
- (BOOL)gestureRecognizer:(UIGestureRecognizer *)one shouldRecognizeSimultaneouslyWithGestureRecognizer:(UIGestureRecognizer *)other {
    return (one == _pan && other == _rest) || (one == _rest && other == _pan);
}
- (BOOL)gestureRecognizer:(UIGestureRecognizer *)one shouldReceiveTouch:(UITouch *)touch { (void)one; return ![touch.view isDescendantOfView:_text]; }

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

- (void)panned {
    CGPoint gone = [_pan translationInView:self], speed = [_pan velocityInView:self];
    if (_pan.state == UIGestureRecognizerStateBegan) {
        // UIKit counts from here, where the finger has already gone a little.
        CGPoint at = [_pan locationInView:self];
        _across = fabs(at.x - _from.x) > fabs(at.y - _from.y);
        _was = 0;
        if (!_across && at.y > _from.y) { [_text resignFirstResponder]; [_keys resignFirstResponder]; }
        // Blood scrolls what is under the place it last heard of.
        [self send:Move at:_from];
    }
    CGFloat to = _across ? gone.x : gone.y;
    [self scroll:to - _was];
    _was = to;
    if (_pan.state != UIGestureRecognizerStateEnded) return;
    _speed = _across ? speed.x : speed.y;
    if (fabs(_speed) < 60) _speed = 0;
    _wentAt = CACurrentMediaTime();
    _link.paused = !_speed && _link.paused;
}
- (void)scroll:(CGFloat)by { [self send:Scroll mods:UI_WHEEL_PRECISE a:_across ? sixteenths(by) : 0 b:_across ? 0 : sixteenths(by)]; }

/// After the finger is off: slower by the rate of a UIScrollView.
- (void)glide {
    CFTimeInterval at = CACurrentMediaTime(), gone = MIN(at - _wentAt, 0.1);
    _wentAt = at;
    CGFloat by = _speed * gone;
    _speed *= pow(UIScrollViewDecelerationRateNormal, gone * 1000);
    if (fabs(_speed) < 20) _speed = 0;
    [self scroll:by];
}

// MARK: The text box

- (void)place:(Field)field refills:(uint32_t)refills {
    BOOL shown = field.shown != 0;
    if (_text.font.pointSize != field.size) _text.font = [UIFont systemFontOfSize:field.size];
    if (shown) _text.frame = CGRectMake(field.x, field.y, field.w, field.h);
    if (!shown && _text.isFirstResponder) [_text resignFirstResponder];
    if (_text.hidden == shown) _elements = nil;
    _text.hidden = !shown;
    _text.scrollEnabled = field.h >= field.high;
    if (refills == _refills) return;
    _text.text = [self wordsFor:NO];
    _text.accessibilityLabel = [self wordsFor:YES];
    _refills = refills;
    if (_text.text.length) [self textViewDidChange:_text];
}

/// What is in the box, or what it is for.
- (NSString *)wordsFor:(BOOL)hint {
    __block uint64_t length = 0;
    if (![self ran:^(uint64_t h) { length = phone_words(h, hint, NULL, 0); }] || !length) return @"";
    NSMutableData *all = [NSMutableData dataWithLength:length];
    if (![self ran:^(uint64_t h) { phone_words(h, hint, all.mutableBytes, all.length); }]) return @"";
    return [[NSString alloc] initWithData:all encoding:NSUTF8StringEncoding] ?: @"";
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

- (void)openLinks {
    __block uint64_t length = 0;
    if (![self ran:^(uint64_t h) { length = phone_link(h, NULL, 0); }] || !length) return;
    NSMutableData *all = [NSMutableData dataWithLength:length];
    if (![self ran:^(uint64_t h) { phone_link(h, all.mutableBytes, all.length); }]) return;
    NSURL *url = [NSURL URLWithString:[[NSString alloc] initWithData:all encoding:NSUTF8StringEncoding] ?: @""];
    if (url) [UIApplication.sharedApplication openURL:url options:@{} completionHandler:nil];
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

- (NSArray *)accessibilityElements {
    if (_elements) return _elements;
    NSMutableArray *all = [NSMutableArray array];
    NSMutableDictionary *kept = [NSMutableDictionary dictionary];
    const UiA11yNode *nodes = _nodes.bytes;
    for (NSUInteger i = 0; i < _nodes.length / sizeof *nodes; i++) {
        const UiA11yNode *node = nodes + i;
        Drawn *one = _byNode[@(node->id)] ?: [[Drawn alloc] initWithAccessibilityContainer:self];
        BOOL button = node->role == UI_A11Y_ROLE_BUTTON || node->role == UI_A11Y_ROLE_SWITCH;
        UIAccessibilityTraits traits = button ? UIAccessibilityTraitButton : UIAccessibilityTraitStaticText;
        if (node->flags & UI_A11Y_FLAG_DISABLED) traits |= UIAccessibilityTraitNotEnabled;
        if (node->flags & (UI_A11Y_FLAG_SELECTED | UI_A11Y_FLAG_CHECKED)) traits |= UIAccessibilityTraitSelected;
        one.node = node->id;
        one.accessibilityTraits = traits;
        one.accessibilityLabel = words(_nodeText.bytes, _nodeText.length, node->label_at, node->label_len);
        one.accessibilityValue = words(_nodeText.bytes, _nodeText.length, node->value_at, node->value_len);
        one.accessibilityFrameInContainerSpace = CGRectMake(node->x, node->y, node->w, node->h);
        kept[@(node->id)] = one;
        [all addObject:one];
    }
    _byNode = kept;
    // The box is at the foot of the screen, before the button that sends.
    if (!_text.hidden) {
        NSUInteger spot = [all indexOfObjectPassingTest:^BOOL(Drawn *one, NSUInteger i, BOOL *stop) {
            (void)i, (void)stop;
            return [one.accessibilityLabel isEqual:@"Send"];
        }];
        [all insertObject:_text atIndex:spot == NSNotFound ? all.count : spot];
    }
    return _elements = all;
}

- (BOOL)press:(uint64_t)node {
    [self unmark]; // As a finger does.
    [self send:UI_EV_A11Y_ACTION mods:UI_A11Y_ACT_PRESS a:(int32_t)node b:(int32_t)(node >> 32)];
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
