// Procedural 3D Obsidian Forge persona medallion (Metal + Core Animation fallback):
// - AVATAR_IDLE: renders a single crisp Retina frame on draw/resize/theme/seed change and never creates a CADisplayLink (0% idle GPU).
// - AVATAR_ACTIVE: subtle active breathing specular pulse + micro-tilt while visible; stops immediately when hidden or under Reduce Motion.
// - Dark & Light modes: obsidian recessed dish in dark mode, machined alabaster dish in light mode, deterministic faceted 3D crystal core from seed.
#import "shell.h"
#import <Metal/Metal.h>
#include <simd/simd.h>

enum { AVATAR_SAMPLES = 4 };

typedef struct {
    simd_float4 accent;
    float seed;
    float phase;
    float active;
    float dark;
    float calm;
    float scale;
    float pad0;
    float pad1;
} AvatarUniforms;

#define AVATAR_SRC(...) @#__VA_ARGS__
static NSString *const AVATAR_SHADER = @"#include <metal_stdlib>\nusing namespace metal;\n" AVATAR_SRC(
struct AvatarUniforms {
    float4 accent;
    float seed;
    float phase;
    float active;
    float dark;
    float calm;
    float scale;
    float pad0;
    float pad1;
};

struct AvatarOut {
    float4 position [[position]];
    float2 uv;
};

vertex AvatarOut avatar_vertex(uint vid [[vertex_id]]) {
    const float2 corners[4] = { float2(-1.0, -1.0), float2(1.0, -1.0), float2(-1.0, 1.0), float2(1.0, 1.0) };
    AvatarOut out;
    out.position = float4(corners[vid], 0.0, 1.0);
    out.uv = corners[vid];
    return out;
}

static float hash11(float n) {
    float x = fract(sin(n * 127.1 + 311.7) * 43758.5453123);
    return x;
}

static float3 rotY(float3 p, float a) {
    float c = cos(a), s = sin(a);
    return float3(c * p.x + s * p.z, p.y, -s * p.x + c * p.z);
}

static float3 rotX(float3 p, float a) {
    float c = cos(a), s = sin(a);
    return float3(p.x, c * p.y - s * p.z, s * p.y + c * p.z);
}

// Deterministic faceted 3D crystal SDF controlled by seed (octahedral / chamfered dodecahedral blend).
static float crystal_sdf(float3 p, float seed, float phase, float active, float calm) {
    float h1 = hash11(seed);
    float h2 = hash11(seed + 19.37);
    float h3 = hash11(seed + 53.11);
    float sway = (active > 0.5 && calm < 0.5) ? sin(phase * 1.15) * 0.16 : 0.0;
    float pitch = (active > 0.5 && calm < 0.5) ? cos(phase * 0.85) * 0.09 : 0.0;
    float3 q = rotY(p, h1 * 6.283185 + sway);
    q = rotX(q, (h2 - 0.5) * 1.15 + pitch);

    // Octahedral core
    float3 a = abs(q);
    float oct = (a.x + a.y + a.z - 0.56) * 0.57735027;

    // Beveled cube/rhombic facets rotated deterministically by seed
    float3 r = rotY(q, 0.785398 + h3 * 1.570796);
    float3 b = abs(r);
    float box = max(max(b.x, b.y), b.z) - (0.37 + 0.06 * h1);

    // Subtle crystal facet blend for distinct silhouettes per persona seed
    float shape = mix(max(oct, box * 0.92), min(oct + 0.04, box + 0.03), 0.35 + 0.35 * h3);
    return shape - 0.025;
}

static float3 crystal_normal(float3 p, float seed, float phase, float active, float calm) {
    float e = 0.0025;
    float3 n = float3(
        crystal_sdf(p + float3(e, 0, 0), seed, phase, active, calm) - crystal_sdf(p - float3(e, 0, 0), seed, phase, active, calm),
        crystal_sdf(p + float3(0, e, 0), seed, phase, active, calm) - crystal_sdf(p - float3(0, e, 0), seed, phase, active, calm),
        crystal_sdf(p + float3(0, 0, e), seed, phase, active, calm) - crystal_sdf(p - float3(0, 0, e), seed, phase, active, calm)
    );
    return normalize(n + float3(1e-5));
}

fragment float4 avatar_fragment(AvatarOut in [[stage_in]], constant AvatarUniforms &u [[buffer(0)]]) {
    float2 p = in.uv;
    float r = length(p);
    float aa = max(2.2 / max(u.scale * 24.0, 24.0), 0.015);
    float outer_mask = 1.0 - smoothstep(0.95 - aa, 0.95 + aa, r);
    if (outer_mask <= 0.001) discard_fragment();

    float3 accent = u.accent.rgb;
    float pulse = (u.active > 0.5) ? ((u.calm > 0.5) ? 0.35 : (0.5 + 0.5 * sin(u.phase * 2.2))) : 0.0;

    // Precision chamfered Obsidian Forge / Machined Alabaster medallion housing
    float3 dish_dark = mix(float3(0.055, 0.058, 0.075), float3(0.11, 0.115, 0.145), smoothstep(0.84, 0.0, r));
    float3 dish_light = mix(float3(0.88, 0.895, 0.92), float3(0.965, 0.97, 0.985), smoothstep(0.84, 0.0, r));
    float3 col = mix(dish_light, dish_dark, u.dark);

    // Subtle recessed inner lip shadow + accent rim reflection
    float bezel = smoothstep(0.81 - aa, 0.84 + aa, r);
    float light_dir = clamp(dot(normalize(p + float2(1e-4)), normalize(float2(-0.55, 0.83))), -1.0, 1.0);
    float3 rim_dark = mix(float3(0.15, 0.16, 0.20), float3(0.36, 0.38, 0.44), 0.5 + 0.5 * light_dir);
    float3 rim_light = mix(float3(0.72, 0.75, 0.80), float3(0.98, 0.985, 1.0), 0.5 + 0.5 * light_dir);
    float3 rim_col = mix(rim_light, rim_dark, u.dark);
    rim_col = mix(rim_col, accent, 0.22 + 0.38 * pulse);
    col = mix(col, rim_col, bezel);

    // Inner chamfer groove
    float groove = exp(-pow((r - 0.82) / 0.032, 2.0));
    col *= mix(1.0, u.dark > 0.5 ? 0.55 : 0.82, groove);

    // Subtle ambient accent glow inside dish
    float core_glow = exp(-r * r * 3.8) * (0.14 + 0.18 * pulse);
    col += accent * core_glow * mix(0.45, 1.0, u.dark);

    // Raymarch deterministic 3D faceted crystal inside recessed dish
    if (r < 0.83) {
        float3 ro = float3(0.0, 0.0, 2.25);
        float3 rd = normalize(float3(p * 0.92, -2.0));
        float t = 0.0;
        bool hit = false;
        for (int i = 0; i < 28; i++) {
            float3 pos = ro + rd * t;
            float d = crystal_sdf(pos, u.seed, u.phase, u.active, u.calm);
            if (d < 0.002) { hit = true; break; }
            if (t > 3.6) break;
            t += d;
        }
        if (hit) {
            float3 pos = ro + rd * t;
            float3 n = crystal_normal(pos, u.seed, u.phase, u.active, u.calm);
            float3 view_dir = normalize(ro - pos);
            float3 key_dir = normalize(float3(-0.48, 0.72, 0.58));
            float3 fill_dir = normalize(float3(0.65, -0.42, 0.35));
            float diff = max(dot(n, key_dir), 0.0);
            float fill_l = max(dot(n, fill_dir), 0.0);
            float3 half_v = normalize(key_dir + view_dir);
            float spec = pow(max(dot(n, half_v), 0.0), 28.0);
            float fresnel = pow(1.0 - max(dot(n, view_dir), 0.0), 2.4);

            float3 base_dark = mix(accent * 0.42, accent * 1.15, 0.28 + 0.72 * diff);
            float3 base_light = mix(accent * 0.58, accent * 0.96, 0.25 + 0.75 * diff);
            float3 crystal = mix(base_light, base_dark, u.dark);
            crystal += accent * fill_l * (0.24 + 0.16 * pulse);
            crystal += mix(accent, float3(1.0), 0.75) * spec * (0.72 + 0.25 * pulse);
            crystal += mix(accent, float3(1.0), 0.45) * fresnel * (0.34 + 0.32 * pulse);

            float inner_clip = 1.0 - smoothstep(0.76, 0.82, r);
            col = mix(col, crystal, inner_clip);
        }
    }

    // Crisp outer specular hairline
    float outer_rim = exp(-pow((r - 0.935) / 0.022, 2.0)) * (0.18 + 0.32 * pulse);
    col += mix(accent, float3(1.0), 0.5) * outer_rim;

    return float4(col * outer_mask, outer_mask);
}
);

static id<MTLCommandQueue> g_avatar_queue;
static id<MTLRenderPipelineState> g_avatar_pipe;
static dispatch_queue_t g_avatar_maker;
static NSString *const AVATAR_READY = @"ShellAvatarReady";
static uint64_t g_avatar_moving;
static uint64_t g_avatar_renders;

uint64_t shell_avatar_moves(void) { return g_avatar_moving; }
uint64_t shell_avatar_renders(void) { return g_avatar_renders; }

static void make_avatar_pipeline(void) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    if (!device) return;
    NSError *err = nil;
    id<MTLLibrary> lib = [device newLibraryWithSource:AVATAR_SHADER options:nil error:&err];
    if (!lib) return;
    MTLRenderPipelineDescriptor *desc = [MTLRenderPipelineDescriptor new];
    desc.vertexFunction = [lib newFunctionWithName:@"avatar_vertex"];
    desc.fragmentFunction = [lib newFunctionWithName:@"avatar_fragment"];
    desc.rasterSampleCount = AVATAR_SAMPLES;
    MTLRenderPipelineColorAttachmentDescriptor *color = desc.colorAttachments[0];
    color.pixelFormat = MTLPixelFormatBGRA8Unorm;
    color.blendingEnabled = YES;
    color.sourceRGBBlendFactor = color.sourceAlphaBlendFactor = MTLBlendFactorOne;
    color.destinationRGBBlendFactor = color.destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
    id<MTLRenderPipelineState> pipe = (desc.vertexFunction && desc.fragmentFunction)
        ? [device newRenderPipelineStateWithDescriptor:desc error:&err] : nil;
    if (!pipe) return;
    id<MTLCommandQueue> queue = [device newCommandQueue];
    dispatch_async(dispatch_get_main_queue(), ^{
        g_avatar_queue = queue;
        g_avatar_pipe = pipe;
        [NSNotificationCenter.defaultCenter postNotificationName:AVATAR_READY object:nil];
    });
}

void shell_avatar_warm(void) {
    if (g_avatar_maker) return;
    g_avatar_maker = dispatch_queue_create("clawban.avatar", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    dispatch_async(g_avatar_maker, ^{ @autoreleasepool { make_avatar_pipeline(); } });
}

static simd_float4 avatar_accent(uint32_t tone) {
    CGFloat part[4];
    shell_tint(tone, part);
    // Fallback to Obsidian Forge Indigo (#6366F1) when no theme palette has been loaded (e.g., standalone native tests).
    if (part[3] <= 0.01) return (simd_float4){ 0.388f, 0.400f, 0.945f, 1.0f };
    simd_float4 out;
    for (int i = 0; i < 4; i++) {
        out[i] = (float)(i == 3 ? part[i] : part[i] <= 0.0031308 ? part[i] * 12.92 : 1.055 * pow(part[i], 1.0 / 2.4) - 0.055);
    }
    return out;
}

@implementation ShellAvatar {
    uint32_t _motion;
    uint32_t _tone;
    CADisplayLink *_link;
    id<MTLTexture> _msaa;
    CAShapeLayer *_fallbackDish;
    CAShapeLayer *_fallbackCore;
    NSSize _size;
    CGFloat _seed;
    double _phase;
    double _lastTick;
    bool _stopped;
    bool _drawn;
    bool _lastDark;
    bool _lastCalm;
}

- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithSlot:slot];
    _motion = (slot - MOVING_SLOTS) / MOVING_TONES;
    _tone = slot % MOVING_TONES;
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(redraw) name:AVATAR_READY object:nil];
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

- (bool)isActive { return _motion == AVATAR_ACTIVE; }
- (bool)isCalm { return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
- (bool)isDark {
    return [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
}

- (void)redraw {
    _drawn = false;
    [self drawWithRadius:_seed];
}

- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    [self redraw];
}

- (void)drawWithRadius:(CGFloat)radius {
    shell_avatar_warm();
    NSSize size = self.bounds.size;
    CGFloat seed = radius > 0 ? radius : 1;
    bool dark = self.isDark, calm = self.isCalm;
    if (NSIsEmptyRect(self.bounds)) return;
    if (_drawn && seed == _seed && NSEqualSizes(size, _size) && dark == _lastDark && calm == _lastCalm) return;
    _drawn = true, _size = size, _seed = seed, _lastDark = dark, _lastCalm = calm;

    if (g_avatar_pipe) {
        [self clearFallback];
        [self renderMetalFirst:true];
    } else {
        [self renderFallback];
    }

    // 0% idle GPU: only active avatars with motion allowed ever start a display link.
    if (self.isActive && !calm && g_avatar_pipe) [self start]; else [self rest];
}

- (void)clearFallback {
    [_fallbackDish removeFromSuperlayer];
    [_fallbackCore removeFromSuperlayer];
    _fallbackDish = _fallbackCore = nil;
}

// Core Animation Retina fallback while shader warms or when Metal is unavailable.
- (void)renderFallback {
    [self clearFallback];
    CGFloat scale = self.window.backingScaleFactor ?: 2.0;
    CGRect bounds = self.layer.bounds;
    CGRect inset = CGRectInset(bounds, 1.0, 1.0);
    CGPathRef circle = CGPathCreateWithEllipseInRect(inset, NULL);
    CAShapeLayer *dish = [CAShapeLayer layer];
    dish.frame = bounds;
    dish.path = circle;
    dish.contentsScale = scale;
    dish.fillColor = (self.isDark ? [NSColor colorWithSRGBRed:0.08 green:0.085 blue:0.105 alpha:1.0]
                                  : [NSColor colorWithSRGBRed:0.93 green:0.94 blue:0.96 alpha:1.0]).CGColor;
    simd_float4 acc = avatar_accent(_tone);
    NSColor *accColor = [NSColor colorWithSRGBRed:acc.x green:acc.y blue:acc.z alpha:self.isActive ? 0.92 : 0.65];
    dish.strokeColor = accColor.CGColor;
    dish.lineWidth = 1.25;
    CGPathRelease(circle);
    [self.layer addSublayer:_fallbackDish = dish];

    // Deterministic rotated faceted diamond core from _seed.
    CGFloat cx = CGRectGetMidX(bounds), cy = CGRectGetMidY(bounds);
    CGFloat rad = MIN(bounds.size.width, bounds.size.height) * 0.27;
    CGFloat angle = fmod((double)_seed * 0.61803398875, 1.0) * M_PI * 2.0;
    CGMutablePathRef poly = CGPathCreateMutable();
    for (int i = 0; i < 6; i++) {
        CGFloat a = angle + i * (M_PI / 3.0);
        CGFloat r = (i % 2 == 0) ? rad : rad * 0.72;
        CGFloat px = cx + cos(a) * r, py = cy + sin(a) * r;
        if (i == 0) CGPathMoveToPoint(poly, NULL, px, py); else CGPathAddLineToPoint(poly, NULL, px, py);
    }
    CGPathCloseSubpath(poly);
    CAShapeLayer *core = [CAShapeLayer layer];
    core.frame = bounds;
    core.path = poly;
    core.contentsScale = scale;
    core.fillColor = [NSColor colorWithSRGBRed:acc.x green:acc.y blue:acc.z alpha:0.88].CGColor;
    CGPathRelease(poly);
    [self.layer addSublayer:_fallbackCore = core];
    g_avatar_renders++;
}

- (void)renderMetalFirst:(bool)first {
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGFloat scale = self.window.backingScaleFactor ?: 2.0;
    CGSize px = CGSizeMake(MAX(1.0, ceil(_size.width * scale)), MAX(1.0, ceil(_size.height * scale)));
    if (!layer.device) layer.device = g_avatar_queue.device;
    if (!CGSizeEqualToSize(layer.drawableSize, px)) layer.contentsScale = scale, layer.drawableSize = px;
    layer.presentsWithTransaction = first;

    id<CAMetalDrawable> drawable = [layer nextDrawable];
    if (!drawable) return;
    if (_msaa.width != drawable.texture.width || _msaa.height != drawable.texture.height) {
        MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:layer.pixelFormat
                                                                                        width:drawable.texture.width
                                                                                       height:drawable.texture.height
                                                                                    mipmapped:NO];
        desc.textureType = MTLTextureType2DMultisample;
        desc.sampleCount = AVATAR_SAMPLES;
        desc.usage = MTLTextureUsageRenderTarget;
        desc.storageMode = [layer.device supportsFamily:MTLGPUFamilyApple1] ? MTLStorageModeMemoryless : MTLStorageModePrivate;
        _msaa = [layer.device newTextureWithDescriptor:desc];
    }

    AvatarUniforms u = {
        .accent = avatar_accent(_tone),
        .seed = (float)_seed,
        .phase = (self.isActive && !self.isCalm) ? (float)_phase : 0.0f,
        .active = self.isActive ? 1.0f : 0.0f,
        .dark = self.isDark ? 1.0f : 0.0f,
        .calm = self.isCalm ? 1.0f : 0.0f,
        .scale = (float)scale,
    };

    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *att = pass.colorAttachments[0];
    att.texture = _msaa;
    att.resolveTexture = drawable.texture;
    att.loadAction = MTLLoadActionClear;
    att.clearColor = MTLClearColorMake(0, 0, 0, 0);
    att.storeAction = MTLStoreActionMultisampleResolve;

    id<MTLCommandBuffer> cmd = [g_avatar_queue commandBuffer];
    id<MTLRenderCommandEncoder> enc = [cmd renderCommandEncoderWithDescriptor:pass];
    [enc setRenderPipelineState:g_avatar_pipe];
    [enc setFragmentBytes:&u length:sizeof u atIndex:0];
    [enc drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    [enc endEncoding];

    if (first) [cmd commit], [cmd waitUntilScheduled], [drawable present];
    else [cmd presentDrawable:drawable], [cmd commit];
    g_avatar_renders++;
}

- (void)start {
    if (_link || _stopped || !_drawn || !self.window || !self.isActive || self.isCalm || !g_avatar_pipe) return;
    _lastTick = CACurrentMediaTime();
    _link = [self displayLinkWithTarget:self selector:@selector(tick:)];
    _link.preferredFrameRateRange = CAFrameRateRangeMake(30, 60, 60);
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    g_avatar_moving++;
}

- (void)rest {
    if (!_link) return;
    [_link invalidate];
    _link = nil;
    g_avatar_moving--;
}

- (void)tick:(CADisplayLink *)link {
    if (!self.isActive || self.isCalm || _stopped) {
        [self rest];
        return;
    }
    double now = link.targetTimestamp;
    double dt = MIN(MAX(now - _lastTick, 0.0), 0.1);
    _lastTick = now;
    _phase += dt;
    [self renderMetalFirst:false];
}

- (void)run:(bool)run {
    _stopped = !run;
    if (run) [self start]; else [self rest];
}

- (void)viewDidMoveToWindow {
    [super viewDidMoveToWindow];
    if (self.window) [self start]; else [self rest];
}
@end
