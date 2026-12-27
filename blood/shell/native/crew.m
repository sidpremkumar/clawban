// The captain's crew: the soft blocks of the app's icon, alive. Each stands for a kind of work: the Shipwright builds, the Lookout reviews and hunts
// bugs, the Bosun mends, and the Navigator plans and reads. The claw sets one down when its work begins and lifts it away when that is over.
// They are side by side in one picture. `kit.crew` (kit/theme/crew.blood) says who stands where, and avatar.m when it is drawn.
#import "shell.h"
#include <simd/simd.h>

enum { PLACES = 4, KINDS = 4, STANDS = 1 + 2 * KINDS };
// How wide one place is beside how high it is.
static const double PLACE = 28.0 / 44;

// As `Hand` in the shader has it. `t` goes from 0 to 1 in a round, `lift` and `claw` are how high the block and the claw hang, and `tall` is how high its
// place is beside how wide.
typedef struct { simd_float4 glow; float kind, t, open, look, lift, claw, grip, zoom, tall, dark, pixel; } Hand;

#define SOURCE(...) @#__VA_ARGS__
NSString *const SHELL_CREW = SOURCE(
struct Hand { float4 glow; float kind; float t; float open; float look; float lift; float claw; float grip; float zoom; float tall; float dark; float pixel; };
constant float FLOOR = -0.9;
constant float3 KEY = float3(-0.49, 0.67, 0.56);
constant float TAU = 6.2831853;

vertex Out crew_vertex(uint v [[vertex_id]], constant Hand &l [[buffer(0)]]) {
    float2 at = float2(v == 1 ? 3.0 : -1.0, v == 2 ? 3.0 : -1.0);
    Out r;
    r.at = float4(at, 0.5, 1.0);
    r.place = at * l.zoom * float2(1.0, l.tall);
    return r;
}

static float2 nearer(float2 a, float d, float m) { return d < a.x ? float2(d, m) : a; }
static float two(float3 p, float3 at, float3 r) { p.x = abs(p.x); return egg(p - at, r); }

static float3 stand(constant Hand &l, float3 p, float tilt) { p.y -= 0.035 * abs(sin(TAU * 2.0 * l.t)); p.xy = turned(p.xy, tilt + 0.05 * sin(TAU * 2.0 * l.t)); return p; }
// The block of the icon, with feet and eyes. 0 is it, 1 a foot, 2 an eye, 3 dark, 4 leather, 5 wood, 6 iron, 7 brass, 8 rope, 9 paper, 10 a patch, 11 glass.
static float2 card(constant Hand &l, float3 p, float3 q, float2 at, float wink) {
    float2 r = float2(two(p, float3(0.24, -0.8, 0.06), float3(0.16, 0.1, 0.2)), 1.0);
    r = nearer(r, block(q - float3(0.0, -0.16, 0.0), float3(0.56, 0.56, 0.4), 0.2), 0.0);
    float side = q.x < at.x ? 1.0 - wink : 1.0;
    float3 e = q - float3(at, 0.39);
    e.x = abs(e.x) - 0.17;
    e.y += (1.0 - l.open * side) * 3.0 * e.x * e.x;
    return nearer(r, egg(e, float3(0.085, max(0.12 * l.open * side, 0.034), 0.05)), 2.0);
}
static float2 shipwright(constant Hand &l, float3 p) {
    // Room for its hammer.
    p.x += 0.1;
    float3 q = stand(l, p, 0.0);
    float2 r = card(l, p, q, float2(-0.05, 0.02), 0.0);
    r = nearer(r, block(q - float3(0.0, -0.46, 0.0), float3(0.585, 0.075, 0.425), 0.05), 4.0);
    r = nearer(r, block(q - float3(0.0, -0.46, 0.43), float3(0.1, 0.085, 0.03), 0.02), 7.0);
    r = nearer(r, block(q - float3(-0.34, -0.55, 0.44), float3(0.12, 0.13, 0.06), 0.04), 4.0);
    // It swings from the hand.
    float hit = pow(0.5 + 0.5 * sin(TAU * 2.0 * l.t), 2.0);
    float3 h = q - float3(0.6, -0.12, 0.3);
    h.xy = turned(h.xy, -0.3 + 0.45 * hit);
    r = nearer(r, length(h) - 0.12, 0.0);
    r = nearer(r, stick(h, float3(0.0, -0.12, 0.0), float3(0.0, 0.6, 0.0), 0.05, 0.05), 5.0);
    return nearer(r, block(h - float3(0.03, 0.64, 0.0), float3(0.27, 0.13, 0.13), 0.035), 6.0);
}
static float2 lookout(constant Hand &l, float3 p) {
    float3 q = stand(l, p, 0.0);
    q.xz = turned(q.xz, -0.3 + 0.12 * sin(TAU * l.t));
    float2 r = card(l, p, q, float2(-0.02, 0.06), 1.0);
    // Three tubes, each wider than the last.
    float3 g = q - float3(0.15, 0.06, 0.42);
    float3 to = normalize(float3(0.84, 0.36, 0.45));
    float along = dot(g, to);
    float off = length(g - to * along);
    float tube = max(off - (along < 0.3 ? 0.105 : along < 0.58 ? 0.14 : 0.175), abs(along - 0.42) - 0.44);
    tube *= 0.7;
    bool ring = abs(along - 0.3) < 0.035 || abs(along - 0.58) < 0.035 || along > 0.79;
    r = nearer(r, tube, along > 0.85 && off < 0.13 ? 11.0 : ring ? 7.0 : 4.0);
    return nearer(r, length(q - float3(0.5, 0.02, 0.6)) - 0.115, 0.0);
}
static float2 bosun(constant Hand &l, float3 p) {
    float3 q = stand(l, p, 0.0);
    float2 r = card(l, p, q, float2(0.0, 0.12), 0.0);
    // The rope hangs over its corner, in two turns.
    float3 c = q - float3(-0.5, 0.2, 0.0);
    c.xy = turned(c.xy, 0.85);
    c.y = abs(c.y) - 0.055;
    float2 ring = float2(length(c.xz * float2(1.0, 0.75)) - 0.3, c.y);
    float a = atan2(c.z, c.x);
    r = nearer(r, (length(ring) - 0.075 - 0.012 * sin(18.0 * a + 30.0 * c.y)) * 0.8, 8.0);
    float3 w = p - float3(0.0, -0.47, 0.6);
    w.xy = turned(w.xy, -0.06);
    r = nearer(r, block(w, float3(0.86, 0.2, 0.06), 0.03), 5.0);
    float on = smoothstep(0.2, 0.4, l.t) * (1.0 - smoothstep(0.95, 1.0, l.t));
    if (on > 0.02) r = nearer(r, block(w - float3(0.3, 0.0, 0.07 + 0.3 * (1.0 - on)), float3(0.2, 0.15, 0.03) * on, 0.02 * on), 10.0);
    float3 s = float3(abs(q.x) - 0.52, q.yz) - float3(0.0, -0.26, 0.62);
    return nearer(r, length(s) - 0.115, 0.0);
}
static float2 navigator(constant Hand &l, float3 p) {
    float3 q = stand(l, p, 0.0);
    float2 r = card(l, p, q, float2(0.05 * l.look, 0.14), 0.0);
    // The chart, rolled at both ends.
    float3 m = p - float3(-0.12, -0.45, 0.58);
    m.yz = turned(m.yz, -0.25);
    r = nearer(r, block(m, float3(0.6, 0.29, 0.02), 0.01), 9.0);
    float3 e = float3(abs(m.x) - 0.62, m.yz);
    r = nearer(r, max(length(e.xz) - 0.085, abs(e.y) - 0.35) - 0.01, 9.0);
    // And the compass, held up.
    float3 k = q - float3(0.66, 0.34, 0.3);
    r = nearer(r, max(length(k.xy) - 0.26, abs(k.z) - 0.05) - 0.02, 7.0);
    r = nearer(r, max(length(k.xy) - 0.205, abs(k.z - 0.06) - 0.02), 9.0);
    float3 n = k - float3(0.0, 0.0, 0.09);
    n.xy = turned(n.xy, 0.6 + 0.5 * sin(TAU * l.t) + 0.2 * sin(TAU * 3.0 * l.t));
    r = nearer(r, block(n, float3(0.045 * (1.0 - min(abs(n.y) / 0.19, 0.9)) + 0.005, 0.18, 0.012), 0.004) * 0.7, n.y > 0.0 ? 10.0 : 3.0);
    return nearer(r, length(q - float3(0.6, 0.02, 0.32)) - 0.115, 0.0);
}
// The claw that brings it and takes it away, as in the icon. 12 is its lilac, and 13 its visor.
static float2 claw(constant Hand &l, float3 p) {
    float3 h = p - float3(0.0, 0.9, 0.0);
    float r = block(h, float3(0.36, 0.23, 0.26), 0.19);
    r = min(r, max(length(h.xz) - 0.1, -h.y));
    float3 q = float3(abs(p.x), p.yz);
    float out = 0.22 * (1.0 - l.grip);
    float3 elbow = float3(0.7 + out, 0.62, 0.0);
    r = joined(r, joined(stick(q, float3(0.22, 0.84, 0.0), elbow, 0.12, 0.125), stick(q, elbow, float3(0.6 + 1.6 * out, 0.12 + 0.3 * out, 0.0), 0.125, 0.075), 0.05), 0.04);
    float eye = block(h - float3(0.0, 0.0, 0.26), float3(0.2, 0.05, 0.03), 0.028);
    return eye < r ? float2(eye, 13.0) : float2(r, 12.0);
}
static float2 all(constant Hand &l, float3 p) {
    float3 q = p;
    q.y -= l.lift;
    float2 r = l.kind < 0.5 ? shipwright(l, q) : l.kind < 1.5 ? lookout(l, q) : l.kind < 2.5 ? bosun(l, q) : navigator(l, q);
    if (l.claw > 2.5) return r;
    float2 c = claw(l, p - float3(0.0, l.claw, 0.0));
    return c.x < r.x ? c : r;
}

static float3 paint(constant Hand &l, float m, float3 p) {
    if (m > 12.5) return mix(l.glow.rgb, float3(1.0), 0.62);
    if (m > 11.5) return mix(float3(0.74, 0.52, 0.86), float3(0.42, 0.32, 0.79), smoothstep(0.1, 0.9, p.y - l.claw)) * mix(0.8, 1.0, l.dark);
    p.y -= l.lift;
    if (m < 1.5) {
        // Lighter above, as in the icon.
        float high = smoothstep(-0.75, 0.45, p.y);
        float3 c = l.kind < 0.5 ? mix(float3(0.95, 0.38, 0.12), float3(1.0, 0.72, 0.2), high) : l.kind < 1.5 ? mix(float3(0.2, 0.09, 0.66), float3(0.42, 0.24, 0.86), high) : l.kind < 2.5 ? mix(float3(0.06, 0.38, 0.28), float3(0.22, 0.75, 0.48), high) : mix(float3(0.04, 0.2, 0.62), float3(0.16, 0.5, 0.95), high);
        return c * (m > 0.5 ? 0.6 : 1.0) * mix(0.92, 1.0, l.dark);
    }
    if (m < 3.5) return float3(0.012, 0.009, 0.02);
    if (m < 4.5) return float3(0.2, 0.07, 0.03);
    if (m < 5.5) {
        float3 wood = float3(0.46, 0.22, 0.08) * (0.85 + 0.15 * sin(40.0 * p.y + 3.0 * sin(3.0 * p.x)));
        if (l.kind < 1.5) return wood;
        // The crack in the plank.
        float mended = smoothstep(0.45, 0.65, l.t) * (1.0 - smoothstep(0.96, 1.0, l.t));
        float x = p.x - 0.28 + 0.09 * (abs(fract(p.y * 5.0) - 0.5) * 4.0 - 1.0);
        return mix(wood, float3(0.01), smoothstep(0.06, 0.035, abs(x)) * (1.0 - mended));
    }
    if (m < 6.5) return float3(0.36, 0.38, 0.44);
    if (m < 7.5) return float3(0.95, 0.55, 0.1);
    if (m < 8.5) return float3(0.8, 0.56, 0.27);
    if (m < 9.5) {
        float3 paper = float3(0.92, 0.83, 0.62);
        if (l.kind < 2.5 || p.x > 0.42) return paper;
        // A course in dashes, and the cross at its end.
        float2 q = float2(p.x + 0.12, p.y + 0.47);
        float way = smoothstep(0.035, 0.018, abs(q.y - 0.09 * sin(7.0 * q.x))) * step(0.42, fract(q.x * 7.0)) * step(-0.45, q.x) * step(q.x, 0.2);
        float2 x = abs(turned(q - float2(0.35, 0.05), 0.785));
        float cross = smoothstep(0.035, 0.022, min(x.x, x.y)) * step(max(x.x, x.y), 0.12);
        return mix(mix(paper, float3(0.05, 0.12, 0.35), way), float3(0.75, 0.04, 0.04), cross);
    }
    if (m < 10.5) return l.kind < 2.5 ? float3(0.95, 0.9, 0.8) : float3(0.8, 0.05, 0.05);
    return float3(0.45, 0.8, 1.0);
}
static float3 looked(constant Hand &l, float2 at, thread float &much) {
    float3 from = float3(0.0, 0.5, 5.2);
    float3 to = normalize(float3(at.x, at.y - 0.02, 0.0) - from);
    float t = 3.7;
    float2 is = float2(1.0, 0.0);
    bool met = false;
    for (int i = 0; i < 56 && t < 6.8; i++) { is = all(l, from + to * t); if (is.x < 0.003) { met = true; break; } t += is.x * 0.86; }
    if (!met) {
        float3 g = from + to * ((FLOOR - from.y) / to.y);
        float2 off = float2(g.x - 0.06, (g.z - 0.06) * 0.8) / 0.62;
        // Its shadow, fainter the higher it hangs.
        much = exp(-2.6 * dot(off, off)) * mix(0.34, 0.6, l.dark) * smoothstep(0.0, 0.12, l.zoom - abs(at.x)) * exp(-2.0 * l.lift);
        return 0.0;
    }
    // The cable comes from nowhere, and so do they.
    much = smoothstep(0.0, 0.3, l.zoom * l.tall - at.y);
    float3 p = from + to * t;
    float2 e = float2(1.0, -1.0) * 0.004;
    float3 n = normalize(e.xyy * all(l, p + e.xyy).x + e.yyx * all(l, p + e.yyx).x + e.yxy * all(l, p + e.yxy).x + e.xxx * all(l, p + e.xxx).x);
    float lit = dot(n, KEY);
    float skims = pow(1.0 - max(dot(n, -to), 0.0), 3.0);
    float shine = pow(max(dot(n, normalize(KEY - to)), 0.0), 60.0);
    float3 skin = paint(l, is.y, p);
    if (is.y > 12.5) return skin;
    if (is.y > 1.5 && is.y < 2.5) return skin + 0.9 * smoothstep(0.55, 0.9, shine) + 0.06 * skims + (n.x < -0.15 && n.y > 0.2 && n.x > -0.62 && n.y < 0.7 ? 0.85 : 0.0) * step(0.4, l.open);
    bool wet = is.y < 1.5 || is.y > 11.5;
    float shut_in = clamp(0.4 + 0.6 * all(l, p + n * 0.14).x / 0.14, 0.0, 1.0);
    float3 deep = skin * skin * 0.2 + skin * 0.1;
    float3 c = mix(deep, skin * 1.06, smoothstep(-0.5, 1.0, lit)) * shut_in;
    if (wet) c += skin * 0.3 * pow(max(dot(n, normalize(float3(0.5, -0.62, 0.42))), 0.0), 3.0) * shut_in + mix(skin, float3(1.0), 0.35) * skims * mix(0.2, 0.45, l.dark) + 0.45 * shine;
    else c += (is.y > 5.5 && is.y < 7.5 || is.y > 10.5 ? 0.6 : 0.08) * shine + skin * skims * 0.15;
    return c;
}

fragment float4 crew_fragment(Out r [[stage_in]], constant Hand &l [[buffer(0)]]) {
    float3 c = 0.0;
    float a = 0.0;
    for (int i = 0; i < 4; i++) {
        float much;
        float3 one = looked(l, r.place + OFF[i] * l.pixel, much);
        c += min(one, float3(1.0)) * 0.25 * much;
        a += much * 0.25;
    }
    return inked(c, a);
}
);

// MARK: How they hold themselves

// All of them work for the first seconds of a round, each a little after the one before it, and then rest together.
static const double ROUND = 5.6, WORK = 2.6, AFTER = 0.2;
static const float RATE = 15;
// How far they are in their work while they rest: the plank is mended there, and the hammer is up.
static const float RESTS[KINDS] = { 0.05f, 0.1f, 0.75f, 0.2f };
// How long the claw takes to set one down and go, which is also how long it takes to come and take it away.
static const double SETS = 1.1;
// Up there neither shows.
static const float AWAY = 2.8f;

static float eased(double x) { return (float)simd_smoothstep(0.0, 1.0, x); }
static float bump(double t, double from, double to) { return t <= from || t >= to ? 0 : (float)pow(sin(M_PI * (t - from) / (to - from)), 2); }

// The one at a place, `at` seconds into a round and `there` of the way from hanging out of sight, 0, to standing alone, 1.
static Hand hand(int kind, int place, double at, double there) {
    double x = simd_clamp((at - AFTER * place) / WORK, 0.0, 1.0);
    Hand h = { .kind = kind, .zoom = 1.1f };
    h.t = (float)fmod(RESTS[kind] + eased(x), 1), h.look = 0.6f * (float)sin(2 * M_PI * h.t), h.open = 1 - bump(x, 0.5, 0.58);
    h.lift = AWAY * (1 - eased(there / 0.6)), h.grip = 1 - eased((there - 0.6) / 0.12), h.claw = h.lift + AWAY * eased((there - 0.72) / 0.28);
    return h;
}

// Draws one into its part of the picture, which is `size` large with so many places.
static void draw_hand(id<MTLRenderCommandEncoder> draw, Hand h, int place, int places, CGSize size, bool dark, simd_float4 glow) {
    double w = size.width / places;
    h.dark = dark, h.glow = glow, h.tall = (float)(size.height / w), h.pixel = (float)(2 * h.zoom / w);
    [draw setViewport:(MTLViewport){ place * w, 0, w, size.height, 0, 1 }];
    [draw setVertexBytes:&h length:sizeof h atIndex:0];
    [draw setFragmentBytes:&h length:sizeof h atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
}

@implementation ShellCrew {
    int _number, _places;
    double _began, _last;
@public
    // Who stands at each place, who should, and how far the claw is with it. 0 is nobody, and one more than the kind with `KINDS` more for every other
    // one who comes: the next of the same kind is somebody else.
    struct { int is, to; double there; } _at[PLACES];
}

- (bool)isMade { return shell_crew_ready(); }

- (void)drawWithRadius:(CGFloat)radius {
    shell_actors_warm();
    int number = (int)radius;
    NSSize size = self.bounds.size;
    if (_drawn && number == _number && NSEqualSizes(size, _size)) return;
    int each = STANDS * STANDS * STANDS * STANDS;
    // Whoever is there first, or on another board, was there before.
    bool fresh = !_drawn || number / each != _number / each;
    if (!_drawn) _began = CACurrentMediaTime();
    _drawn = _stale = true, _number = number, _size = size, _last = 0;
    _places = MAX(1, MIN((int)lround(size.width / MAX(size.height, 1) / PLACE), PLACES));
    for (int i = 0, left = number % each; i < PLACES; i++, left /= STANDS) _at[i].to = left % STANDS;
    if (fresh) [self stand];
    [self go];
}

- (bool)stand {
    bool other = false;
    for (int i = 0; i < PLACES; i++) other |= _at[i].is != _at[i].to || (_at[i].is && _at[i].there < 1), _at[i].is = _at[i].to, _at[i].there = _at[i].is ? 1 : 0;
    return other;
}
- (void)moveTo:(double)now {
    // After a rest there is no step to make up for.
    double by = _last ? simd_clamp(now - _last, 0.0, 0.1) / SETS : 0;
    _last = now;
    for (int i = 0; i < PLACES; i++) {
        if (_at[i].is != _at[i].to) _at[i].there -= by;
        else if (_at[i].is) _at[i].there = MIN(_at[i].there + by, 1);
        if (_at[i].is != _at[i].to && _at[i].there <= 0) _at[i].is = _at[i].to, _at[i].there = 0;
    }
}
- (double)restsAt:(double)now rate:(float *)rate {
    bool any = false;
    for (int i = 0; i < PLACES; i++) {
        if (_at[i].is != _at[i].to || (_at[i].is && _at[i].there < 1)) return 0;
        any |= _at[i].is && i < _places;
    }
    if (!any) return INFINITY;
    double at = fmod(MAX(now - _began, 0), ROUND);
    *rate = RATE;
    if (at < WORK + AFTER * (PLACES - 1)) return 0;
    _last = 0;
    return ROUND - at;
}
- (void)encode:(id<MTLCommandBuffer>)work onto:(id<MTLTexture>)onto dark:(bool)dark scale:(CGFloat)scale {
    (void)scale;
    id<MTLRenderCommandEncoder> draw = shell_crew_begun(work, onto);
    CGFloat part[4];
    shell_tint(_tone, part);
    // Standing still they are as at the end of a round.
    double at = _last ? fmod(MAX(_last - _began, 0), ROUND) : ROUND;
    for (int i = 0; i < _places; i++) if (_at[i].is) draw_hand(draw, hand((_at[i].is - 1) % KINDS, i, at, _at[i].there), i, _places, CGSizeMake(onto.width, onto.height), dark, (simd_float4){ (float)part[0], (float)part[1], (float)part[2], 1 });
    [draw endEncoding];
}
@end
