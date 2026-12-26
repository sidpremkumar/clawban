// The wave of the voice: ribbons in space that follow what is heard, close to a ring while it is written down, and swing together while
// an answer is said. Metal draws it only while somebody can see it. Without Metal, with Reduce Motion, and until the shader is there,
// it is one thin line that stands still.
// Once the key is up it falls flat onto the line that the words stand on, and stays there without a further frame. When all the words are
// in their field, that line runs into the caret, and nothing is left.
#import "shell.h"
#import <Metal/Metal.h>
#include <simd/simd.h>

void shell_wave_warm(void);
uint64_t shell_wave_moves(void);

enum { RIBBONS = 5, STEPS = 128, SAMPLES = 4 };
// As `Look` in the shader has it.
typedef struct {
    simd_float4 tone;
    simd_float4 is; // How far it listens, thinks and speaks, together 1, and how loud it is.
    simd_float4 ink; // Of the flat line.
    float bands[SHELL_BANDS];
    float time, aspect, dark;
    // The one thing that moves it at the end of a hold: 1 is the whole wave, 0 the flat line, and -1 nothing, as it ran into the caret.
    float rise;
    // The part at the bottom that the words have, where the flat line lies, from -1 to 1, and half its height there.
    float foot, base, thin;
} Look;

#define SOURCE(...) @#__VA_ARGS__
static NSString *const SHADER = @"#include <metal_stdlib>\nusing namespace metal;\n" SOURCE(
struct Look { float4 tone; float4 is; float4 ink; float bands[12]; float time; float aspect; float dark; float rise; float foot; float base; float thin; };
struct Out { float4 at [[position]]; float3 normal; float3 place; float across; float along; float fades; float halo [[flat]]; float first [[flat]]; };

constant float RIBBONS = 5;
constant float FAR = 3.4;

static float band(constant Look &l, float x) {
    float at = clamp(x, 0.0, 1.0) * 10.999;
    int i = int(at);
    return mix(l.bands[i], l.bands[i + 1], smoothstep(0.0, 1.0, at - i));
}

// Open at both ends, where it runs out into a point.
static float taper(float s) { float c = cos(clamp(s, -1.0, 1.0) * M_PI_2_F); return c * sqrt(max(c, 0.0)); }

// However loud, it stays within its place.
static float3 kept(float3 p) { return float3(p.x, p.y / sqrt(1.0 + 0.5 * p.y * p.y), p.z); }

// Where the middle of ribbon `o`, from -1 to 1, is at `u`, from 0 to 1.
static float3 middle(constant Look &l, float u, float o) {
    float t = l.time;
    float s = 2.0 * u - 1.0;
    float e = taper(s);
    float loud = l.is.w;
    // Low voices move its middle and high ones its sides.
    float here = 0.05 + 0.34 * loud + 0.62 * band(l, abs(s));
    float3 listens = float3(s * l.aspect * 0.94,
        e * here * (0.72 * sin(s * 6.1 + t * 2.3 + o * 1.25) + 0.34 * sin(s * 12.7 - t * 3.4 + o * 2.3)),
        e * (0.3 * o + (0.24 + 0.5 * loud) * cos(s * 4.3 + t * 1.5 + o * 1.6)));
    // From the middle to both sides, all ribbons as one.
    float q = sqrt(s * s + 0.012);
    float swing = 0.045 + 0.74 * loud;
    float3 speaks = float3(s * l.aspect * 0.94,
        e * swing * (0.72 + 0.28 * o) * (cos(q * 9.4 - t * 4.2 + o * 0.7) + 0.2 * cos(q * 18.8 - t * 6.0 + o * 0.8)) * 0.95,
        e * (0.62 * o + 0.2 * sin(q * 5.0 - t * 2.0)));
    // Rings about one middle, which breathe and turn slowly.
    float a = u * 2.0 * M_PI_F;
    float r = 0.7 + 0.12 * o + 0.035 * sin(t * 1.3 + o * 0.5);
    float3 thinks = float3(r * cos(a), r * sin(a) + 0.03 * sin(3.0 * a + t * 1.1 + o), 0.05 * sin(2.0 * a - t * 0.9));
    float tilt = 1.1 + 0.13 * o + 0.06 * sin(t * 0.7);
    float turn = 0.5 * sin(t * 0.45 + o * 0.35);
    float c = cos(tilt); float d = sin(tilt);
    thinks = float3(thinks.x, thinks.y * c - thinks.z * d, thinks.y * d + thinks.z * c);
    c = cos(turn); d = sin(turn);
    thinks = float3(thinks.x * c - thinks.y * d * 0.35, thinks.y + thinks.x * d * 0.35, thinks.z);
    thinks.x *= 1.55;
    return kept(listens) * l.is.x + thinks * l.is.y + kept(speaks) * l.is.z;
}

vertex Out wave_vertex(uint v [[vertex_id]], uint n [[instance_id]], constant Look &l [[buffer(0)]]) {
    // First the light round each ribbon, then the ribbons.
    float halo = n < uint(RIBBONS) ? 1.0 : 0.0;
    float o = float(n % uint(RIBBONS)) / (RIBBONS - 1.0) * 2.0 - 1.0;
    float u = float(v / 2) / 128.0;
    float side = float(v % 2) * 2.0 - 1.0;
    float s = 2.0 * u - 1.0;
    float t = l.time;
    float3 p = middle(l, u, o);
    float3 along = normalize(middle(l, u + 0.004, o) - middle(l, u - 0.004, o) + float3(1e-5, 0, 0));
    // It is turned about itself, so it shows now its face and now its edge.
    float twist = l.is.x * (s * 3.1 + t * 0.9 + o * 1.1) + l.is.y * (u * 2.0 * M_PI_F + t * 0.5 + o) + l.is.z * (0.5 + s * 1.6 + 0.4 * sin(t * 1.2) + o * 0.3);
    float3 up = normalize(cross(along, float3(0, 0, 1)) + float3(0, 1e-5, 0));
    float3 out = cross(along, up);
    float3 wide = up * cos(twist) + out * sin(twist);
    float open = mix(taper(s), 1.0, l.is.y);
    float width = open * (0.05 + 0.085 * l.is.w * (1.0 - l.is.y));
    // The light round it always faces the user.
    p += halo > 0.5 ? up * side * (width + 0.2 * open) : wide * side * width;
    float near = FAR / (FAR - p.z);
    Out r;
    float2 wave = float2(p.x * near / l.aspect, l.foot + p.y * near * 0.86 * (1.0 - l.foot));
    float up_here = clamp(l.rise, 0.0, 1.0);
    float gone = clamp(-l.rise, 0.0, 1.0);
    // Its right end is the caret, and the left one runs there.
    float2 line = float2(mix(mix(-1.0, 1.0, gone), 1.0, u), l.base + side * l.thin * (halo > 0.5 ? 3.0 : 1.0));
    r.at = float4(mix(line, wave, up_here), 0.5, 1.0);
    r.first = n % uint(RIBBONS) == 0 ? 1.0 : 0.0;
    r.normal = normalize(cross(along, wide));
    r.place = p;
    r.across = side;
    r.along = u;
    r.fades = open;
    r.halo = halo;
    return r;
}

fragment float4 wave_fragment(Out r [[stage_in]], constant Look &l [[buffer(0)]]) {
    // All ribbons lie in one place when it is flat, so there one of them is the line, and on dark it has a faint gleam round it.
    float up_here = clamp(l.rise, 0.0, 1.0);
    float glows = 0.16 * l.dark * max(1.0 - r.across * r.across, 0.0);
    float4 line = float4(l.ink.rgb, 1.0) * l.ink.a * r.first * (r.halo > 0.5 ? glows : mix(1.0, 0.86, l.dark)) * (1.0 - up_here);
    float depth = clamp(0.5 + 0.6 * r.place.z, 0.0, 1.0);
    float3 tone = l.tone.rgb;
    float loud = l.is.w;
    if (r.halo > 0.5) {
        float soft = exp(-4.5 * r.across * r.across) - 0.011;
        float a = max(soft, 0.0) * r.fades * mix(0.05, 0.1, depth) * (0.55 + 0.9 * loud) * mix(0.55, 1.0, l.dark);
        return line + float4(tone * a, a * mix(1.0, 0.35, l.dark)) * up_here;
    }
    float3 n = normalize(r.normal);
    n = n.z < 0.0 ? -n : n;
    float3 eye = normalize(float3(0, 0, FAR) - r.place);
    float3 half_way = normalize(eye + normalize(float3(-0.35, 0.85, 0.7)));
    float shine = pow(max(dot(n, half_way), 0.0), 26.0);
    float skims = pow(1.0 - abs(dot(n, eye)), 2.5);
    float rim = smoothstep(0.45, 0.98, abs(r.across));
    float body = mix(0.16, 0.3, depth);
    float a = body + 0.5 * rim * mix(0.45, 1.0, depth) + 0.35 * skims;
    // Light on dark is light, and on white it is a deeper tone with a pale gleam.
    float3 deep = tone * mix(0.86, 1.0, depth);
    float3 lit = mix(tone, float3(1.0), 0.62);
    float3 on_dark = mix(tone * mix(0.72, 1.05, depth), lit, clamp(0.55 * rim * depth + shine, 0.0, 1.0));
    float3 on_light = mix(deep, float3(1.0), 0.45 * shine);
    float3 color = mix(on_light, on_dark, l.dark);
    a = clamp(a + 0.45 * shine * l.dark, 0.0, 1.0) * smoothstep(0.0, 0.22, r.fades) * mix(0.9, 0.95, l.dark);
    // On dark they add up where they cross, as light does.
    return line + float4(color * a, a * mix(1.0, 0.62, l.dark)) * up_here;
}
);

// MARK: What is made once

static id<MTLCommandQueue> g_queue;
static id<MTLRenderPipelineState> g_drawn_by;
static dispatch_queue_t g_maker;
static NSString *const READY = @"ShellWaveReady";

static void make(void) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    NSError *why = nil;
    id<MTLLibrary> all = [device newLibraryWithSource:SHADER options:nil error:&why];
    MTLRenderPipelineDescriptor *how = [MTLRenderPipelineDescriptor new];
    how.vertexFunction = [all newFunctionWithName:@"wave_vertex"], how.fragmentFunction = [all newFunctionWithName:@"wave_fragment"];
    how.rasterSampleCount = SAMPLES;
    MTLRenderPipelineColorAttachmentDescriptor *color = how.colorAttachments[0];
    color.pixelFormat = MTLPixelFormatBGRA8Unorm;
    color.blendingEnabled = YES;
    color.sourceRGBBlendFactor = color.sourceAlphaBlendFactor = MTLBlendFactorOne;
    color.destinationRGBBlendFactor = color.destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    id<MTLRenderPipelineState> by = how.vertexFunction && how.fragmentFunction ? [device newRenderPipelineStateWithDescriptor:how error:&why] : nil;
    if (!by) return NSLog(@"clawban: the wave of the voice can't be drawn: %@", why.localizedDescription);
    id<MTLCommandQueue> queue = [device newCommandQueue];
    dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue, g_drawn_by = by, [NSNotificationCenter.defaultCenter postNotificationName:READY object:nil]; });
}

// Before the first hold, off the main thread: macOS takes a moment to make a program for the GPU of the text above.
void shell_wave_warm(void) {
    if (g_maker) return;
    g_maker = dispatch_queue_create("clawban.wave", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    dispatch_async(g_maker, ^{ @autoreleasepool { make(); } });
}

// MARK: The wave

// Whichever view shows it, it is one wave: a new one goes on where the last one was, so a change can come at any time.
static Look g_look;
static double g_drawn_at;
static uint64_t g_moving;

// How many of them move now.
uint64_t shell_wave_moves(void) { return g_moving; }

// What an app that a script plays shows, the same each time.
static const ShellLevel MADE_UP = { 0.62, { 0.55, 0.8, 0.92, 0.7, 0.52, 0.66, 0.6, 0.4, 0.46, 0.3, 0.22, 0.14 } };
static const float MADE_UP_TIME = 2.4;

// How long it takes to fall flat, or to rise again, and to run into the caret, in seconds.
static const double FALLS = 0.115, RUNS_IN = 0.085;
// Half as high as the caret is wide, and its middle above the bottom, both in points and on whole pixels of a Retina display.
static const CGFloat THIN = 0.75, ABOVE = 2.75;

static void read_tint(uint32_t tone, simd_float4 *out) {
    CGFloat part[4];
    shell_tint(tone, part);
    for (int i = 0; i < 4; i++) (*out)[i] = (float)(i == 3 ? part[i] : part[i] <= 0.0031308 ? part[i] * 12.92 : 1.055 * pow(part[i], 1 / 2.4) - 0.055);
}
static float toward(float from, float to, double dt, double seconds) { return from + (to - from) * (float)(1 - exp(-dt / seconds)); }

@implementation ShellWave {
    int _motion;
    uint32_t _tone;
    CAShapeLayer *_line;
    CADisplayLink *_link;
    id<MTLTexture> _smooth;
    NSSize _size;
    CGFloat _foot;
    bool _stopped, _drawn, _done;
    // Since when this one shows its part, and from which `rise`.
    double _since;
    float _from;
}

- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithSlot:slot];
    _motion = (int)((slot - MOVING_SLOTS) / MOVING_TONES), _tone = slot % MOVING_TONES;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(redraw) name:READY object:nil];
    return self;
}
- (CALayer *)makeBackingLayer {
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
    layer.opaque = NO;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    layer.colorspace = space;
    CGColorSpaceRelease(space);
    return layer;
}
- (CGFloat)reach { return 0; }
- (void)dealloc { [self rest]; }

- (bool)isStill { return !g_drawn_by || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }

// The slot's place, the theme, the display or macOS's settings changed.
- (void)redraw { _drawn = false; [self drawWithRadius:_foot]; }
- (bool)isFlat { return _motion == WAVE_SETTLES || _motion == WAVE_LANDS; }
- (void)viewDidChangeEffectiveAppearance { [super viewDidChangeEffectiveAppearance]; [self redraw]; }
// `radius` is how much at the bottom belongs to the words (kit/moving.blood).
- (void)drawWithRadius:(CGFloat)radius {
    shell_wave_warm();
    NSSize size = self.bounds.size;
    if (NSIsEmptyRect(self.bounds) || (_drawn && radius == _foot && NSEqualSizes(size, _size))) return;
    ShellLevel now;
    // A script takes a picture right away, so here it is waited for: `redraw` then comes at once.
    if (!shell_voice_level(&now) && !g_drawn_by) dispatch_sync(g_maker, ^{});
    _drawn = true, _size = size, _foot = MIN(radius, size.height / 2);
    [self drawLine:self.isStill];
    if (g_drawn_by) [self drawAt:CACurrentMediaTime() first:true];
    [self start];
}

- (void)drawLine:(bool)shown {
    [_line removeFromSuperlayer];
    _line = nil;
    // With nothing that moves, the caret alone says where the words went.
    if (!shown || _motion == WAVE_LANDS) return;
    CGFloat w = _size.width, h = _size.height - _foot, middle = h / 2;
    CGMutablePathRef path = CGPathCreateMutable();
    if (_motion == WAVE_SETTLES) middle = _foot > 0 ? _size.height - ABOVE : middle, CGPathMoveToPoint(path, NULL, 0, middle), CGPathAddLineToPoint(path, NULL, w, middle);
    else if (_motion == WAVE_THINKS) CGPathAddEllipseInRect(path, NULL, CGRectMake(w / 2 - h * 0.62, middle - h * 0.16, h * 1.24, h * 0.32));
    else for (int i = 0; i <= STEPS; i++) {
        CGFloat s = 2.0 * i / STEPS - 1, e = pow(cos(s * M_PI_2), 1.5);
        CGFloat y = middle + e * h * (_motion == WAVE_SPEAKS ? 0.26 * cos(fabs(s) * 9.4) : 0.15 * sin(s * 12));
        if (i) CGPathAddLineToPoint(path, NULL, w / 2 * (1 + s * 0.94), y); else CGPathMoveToPoint(path, NULL, w / 2 * (1 + s * 0.94), y);
    }
    CGFloat part[4];
    shell_tint(_tone, part);
    CGColorSpaceRef linear = CGColorSpaceCreateWithName(kCGColorSpaceLinearSRGB);
    CGColorRef ink = CGColorCreate(linear, part);
    _line = [CAShapeLayer layer];
    _line.frame = self.layer.bounds, _line.path = path, _line.fillColor = NULL, _line.strokeColor = ink;
    _line.lineWidth = _motion == WAVE_SETTLES ? 2 * THIN : 1.25, _line.lineCap = kCALineCapRound, _line.lineJoin = kCALineJoinRound, _line.contentsScale = self.window.backingScaleFactor ?: 2;
    CGColorRelease(ink), CGColorSpaceRelease(linear), CGPathRelease(path);
    [self.layer addSublayer:_line];
}

// Goes on by the time since the last frame. What an app that a script plays shows doesn't move.
- (void)lookAt:(double)now {
    ShellLevel is;
    bool plays = !shell_voice_level(&is);
    if (plays) is = MADE_UP;
    double dt = MIN(MAX(now - g_drawn_at, 0), 0.1);
    bool flat = self.isFlat;
    // As it falls flat it keeps its shape, so that nothing but `rise` moves it.
    simd_float4 last = g_look.is, to = flat && last.x + last.y + last.z > 0 ? last : flat ? (simd_float4){ 1, 0, 0, 0 } : (simd_float4){ _motion == WAVE_LISTENS, _motion == WAVE_THINKS, _motion == WAVE_SPEAKS, _motion == WAVE_THINKS ? 0 : is.level };
    if (plays || now - g_drawn_at > 0.5) {
        // Nothing of the last hold is left. It begins as a calm line at once, and rises with the first sound.
        // Only the flat line may have lain there for longer.
        g_look = (Look){ .is = to, .ink = g_look.ink, .rise = _motion == WAVE_THINKS && g_look.rise <= 0 ? 0 : 1 };
        if (!plays) g_look.is.w = 0;
        dt = 0;
    }
    g_drawn_at = now;
    for (int i = 0; i < 3; i++) g_look.is[i] = toward(g_look.is[i], to[i], dt, 0.09);
    if (!flat || plays) g_look.is.w = plays ? to.w : toward(g_look.is.w, to.w, dt, to.w > g_look.is.w ? 0.035 : 0.14);
    if (!flat || plays) for (int i = 0; i < SHELL_BANDS; i++) g_look.bands[i] = plays ? is.bands[i] : toward(g_look.bands[i], is.bands[i], dt, is.bands[i] > g_look.bands[i] ? 0.04 : 0.16);
    g_look.time = plays ? MADE_UP_TIME : g_look.time + (float)dt * (0.7f + 0.9f * g_look.is.w);
    if (!_since) _since = now, _from = _motion == WAVE_LANDS ? 0 : MAX(g_look.rise, 0);
    float goal = _motion == WAVE_LANDS ? -1 : flat ? 0 : 1;
    double left = plays ? 0 : 1 - simd_clamp((now - _since) / (_motion == WAVE_LANDS ? RUNS_IN : FALLS), 0.0, 1.0);
    // Fast at first and then slower, and exactly there at the end.
    g_look.rise = goal + (_from - goal) * (float)(left * left * left);
    _done = flat && left == 0;
    read_tint(_tone, flat ? &g_look.ink : &g_look.tone);
    CGFloat h = _size.height;
    g_look.aspect = (float)(_size.width / (h - _foot)), g_look.foot = (float)(_foot / h), g_look.thin = (float)(2 * THIN / h);
    g_look.base = _motion == WAVE_LANDS || _foot > 0 ? (float)(2 * ABOVE / h - 1) : 0;
    g_look.dark = [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
}

// With `first` in the same moment as what Blood draws around it.
- (void)drawAt:(double)now first:(bool)first {
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGFloat scale = self.window.backingScaleFactor ?: 2;
    CGSize size = CGSizeMake(ceil(_size.width * scale), ceil(_size.height * scale));
    if (!layer.device) layer.device = g_queue.device;
    if (!CGSizeEqualToSize(layer.drawableSize, size)) layer.contentsScale = scale, layer.drawableSize = size;
    layer.presentsWithTransaction = first;
    [self lookAt:now];
    id<CAMetalDrawable> frame = [layer nextDrawable];
    if (!frame) return;
    if (_smooth.width != frame.texture.width || _smooth.height != frame.texture.height) {
        MTLTextureDescriptor *is = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:layer.pixelFormat width:frame.texture.width height:frame.texture.height mipmapped:NO];
        is.textureType = MTLTextureType2DMultisample, is.sampleCount = SAMPLES, is.usage = MTLTextureUsageRenderTarget;
        is.storageMode = [layer.device supportsFamily:MTLGPUFamilyApple1] ? MTLStorageModeMemoryless : MTLStorageModePrivate;
        _smooth = [layer.device newTextureWithDescriptor:is];
    }
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *onto = pass.colorAttachments[0];
    onto.texture = _smooth, onto.resolveTexture = frame.texture;
    onto.loadAction = MTLLoadActionClear, onto.clearColor = MTLClearColorMake(0, 0, 0, 0), onto.storeAction = MTLStoreActionMultisampleResolve;
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    id<MTLRenderCommandEncoder> draw = [work renderCommandEncoderWithDescriptor:pass];
    // Behind the line that stands still there is nothing.
    if (!_line && g_look.rise > -1) {
        [draw setRenderPipelineState:g_drawn_by];
        [draw setVertexBytes:&g_look length:sizeof g_look atIndex:0];
        [draw setFragmentBytes:&g_look length:sizeof g_look atIndex:0];
        [draw drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:2 * (STEPS + 1) instanceCount:2 * RIBBONS];
    }
    [draw endEncoding];
    if (first) [work commit], [work waitUntilScheduled], [frame present];
    else [work presentDrawable:frame], [work commit];
}

// MARK: When it moves

- (void)start {
    ShellLevel now;
    if (_link || _stopped || _done || !_drawn || !self.window || self.isStill || !shell_voice_level(&now)) return;
    _link = [self displayLinkWithTarget:self selector:@selector(tick:)];
    _link.preferredFrameRateRange = CAFrameRateRangeMake(60, 120, 120);
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    g_moving++;
}
- (void)rest {
    if (!_link) return;
    [_link invalidate];
    _link = nil, g_moving--;
}
- (void)tick:(CADisplayLink *)link {
    if (self.isStill) return [self rest];
    [self drawAt:link.targetTimestamp first:false];
    // The last frame stays: a flat line needs no other.
    if (_done) [self rest];
}
- (void)run:(bool)run {
    _stopped = !run;
    if (run) [self start]; else [self rest];
}
// Its slot is gone, and with it every frame.
- (void)viewDidMoveToWindow {
    [super viewDidMoveToWindow];
    if (self.window) [self start]; else [self rest];
}
@end
