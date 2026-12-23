#import "BoardView.h"
#import "BloodApp.h"
#import "mac/ui_abi.h"
#import <QuartzCore/QuartzCore.h>
#import <WebKit/WebKit.h>

// What spike_ios_slots writes, in order (src/host.blood).
typedef struct {
    float field[4], fieldShown;
    float canvas[4], canvasShown, canvasClip[4];
    float scroller[4], scrollMost, scrollAt;
    float openCard;
} Slots;
_Static_assert(sizeof(Slots) == 21 * sizeof(float), "21 numbers, as in SLOT_FLOATS");

static CGRect rect(const float r[4]) { return CGRectMake(r[0], r[1], r[2], r[3]); }
static int32_t sixteenths(CGFloat points) { return (int32_t)lround(points * 16); }
static uint64_t now(void) { return (uint64_t)(CACurrentMediaTime() * 1e9); }

@interface BoardView () <UITextFieldDelegate, UIScrollViewDelegate, WKNavigationDelegate>
- (uint64_t)paint:(uint64_t (^)(UiMetal *metal, uint32_t flags))draw;
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length;
- (void)press:(uint64_t)node;
@property(nonatomic, readonly) UiMetal *metal;
@end

/// Something Blood drew, as VoiceOver sees it.
@interface DrawnElement : UIAccessibilityElement
@property(nonatomic) uint64_t node;
@end

@implementation DrawnElement
- (BOOL)accessibilityActivate {
    if (!(self.accessibilityTraits & UIAccessibilityTraitButton)) return NO;
    [(BoardView *)self.accessibilityContainer press:self.node];
    return YES;
}
@end

// Blood calls the functions below while it draws, with the handle it was given. Only the view that is drawing may answer.
static __unsafe_unretained BoardView *drawing;
static uint64_t drawingHandle;
static BoardView *viewFor(uint64_t handle) { return handle && handle == drawingHandle ? drawing : nil; }

float blood_ui_measure_text(uint64_t host, const uint8_t *text, uint64_t length, float size, uint64_t weight,
                            const uint8_t *family, uint64_t familyLength) {
    BoardView *view = viewFor(host);
    return view ? ui_metal_measure_text(view.metal, text, length, size, (uint32_t)weight, family, familyLength) : 0;
}

uint64_t blood_ui_font_metrics(uint64_t host, float size, uint64_t face, float *out, uint64_t room) {
    BoardView *view = viewFor(host);
    if (!view || !out || room < 4 || face > UINT32_MAX) return 0;
    float four[4];
    if (!ui_metal_font_metrics(view.metal, size, (uint32_t)face, four)) return 0;
    memcpy(out, four, sizeof four);
    return 4;
}

uint64_t blood_ui_toggle_fullscreen(uint64_t host) { (void)host; return 0; }

uint64_t blood_ui_present_frame(uint64_t host, const QuadInst *quads, uint64_t quadCount, const TriInst *tris, uint64_t triCount,
                                const IconRun *icons, uint64_t iconCount, const TextRun *runs, uint64_t runCount,
                                const uint8_t *text, uint64_t textLength, const StrokeInst *strokes, uint64_t strokeCount,
                                const ImageInst *images, uint64_t imageCount, const ClipRect *clips, uint64_t clipCount,
                                uint64_t flags, uint64_t sidebar) {
    (void)flags; (void)sidebar;
    return [viewFor(host) paint:^uint64_t(UiMetal *metal, uint32_t frameFlags) {
        return ui_metal_render_frame(metal, quads, (uint32_t)quadCount, tris, (uint32_t)triCount, icons, (uint32_t)iconCount,
                                     runs, (uint32_t)runCount, text, textLength, strokes, (uint32_t)strokeCount,
                                     images, (uint32_t)imageCount, clips, (uint32_t)clipCount, 0, frameFlags);
    }];
}

uint64_t blood_ui_a11y_update(uint64_t host, const UiA11yNode *nodes, uint64_t count, const uint64_t *removed, uint64_t removedCount,
                              const uint8_t *text, uint64_t length, uint64_t focus, uint64_t focusChanged) {
    (void)removed; (void)removedCount; (void)focus; (void)focusChanged;
    BoardView *view = viewFor(host);
    if (!view) return 0;
    [view describe:nodes count:count text:text length:length];
    return 1;
}

uint64_t blood_ui_a11y_announce(uint64_t host, const uint8_t *text, uint64_t length, uint64_t polite) {
    (void)polite;
    if (!viewFor(host) || !length) return 0;
    NSString *words = [[NSString alloc] initWithBytes:text length:length encoding:NSUTF8StringEncoding];
    UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification, words);
    return 1;
}

@implementation BoardView {
    uint64_t _handle;
    CADisplayLink *_link;
    CGSize _size;
    BOOL _asleep, _again, _placing;

    UITextField *_field;
    uint32_t _taken;
    /// Sits on top of the keyboard, or on the home indicator without one.
    UIView *_dock;
    CFTimeInterval _followDockUntil;

    /// Never touched itself: its gesture is on this view, and it shows the scroll bar.
    UIScrollView *_scroller;
    float _scrollerCard;
    UITouch *_finger;

    UIView *_canvasClip;
    WKWebView *_canvas;

    NSData *_nodes, *_nodeText;
    NSArray *_elements;
    NSMutableDictionary<NSNumber *, DrawnElement *> *_elementsByNode;

    CFTimeInterval _selfScrollEnd, _selfScrollStart;
    NSUInteger _frames, _dropped;
}

+ (Class)layerClass { return CAMetalLayer.class; }

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    _elementsByNode = [NSMutableDictionary dictionary];

    _scroller = [UIScrollView new];
    _scroller.delegate = self;
    _scroller.userInteractionEnabled = NO;
    _scroller.accessibilityElementsHidden = YES;
    _scroller.bounces = NO;
    _scroller.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    _scroller.keyboardDismissMode = UIScrollViewKeyboardDismissModeInteractive;
    [self addSubview:_scroller];
    [self addGestureRecognizer:_scroller.panGestureRecognizer];

    _field = [UITextField new];
    _field.delegate = self;
    _field.hidden = YES;
    _field.placeholder = @"New card title";
    _field.accessibilityLabel = @"New card title";
    _field.returnKeyType = UIReturnKeyDone;
    [_field addTarget:self action:@selector(typed) forControlEvents:UIControlEventEditingChanged];
    [self addSubview:_field];

    _dock = [UIView new];
    _dock.hidden = YES;
    _dock.translatesAutoresizingMaskIntoConstraints = NO;
    [self addSubview:_dock];
    [NSLayoutConstraint activateConstraints:@[
        [_dock.leadingAnchor constraintEqualToAnchor:self.leadingAnchor],
        [_dock.widthAnchor constraintEqualToConstant:1],
        [_dock.heightAnchor constraintEqualToConstant:1],
        [_dock.topAnchor constraintEqualToAnchor:self.keyboardLayoutGuide.topAnchor],
    ]];

    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(sleep) name:UIApplicationDidEnterBackgroundNotification object:nil];
    [center addObserver:self selector:@selector(wake) name:UIApplicationWillEnterForegroundNotification object:nil];
    [center addObserver:self selector:@selector(keyboardMoves:) name:UIKeyboardWillChangeFrameNotification object:nil];
    __weak BoardView *weak = self;
    [self registerForTraitChanges:@[UITraitUserInterfaceStyle.class, UITraitPreferredContentSizeCategory.class]
                      withHandler:^(id<UITraitEnvironment> view, UITraitCollection *before) {
        (void)view; (void)before;
        [weak tick];
    }];
    return self;
}

- (void)dealloc {
    if (_handle) blood_ios_close(_handle);
    if (_metal) ui_metal_destroy(_metal);
}

// MARK: Frames

- (void)didMoveToWindow {
    [super didMoveToWindow];
    [_link invalidate];
    _link = nil;
    if (!self.window) return;
    _link = [CADisplayLink displayLinkWithTarget:self selector:@selector(tick)];
    _link.paused = YES;
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}

- (void)layoutSubviews {
    [super layoutSubviews];
    CGSize size = self.bounds.size;
    CGFloat scale = self.traitCollection.displayScale;
    if (!self.window || size.width < 1 || size.height < 1 || scale <= 0) return;
    if (!_metal) {
        _metal = ui_metal_create((__bridge void *)self.layer, (uint32_t)size.width, (uint32_t)size.height, (float)scale, false);
        _handle = _metal ? spike_ios_open() : 0;
        if (!_handle) { NSLog(@"BloodSpike: no screen: %s", blood_last_trap_msg()); return; }
    } else if (CGSizeEqualToSize(_size, size)) {
        [self tick];
        return;
    } else {
        ui_metal_resize(_metal, (uint32_t)size.width, (uint32_t)size.height, (float)scale);
    }
    _size = size;
    [self send:2 a:sixteenths(size.width) b:sixteenths(size.height) mods:0];
}

- (void)safeAreaInsetsDidChange { [super safeAreaInsetsDidChange]; [self setNeedsLayout]; }

- (void)sleep { _asleep = YES; _link.paused = YES; }
- (void)wake { _asleep = NO; _again = YES; [self tick]; }

- (void)keyboardMoves:(NSNotification *)note {
    _followDockUntil = CACurrentMediaTime() + [note.userInfo[UIKeyboardAnimationDurationUserInfoKey] doubleValue] + 0.1;
    _link.paused = _asleep;
}

- (BOOL)followsDock {
    return CACurrentMediaTime() < _followDockUntil || (_scroller.dragging && _field.isFirstResponder);
}

- (void)tick {
    if (CACurrentMediaTime() < _selfScrollEnd) {
        // A triangle wave, 1500 points a second.
        double far = _scroller.contentSize.height - _scroller.bounds.size.height;
        double gone = fmod((CACurrentMediaTime() - _selfScrollStart) * 1500, 2 * far);
        _scroller.contentOffset = CGPointMake(0, gone < far ? gone : 2 * far - gone);
        return;
    }
    if (_selfScrollEnd) {
        NSLog(@"BloodSpike: %lu frames in %.1f s, %lu dropped", (unsigned long)_frames, _selfScrollEnd - _selfScrollStart, (unsigned long)_dropped);
        _selfScrollEnd = 0;
    }
    // Asked again after a frame Metal had no room for, or after sleeping: a resize draws everything anew.
    uint32_t kind = _again ? 2 : 1;
    [self send:kind a:sixteenths(_size.width) b:sixteenths(_size.height) mods:0];
}

- (void)send:(uint32_t)kind a:(int32_t)a b:(int32_t)b mods:(uint32_t)mods {
    [self run:^uint32_t(uint64_t handle) {
        return blood_ios_event(handle, kind, mods, a, b, now(), UIAccessibilityIsReduceMotionEnabled(), NULL, 0);
    }];
}

/// Tells Blood what the phone looks like, lets it draw, and puts the native views where it left room for them.
- (void)run:(uint32_t (^)(uint64_t handle))turn {
    if (!_handle || _asleep || drawing) return;
    UIEdgeInsets safe = self.safeAreaInsets;
    CALayer *dock = _dock.layer.presentationLayer ?: _dock.layer;
    CGFloat bottom = MAX(0, self.bounds.size.height - ([self followsDock] ? dock : _dock.layer).frame.origin.y);
    CGFloat text = [[UIFontMetrics defaultMetrics] scaledValueForValue:17 compatibleWithTraitCollection:self.traitCollection] / 17;
    BOOL dark = self.traitCollection.userInterfaceStyle != UIUserInterfaceStyleLight;
    spike_ios_look(_handle, dark, (float)text, (float)safe.left, (float)safe.top, (float)safe.right, (float)bottom);

    drawing = self;
    drawingHandle = _handle;
    uint32_t wants = turn(_handle);
    drawing = nil;
    drawingHandle = 0;
    if (blood_last_trap_code()) {
        NSLog(@"BloodSpike: Blood stopped: %s", blood_last_trap_msg());
        _link.paused = YES;
        return;
    }
    [UIView performWithoutAnimation:^{ [self placeViewsWithText:text dark:dark]; }];
    _link.paused = !(_again || (wants & 1) || [self followsDock] || _selfScrollEnd);
}

- (uint64_t)paint:(uint64_t (^)(UiMetal *, uint32_t))draw {
    // While the keyboard moves, the drawing and the real text field have to land in the same frame.
    uint64_t before = ui_metal_dropped_frames(_metal);
    uint64_t took = draw(_metal, [self followsDock] ? UI_METAL_FRAME_SYNC : 0);
    _again = ui_metal_dropped_frames(_metal) != before;
    _frames++;
    _dropped += _again;
    return took;
}

- (void)placeViewsWithText:(CGFloat)text dark:(BOOL)dark {
    Slots at;
    if (spike_ios_slots(_handle, (float *)&at, sizeof at / sizeof(float)) == 0) return;

    if (_field.font.pointSize != 17 * text) _field.font = [UIFont systemFontOfSize:17 * text];
    UIKeyboardAppearance keys = dark ? UIKeyboardAppearanceDark : UIKeyboardAppearanceLight;
    if (_field.keyboardAppearance != keys) _field.keyboardAppearance = keys;
    BOOL shown = at.fieldShown != 0;
    if (shown) _field.frame = CGRectInset(rect(at.field), 12, 1);
    if (!shown && _field.isFirstResponder) [_field resignFirstResponder];
    _field.hidden = !shown;
    uint32_t taken = spike_ios_taken(_handle);
    if (taken != _taken) {
        _taken = taken;
        _field.text = @"";
        at.scrollAt = -1;
    }

    _placing = YES;
    CGRect area = rect(at.scroller);
    CGSize content = CGSizeMake(area.size.width, area.size.height + at.scrollMost);
    if (!CGRectEqualToRect(_scroller.frame, area)) _scroller.frame = area;
    if (!CGSizeEqualToSize(_scroller.contentSize, content)) _scroller.contentSize = content;
    if (at.openCard != _scrollerCard) {
        _scrollerCard = at.openCard;
        [_scroller setContentOffset:CGPointMake(0, at.scrollAt) animated:NO];
    }
    _placing = NO;
    // The new card is at the top.
    if (at.scrollAt < 0) dispatch_async(dispatch_get_main_queue(), ^{ [self->_scroller setContentOffset:CGPointZero animated:NO]; });

    if (at.canvasShown) {
        if (!_canvas) [self openCanvas];
        CGRect clip = rect(at.canvasClip), whole = rect(at.canvas);
        _canvasClip.frame = clip;
        _canvas.frame = CGRectOffset(whole, -clip.origin.x, -clip.origin.y);
    } else if (_canvas && at.openCard == 0) {
        // Its process goes with it.
        [_canvasClip removeFromSuperview];
        _canvasClip = nil;
        _canvas = nil;
    }
    _canvasClip.hidden = !at.canvasShown;
}

// MARK: The text field

- (void)typed {
    NSData *text = [_field.text dataUsingEncoding:NSUTF8StringEncoding];
    if (_handle) spike_ios_draft(_handle, text.bytes, text.length);
    [self tick];
}

- (BOOL)textFieldShouldReturn:(UITextField *)field {
    (void)field;
    if (_handle) spike_ios_add(_handle);
    [self tick];
    return NO;
}

// MARK: Scrolling and touches

- (void)scrollViewDidScroll:(UIScrollView *)scroller {
    if (_placing) return;
    float offset = (float)scroller.contentOffset.y;
    [self run:^uint32_t(uint64_t handle) { return spike_ios_scroll(handle, offset, now()); }];
}

- (void)scrollByItselfFor:(NSTimeInterval)seconds {
    _selfScrollStart = CACurrentMediaTime();
    _selfScrollEnd = _selfScrollStart + seconds;
    _frames = _dropped = 0;
    _link.paused = NO;
}

- (void)touch:(uint32_t)kind {
    CGPoint at = [_finger locationInView:self];
    [self send:kind a:sixteenths(at.x) b:sixteenths(at.y) mods:0];
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (_finger) return;
    _finger = touches.anyObject;
    if (_scroller.decelerating) {
        // A tap on a list that is still moving stops it, and presses nothing.
        [_scroller setContentOffset:_scroller.contentOffset animated:NO];
        _finger = nil;
        return;
    }
    [self touch:4];
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (!_finger || ![touches containsObject:_finger]) return;
    [self touch:5];
    _finger = nil;
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (!_finger || ![touches containsObject:_finger]) return;
    [self touch:UI_EV_BLUR];
    _finger = nil;
}

// MARK: The canvas

- (void)openCanvas {
    WKWebViewConfiguration *setup = [WKWebViewConfiguration new];
    setup.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    _canvas = [[WKWebView alloc] initWithFrame:CGRectZero configuration:setup];
    _canvas.navigationDelegate = self;
    _canvas.scrollView.scrollEnabled = NO;
    _canvas.opaque = NO;
    _canvas.backgroundColor = UIColor.clearColor;
    _canvasClip = [UIView new];
    _canvasClip.clipsToBounds = YES;
    _canvasClip.layer.cornerRadius = 12;
    [_canvasClip addSubview:_canvas];
    [self insertSubview:_canvasClip belowSubview:_scroller];
    NSURL *page = [NSBundle.mainBundle URLForResource:@"canvas" withExtension:@"html"];
    [_canvas loadHTMLString:[NSString stringWithContentsOfURL:page encoding:NSUTF8StringEncoding error:NULL] baseURL:nil];
}

- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    (void)web;
    // Only the page we gave it.
    decide([action.request.URL.absoluteString isEqual:@"about:blank"] ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}

// MARK: Accessibility

/// Keeps what Blood says it drew. Elements are only made when something asks, so scrolling doesn't pay for them.
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length {
    BOOL changed = _nodes.length != count * sizeof *nodes;
    _nodes = [NSData dataWithBytes:nodes length:count * sizeof *nodes];
    _nodeText = [NSData dataWithBytes:text length:length];
    _elements = nil;
    if (changed && UIAccessibilityIsVoiceOverRunning())
        UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, nil);
}

- (NSString *)wordsAt:(uint32_t)start length:(uint32_t)length {
    if (!length || start > _nodeText.length || length > _nodeText.length - start) return nil;
    return [[NSString alloc] initWithData:[_nodeText subdataWithRange:NSMakeRange(start, length)] encoding:NSUTF8StringEncoding];
}

- (NSArray *)accessibilityElements {
    if (_elements) return _elements;
    NSMutableArray *all = [NSMutableArray array];
    NSMutableDictionary *kept = [NSMutableDictionary dictionary];
    const UiA11yNode *nodes = _nodes.bytes;
    for (NSUInteger i = 0; i < _nodes.length / sizeof *nodes; i++) {
        const UiA11yNode *node = nodes + i;
        DrawnElement *element = _elementsByNode[@(node->id)] ?: [[DrawnElement alloc] initWithAccessibilityContainer:self];
        element.node = node->id;
        element.accessibilityLabel = [self wordsAt:node->label_at length:node->label_len];
        element.accessibilityValue = [self wordsAt:node->value_at length:node->value_len];
        element.accessibilityFrameInContainerSpace = CGRectMake(node->x, node->y, node->w, node->h);
        UIAccessibilityTraits traits = node->role == UI_A11Y_ROLE_BUTTON ? UIAccessibilityTraitButton : UIAccessibilityTraitStaticText;
        if (node->role == UI_A11Y_ROLE_HEADING) traits |= UIAccessibilityTraitHeader;
        if (node->flags & UI_A11Y_FLAG_DISABLED) traits |= UIAccessibilityTraitNotEnabled;
        element.accessibilityTraits = traits;
        kept[@(node->id)] = element;
        [all addObject:element];
    }
    _elementsByNode = kept;
    // The real views go where they are on the screen, reading downwards.
    for (UIView *view in @[_field, _canvasClip ?: _field]) {
        if (view.hidden || [all containsObject:view]) continue;
        NSUInteger spot = [all indexOfObjectPassingTest:^BOOL(id other, NSUInteger i, BOOL *stop) {
            (void)i; (void)stop;
            return [other isKindOfClass:DrawnElement.class] && CGRectGetMaxY([other accessibilityFrameInContainerSpace]) > CGRectGetMinY(view.frame);
        }];
        [all insertObject:view atIndex:spot == NSNotFound ? all.count : spot];
    }
    return _elements = all;
}

- (void)press:(uint64_t)node { [self send:UI_EV_A11Y_ACTION a:(int32_t)node b:(int32_t)(node >> 32) mods:UI_A11Y_ACT_PRESS]; }

- (BOOL)accessibilityScroll:(UIAccessibilityScrollDirection)direction {
    CGFloat page = _scroller.bounds.size.height * 0.8, far = _scroller.contentSize.height - _scroller.bounds.size.height;
    if (direction != UIAccessibilityScrollDirectionDown && direction != UIAccessibilityScrollDirectionUp) return NO;
    CGFloat to = _scroller.contentOffset.y + (direction == UIAccessibilityScrollDirectionDown ? page : -page);
    [_scroller setContentOffset:CGPointMake(0, MIN(MAX(0, to), far)) animated:NO];
    UIAccessibilityPostNotification(UIAccessibilityPageScrolledNotification, nil);
    return YES;
}
@end
