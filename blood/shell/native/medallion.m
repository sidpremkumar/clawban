// A persona's medallion: a cut stone in a round frame, in the colour that the user gave it. Its seed says how the stone is cut and what the frame
// has on it, so the same persona has the same one everywhere. `kit.medallion` (kit/moving.blood) says which, and avatar.m when it is drawn.
#import "shell.h"
#include <simd/simd.h>

// As `Gem` in the shader has it. `sides` to `studs` are of the seed, and `sway` and `lit` go from 0 and back while its agent works.
typedef struct { simd_float4 glow; float sides, tall, steep, twist, studs, sway, lit, zoom, dark, pixel; } Gem;

#define SOURCE(...) @#__VA_ARGS__
NSString *const SHELL_MEDALLION = SOURCE(
struct Gem { float4 glow; float sides; float tall; float steep; float twist; float studs; float sway; float lit; float zoom; float dark; float pixel; };
constant float3 KEY = float3(-0.48, 0.66, 0.58);
constant float TAU = 6.2831853;

vertex Out medallion_vertex(uint v [[vertex_id]], constant Gem &l [[buffer(0)]]) {
    float2 at = float2(v == 1 ? 3.0 : -1.0, v == 2 ? 3.0 : -1.0);
    Out r;
    r.at = float4(at, 0.5, 1.0);
    r.place = at * l.zoom;
    return r;
}

// Into the first of so many equal parts of a circle, with its middle at the right.
static float2 folded(float2 p, float parts) {
    float one = TAU / parts;
    float a = atan2(p.y, p.x);
    return turned(p, -one * round(a / one));
}

static float stone(constant Gem &l, float3 p) {
    // The corners of one with few sides are cut off round, before they reach the frame.
    float inside = length(p.xy) - 0.74;
    p.xy = turned(p.xy, l.twist);
    p.y /= l.tall;
    float3 q = float3(folded(p.xy, l.sides), p.z);
    // Half a side further: the small cuts between the large ones.
    float half_side = TAU * 0.5 / l.sides;
    float3 between = float3(folded(turned(p.xy, half_side), l.sides), p.z);
    float d = max(q.x - 0.6, abs(p.z) - 0.36);
    d = max(d, dot(q, normalize(float3(l.steep, 0.0, 1.0))) - 0.5);
    d = max(d, dot(between, normalize(float3(l.steep * 1.5, 0.0, 1.0))) - 0.56);
    return max(d * 0.8, inside);
}
static float frame(constant Gem &l, float3 p) {
    float r = length(p.xy);
    float d = length(float2(r - 0.86, p.z * 0.8)) - 0.115;
    if (l.studs > 0.5) {
        float2 q = folded(turned(p.xy, 1.5707963), l.studs);
        d = joined(d, length(float3(q - float2(0.88, 0.0), p.z - 0.05)) - 0.17, 0.05);
    }
    return d;
}
static float2 scene(constant Gem &l, float3 p) {
    p.xz = turned(p.xz, 0.5 * l.sway);
    float a = stone(l, p);
    float b = frame(l, p);
    return a < b ? float2(a, 1.0) : float2(b, 0.0);
}

static float3 seen(constant Gem &l, float2 at, thread float &much) {
    much = 0.0;
    if (dot(at, at) > 1.21) return float3(0.0);
    float3 p = float3(at, 1.2);
    float2 is = float2(1.0, 0.0);
    for (int i = 0; i < 40 && is.x > 0.003 && p.z > -0.6; i++) { is = scene(l, p); p.z -= is.x * 0.9; }
    if (is.x > 0.01) return float3(0.0);
    much = 1.0;
    float2 e = float2(0.004, 0.0);
    float3 n = normalize(float3(scene(l, p + e.xyy).x - scene(l, p - e.xyy).x, scene(l, p + e.yxy).x - scene(l, p - e.yxy).x, scene(l, p + e.yyx).x - scene(l, p - e.yyx).x));
    float light = max(dot(n, KEY), 0.0);
    float3 halfway = normalize(KEY + float3(0.0, 0.0, 1.0));
    if (is.y < 0.5) {
        float3 metal = mix(float3(0.13, 0.135, 0.15), float3(0.065, 0.07, 0.085), l.dark);
        return metal * (0.55 + 1.7 * light) + 0.5 * pow(max(dot(n, halfway), 0.0), 26.0) + l.glow.rgb * 0.2 * pow(1.0 - abs(n.z), 2.0) * (1.0 + l.lit);
    }
    // Each cut catches the light by itself, and the stone is lit from below too, as glass is.
    float under = 0.5 + 0.5 * dot(n, normalize(float3(0.55, -0.6, 0.3)));
    float3 c = l.glow.rgb * (0.16 + 0.95 * light + 0.4 * under * under);
    c += mix(l.glow.rgb, float3(1.0), 0.6) * 0.75 * pow(max(dot(n, halfway), 0.0), 34.0);
    return c + l.glow.rgb * 0.5 * l.lit;
}

fragment float4 medallion_fragment(Out r [[stage_in]], constant Gem &l [[buffer(0)]]) {
    float3 c = 0.0;
    float a = 0.0;
    for (int i = 0; i < 4; i++) {
        float much;
        float3 one = seen(l, r.place + OFF[i] * l.pixel, much);
        c += min(one, float3(1.0)) * 0.25 * much;
        a += much * 0.25;
    }
    return inked(c, a);
}
);

// While its agent works it turns a little for the first seconds of a round, and rests for the others.
static const double ROUND = 5.4, MOVES = 3;
static const float RATE = 15;

// The medallion of a seed, `at` seconds into a round.
static Gem gem(uint32_t seed, double at) {
    // So that two seeds side by side are nothing alike.
    uint32_t h = seed * 2654435761u;
    h ^= h >> 15, h *= 2246822519u, h ^= h >> 13;
    double x = simd_clamp(at / MOVES, 0.0, 1.0);
    Gem g = { .sides = 3 + h % 6, .tall = 0.82f + 0.09f * ((h >> 4) % 3), .steep = 0.7f + 0.22f * ((h >> 7) % 3), .studs = (h >> 10) % 4 ? 2 + (h >> 10) % 4 : 0, .zoom = 1.15f };
    g.twist = (float)M_PI_2 + (float)M_PI / g.sides * ((h >> 13) % 2);
    g.sway = (float)(sin(2 * M_PI * x) * sin(M_PI * x)), g.lit = (float)pow(sin(M_PI * x), 2);
    return g;
}

@implementation ShellMedallion {
    uint32_t _seed;
    double _began;
    bool _works;
@public
    double _at; // How far it is in its turn, in seconds. 0 is how it stands still.
}

- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithSlot:slot];
    _works = (slot - MOVING_SLOTS) / MOVING_TONES == MEDALLION_WORKS;
    return self;
}
- (bool)isMade { return shell_medallion_ready(); }

- (void)drawWithRadius:(CGFloat)radius {
    shell_actors_warm();
    uint32_t seed = (uint32_t)MAX(radius, 0);
    NSSize size = self.bounds.size;
    if (_drawn && seed == _seed && NSEqualSizes(size, _size)) return;
    if (!_drawn) _began = CACurrentMediaTime();
    _drawn = _stale = true, _seed = seed, _size = size;
    [self go];
}

- (bool)stand { bool other = _at != 0; _at = 0; return other; }
- (void)moveTo:(double)now {
    double at = _works ? fmod(MAX(now - _began, 0), ROUND) : 0;
    _at = at < MOVES ? at : 0;
}
- (double)restsAt:(double)now rate:(float *)rate {
    if (!_works) return INFINITY;
    double at = fmod(MAX(now - _began, 0), ROUND);
    *rate = RATE;
    return at < MOVES ? 0 : ROUND - at;
}
- (NSSize)drawnSize { CGFloat side = MIN(_size.width, _size.height); return NSMakeSize(side, side); }
- (void)encode:(id<MTLCommandBuffer>)work onto:(id<MTLTexture>)onto dark:(bool)dark scale:(CGFloat)scale {
    (void)scale;
    Gem g = gem(_seed, _at);
    CGFloat part[4];
    shell_tint(_tone, part);
    g.glow = (simd_float4){ (float)part[0], (float)part[1], (float)part[2], 1 }, g.dark = dark, g.pixel = (float)(2 * g.zoom / onto.width);
    id<MTLRenderCommandEncoder> draw = shell_medallion_begun(work, onto);
    [draw setVertexBytes:&g length:sizeof g atIndex:0];
    [draw setFragmentBytes:&g length:sizeof g atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [draw endEncoding];
}
@end
