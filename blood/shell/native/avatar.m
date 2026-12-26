// The captain's avatar: a drop with a tip, two eyes, a brow and feet, as a solid thing with light on it. Metal draws it, by walking along the
// ray of each pixel until it meets the drop, so there is no model and no picture of it. `kit.avatar` (kit/theme/traits.blood) says how it is.
// The app draws it only while it is in front, somebody can see the window and something of it moves: in its breaks, and with Reduce Motion,
// it is the last picture.
#import "shell.h"
#import <Metal/Metal.h>
#include <simd/simd.h>

uint64_t shell_avatar_moves(void), shell_avatar_frames(void);

// kit.Bearing. The number that a slot brings is one of these, and MOODS times whose hand draws it, as `Theme.hand` has them: 1 is the pink one.
typedef enum { READY, WORKS, ASKS, DOWN, ASLEEP, MOODS } Mood;
enum { PINK = 1, AMBER = 24 };

// How it holds itself: all floats, so that one goes over into the next.
typedef struct {
    float squash; // Above 0 it is longer and thinner.
    float lean, turn, nod; // To its side, about itself and forward, in radians.
    float hop, bend; // How high it is, and how far its tip falls to the side.
    float open, wide; // Its eyes: 0 is shut, and 1 more than usual.
    float look, brow, tilt, smile;
    float dull, glow;
} Pose;
// As `Look` in the shader has it.
typedef struct {
    simd_float4 skin, ink, amber;
    Pose pose;
    float pink, zoom, dark, pixel;
} Look;

#define SOURCE(...) @#__VA_ARGS__
static NSString *const SHADER = @"#include <metal_stdlib>\nusing namespace metal;\n" SOURCE(
struct Look {
    float4 skin; float4 ink; float4 amber;
    float squash; float lean; float turn; float nod; float hop; float bend; float open; float wide; float look; float brow; float tilt; float smile; float dull; float glow;
    float pink; float zoom; float dark; float pixel;
};
struct Out { float4 at [[position]]; float2 place; };

constant float FLOOR = -0.9;
constant float3 KEY = float3(-0.49, 0.67, 0.56);

vertex Out avatar_vertex(uint v [[vertex_id]], constant Look &l [[buffer(0)]]) {
    float2 at = float2(v == 1 ? 3.0 : -1.0, v == 2 ? 3.0 : -1.0);
    Out r;
    r.at = float4(at, 0.5, 1.0);
    r.place = at * l.zoom;
    return r;
}

static float2 turned(float2 p, float by) { float c = cos(by); float s = sin(by); return float2(c * p.x - s * p.y, s * p.x + c * p.y); }
static float joined(float a, float b, float k) { float h = max(k - abs(a - b), 0.0) / k; return min(a, b) - h * h * k * 0.25; }
static float egg(float3 p, float3 r) { float k = length(p / r); return k * (k - 1.0) / max(length(p / (r * r)), 1e-4); }
static float stick(float3 p, float3 a, float3 b, float r) { float3 q = p - a; float3 d = b - a; return length(q - d * clamp(dot(q, d) / dot(d, d), 0.0, 1.0)) - r; }
static float horn(float3 p, float low, float high) {
    float h = high - low;
    float2 q = float2(length(p.xz), p.y - low);
    float b = 0.32 / h;
    float a = sqrt(1.0 - b * b);
    float k = dot(q, float2(-b, a));
    if (k < 0.0) return length(q) - 0.38;
    if (k > a * h) return length(q - float2(0.0, h)) - 0.06;
    return dot(q, float2(a, b)) - 0.38;
}

// From the room to the drop's own space, where it stands straight.
static float3 own(constant Look &l, float3 p) {
    p.y -= FLOOR + l.hop;
    p.xy = turned(p.xy, -l.lean);
    p.xz = turned(p.xz, l.turn);
    p.yz = turned(p.yz, -l.nod);
    float tall = 1.0 + l.squash;
    p.y /= tall;
    p.xz *= sqrt(tall);
    p.y += FLOOR;
    return p;
}
constant float3 MIDDLE = float3(0.0, -0.17, 0.0);
constant float ROUND = 0.62;

static float body(constant Look &l, float3 p) {
    float up = clamp(p.y - 0.05, 0.0, 0.9);
    p.x -= l.bend * up * up;
    // Bent, a step along the ray may go too far.
    float bent = 2.0 * l.bend * up;
    return joined(length(p - MIDDLE) - ROUND, horn(p, 0.12, 0.86), 0.3) / sqrt(1.0 + bent * bent);
}
static float feet(constant Look &l, float3 p) {
    p.y -= FLOOR + l.hop * 0.72;
    p.xz = turned(p.xz, l.turn * 0.6);
    p.x = abs(p.x) - 0.25;
    return egg(p - float3(0.0, 0.1, 0.13), float3(0.17, 0.115, 0.23));
}
// Where the middle of an eye is: on the drop's own skin.
static float3 eye(constant Look &l, float side) {
    float2 at = float2(side * 0.235 + l.look * 0.07 + 0.02, 0.0);
    return float3(at, MIDDLE.z + sqrt(max(ROUND * ROUND - at.x * at.x - (at.y - MIDDLE.y) * (at.y - MIDDLE.y), 0.0)) - 0.01);
}
static float eyes(constant Look &l, float3 p) {
    float shut = 1.0 - min(l.open, 1.0);
    float r = mix(0.108, 0.122, l.pink) * (1.0 + 0.2 * l.wide);
    float all = 1e3;
    for (int side = -1; side <= 1; side += 2) {
        float3 q = p - eye(l, side);
        // Shut, it is a line that hangs.
        q.y -= shut * (4.0 * min(q.x * q.x, 0.02) - 0.03);
        all = min(all, egg(q, float3(r * (1.0 + 0.15 * shut), r * max(l.open * 1.22, 0.24), 0.06)));
    }
    return all;
}
// It lies on the skin, however that bulges there.
static float brow(constant Look &l, float3 p, float skin) {
    float2 at = eye(l, 1.0).xy + float2(0.0, 0.225 + 0.075 * l.brow);
    float2 along = float2(0.1, 0.1 * l.tilt);
    float2 q = p.xy - at;
    q -= along * clamp(dot(q, along) / dot(along, along), -1.0, 1.0);
    return length(float3(q, p.z > 0.0 ? skin : 1.0)) - 0.034 + l.pink;
}

// How far it is, and what is there: 0 is skin, 1 a foot, 2 an eye and 3 the brow.
static float2 all(constant Look &l, float3 p) {
    float3 q = own(l, p);
    float skin = body(l, q);
    float2 r = float2(skin, 0.0);
    float f = feet(l, p);
    if (f < r.x) r = float2(f, 1.0);
    float e = eyes(l, q);
    if (e < r.x) r = float2(e, 2.0);
    float b = brow(l, q, skin);
    if (b < r.x) r = float2(b, 3.0);
    return r;
}

static float3 looked(constant Look &l, float2 at, thread float &much) {
    // The user looks down on it a little.
    float3 from = float3(0.0, 0.5, 5.2);
    float3 to = normalize(float3(at.x, at.y - 0.02, 0.0) - from);
    float t = 4.0;
    float near = 1e3;
    float2 is = float2(1.0, 0.0);
    bool met = false;
    for (int i = 0; i < 44 && t < 6.6; i++) {
        is = all(l, from + to * t);
        near = min(near, is.x);
        if (is.x < 0.0025) { met = true; break; }
        t += is.x * 0.86;
    }
    if (!met) {
        // Its shadow on the ground, and the light round it as it asks.
        float down = (FLOOR - from.y) / to.y;
        float3 g = from + to * down;
        float2 off = float2(g.x - 0.06, (g.z - 0.06) * 0.8) / (0.56 + 0.35 * l.hop);
        float shade = down > 0.0 ? exp(-2.6 * dot(off, off)) * mix(0.34, 0.6, l.dark) * (1.0 - 1.6 * min(l.hop, 0.4)) : 0.0;
        float edge = l.zoom - max(abs(at.x), abs(at.y));
        float halo = l.glow * exp(-6.5 * max(near, 0.0)) * 0.62 * smoothstep(0.0, 0.3, edge);
        shade *= smoothstep(0.0, 0.12, edge);
        much = shade + halo * (1.0 - shade);
        return l.amber.rgb * halo;
    }
    much = 1.0;
    float3 p = from + to * t;
    float2 e = float2(1.0, -1.0) * 0.004;
    float3 n = normalize(e.xyy * all(l, p + e.xyy).x + e.yyx * all(l, p + e.yyx).x + e.yxy * all(l, p + e.yxy).x + e.xxx * all(l, p + e.xxx).x);
    float3 q = own(l, p);
    float lit = dot(n, KEY);
    float faces = max(dot(n, -to), 0.0);
    float skims = pow(1.0 - faces, 3.0);
    float3 back = reflect(to, n);
    float shine = pow(max(dot(n, normalize(KEY - to)), 0.0), 70.0);
    float gloss = 1.0 - 0.75 * l.dull;
    // A window that it mirrors, high on its left.
    float2 pane = turned(back.xy - float2(-0.62, 0.62), 0.78);
    float mirrors = smoothstep(0.3, 0.2, abs(pane.x)) * smoothstep(0.15, 0.08, abs(pane.y)) * step(0.0, back.z + 0.35);
    if (is.y > 1.5) {
        bool blinks = is.y > 2.5;
        float3 dark = l.ink.rgb;
        float3 c = dark * (0.7 + 0.5 * max(lit, 0.0)) + 0.05 * skims;
        if (blinks) return c;
        // What makes it look alive: a light in it, and a lesser one across.
        float side = q.x > l.look * 0.07 + 0.02 ? 1.0 : -1.0;
        float2 in = (q.xy - eye(l, side).xy) / 0.1;
        float open = smoothstep(0.35, 0.75, l.open);
        c += open * gloss * (0.95 * smoothstep(0.42, 0.26, length(in - float2(-0.3, 0.42))) + 0.3 * smoothstep(0.26, 0.12, length(in - float2(0.34, -0.42))));
        return c;
    }
    float3 skin = l.skin.rgb;
    float grey = dot(skin, float3(0.2126, 0.7152, 0.0722));
    skin = mix(skin, mix(float3(grey), skin, 0.42) * 0.62, l.dull);
    float3 deep = skin * skin * 0.16 + skin * 0.07;
    if (is.y > 0.5) skin *= 0.72;
    if (l.pink > 0.5 && is.y < 0.5 && q.z > 0.0) {
        for (int side = -1; side <= 1; side += 2) {
            float2 cheek = (q.xy - float2(side * 0.385 + 0.02 + l.look * 0.05, -0.16)) / float2(0.1, 0.062);
            skin = mix(skin, float3(0.82, 0.05, 0.13), 0.5 * smoothstep(1.3, 0.5, length(cheek)) * (1.0 - 0.6 * l.dull));
        }
        float2 m = q.xy - float2(0.02 + l.look * 0.07, -0.135);
        float line = abs(m.y + l.smile * (0.035 - 5.0 * m.x * m.x));
        skin = mix(skin, l.ink.rgb, smoothstep(0.026, 0.012, line) * smoothstep(0.095, 0.078, abs(m.x)));
    }
    // Close to the ground and between its feet there is less light.
    float shut_in = clamp(0.35 + 0.65 * all(l, p + n * 0.16).x / 0.16, 0.0, 1.0) * mix(0.62, 1.0, smoothstep(FLOOR, FLOOR + 0.42, p.y - l.hop * 0.5));
    float wraps = smoothstep(-0.5, 1.0, lit);
    float3 c = mix(deep, skin * 1.06, wraps) * shut_in;
    // Light that went through it comes out across from where it went in, as in anything wet.
    c += skin * 0.42 * pow(max(dot(n, normalize(float3(0.5, -0.62, 0.42))), 0.0), 3.0) * gloss * shut_in;
    c += mix(skin, float3(1.0), 0.35) * skims * mix(0.22, 0.5, l.dark) * gloss * (0.35 + 0.65 * smoothstep(-0.5, 0.6, n.y));
    c += l.amber.rgb * l.glow * (0.75 * skims + 0.04);
    c += gloss * (is.y > 0.5 ? 0.25 : 1.0) * (0.5 * shine + 0.55 * mirrors);
    return c;
}

fragment float4 avatar_fragment(Out r [[stage_in]], constant Look &l [[buffer(0)]]) {
    float3 c = 0.0;
    float a = 0.0;
    // Four rays a pixel, turned a little, so that its edges are smooth.
    for (int i = 0; i < 4; i++) {
        float2 off = i == 0 ? float2(-0.125, -0.375) : i == 1 ? float2(0.375, -0.125) : i == 2 ? float2(-0.375, 0.125) : float2(0.125, 0.375);
        float much;
        float3 one = looked(l, r.place + off * l.pixel, much);
        c += min(one, float3(1.0)) * 0.25;
        a += much * 0.25;
    }
    if (a < 0.002) return float4(0.0);
    c /= a;
    c = mix(c * 12.92, 1.055 * pow(max(c, 1e-5), 1.0 / 2.4) - 0.055, step(0.0031308, c));
    return float4(c * a, a);
}
);

// MARK: What is made once

static id<MTLCommandQueue> g_queue;
static id<MTLRenderPipelineState> g_drawn_by;
static dispatch_queue_t g_maker;
static NSString *const MADE = @"ShellAvatarMade";

static void make(void) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    NSError *why = nil;
    id<MTLLibrary> all = [device newLibraryWithSource:SHADER options:nil error:&why];
    MTLRenderPipelineDescriptor *how = [MTLRenderPipelineDescriptor new];
    how.vertexFunction = [all newFunctionWithName:@"avatar_vertex"], how.fragmentFunction = [all newFunctionWithName:@"avatar_fragment"];
    how.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
    id<MTLRenderPipelineState> by = how.vertexFunction && how.fragmentFunction ? [device newRenderPipelineStateWithDescriptor:how error:&why] : nil;
    if (!by) return NSLog(@"clawban: the avatar can't be drawn: %@", why.localizedDescription);
    id<MTLCommandQueue> queue = [device newCommandQueue];
    dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue, g_drawn_by = by, [NSNotificationCenter.defaultCenter postNotificationName:MADE object:nil]; });
}
// Off the main thread: macOS takes a moment to make a program for the GPU of the text above.
static void warm(void) {
    if (g_maker) return;
    g_maker = dispatch_queue_create("clawban.avatar", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_UTILITY, 0));
    dispatch_async(g_maker, ^{ @autoreleasepool { make(); } });
}

static void encode(id<MTLCommandBuffer> work, id<MTLTexture> onto, const Look *look) {
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = onto, pass.colorAttachments[0].loadAction = MTLLoadActionDontCare, pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTLRenderCommandEncoder> draw = [work renderCommandEncoderWithDescriptor:pass];
    [draw setRenderPipelineState:g_drawn_by];
    [draw setVertexBytes:look length:sizeof *look atIndex:0];
    [draw setFragmentBytes:look length:sizeof *look atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [draw endEncoding];
}

// MARK: How it holds itself

// From 0 up to 1 and back, between two moments.
static float bump(double t, double from, double to) { return t <= from || t >= to ? 0 : (float)pow(sin(M_PI * (t - from) / (to - from)), 2); }
// One hop: a parabola.
static float arc(double t, double from, double to) { double x = (t - from) / (to - from); return x <= 0 || x >= 1 ? 0 : (float)(4 * x * (1 - x)); }

// Each mood goes round in so many seconds, moves for the first of them, and has so many pictures a second meanwhile. Then it rests.
static const struct { double round, moves; float rate; double still; } BEATS[MOODS] = {
    [READY] = { 5.4, 3.2, 15, 0 }, [WORKS] = { 13.2, 13.2, 20, 0.55 }, [ASKS] = { 3.6, 1.7, 30, 3 }, [DOWN] = { 8, 1.8, 15, 0 }, [ASLEEP] = { 5.6, 3.8, 12, 0 },
};

static Pose pose(Mood mood, double t) {
    long nth = (long)(t / BEATS[mood].round);
    t = fmod(t, BEATS[mood].round);
    Pose p = { .turn = 0.3f, .nod = 0.02f, .bend = 0.42f, .open = 1, .tilt = -0.35f, .smile = 1 };
    switch (mood) {
        case READY:
            p.squash = 0.045f * bump(t, 0, 3.2);
            p.bend += 0.08f * bump(t, 0.3, 3.2);
            if (nth % 3 == 2) p.turn -= 0.55f * bump(t, 0.2, 3.1), p.look = -0.6f * bump(t, 0.1, 2.9);
            p.open = 1 - fmaxf(bump(t, 1.4, 1.68), nth % 4 == 1 ? bump(t, 1.76, 2.04) : 0);
            break;
        case WORKS: {
            // Whole swings in one round, so that it starts over where it ends.
            double w = 2 * M_PI / BEATS[WORKS].round;
            p.lean = 0.12f * (float)sin(4 * w * t), p.turn = 0.12f + 0.34f * (float)sin(2 * w * t), p.nod = 0.1f;
            p.bend = 0.36f - 0.42f * (float)cos(4 * w * t - 0.5), p.squash = -0.02f + 0.035f * (float)sin(8 * w * t);
            // It reads: along a line in steps, and back.
            double line = fmod(t, 1.65) / 1.65;
            p.look = line < 0.86 ? -1 + 0.5f * (float)(floor(line / 0.172) + simd_smoothstep(0.0, 0.25, fmod(line / 0.172, 1))) - 0.5f : 1 - 2.5f * (float)((line - 0.86) / 0.14);
            p.look = simd_clamp(p.look, -1.f, 1.f);
            p.open = 0.86f - 0.8f * bump(t, 6.5, 6.75), p.brow = 0.1f, p.tilt = 0.2f;
            break;
        }
        case ASKS:
            p.turn = 0, p.bend = 0.3f, p.wide = 1, p.brow = 1, p.tilt = 0.1f, p.glow = 1, p.smile = 0.35f;
            p.hop = 0.19f * arc(t, 0.16, 0.6) + 0.11f * arc(t, 0.74, 1.1);
            p.squash = -0.13f * bump(t, 0, 0.24) + 0.06f * bump(t, 0.16, 0.5) - 0.15f * bump(t, 0.54, 0.82) + 0.04f * bump(t, 0.74, 1.04) - 0.1f * bump(t, 1.06, 1.36) + 0.03f * bump(t, 1.3, 1.7);
            p.bend += 0.5f * (arc(t, 0.4, 0.76) - arc(t, 0.16, 0.44)) + 0.25f * arc(t, 0.95, 1.4);
            p.lean = 0.05f * (float)(arc(t, 0.16, 0.6) - arc(t, 0.74, 1.1));
            break;
        case DOWN:
            p.turn = 0.34f, p.nod = 0.2f, p.lean = 0.06f, p.bend = 0.95f, p.dull = 1, p.brow = -0.25f, p.tilt = -0.75f, p.smile = -1, p.look = 0.3f;
            // A sigh.
            p.squash = -0.13f + 0.05f * bump(t, 0, 0.9) - 0.04f * bump(t, 0.7, 1.8);
            p.open = 0.52f - 0.45f * bump(t, 0.9, 1.5);
            break;
        case ASLEEP: case MOODS:
            p.turn = 0.26f, p.nod = 0.13f, p.lean = 0.05f, p.bend = 0.75f, p.open = 0, p.brow = -0.3f, p.tilt = -0.3f, p.smile = 0.5f;
            p.squash = -0.07f + 0.075f * bump(t, 0, 3.8), p.bend -= 0.18f * bump(t, 0.2, 3.8);
            break;
    }
    return p;
}

static Pose between(Pose a, Pose b, float x) {
    float *to = (float *)&a, *of = (float *)&b;
    for (size_t i = 0; i < sizeof(Pose) / sizeof(float); i++) to[i] += (of[i] - to[i]) * x;
    return a;
}

static simd_float4 tint(uint32_t tone) {
    CGFloat part[4];
    shell_tint(tone, part);
    return (simd_float4){ (float)part[0], (float)part[1], (float)part[2], 1 };
}

// `reach` is how much of `side` lies outside its slot at each edge.
static Look look_of(Pose is, uint32_t tone, bool pink, bool dark, float side, float reach, float scale) {
    Look l = { .skin = tint(tone), .ink = { 0.012f, 0.008f, 0.014f, 1 }, .amber = tint(AMBER), .pose = is, .pink = pink, .dark = dark };
    // As flair.m has it: as pink by day, where the accent is too dark for it.
    if (pink) l.skin = (simd_float4){ 1, 0.274f, 0.434f, 1 }, l.ink = (simd_float4){ 0.033f, 0.009f, 0.033f, 1 };
    l.zoom = 1.1f * side / (side - 2 * reach), l.pixel = 2 * l.zoom / (side * scale);
    return l;
}

// MARK: The view

// How long it takes from one mood to another.
static const double GOES_OVER = 0.35;
static uint64_t g_moving, g_frames;
// How many of them move now or will by themselves, and how many pictures they drew.
uint64_t shell_avatar_moves(void) { return g_moving; }
uint64_t shell_avatar_frames(void) { return g_frames; }

@implementation ShellAvatar {
    uint32_t _tone;
    CADisplayLink *_link;
    NSTimer *_wakes;
    NSSize _size;
    Mood _mood;
    bool _pink, _stopped, _drawn, _stale;
@public
    Pose _was, _is;
    double _since;
}

- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithSlot:slot];
    _tone = slot % MOVING_TONES;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:self selector:@selector(redraw) name:MADE object:nil];
    for (NSNotificationName name in @[NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification]) [center addObserver:self selector:@selector(go) name:name object:nil];
    return self;
}
- (void)dealloc { [self rest]; }
- (CALayer *)makeBackingLayer {
    CAMetalLayer *layer = [CAMetalLayer layer];
    layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
    layer.opaque = NO, layer.maximumDrawableCount = 2;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    layer.colorspace = space;
    CGColorSpaceRelease(space);
    return layer;
}
// Room for the light round it.
- (CGFloat)reach { return 6; }

- (bool)isCalm { return !NSApp.isActive || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
- (bool)isLive { return !_stopped && _drawn && g_drawn_by && self.window; }

// The theme, the display or macOS's settings changed.
- (void)redraw { _stale = true; [self go]; }
- (void)viewDidChangeEffectiveAppearance { [super viewDidChangeEffectiveAppearance]; [self redraw]; }
- (void)drawWithRadius:(CGFloat)number {
    warm();
    Mood mood = (Mood)((int)number % MOODS);
    bool pink = (int)number / MOODS == PINK;
    NSSize size = self.bounds.size;
    if (_drawn && mood == _mood && pink == _pink && NSEqualSizes(size, _size)) return;
    if (!_drawn || mood != _mood) _was = _is, _since = CACurrentMediaTime();
    // The first picture of all has nothing to go over from.
    if (!_drawn) _since -= GOES_OVER;
    _drawn = _stale = true, _mood = mood, _pink = pink, _size = size;
    [self go];
}

// Starts and stops it, as things are now. What changed while nobody could see it is drawn once somebody can.
- (void)go {
    [self rest];
    if (!self.isLive) return;
    if (self.isCalm) {
        Pose still = pose(_mood, BEATS[_mood].still);
        // The same picture again would be for nothing.
        if (_stale || memcmp(&still, &_is, sizeof still)) _is = still, [self draw:true];
        return;
    }
    if (_stale) [self drawAt:CACurrentMediaTime() first:true];
    _link = [self displayLinkWithTarget:self selector:@selector(tick:)];
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    [self pace:30];
    g_moving++;
}
- (void)rest {
    [_wakes invalidate], _wakes = nil;
    if (!_link) return;
    [_link invalidate];
    _link = nil, g_moving--;
}
- (void)pace:(float)rate { if (_link.preferredFrameRateRange.preferred != rate) _link.preferredFrameRateRange = CAFrameRateRangeMake(rate / 2, rate, rate); }

- (void)tick:(CADisplayLink *)link {
    if (self.isCalm) return [self go];
    double now = link.targetTimestamp, t = MAX(now - _since, 0);
    [self drawAt:now first:false];
    if (t < GOES_OVER) return [self pace:30];
    [self pace:BEATS[_mood].rate];
    double at = fmod(t, BEATS[_mood].round);
    if (at < BEATS[_mood].moves) return;
    // Not a picture until it moves again.
    link.paused = YES;
    __weak ShellAvatar *me = self;
    _wakes = [NSTimer timerWithTimeInterval:BEATS[_mood].round - at repeats:NO block:^(NSTimer *timer) { (void)timer; [me wake]; }];
    _wakes.tolerance = 0.1;
    [NSRunLoop.mainRunLoop addTimer:_wakes forMode:NSRunLoopCommonModes];
}
- (void)wake { _wakes = nil, _link.paused = NO; }

- (void)drawAt:(double)now first:(bool)first {
    double t = MAX(now - _since, 0);
    _is = pose(_mood, t);
    if (t < GOES_OVER) _is = between(_was, _is, (float)simd_smoothstep(0.0, 1.0, t / GOES_OVER));
    [self draw:first];
}

// With `first` in the same moment as what Blood draws around it.
- (void)draw:(bool)first {
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGFloat scale = self.window.backingScaleFactor ?: 2, side = MIN(_size.width, _size.height);
    if (side <= 2 * self.reach) return;
    CGSize size = CGSizeMake(ceil(side * scale), ceil(side * scale));
    if (!layer.device) layer.device = g_queue.device;
    if (!CGSizeEqualToSize(layer.drawableSize, size)) layer.contentsScale = scale, layer.drawableSize = size;
    layer.presentsWithTransaction = first;
    id<CAMetalDrawable> frame = [layer nextDrawable];
    if (!frame) return;
    bool dark = [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
    Look look = look_of(_is, _tone, _pink, dark, (float)side, (float)self.reach, (float)scale);
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    encode(work, frame.texture, &look);
    if (first) [work commit], [work waitUntilScheduled], [frame present];
    else [work presentDrawable:frame], [work commit];
    _stale = false, g_frames++;
}

- (void)run:(bool)run {
    if (_stopped == !run) return;
    _stopped = !run;
    [self go];
}
// Its slot is gone, and with it every picture.
- (void)viewDidMoveToWindow {
    [super viewDidMoveToWindow];
    [self go];
}
@end
