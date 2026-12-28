// The Obsidian Forge emblem for cleared and empty states (`kit.forge_mark` in kit/parts/emblem.blood).
// Rendered optically in Metal: an obsidian/porcelain glass disc with directional softbox sheen, outer dashed orbital ring,
// inner precision ring, engraved Forge peak, and luminous center core. When a new ceremony sequence arrives (clearing the last
// Needs-You item or pressing Caught Up), it plays a 1.35s optical ring-sweep, Hex-inspired spectral caustic shockwave,
// diagonal softbox light sweep, and 6-ray spark burst before settling cleanly to rest (0 CPU when idle; gentle vermilion breath while live).
#import "shell.h"
#include <simd/simd.h>

typedef struct {
    simd_float4 accent;
    simd_float4 ink;
    simd_float2 tilt;
    float disc_scale;
    float peak_scale;
    float ring_reveal;
    float ring_rot;
    float inner_rot;
    float wave_r;
    float wave_amp;
    float spark_p;
    float sheen_pos;
    float sheen_amp;
    float core_bloom;
    float glint_angle;
    float glint_amp;
    float live;
    float dark;
    float zoom;
    float pixel;
} ForgeLook;

#define SOURCE(...) @#__VA_ARGS__
NSString *const SHELL_FORGE = SOURCE(
struct ForgeLook {
    float4 accent;
    float4 ink;
    float2 tilt;
    float disc_scale;
    float peak_scale;
    float ring_reveal;
    float ring_rot;
    float inner_rot;
    float wave_r;
    float wave_amp;
    float spark_p;
    float sheen_pos;
    float sheen_amp;
    float core_bloom;
    float glint_angle;
    float glint_amp;
    float live;
    float dark;
    float zoom;
    float pixel;
};
constant float TAU = 6.2831853;
constant float PI = 3.14159265;

vertex Out forge_vertex(uint v [[vertex_id]], constant ForgeLook &l [[buffer(0)]]) {
    float2 at = float2(v == 1 ? 3.0 : -1.0, v == 2 ? 3.0 : -1.0);
    Out r;
    r.at = float4(at, 0.5, 1.0);
    r.place = at * l.zoom;
    return r;
}

static float seg_dist(float2 p, float2 a, float2 b) {
    float2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h);
}

static float bell_f(float x) { return exp(-x * x); }

// 3-band spectral prism dispersion inspired by Blood Hex's caustic waves: warm ember outer, pure white crest (dark) or rich bronze-gold (light), cool cyan-indigo inner.
static float3 spectral_ring(float r, float wave_r, float width, float amp, float dark) {
    if (amp < 0.001) return float3(0.0);
    float disp = 0.028 * (0.55 + 0.45 * amp);
    float d_warm = (r - (wave_r + disp)) / (width * 1.15);
    float d_mid  = (r - wave_r) / width;
    float d_cool = (r - (wave_r - disp)) / (width * 1.15);
    float3 warm_c = mix(float3(0.84, 0.42, 0.06), float3(1.0, 0.52, 0.16), dark);
    float3 mid_c  = mix(float3(0.76, 0.50, 0.12), float3(1.0, 0.98, 0.95), dark);
    float3 cool_c = mix(float3(0.16, 0.44, 0.78), float3(0.28, 0.78, 1.0), dark);
    float3 warm = warm_c * bell_f(d_warm);
    float3 mid  = mid_c * bell_f(d_mid);
    float3 cool = cool_c * bell_f(d_cool);
    return (0.55 * warm + 0.85 * mid + 0.50 * cool) * amp;
}

// 6 tapered radial spark rays bursting outward from the Forge core during the clear ceremony.
static float spark_rays(float2 p, float progress) {
    if (progress <= 0.001 || progress >= 0.999) return 0.0;
    float r = length(p);
    if (r < 0.18 || r > 1.52) return 0.0;
    float a = atan2(p.y, p.x);
    // Align ray 0 straight up at +90 deg (PI/2), 6 rays spaced by 60 deg.
    float sector = TAU / 6.0;
    float idx = round((a - PI * 0.5) / sector);
    float ray_a = PI * 0.5 + idx * sector;
    // Alternate rays lead slightly by 0.05 for organic energy.
    float odd = abs(fmod(abs(idx), 2.0) - 1.0) < 0.5 ? 1.0 : 0.0;
    float u = clamp((progress - odd * 0.06) / (1.0 - odd * 0.06), 0.0, 1.0);
    if (u <= 0.001 || u >= 0.999) return 0.0;
    float2 dir = float2(cos(ray_a), sin(ray_a));
    float along = dot(p, dir);
    float perp = length(p - dir * along);
    float ease = 1.0 - pow(1.0 - u, 3.0);
    float center_r = 0.36 + 0.86 * ease;
    float half_len = 0.17 * sin(PI * u);
    float tip_t = clamp((along - (center_r - half_len)) / max(2.0 * half_len, 0.001), 0.0, 1.0);
    float taper = sin(PI * tip_t);
    float axial = step(center_r - half_len, along) * step(along, center_r + half_len);
    float thick = (0.013 + 0.012 * taper);
    float line = axial * smoothstep(thick, 0.0, perp) * taper;
    float fade = (1.0 - pow(u, 3.0)) * smoothstep(0.0, 0.12, u);
    return line * fade;
}

static float4 forge_sample(constant ForgeLook &l, float2 pt) {
    float inv_scale = 1.0 / max(l.disc_scale, 0.25);
    float aa = max(l.pixel * 1.15, 0.006) * inv_scale;

    // Subtle perspective projection and GPU-side entrance pop-in of the glass plate during arrival (settles flat at rest).
    float2 tilt = l.tilt;
    float2 p = pt / (1.0 + dot(pt, tilt) * 0.36);
    p += tilt * dot(p, tilt) * 0.42;
    p *= inv_scale;

    float r = length(p);
    float3 c = float3(0.0);
    float a = 0.0;

    // 1. Subtle ground-plane optical shadow & obsidian/porcelain glass plate disc.
    float disc_r = 0.86;
    float2 foot = pt - float2(tilt.x * 0.04, -0.04);
    float foot_r = length(foot);
    float drop = smoothstep(disc_r + 0.14, disc_r - 0.08, foot_r) * (1.0 - smoothstep(disc_r - 0.01, disc_r + 0.01, r));
    float shadow_a = drop * mix(0.08, 0.24, l.dark);
    c = float3(0.0);
    a = shadow_a;

    float disc_cov = smoothstep(disc_r + aa, disc_r - aa, r);
    if (disc_cov > 0.001) {
        float edge_t = clamp(r / disc_r, 0.0, 1.0);
        // Subtle convex lens height & overhead softbox wash.
        float3 dark_plate = mix(float3(0.068, 0.070, 0.084), float3(0.036, 0.037, 0.046), edge_t * edge_t);
        float3 light_plate = mix(float3(0.992, 0.990, 0.986), float3(0.945, 0.942, 0.935), edge_t * edge_t);
        float3 plate = mix(light_plate, dark_plate, l.dark);

        // Top-left softbox lamp reflection on the curved glass.
        float2 lamp = float2(-0.28, 0.34) + tilt * 0.9;
        float softbox = exp(-dot(p - lamp, p - lamp) * 3.2);
        plate += mix(float3(1.0), float3(0.86, 0.90, 1.0), l.dark) * softbox * mix(0.05, 0.065, l.dark);

        // Fresnel rim catchlight along the glass perimeter.
        float rim = smoothstep(disc_r - 0.055, disc_r - 0.008, r) * disc_cov;
        float rim_dir = 0.55 + 0.45 * clamp(dot(normalize(p + 1e-4), normalize(float2(-0.45, 0.85))), -1.0, 1.0);
        float3 rim_col = mix(float3(0.32, 0.34, 0.40), float3(0.75, 0.79, 0.88), l.dark);
        plate = mix(plate, rim_col, rim * rim_dir * mix(0.26, 0.24, l.dark));

        // Diagonal optical softbox sweep crossing the glass plate during ceremony.
        if (l.sheen_amp > 0.001) {
            float strip = p.x + 0.57 * p.y - l.sheen_pos;
            float sheen = exp(-strip * strip * 22.0) * l.sheen_amp;
            float3 sheen_col = mix(mix(l.accent.rgb, float3(0.82, 0.58, 0.18), 0.35), mix(l.accent.rgb, float3(1.0), 0.72), l.dark);
            plate = mix(plate, sheen_col, clamp(sheen * mix(0.36, 0.38, l.dark), 0.0, 0.75));
        }

        // Composite glass disc over shadow (premultiplied).
        float disc_a = disc_cov * mix(0.88, 0.92, l.dark);
        c = plate * disc_a + c * (1.0 - disc_a);
        a = disc_a + a * (1.0 - disc_a);
    }

    // 2. Outer dashed orbital ring (24 dashes, sweeps in clockwise from apex during ceremony).
    float outer_r = 0.75;
    float outer_band = abs(r - outer_r);
    if (outer_band < 0.06) {
        float2 rp = turned(p, l.ring_rot);
        float ang = atan2(rp.y, rp.x);
        // Progress clockwise from top apex (+PI/2) in [0, 1).
        float cw = fract((PI * 0.5 - ang) / TAU);
        float reveal_mask = l.ring_reveal >= 0.999 ? 1.0 : smoothstep(l.ring_reveal + 0.03, l.ring_reveal - 0.02, cw);
        float head_glow = l.ring_reveal < 0.995 ? exp(-pow((cw - l.ring_reveal) * 14.0, 2.0)) * smoothstep(0.0, 0.08, l.ring_reveal) : 0.0;

        float sector = TAU / 24.0;
        float local_a = abs(fmod(ang + PI + sector * 0.5, sector) - sector * 0.5);
        float arc_d = max(local_a * outer_r - 0.040, 0.0);
        float dash_d = length(float2(outer_band, arc_d)) - 0.011;
        float dash_cov = smoothstep(aa, -aa, dash_d) * reveal_mask;
        float3 dash_col = mix(l.ink.rgb, l.accent.rgb, head_glow * 0.85);
        float dash_a = dash_cov * (mix(0.32, 0.28, l.dark) + 0.55 * head_glow);
        c = dash_col * dash_a + c * (1.0 - dash_a);
        a = dash_a + a * (1.0 - dash_a);
    }

    // 3. Inner precision ring with traveling orbital catchlight.
    float inner_r = 0.54;
    float inner_d = abs(r - inner_r) - 0.014;
    if (inner_d < 0.05) {
        float inner_cov = smoothstep(aa, -aa, inner_d);
        float2 ip = turned(p, l.inner_rot);
        float iang = atan2(ip.y, ip.x);
        float da = abs(atan2(sin(iang - l.glint_angle), cos(iang - l.glint_angle)));
        float glint = exp(-da * da * 6.0) * l.glint_amp;
        float3 ring_col = mix(l.ink.rgb, mix(l.accent.rgb, float3(1.0), 0.55), clamp(glint, 0.0, 1.0));
        float ring_a = inner_cov * clamp(mix(0.34, 0.30, l.dark) + 0.62 * glint, 0.0, 1.0);
        c = ring_col * ring_a + c * (1.0 - ring_a);
        a = ring_a + a * (1.0 - ring_a);
    }

    // 4. Engraved Forge Peak (triangle emblem) with damped elastic scale & optical sheen.
    float2 tp = p / max(l.peak_scale, 0.05);
    float2 v0 = float2(0.0, 0.43);
    float2 v1 = float2(0.39, -0.27);
    float2 v2 = float2(-0.39, -0.27);
    float tri_d = min(seg_dist(tp, v0, v1), min(seg_dist(tp, v1, v2), seg_dist(tp, v2, v0))) - 0.022;
    float tri_cov = smoothstep(aa, -aa, tri_d);
    if (tri_cov > 0.001) {
        float top_light = smoothstep(-0.3, 0.45, tp.y);
        float strip = tp.x + 0.57 * tp.y - l.sheen_pos;
        float sheen = exp(-strip * strip * 18.0) * l.sheen_amp;
        float3 peak_col = l.ink.rgb * mix(0.84, 1.12, top_light) + mix(l.accent.rgb, float3(1.0), 0.65) * sheen * 0.85;
        float peak_a = tri_cov * 0.96;
        c = peak_col * peak_a + c * (1.0 - peak_a);
        a = peak_a + a * (1.0 - peak_a);
    }

    // 5. Center Forge Core + radial Gaussian ember/spark bloom.
    float core_r = 0.056 * (0.9 + 0.1 * l.peak_scale);
    float core_cov = smoothstep(aa, -aa, r - core_r);
    float3 core_col = mix(l.ink.rgb, l.accent.rgb, clamp(l.live + l.core_bloom * 0.85, 0.0, 1.0));
    if (l.core_bloom > 0.001) {
        float halo = exp(-r * r * 14.0) * l.core_bloom * mix(0.34, 0.58, l.dark);
        float3 halo_col = mix(l.accent.rgb, float3(1.0, 0.96, 0.90), 0.32 * exp(-r * r * 30.0));
        c += halo_col * halo;
        a = max(a, clamp(halo * 0.85, 0.0, 1.0));
    }
    if (core_cov > 0.001) {
        float spec = exp(-dot(p - float2(-0.016, 0.018), p - float2(-0.016, 0.018)) * 900.0);
        float3 dot_col = core_col + float3(1.0) * spec * 0.45;
        c = dot_col * core_cov + c * (1.0 - core_cov);
        a = core_cov + a * (1.0 - core_cov);
    }

    // 6. Expanding Hex-inspired spectral caustic shockwave ring (blooms into the reach margin!).
    if (l.wave_amp > 0.001) {
        float3 wave = spectral_ring(r, l.wave_r, 0.044, l.wave_amp * mix(0.78, 0.88, l.dark), l.dark);
        float wave_a = clamp(max(wave.r, max(wave.g, wave.b)) * mix(1.15, 1.0, l.dark), 0.0, 1.0);
        c = mix(wave + c * (1.0 - wave_a), c + wave, l.dark);
        a = clamp(a + wave_a * (1.0 - a), 0.0, 1.0);
    }

    // 7. 6 tapered radial spark rays (homage to Rune's done_spark).
    if (l.spark_p > 0.001 && l.spark_p < 0.999) {
        float sp = spark_rays(p, l.spark_p);
        if (sp > 0.001) {
            float3 sp_col = mix(mix(l.accent.rgb, float3(0.72, 0.42, 0.06), 0.35), mix(l.accent.rgb, float3(1.0, 0.95, 0.84), 0.45), l.dark);
            float sp_a = clamp(sp * mix(0.92, 0.95, l.dark), 0.0, 1.0);
            c = sp_col * sp_a + c * (1.0 - sp_a * mix(0.85, 0.35, l.dark));
            a = clamp(a + sp_a * (1.0 - a), 0.0, 1.0);
        }
    }

    return float4(min(c, float3(1.0)), clamp(a, 0.0, 1.0));
}

fragment float4 forge_fragment(Out r [[stage_in]], constant ForgeLook &l [[buffer(0)]]) {
    float3 c = 0.0;
    float a = 0.0;
    for (int i = 0; i < 4; i++) {
        float4 one = forge_sample(l, r.place + OFF[i] * l.pixel);
        c += one.rgb * 0.25;
        a += one.a * 0.25;
    }
    return inked(c, a);
}
);

// Duration of the optical clearing ceremony, and the calm live ambient breathing cycle.
static const double CEREMONY = 1.35;
static const double LIVE_ROUND = 4.8, LIVE_MOVES = 2.4;
static const float CEREMONY_RATE = 60.0f, LIVE_RATE = 24.0f;
static const CGFloat FORGE_REACH = 22.0;

// Remember the last ceremony sequence played per window so switching tabs away and back doesn't replay it.
static NSMapTable<NSWindow *, NSNumber *> *forge_seen_table(void) {
    static NSMapTable<NSWindow *, NSNumber *> *table;
    if (!table) table = [NSMapTable weakToStrongObjectsMapTable];
    return table;
}

static ForgeLook forge_pose(double ceremony_t, double live_t, bool live, uint32_t tone, bool dark, float drawn_side, float reach, float scale) {
    ForgeLook f = { 0 };
    CGFloat part[4], ink_part[4];
    shell_tint(tone, part);
    // Tone.TextDim is ordinal 16 in kit.Tone.
    shell_tint(16, ink_part);
    if (ink_part[3] < 0.05) {
        ink_part[0] = dark ? 0.66 : 0.34, ink_part[1] = dark ? 0.67 : 0.35, ink_part[2] = dark ? 0.72 : 0.38, ink_part[3] = 1.0;
    }
    f.accent = (simd_float4){ (float)part[0], (float)part[1], (float)part[2], 1.0f };
    f.ink = (simd_float4){ (float)ink_part[0], (float)ink_part[1], (float)ink_part[2], 1.0f };
    f.live = live ? 1.0f : 0.0f;
    f.dark = dark ? 1.0f : 0.0f;

    float core_side = fmaxf(drawn_side - 2.0f * reach, 1.0f);
    f.zoom = 1.02f * drawn_side / core_side;
    f.pixel = 2.0f * f.zoom / fmaxf(drawn_side * scale, 1.0f);

    if (ceremony_t >= 0.0 && ceremony_t < CEREMONY) {
        double t = ceremony_t;
        double settle = 1.0 - simd_smoothstep(0.88, CEREMONY, t);
        f.disc_scale = (float)(1.0 - 0.14 * exp(-7.0 * t) * cos(7.5 * t) * settle);
        f.tilt = (simd_float2){
            (float)(-0.18 * exp(-4.8 * t) * cos(6.2 * t) * settle),
            (float)(0.24 * exp(-4.5 * t) * cos(5.4 * t) * settle),
        };
        f.peak_scale = (float)(1.0 - 0.16 * exp(-6.5 * t) * cos(11.5 * t) * settle);
        f.ring_reveal = (float)simd_smoothstep(0.0, 0.44, t);
        double rr = 1.0 - simd_clamp(t / 0.68, 0.0, 1.0);
        f.ring_rot = (float)(-0.72 * rr * rr * rr);
        double ir = 1.0 - simd_clamp(t / 0.62, 0.0, 1.0);
        f.inner_rot = (float)(0.52 * ir * ir * ir);

        double wp = simd_clamp((t - 0.05) / 0.90, 0.0, 1.0);
        double we = 1.0 - pow(1.0 - wp, 3.0);
        f.wave_r = (float)(0.20 + 1.14 * we);
        f.wave_amp = (float)(sin(M_PI * pow(wp, 0.62)) * (1.0 - wp));

        f.spark_p = (float)simd_clamp((t - 0.10) / 0.68, 0.0, 1.0);

        double sp = simd_clamp((t - 0.18) / 0.76, 0.0, 1.0);
        f.sheen_pos = (float)(-1.25 + 2.50 * simd_smoothstep(0.0, 1.0, sp));
        f.sheen_amp = (float)sin(M_PI * sp);

        double cp = simd_clamp(t / 0.78, 0.0, 1.0);
        f.core_bloom = (float)((live ? 0.42 : 0.08) + 1.25 * sin(M_PI * cp) * exp(-1.6 * t));

        double gp = simd_clamp((t - 0.08) / 1.05, 0.0, 1.0);
        f.glint_angle = (float)(M_PI_2 - 2.0 * M_PI * (1.0 - pow(1.0 - gp, 2.2)));
        f.glint_amp = (float)sin(M_PI * gp);
    } else {
        f.disc_scale = 1.0f;
        f.peak_scale = 1.0f;
        f.ring_reveal = 1.0f;
        if (live) {
            double p = simd_clamp(live_t / LIVE_MOVES, 0.0, 1.0);
            double breath = 0.5 - 0.5 * cos(2.0 * M_PI * p);
            f.core_bloom = (float)(0.34 + 0.34 * breath);
            f.glint_angle = (float)(M_PI_2 - 2.0 * M_PI * p);
            f.glint_amp = (float)(0.58 * sin(M_PI * p));
            f.sheen_pos = (float)(-1.2 + 2.4 * p);
            f.sheen_amp = (float)(0.26 * sin(M_PI * p));
        }
    }
    return f;
}

@implementation ShellForge {
    bool _live;
    uint32_t _seq;
    double _ceremonyBegan;
    double _liveBegan;
    bool _inCeremony;
    bool _ceremonyPending;
@public
    double _ceremonyAt;
    double _liveAt;
}

- (instancetype)initWithSlot:(uint32_t)slot {
    self = [super initWithSlot:slot];
    _live = (slot - MOVING_SLOTS) / MOVING_TONES == FORGE_LIVE;
    _ceremonyAt = CEREMONY;
    return self;
}

- (CGFloat)reach { return FORGE_REACH; }
- (bool)isMade { return shell_forge_ready(); }

- (void)maybeStartCeremony:(uint32_t)seq {
    if (seq == 0) return;
    NSWindow *win = self.window;
    if (win) {
        NSNumber *seen = [forge_seen_table() objectForKey:win];
        if (seen && seen.unsignedIntValue == seq) return;
        [forge_seen_table() setObject:@(seq) forKey:win];
    } else if (_drawn && seq == _seq) {
        return;
    }
    _inCeremony = true;
    _ceremonyPending = !(self.isMade && self.window);
    _ceremonyBegan = CACurrentMediaTime();
    _ceremonyAt = 0;
}

- (void)drawWithRadius:(CGFloat)radius {
    shell_actors_warm();
    uint32_t seq = (uint32_t)MAX(radius, 0);
    NSSize size = self.bounds.size;
    if (_drawn && seq == _seq && NSEqualSizes(size, _size)) return;
    if (!_drawn) _liveBegan = CACurrentMediaTime();
    if (seq > 0 && seq != _seq) [self maybeStartCeremony:seq];
    _drawn = _stale = true, _seq = seq, _size = size;
    [self go];
}

- (void)viewDidMoveToWindow {
    if (self.window && _seq > 0 && !_inCeremony) [self maybeStartCeremony:_seq];
    [super viewDidMoveToWindow];
}

- (void)go {
    if (_ceremonyPending && self.isMade && self.window && _drawn) {
        _ceremonyPending = false;
        _ceremonyBegan = CACurrentMediaTime();
        _ceremonyAt = 0;
    }
    [super go];
}

- (bool)stand {
    bool other = _inCeremony || _ceremonyPending || _ceremonyAt < CEREMONY || _liveAt != 0;
    _inCeremony = false;
    _ceremonyPending = false;
    _ceremonyAt = CEREMONY;
    _liveAt = 0;
    return other;
}

- (void)moveTo:(double)now {
    if (_inCeremony) {
        double t = MAX(now - _ceremonyBegan, 0);
        if (t < CEREMONY) {
            _ceremonyAt = t;
            _liveAt = 0;
            return;
        }
        _inCeremony = false;
        _ceremonyAt = CEREMONY;
        _liveBegan = now;
    }
    if (_live) {
        double at = fmod(MAX(now - _liveBegan, 0), LIVE_ROUND);
        _liveAt = at < LIVE_MOVES ? at : 0;
    } else {
        _liveAt = 0;
    }
}

- (double)restsAt:(double)now rate:(float *)rate {
    if (_inCeremony) {
        double t = MAX(now - _ceremonyBegan, 0);
        if (t < CEREMONY) {
            *rate = CEREMONY_RATE;
            return 0;
        }
    }
    if (!_live) return INFINITY;
    double at = fmod(MAX(now - _liveBegan, 0), LIVE_ROUND);
    *rate = LIVE_RATE;
    return at < LIVE_MOVES ? 0 : LIVE_ROUND - at;
}

- (NSSize)drawnSize { CGFloat side = MIN(_size.width, _size.height); return NSMakeSize(side, side); }

- (void)encode:(id<MTLCommandBuffer>)work onto:(id<MTLTexture>)onto dark:(bool)dark scale:(CGFloat)scale {
    ForgeLook f = forge_pose(_inCeremony ? _ceremonyAt : CEREMONY, _liveAt, _live, _tone, dark, (float)self.drawnSize.width, (float)self.reach, (float)scale);
    id<MTLRenderCommandEncoder> draw = shell_forge_begun(work, onto);
    [draw setVertexBytes:&f length:sizeof f atIndex:0];
    [draw setFragmentBytes:&f length:sizeof f atIndex:0];
    [draw drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [draw endEncoding];
}
@end
