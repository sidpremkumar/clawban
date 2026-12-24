#import "ListView.h"
#import "BloodApp.h"
#import "mac/ui_abi.h"
#import <QuartzCore/QuartzCore.h>

enum { EVENT_TICK = 1, EVENT_RESIZE = 2 };

static int32_t sixteenths(CGFloat points) { return (int32_t)lround(points * 16); }
static uint64_t now(void) { return (uint64_t)(CACurrentMediaTime() * 1e9); }

@interface ListView () <UITextFieldDelegate, UIScrollViewDelegate>
- (uint64_t)paint:(uint64_t (^)(UiMetal *metal))draw;
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length;
@property(nonatomic, readonly) UiMetal *metal;
@end

// Blood calls the functions below while it draws, with the handle it was given. Only the view that is drawing may answer.
static __unsafe_unretained ListView *drawing;
static uint64_t drawingHandle;
static ListView *viewFor(uint64_t handle) { return handle && handle == drawingHandle ? drawing : nil; }

float blood_ui_measure_text(uint64_t host, const uint8_t *text, uint64_t length, float size, uint64_t weight,
                            const uint8_t *family, uint64_t familyLength) {
    ListView *view = viewFor(host);
    return view ? ui_metal_measure_text(view.metal, text, length, size, (uint32_t)weight, family, familyLength) : 0;
}

uint64_t blood_ui_font_metrics(uint64_t host, float size, uint64_t face, float *out, uint64_t room) {
    ListView *view = viewFor(host);
    if (!view || !out || room < 4 || face > UINT32_MAX) return 0;
    return ui_metal_font_metrics(view.metal, size, (uint32_t)face, out) ? 4 : 0;
}

uint64_t blood_ui_toggle_fullscreen(uint64_t host) { (void)host; return 0; }

uint64_t blood_ui_present_frame(uint64_t host, const QuadInst *quads, uint64_t quadCount, const TriInst *tris, uint64_t triCount,
                                const IconRun *icons, uint64_t iconCount, const TextRun *runs, uint64_t runCount,
                                const uint8_t *text, uint64_t textLength, const StrokeInst *strokes, uint64_t strokeCount,
                                const ImageInst *images, uint64_t imageCount, const ClipRect *clips, uint64_t clipCount,
                                uint64_t flags, uint64_t sidebar) {
    (void)flags; (void)sidebar;
    return [viewFor(host) paint:^uint64_t(UiMetal *metal) {
        return ui_metal_render_frame(metal, quads, (uint32_t)quadCount, tris, (uint32_t)triCount, icons, (uint32_t)iconCount,
                                     runs, (uint32_t)runCount, text, textLength, strokes, (uint32_t)strokeCount,
                                     images, (uint32_t)imageCount, clips, (uint32_t)clipCount, 0, 0);
    }];
}

uint64_t blood_ui_a11y_update(uint64_t host, const UiA11yNode *nodes, uint64_t count, const uint64_t *removed, uint64_t removedCount,
                              const uint8_t *text, uint64_t length, uint64_t focus, uint64_t focusChanged) {
    (void)removed; (void)removedCount; (void)focus; (void)focusChanged;
    ListView *view = viewFor(host);
    [view describe:nodes count:count text:text length:length];
    return view != nil;
}

uint64_t blood_ui_a11y_announce(uint64_t host, const uint8_t *text, uint64_t length, uint64_t polite) {
    (void)host; (void)text; (void)length; (void)polite;
    return 0; // This screen announces nothing.
}

@implementation ListView {
    uint64_t _handle;
    CADisplayLink *_link;
    CGSize _size;
    BOOL _asleep, _again, _placing;
    UITextField *_field;
    /// Never touched itself: its gesture is on this view, and it shows the scroll bar.
    UIScrollView *_scroller;
    NSData *_nodes, *_words;
    NSArray *_elements;
}

+ (Class)layerClass { return CAMetalLayer.class; }

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    _scroller = [UIScrollView new];
    _scroller.delegate = self;
    _scroller.userInteractionEnabled = NO;
    _scroller.accessibilityElementsHidden = YES;
    _scroller.bounces = NO;
    _scroller.contentInsetAdjustmentBehavior = UIScrollViewContentInsetAdjustmentNever;
    _scroller.keyboardDismissMode = UIScrollViewKeyboardDismissModeOnDrag;
    [self addSubview:_scroller];
    [self addGestureRecognizer:_scroller.panGestureRecognizer];

    _field = [UITextField new];
    _field.delegate = self;
    _field.borderStyle = UITextBorderStyleRoundedRect;
    _field.placeholder = _field.accessibilityLabel = @"New job";
    _field.font = [UIFont preferredFontForTextStyle:UIFontTextStyleBody];
    _field.adjustsFontForContentSizeCategory = YES;
    _field.returnKeyType = UIReturnKeyDone;
    _field.translatesAutoresizingMaskIntoConstraints = NO;
    [self addSubview:_field];
    [NSLayoutConstraint activateConstraints:@[
        [_field.leadingAnchor constraintEqualToAnchor:self.safeAreaLayoutGuide.leadingAnchor constant:16],
        [_field.trailingAnchor constraintEqualToAnchor:self.safeAreaLayoutGuide.trailingAnchor constant:-16],
        [_field.heightAnchor constraintGreaterThanOrEqualToConstant:44],
        [_field.bottomAnchor constraintEqualToAnchor:self.keyboardLayoutGuide.topAnchor constant:-8],
    ]];

    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(sleep) name:UIApplicationDidEnterBackgroundNotification object:nil];
    [center addObserver:self selector:@selector(wake) name:UIApplicationWillEnterForegroundNotification object:nil];
    [self registerForTraitChanges:@[UITraitUserInterfaceStyle.class, UITraitPreferredContentSizeCategory.class] withAction:@selector(tick)];
    return self;
}

- (void)dealloc {
    if (_handle) { phone_close(_handle); [self stopped]; }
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

/// Also runs when the keyboard comes or goes, because the field sits on it.
- (void)layoutSubviews {
    [super layoutSubviews];
    CGSize size = self.bounds.size;
    float scale = (float)self.traitCollection.displayScale;
    if (!self.window || size.width < 1 || size.height < 1 || scale <= 0) return;
    if (!_metal) {
        _metal = ui_metal_create((__bridge void *)self.layer, (uint32_t)size.width, (uint32_t)size.height, scale, false);
        _handle = _metal ? phone_open() : 0;
        if (!_handle) { NSLog(@"Blood Trial: no screen: %s", blood_last_trap_msg()); return; }
    } else if (!CGSizeEqualToSize(_size, size)) {
        ui_metal_resize(_metal, (uint32_t)size.width, (uint32_t)size.height, scale);
    } else {
        [self tick];
        return;
    }
    _size = size;
    _again = YES;
    [self tick];
}

- (void)sleep { _asleep = YES; _link.paused = YES; }
- (void)wake { _asleep = NO; _again = YES; [self tick]; }

/// The next frame. A resize draws everything anew: also after sleeping, and after a frame Metal had no room for.
- (void)tick {
    uint32_t kind = _again ? EVENT_RESIZE : EVENT_TICK;
    [self run:^uint32_t(uint64_t handle) {
        return phone_event(handle, kind, sixteenths(self->_size.width), sixteenths(self->_size.height), now(), UIAccessibilityIsReduceMotionEnabled());
    }];
}

/// Asked after every call into Blood, because the next good call wipes out what the last one said. After a fault the screen
/// stays as it is and nothing more goes to Blood. The real app should open a new screen, as blood/proofs/crash does.
- (BOOL)stopped {
    if (!blood_last_trap_code()) return NO;
    NSLog(@"Blood Trial: Blood stopped: %s", blood_last_trap_msg());
    _handle = 0;
    _link.paused = YES;
    return YES;
}

/// Tells Blood what the phone looks like, lets it draw, and lays UIKit's scrolling over the list.
- (void)run:(uint32_t (^)(uint64_t handle))turn {
    if (!_handle || _asleep || drawing) return;
    UIEdgeInsets safe = self.safeAreaInsets;
    CGFloat bottom = self.bounds.size.height - CGRectGetMinY(_field.frame) + 8;
    CGFloat text = [UIFontMetrics.defaultMetrics scaledValueForValue:17 compatibleWithTraitCollection:self.traitCollection] / 17;
    BOOL dark = self.traitCollection.userInterfaceStyle != UIUserInterfaceStyleLight;
    phone_look(_handle, dark, (float)text, (float)safe.left, (float)safe.top, (float)safe.right, (float)bottom);
    if ([self stopped]) return;

    drawing = self;
    drawingHandle = _handle;
    uint32_t wants = turn(_handle);
    drawing = nil;
    drawingHandle = 0;
    if ([self stopped]) return;
    float list[5]; // x, y, width, height, and how far it scrolls
    BOOL there = phone_list(_handle, list, 5);
    if ([self stopped]) return;
    if (there) {
        _placing = YES;
        _scroller.frame = CGRectMake(list[0], list[1], list[2], list[3]);
        _scroller.contentSize = CGSizeMake(list[2], list[3] + list[4]);
        _placing = NO;
    }
    _link.paused = !(_again || (wants & 1));
}

- (uint64_t)paint:(uint64_t (^)(UiMetal *))draw {
    uint64_t before = ui_metal_dropped_frames(_metal);
    uint64_t took = draw(_metal);
    _again = ui_metal_dropped_frames(_metal) != before;
    return took;
}

// MARK: Typing and scrolling

- (BOOL)textFieldShouldReturn:(UITextField *)field {
    NSData *text = [field.text dataUsingEncoding:NSUTF8StringEncoding];
    if (!_handle) return NO;
    BOOL added = phone_add(_handle, text.bytes, text.length);
    if ([self stopped] || !added) return NO; // The text stays in the field.
    field.text = @"";
    [self tick];
    [_scroller setContentOffset:CGPointZero animated:NO]; // The new job is at the top.
    return NO;
}

- (void)scrollViewDidScroll:(UIScrollView *)scroller {
    if (_placing) return;
    float offset = (float)scroller.contentOffset.y;
    [self run:^uint32_t(uint64_t handle) { return phone_scroll(handle, offset, now()); }];
}

// MARK: Accessibility

/// Keeps what Blood says it drew. Elements are only made when something asks, so scrolling doesn't pay for them.
- (void)describe:(const UiA11yNode *)nodes count:(uint64_t)count text:(const uint8_t *)text length:(uint64_t)length {
    _nodes = [NSData dataWithBytes:nodes length:count * sizeof *nodes];
    _words = [NSData dataWithBytes:text length:length];
    _elements = nil;
}

- (NSArray *)accessibilityElements {
    if (_elements) return _elements;
    NSMutableArray *all = [NSMutableArray array];
    const UiA11yNode *nodes = _nodes.bytes;
    for (NSUInteger i = 0; i < _nodes.length / sizeof *nodes; i++) {
        const UiA11yNode *node = nodes + i;
        if (!node->label_len || node->label_at > _words.length || node->label_len > _words.length - node->label_at) continue;
        UIAccessibilityElement *element = [[UIAccessibilityElement alloc] initWithAccessibilityContainer:self];
        NSData *label = [_words subdataWithRange:NSMakeRange(node->label_at, node->label_len)];
        element.accessibilityLabel = [[NSString alloc] initWithData:label encoding:NSUTF8StringEncoding];
        element.accessibilityFrameInContainerSpace = CGRectMake(node->x, node->y, node->w, node->h);
        element.accessibilityTraits = UIAccessibilityTraitStaticText;
        [all addObject:element];
    }
    [all addObject:_field];
    return _elements = all;
}

- (BOOL)accessibilityScroll:(UIAccessibilityScrollDirection)direction {
    if (direction != UIAccessibilityScrollDirectionDown && direction != UIAccessibilityScrollDirectionUp) return NO;
    CGFloat page = _scroller.bounds.size.height * 0.8, far = _scroller.contentSize.height - _scroller.bounds.size.height;
    CGFloat to = _scroller.contentOffset.y + (direction == UIAccessibilityScrollDirectionDown ? page : -page);
    [_scroller setContentOffset:CGPointMake(0, MIN(MAX(0, to), far)) animated:NO];
    UIAccessibilityPostNotification(UIAccessibilityPageScrolledNotification, nil);
    return YES;
}
@end
