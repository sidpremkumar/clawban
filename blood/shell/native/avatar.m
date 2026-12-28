// The captain's avatar: the claw of the app's icon, alive. A cable, a housing with one glowing visor, two prongs and a cap; at work it is ripped. Metal
// draws it, by walking along the ray of each pixel until it meets the claw, so there is no model and no picture of it. `kit.avatar`
// (kit/theme/traits.blood) says how it is.
// The app draws it only while it is in front, somebody can see the window and something of it moves: in its breaks, and with Reduce Motion,
// it is the last picture.
#import "shell.h"
#include <simd/simd.h>

uint64_t shell_avatar_moves(void), shell_avatar_frames(void);

// kit.Bearing: the number that a slot brings.
typedef enum { READY, WORKS, ASKS, DOWN, ASLEEP, MOODS } Mood;
enum { AMBER = 24 };

// How it holds itself: all floats, so that one goes over into the next.
typedef struct {
    float lean, turn, sink; // How far it swings on its cable and turns about it, in radians, and how far down it comes.
    float open, wide, look, knit, power; // Its visor: 0 is shut, 1 is wider than usual, where it looks, how grim, and how bright.
    float dull, amber, slack, cap; // `slack` is how far the cable sags, and `cap` how far the cap has slipped.
    float upper[2], fore[2]; // Where its prongs point, left and right: 0 is out to the side, and below 0 down.
    float buff; // How much muscle it has: 0 is none, and then that costs nothing.
    float curl, bar; // How far up its arms are, and how much of the barbell is there.
} Pose;
// As `Look` in the shader has it.
typedef struct {
    simd_float4 glow, elbow[2], hand[2];
    float lean, turn, sink, open, wide, look, knit, power, dull, slack, cap, buff, bar;
    float zoom, dark, pixel;
} Look;

#define SOURCE(...) @#__VA_ARGS__
NSString *const SHELL_SOLIDS = @"#include <metal_stdlib>\nusing namespace metal;\n" SOURCE(
struct Out { float4 at [[position]]; float2 place; };
constant float2 OFF[4] = { float2(-0.125, -0.375), float2(0.375, -0.125), float2(-0.375, 0.125), float2(0.125, 0.375) };
static float2 turned(float2 p, float by) { float c = cos(by); float s = sin(by); return float2(c * p.x - s * p.y, s * p.x + c * p.y); }
static float joined(float a, float b, float k) { float h = max(k - abs(a - b), 0.0) / k; return min(a, b) - h * h * k * 0.25; }
static float egg(float3 p, float3 r) { float k = length(p / r); return k * (k - 1.0) / max(length(p / (r * r)), 1e-4); }
static float block(float3 p, float3 r, float soft) { float3 q = abs(p) - r + soft; return length(max(q, 0.0)) + min(max(q.x, max(q.y, q.z)), 0.0) - soft; }
// From `a` to `b`, as thick as `r` at the one and `e` at the other.
static float stick(float3 p, float3 a, float3 b, float r, float e) { float3 q = p - a; float3 d = b - a; float h = clamp(dot(q, d) / dot(d, d), 0.0, 1.0); return length(q - d * h) - mix(r, e, h); }
// Four rays of a pixel, of which `c` is the light and `a` how much they cover, as its colour.
static float4 inked(float3 c, float a) {
    if (a < 0.002) return float4(0.0);
    c /= a;
    c = mix(c * 12.92, 1.055 * pow(max(c, 1e-5), 1.0 / 2.4) - 0.055, step(0.0031308, c));
    return float4(c * a, a);
}
);
static NSString *const SHADER = SOURCE(
struct Look {
    float4 glow; float4 elbow[2]; float4 hand[2];
    float lean; float turn; float sink; float open; float wide; float look; float knit; float power; float dull; float slack; float cap; float buff; float bar;
    float zoom; float dark; float pixel;
};
constant float3 KEY = float3(-0.42, 0.72, 0.55);
constant float PIVOT = 1.5;
constant float FRONT = 0.3;

vertex Out avatar_vertex(uint v [[vertex_id]], constant Look &l [[buffer(0)]]) {
    float2 at = float2(v == 1 ? 3.0 : -1.0, v == 2 ? 3.0 : -1.0);
    Out r;
    r.at = float4(at, 0.5, 1.0);
    r.place = at * l.zoom;
    return r;
}


// From the room to the claw's own space, where it hangs straight.
static float3 own(constant Look &l, float3 p) {
    p.y += l.sink - PIVOT;
    p.xy = turned(p.xy, -l.lean);
    p.y += PIVOT;
    p.xz = turned(p.xz, l.turn);
    return p;
}
// Its head goes up to make room for the chest.
static float3 head(constant Look &l) { return float3(0.0, 0.4 + 0.1 * l.buff, 0.0); }

// How far the visor is, as a flat shape on the housing.
static float visor(constant Look &l, float2 p) {
    p.x -= 0.09 * l.look;
    p.y -= l.knit * (abs(p.x) - 0.12);
    float2 r = float2(0.235 + 0.03 * l.wide, 0.012 + 0.046 * l.open + 0.04 * l.wide * l.open);
    float2 q = abs(p) - r + r.y;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r.y;
}

// The six of its belly: how far out each stands, 0 between them.
static float belly(float2 p) {
    float row = clamp(round((p.y + 0.4) / 0.135), -1.0, 1.0);
    float2 q = float2(abs(p.x) - 0.1, p.y + 0.4 - row * 0.135) / float2(0.095, 0.066);
    q *= q;
    return clamp(1.0 - q.x * q.x, 0.0, 1.0) * clamp(1.0 - q.y * q.y, 0.0, 1.0);
}
static float torso(constant Look &l, float3 p) {
    float b = l.buff;
    float3 q = float3(abs(p.x), p.yz);
    float r = block(p - float3(0.0, -0.02 - 0.14 * b, 0.0), float3(0.18 + 0.06 * b, 0.24 + 0.24 * b, 0.17 + 0.05 * b), 0.1 + 0.08 * b);
    if (b < 0.02) return r;
    // Broad at the top.
    r = joined(r, egg(p - float3(0.0, 0.02, -0.02), b * float3(0.6, 0.24, 0.27)), 0.14);
    r = joined(r, egg(q - float3(0.2, -0.05, 0.17 * b), b * float3(0.225, 0.165, 0.17)), 0.03);
    if (p.z > 0.0) r -= 0.035 * b * belly(p.xy);
    return r / 1.2;
}
static float prong(constant Look &l, float3 p) {
    int side = p.x < 0.0 ? 0 : 1;
    p.x = abs(p.x);
    float b = l.buff;
    float3 from = float3(0.2 + 0.31 * b, 0.1 - 0.04 * b, 0.0);
    float3 elbow = l.elbow[side].xyz;
    float3 hand = l.hand[side].xyz;
    float r = joined(stick(p, from, elbow, 0.145, 0.15 - 0.02 * b), stick(p, elbow, hand, 0.145 - 0.015 * b, 0.085), 0.05);
    if (b < 0.02) return r;
    float up = l.elbow[side].w;
    r = joined(r, length(p - from) - 0.215 * b, 0.05);
    r = joined(r, egg(p - mix(from, elbow, 0.55) - b * float3(0.0, 0.05 + 0.08 * up, 0.04), b * float3(0.16, 0.13 + 0.05 * up, 0.15)), 0.025);
    // The point of the prong closes to a hand.
    return joined(r, stick(p, hand, hand + b * float3(-0.13, 0.06, 0.05), 0.085, 0.055), 0.03);
}

// How far it is, how far for the light round it, for which the cap is a ball, and what is there, in this order: x, z and y. For y 0 is the claw, 1 the cap, 2 its band and peak, 3 its badge, 4 the visor, 5 iron, and 6 and 7 the blocks of the barbell.
static float3 all(constant Look &l, float3 p) {
    float3 q = own(l, p);
    float3 h = q - head(l);
    float3 c = q;
    if (l.slack > 0.0) c.x -= l.slack * 0.16 * sin(7.0 * (q.y - 0.75)) * smoothstep(0.75, 1.0, q.y);
    float skin = max(length(c.xz) - 0.115, 0.5 - q.y);
    float box = block(h, float3(0.43, 0.275, FRONT), 0.23);
    skin = min(skin, box);
    skin = min(skin, joined(torso(l, q), prong(l, q), 0.04 + 0.03 * l.buff));
    float2 r = float2(skin, 0.0);
    float eye = max(visor(l, h.xy), abs(h.z - FRONT) - 0.022);
    if (eye < r.x) r = float2(eye, 4.0);
    // The cap sits round the cable.
    float3 k = h - float3(0.02 + 0.16 * l.cap, 0.275 - 0.05 * l.cap, 0.02);
    k.xy = turned(k.xy, 0.1 + 0.4 * l.cap);
    k.yz = turned(k.yz, -0.1);
    float cap = length(k - float3(0.0, 0.12, 0.04)) - 0.36;
    if (length(k) < 0.7) {
        float crown = egg(k - float3(0.0, 0.15, 0.0), float3(0.38, 0.135, 0.33));
        if (crown < r.x) r = float2(crown, 1.0);
        float band = max(length(k.xz * float2(1.0, 1.12)) - 0.3, abs(k.y - 0.045) - 0.06) - 0.012;
        float peak = max(egg(k - float3(0.0, -0.005 - 0.16 * max(k.z - 0.2, 0.0), 0.2), float3(0.3, 0.05, 0.28)), 0.1 - k.z);
        band = min(band, peak);
        if (band < r.x) r = float2(band, 2.0);
        float badge = egg(k - float3(0.0, 0.1, 0.315), float3(0.075, 0.075, 0.04));
        if (badge < r.x) r = float2(badge, 3.0);
    } else r.x = min(r.x, length(k) - 0.55);
    if (l.bar > 0.02) {
        float3 at = q - float3(0.0, 0.5 * (l.hand[0].y + l.hand[1].y), 0.5 * (l.hand[0].z + l.hand[1].z) + 0.09);
        float iron = max(length(at.yz) - 0.035 * l.bar, abs(at.x) - 0.9);
        if (iron < r.x) r = float2(iron, 5.0);
        float heavy = block(float3(abs(at.x) - 0.95, at.yz), l.bar * float3(0.17, 0.2, 0.2), 0.075 * l.bar);
        if (heavy < r.x) r = float2(heavy, at.x < 0.0 ? 6.0 : 7.0);
    }
    return float3(r, min(skin, cap));
}

static float3 looked(constant Look &l, float2 at, thread float &much) {
    float3 from = float3(0.0, 0.25, 5.2);
    float3 to = normalize(float3(at.x, at.y, 0.0) - from);
    float t = 3.9;
    float near = 1e3;
    float3 is = float3(1.0, 0.0, 1.0);
    bool met = false;
    for (int i = 0; i < 48 && t < 6.2; i++) {
        is = all(l, from + to * t);
        near = min(near, is.z);
        if (is.x < 0.0025) { met = true; break; }
        t += is.x * 0.88;
    }
    // The cable comes from nowhere.
    float shown = smoothstep(0.0, 0.16, l.zoom - at.y);
    if (!met) {
        float edge = smoothstep(0.0, 0.3, l.zoom - max(abs(at.x), abs(at.y)));
        much = l.glow.w * exp(-6.0 * max(near, 0.0)) * 0.6 * edge;
        return l.glow.rgb;
    }
    much = shown;
    float3 p = from + to * t;
    float2 e = float2(1.0, -1.0) * 0.004;
    float3 n = normalize(e.xyy * all(l, p + e.xyy).x + e.yyx * all(l, p + e.yyx).x + e.yxy * all(l, p + e.yxy).x + e.xxx * all(l, p + e.xxx).x);
    float3 q = own(l, p);
    float3 h = q - head(l);
    float lit = dot(n, KEY);
    float skims = pow(1.0 - max(dot(n, -to), 0.0), 3.0);
    float shine = pow(max(dot(n, normalize(KEY - to)), 0.0), 40.0);
    if (is.y > 3.5 && is.y < 4.5) {
        float3 lamp = mix(l.glow.rgb, float3(1.0), 0.62);
        return mix(float3(0.035, 0.02, 0.07), lamp, l.power);
    }
    // As in the icon: violet above, and pale and pink where the prongs end.
    float3 skin = mix(float3(0.74, 0.52, 0.86), float3(0.42, 0.32, 0.79), smoothstep(-0.95, 0.05, q.y));
    skin = mix(skin, float3(0.2, 0.125, 0.45), smoothstep(0.1, 0.62, q.y - 0.1 * l.buff) * smoothstep(1.3, 0.7, q.y) * step(abs(h.x), 0.46));
    if (is.y > 0.5) skin = is.y < 1.5 ? float3(0.84, 0.84, 0.88) : is.y < 2.5 ? float3(0.022, 0.028, 0.075) : is.y < 3.5 ? float3(0.95, 0.55, 0.08) : is.y < 5.5 ? float3(0.24, 0.24, 0.3) : is.y < 6.5 ? float3(0.98, 0.55, 0.16) : float3(0.12, 0.6, 0.38);
    // On a light ground it is a little deeper, so that it stands out there.
    else skin *= mix(0.8, 1.0, l.dark);
    // Small, it is these lines that show the belly and the chest.
    if (l.buff > 0.02 && is.y < 0.5 && q.z > 0.08 && abs(q.x) < 0.42 && q.y < 0.1) {
        float cut = smoothstep(0.21, 0.17, abs(q.x)) * smoothstep(-0.64, -0.6, q.y) * smoothstep(-0.18, -0.23, q.y) * (1.0 - smoothstep(0.0, 0.45, belly(q.xy)));
        float under = abs(q.y + 0.205 - 1.5 * (abs(q.x) - 0.19) * (abs(q.x) - 0.19));
        cut = max(cut, smoothstep(0.034, 0.01, under) * smoothstep(0.41, 0.34, abs(q.x)));
        cut = max(cut, smoothstep(0.028, 0.008, abs(q.x)) * smoothstep(-0.2, -0.16, q.y) * smoothstep(0.09, 0.03, q.y));
        skin *= 1.0 - 0.6 * min(l.buff, 1.0) * cut;
    }
    float grey = dot(skin, float3(0.2126, 0.7152, 0.0722));
    skin = mix(skin, mix(float3(grey), skin, 0.4) * 0.6, l.dull);
    float shut_in = clamp(0.35 + 0.65 * all(l, p + n * 0.15).x / 0.15, 0.0, 1.0);
    float3 deep = skin * skin * 0.3 + skin * 0.12;
    float gloss = 1.0 - 0.7 * l.dull;
    float3 c = mix(deep, skin * 1.12, smoothstep(-0.55, 1.0, lit)) * shut_in;
    c += mix(skin, float3(1.0), 0.4) * skims * mix(0.18, 0.4, l.dark) * gloss * (0.35 + 0.65 * smoothstep(-0.5, 0.6, n.y));
    c += 0.3 * shine * gloss;
    // What the visor lights round itself.
    if (is.y < 0.5 && h.z > 0.1) c += l.glow.rgb * l.power * 0.5 * exp(-13.0 * max(visor(l, h.xy), 0.0)) * smoothstep(-0.3, -0.2, h.y);
    c += l.glow.rgb * l.glow.w * (0.6 * skims + 0.03);
    return c;
}

fragment float4 avatar_fragment(Out r [[stage_in]], constant Look &l [[buffer(0)]]) {
    float3 c = 0.0;
    float a = 0.0;
    // Four rays a pixel, turned a little, so that its edges are smooth.
    for (int i = 0; i < 4; i++) {
        float much;
        float3 one = looked(l, r.place + OFF[i] * l.pixel, much);
        c += min(one, float3(1.0)) * 0.25 * much;
        a += much * 0.25;
    }
    return inked(c, a);
}
);

// MARK: What is made once

static id<MTLCommandQueue> g_queue;
static id<MTLRenderPipelineState> g_drawn_by, g_crew_by, g_medallion_by, g_forge_by;
static dispatch_queue_t g_maker;
static NSString *const MADE = @"ShellAvatarMade";

static id<MTLRenderPipelineState> made(id<MTLDevice> device, NSString *text, NSString *name) {
    NSError *why = nil;
    id<MTLLibrary> all = [device newLibraryWithSource:[SHELL_SOLIDS stringByAppendingString:text] options:nil error:&why];
    MTLRenderPipelineDescriptor *how = [MTLRenderPipelineDescriptor new];
    how.vertexFunction = [all newFunctionWithName:[name stringByAppendingString:@"_vertex"]], how.fragmentFunction = [all newFunctionWithName:[name stringByAppendingString:@"_fragment"]];
    how.colorAttachments[0].pixelFormat = MTLPixelFormatBGRA8Unorm;
    id<MTLRenderPipelineState> by = how.vertexFunction && how.fragmentFunction ? [device newRenderPipelineStateWithDescriptor:how error:&why] : nil;
    if (!by) NSLog(@"clawban: the %@ can't be drawn: %@", name, why.localizedDescription);
    return by;
}
// Compile all four Metal actor pipelines concurrently so the Home Forge Mark never waits behind unused shaders.
static void make(void) {
    id<MTLDevice> device = MTLCreateSystemDefaultDevice();
    id<MTLCommandQueue> queue = [device newCommandQueue];
    dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue; });
    dispatch_queue_t pool = dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0);
    dispatch_group_t group = dispatch_group_create();
    dispatch_group_async(group, pool, ^{ @autoreleasepool {
        id<MTLRenderPipelineState> forge = made(device, SHELL_FORGE, @"forge");
        dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue, g_forge_by = forge, [NSNotificationCenter.defaultCenter postNotificationName:MADE object:nil]; });
    } });
    dispatch_group_async(group, pool, ^{ @autoreleasepool {
        id<MTLRenderPipelineState> avatar = made(device, SHADER, @"avatar");
        dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue, g_drawn_by = avatar, [NSNotificationCenter.defaultCenter postNotificationName:MADE object:nil]; });
    } });
    dispatch_group_async(group, pool, ^{ @autoreleasepool {
        id<MTLRenderPipelineState> crew = made(device, SHELL_CREW, @"crew");
        dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue, g_crew_by = crew, [NSNotificationCenter.defaultCenter postNotificationName:MADE object:nil]; });
    } });
    dispatch_group_async(group, pool, ^{ @autoreleasepool {
        id<MTLRenderPipelineState> medallion = made(device, SHELL_MEDALLION, @"medallion");
        dispatch_async(dispatch_get_main_queue(), ^{ g_queue = queue, g_medallion_by = medallion, [NSNotificationCenter.defaultCenter postNotificationName:MADE object:nil]; });
    } });
    dispatch_group_wait(group, DISPATCH_TIME_FOREVER);
}
// Off the main thread: macOS takes a moment to make a program for the GPU of the text above. The user waits for it, before an empty place.
void shell_actors_warm(void) {
    if (g_maker) return;
    g_maker = dispatch_queue_create("clawban.avatar", dispatch_queue_attr_make_with_qos_class(DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INITIATED, 0));
    dispatch_async(g_maker, ^{ @autoreleasepool { make(); } });
}

static id<MTLRenderCommandEncoder> begun(id<MTLCommandBuffer> work, id<MTLTexture> onto, id<MTLRenderPipelineState> by, MTLLoadAction first) {
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = onto, pass.colorAttachments[0].loadAction = first, pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0), pass.colorAttachments[0].storeAction = MTLStoreActionStore;
    id<MTLRenderCommandEncoder> draw = [work renderCommandEncoderWithDescriptor:pass];
    [draw setRenderPipelineState:by];
    return draw;
}
bool shell_crew_ready(void) { return g_crew_by; }
id<MTLRenderCommandEncoder> shell_crew_begun(id<MTLCommandBuffer> work, id<MTLTexture> onto) { return begun(work, onto, g_crew_by, MTLLoadActionClear); }
bool shell_medallion_ready(void) { return g_medallion_by; }
id<MTLRenderCommandEncoder> shell_medallion_begun(id<MTLCommandBuffer> work, id<MTLTexture> onto) { return begun(work, onto, g_medallion_by, MTLLoadActionClear); }
bool shell_forge_ready(void) { return g_forge_by; }
id<MTLRenderCommandEncoder> shell_forge_begun(id<MTLCommandBuffer> work, id<MTLTexture> onto) { return begun(work, onto, g_forge_by, MTLLoadActionClear); }
static void encode(id<MTLCommandBuffer> work, id<MTLTexture> onto, const Look *look) {
    id<MTLRenderCommandEncoder> draw = begun(work, onto, g_drawn_by, MTLLoadActionDontCare);
    [draw setVertexBytes:look length:sizeof *look atIndex:0];
    [draw setFragmentBytes:look length:sizeof *look atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [draw endEncoding];
}

// MARK: How it holds itself

// From 0 up to 1 and back, between two moments.
static float bump(double t, double from, double to) { return t <= from || t >= to ? 0 : (float)pow(sin(M_PI * (t - from) / (to - from)), 2); }

// Each mood goes round in so many seconds, moves for the first of them, and has so many pictures a second meanwhile. Then it rests.
static const struct { double round, moves; float rate; double still; } BEATS[MOODS] = {
    [READY] = { 5.4, 3.2, 15, 0 }, [WORKS] = { 13.2, 13.2, 20, 11.5 }, [ASKS] = { 3.6, 1.9, 30, 0.75 }, [DOWN] = { 8, 1.8, 15, 0 }, [ASLEEP] = { 5.6, 3.8, 12, 0 },
};
// Where the prongs point as in the icon.
static const float UPPER = -0.6f, FORE = -1.88f;

static Pose pose(Mood mood, double t) {
    long nth = (long)(t / BEATS[mood].round);
    t = fmod(t, BEATS[mood].round);
    Pose p = { .open = 1, .power = 1, .upper = { UPPER, UPPER }, .fore = { FORE, FORE } };
    switch (mood) {
        case READY: {
            // To one side and back, and in the next round to the other.
            float sway = bump(t, 0, 3.2) * (nth % 2 ? -1 : 1), grip = 0.07f * bump(t, 0.4, 3.0);
            p.lean = 0.07f * sway, p.turn = 0.2f * sway, p.look = 0.7f * sway;
            for (int i = 0; i < 2; i++) p.upper[i] += grip, p.fore[i] += grip * 1.4f;
            p.open = 1 - fmaxf(bump(t, 1.4, 1.68), nth % 4 == 1 ? bump(t, 1.76, 2.04) : 0);
            break;
        }
        case WORKS: {
            // The barbell up and down three times, and then both arms up without it. It ends as it began.
            double w = 2 * M_PI / BEATS[WORKS].round, lifts = 9.9;
            float up = t < lifts ? 0.5f - 0.5f * (float)cos(8 * w * t) : 0;
            float both = (float)(simd_smoothstep(lifts + 0.3, lifts + 1, t) * (1 - simd_smoothstep(12.2, 12.9, t)));
            p.buff = 1 + 0.06f * both, p.curl = 0.62f * up + both;
            p.bar = 1 - (float)(simd_smoothstep(lifts, lifts + 0.3, t) * (1 - simd_smoothstep(12.9, 13.2, t)));
            p.sink = 0.03f * up, p.turn = 0.1f * (float)sin(2 * w * t), p.lean = 0.02f * (float)sin(4 * w * t);
            p.open = 0.62f - 0.56f * bump(t, 6.5, 6.75), p.knit = 0.3f + 0.1f * up;
            break;
        }
        case ASKS: {
            // It comes down, and waves.
            float waves = (float)sin(2 * M_PI * 3 * t / 1.9) * bump(t, 0, 1.9);
            p.sink = 0.13f - 0.05f * bump(t, 0, 0.7), p.wide = 1, p.amber = 1, p.lean = 0.05f * bump(t, 0.1, 1.8);
            p.upper[1] = 0.3f + 0.1f * waves, p.fore[1] = 1.35f + 0.42f * waves;
            break;
        }
        case DOWN:
            p.sink = 0.04f, p.lean = -0.13f + 0.03f * bump(t, 0, 1.8), p.turn = 0.3f, p.slack = 1, p.dull = 1, p.cap = 1, p.knit = -0.16f, p.look = -0.4f, p.open = 0.6f;
            p.upper[0] = -1.0f, p.upper[1] = -0.9f, p.fore[0] = -1.95f, p.fore[1] = -1.7f;
            // The visor flickers.
            p.power = 0.34f + 0.4f * (bump(t, 0.2, 0.36) + bump(t, 0.5, 0.62)) - 0.24f * bump(t, 0.9, 1.6);
            break;
        case ASLEEP: case MOODS:
            p.sink = -0.06f + 0.035f * bump(t, 0, 3.8), p.open = 0, p.power = 0.4f + 0.15f * bump(t, 0, 3.8), p.knit = -0.1f, p.cap = 0.35f, p.dull = 0.25f;
            for (int i = 0; i < 2; i++) p.upper[i] = -0.92f, p.fore[i] = -2.5f - 0.05f * bump(t, 0, 3.8);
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
static Look look_of(Pose is, uint32_t tone, bool dark, float side, float reach, float scale) {
    Look l = { .lean = is.lean, .turn = is.turn, .sink = is.sink, .open = is.open, .wide = is.wide, .look = is.look, .knit = is.knit, .power = is.power, .dull = is.dull, .slack = is.slack, .cap = is.cap, .buff = is.buff, .bar = is.bar, .dark = dark };
    float amber = simd_clamp(is.amber, 0.f, 1.f), b = is.buff;
    l.glow = simd_mix(tint(tone), tint(AMBER), (simd_float4)amber), l.glow.w = amber;
    for (int i = 0; i < 2; i++) {
        simd_float3 elbow = { 0.2f + 0.7f * cosf(is.upper[i]), 0.1f + 0.7f * sinf(is.upper[i]), 0 }, hand = elbow + 0.6f * (simd_float3){ cosf(is.fore[i]), sinf(is.fore[i]), 0 };
        // With muscles the hand comes up in front of the arm, not at its side.
        float a = 0.4f + 2.4f * is.curl;
        simd_float3 out = { 0.51f + 0.38f + 0.04f * is.curl, 0.06f - 0.22f + 0.2f * is.curl, 0.06f };
        simd_float3 fist = out + 0.46f * simd_normalize((simd_float3){ -0.16f - 0.06f * is.curl, -cosf(a), 0.8f * sinf(a) });
        l.elbow[i] = simd_make_float4(elbow + (out - elbow) * b, is.curl), l.hand[i] = simd_make_float4(hand + (fist - hand) * b, 0);
    }
    // The barbell is this wide. Small it has the room for it, for `reach` is more of it there.
    float room = 1.1f * side / (side - 2 * reach);
    l.zoom = room * (1 + fminf(b, 1) * fmaxf(1.36f / room - 1, 0)), l.pixel = 2 * l.zoom / (side * scale);
    return l;
}

// MARK: The view

// How long it takes from one mood to another, and the muscles, which take longer.
static const double GOES_OVER = 0.35, PUMPS = 0.55;
// On its way from `a` to `b`, wherever `a` was: so nothing jumps when the captain changes again meanwhile.
static Pose over(Pose a, Pose b, double t) {
    Pose is = between(a, b, (float)simd_smoothstep(0.0, 1.0, t / GOES_OVER));
    double x = simd_clamp(t / PUMPS, 0.0, 1.0), y = x - 1;
    // Up it goes a little too far and comes back, down it doesn't.
    is.buff = fmaxf(a.buff + (b.buff - a.buff) * (float)(b.buff > a.buff ? 1 + 2.9 * y * y * y + 1.9 * y * y : simd_smoothstep(0.0, 1.0, x)), 0);
    return is;
}
static uint64_t g_moving, g_frames;
// How many of them and of the crew's strips move now or will by themselves, and how many pictures they drew.
uint64_t shell_avatar_moves(void) { return g_moving; }
uint64_t shell_avatar_frames(void) { return g_frames; }

@implementation ShellActor {
    CADisplayLink *_link;
    NSTimer *_wakes;
    bool _stopped;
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

// What each of them says for itself.
- (bool)isMade { return false; }
- (bool)stand { return false; }
- (void)moveTo:(double)now { (void)now; }
- (double)restsAt:(double)now rate:(float *)rate { (void)now, (void)rate; return INFINITY; }
- (NSSize)drawnSize { return _size; }
- (void)encode:(id<MTLCommandBuffer>)work onto:(id<MTLTexture>)onto dark:(bool)dark scale:(CGFloat)scale { (void)work, (void)onto, (void)dark, (void)scale; }

- (bool)isCalm { return !NSApp.isActive || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
- (bool)isLive { return !_stopped && _drawn && self.isMade && self.window; }

// The theme, the display or macOS's settings changed.
- (void)redraw { _stale = true; [self go]; }
- (void)viewDidChangeEffectiveAppearance { [super viewDidChangeEffectiveAppearance]; [self redraw]; }

// Starts and stops it, as things are now. What changed while nobody could see it is drawn once somebody can.
- (void)go {
    [self rest];
    if (!self.isLive) return;
    if (self.isCalm) {
        // The same picture again would be for nothing.
        if ([self stand] || _stale) [self draw:true];
        return;
    }
    double now = CACurrentMediaTime();
    if (_stale) [self moveTo:now], [self draw:true];
    float rate = 30;
    if (isinf([self restsAt:now rate:&rate])) return;
    _link = [self displayLinkWithTarget:self selector:@selector(tick:)];
    [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    [self pace:rate];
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
    double now = link.targetTimestamp;
    [self moveTo:now], [self draw:false];
    float rate = 30;
    double rests = [self restsAt:now rate:&rate];
    if (rests <= 0) return [self pace:rate];
    // Not a picture until it moves again.
    link.paused = YES;
    if (isinf(rests)) return;
    __weak ShellActor *me = self;
    _wakes = [NSTimer timerWithTimeInterval:rests repeats:NO block:^(NSTimer *timer) { (void)timer; [me wake]; }];
    _wakes.tolerance = 0.1;
    [NSRunLoop.mainRunLoop addTimer:_wakes forMode:NSRunLoopCommonModes];
}
- (void)wake { _wakes = nil, _link.paused = NO; }

// With `first` in the same moment as what Blood draws around it.
- (void)draw:(bool)first {
    CAMetalLayer *layer = (CAMetalLayer *)self.layer;
    CGFloat scale = self.window.backingScaleFactor ?: 2;
    NSSize drawn = self.drawnSize;
    if (MIN(drawn.width, drawn.height) <= 2 * self.reach) return;
    CGSize size = CGSizeMake(ceil(drawn.width * scale), ceil(drawn.height * scale));
    if (!layer.device) layer.device = g_queue.device;
    if (!CGSizeEqualToSize(layer.drawableSize, size)) layer.contentsScale = scale, layer.drawableSize = size;
    layer.presentsWithTransaction = first;
    id<CAMetalDrawable> frame = [layer nextDrawable];
    if (!frame) return;
    id<MTLCommandBuffer> work = [g_queue commandBuffer];
    [self encode:work onto:frame.texture dark:[[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua] scale:scale];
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

@implementation ShellAvatar {
    Mood _mood;
    bool _inked;
@public
    Pose _was, _is;
    double _since;
}

// Room for the light round it.
- (CGFloat)reach { return 6; }
- (bool)isMade { return g_drawn_by; }

- (void)drawWithRadius:(CGFloat)number {
    shell_actors_warm();
    Mood mood = (Mood)((int)number % MOODS);
    // From MOODS on the theme prints with one ink, and it waits in that too, not in amber.
    bool inked = (int)number >= MOODS;
    NSSize size = self.bounds.size;
    if (_drawn && mood == _mood && inked == _inked && NSEqualSizes(size, _size)) return;
    if (!_drawn || mood != _mood) _was = _is, _since = CACurrentMediaTime();
    // The first picture of all has nothing to go over from.
    if (!_drawn) _since -= PUMPS;
    _drawn = _stale = true, _mood = mood, _inked = inked, _size = size;
    [self go];
}

- (bool)stand {
    Pose still = pose(_mood, BEATS[_mood].still);
    bool same = !memcmp(&still, &_is, sizeof still);
    _is = still;
    return !same;
}
- (void)moveTo:(double)now {
    double t = MAX(now - _since, 0);
    _is = pose(_mood, t);
    if (t < PUMPS) _is = over(_was, _is, t);
}
- (double)restsAt:(double)now rate:(float *)rate {
    double t = MAX(now - _since, 0), at = fmod(t, BEATS[_mood].round);
    if (t < PUMPS) return 0;
    *rate = BEATS[_mood].rate;
    return at < BEATS[_mood].moves ? 0 : BEATS[_mood].round - at;
}
- (NSSize)drawnSize { CGFloat side = MIN(_size.width, _size.height); return NSMakeSize(side, side); }
- (void)encode:(id<MTLCommandBuffer>)work onto:(id<MTLTexture>)onto dark:(bool)dark scale:(CGFloat)scale {
    Look look = look_of(_is, _tone, dark, (float)self.drawnSize.width, (float)self.reach, (float)scale);
    if (_inked) look.glow = simd_make_float4(tint(_tone).xyz, look.glow.w);
    encode(work, onto, &look);
}
@end
