// The Clawban optical Claw emblem for cleared and empty states (`kit.forge_mark` in kit/parts/emblem.blood).
// Rendered optically in Metal: an obsidian/porcelain glass disc with directional softbox sheen, outer dashed orbital ring,
// inner precision ring, precision-machined crane claw (hoist cable, sculpted visor housing, articulated pincer prongs),
// and a cradled kanban core tile. When a new ceremony sequence arrives (clearing the last Needs-You item or pressing Caught Up),
// the claw drops on its hoist with prongs wide open, clamps cleanly around the kanban core, flashes its visor, and triggers
// a 1.35s optical ring-sweep, Hex-inspired spectral caustic shockwave, cradle + radial spark burst, and diagonal softbox sheen
// before settling cleanly to rest (0 CPU when idle; calm vermilion breath and gentle hover while agents work).
#import "shell.h"
#include <simd/simd.h>

typedef struct {
    simd_float4 accent;
    simd_float4 ink;
    simd_float2 tilt;
    float disc_scale;
    float claw_y;
    float claw_spread;
    float visor_bloom;
    float block_scale;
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
    float claw_y;
    float claw_spread;
    float visor_bloom;
    float block_scale;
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

static float rbox(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

// Capsule segment from `a` to `b` whose radius tapers linearly from `ra` to `rb`.
static float taper_seg(float2 p, float2 a, float2 b, float ra, float rb) {
    float2 pa = p - a, ba = b - a;
    float h = clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0);
    return length(pa - ba * h) - mix(ra, rb, h);
}

static float smin_f(float a, float b, float k) {
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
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

// 6 tapered radial spark rays bursting outward during the clear ceremony.
static float spark_rays(float2 p, float progress) {
    if (progress <= 0.001 || progress >= 0.999) return 0.0;
    float r = length(p);
    if (r < 0.18 || r > 1.52) return 0.0;
    float a = atan2(p.y, p.x);
    // Align ray 0 straight up at +90 deg (PI/2), 6 rays spaced by 60 deg.
    float sector = TAU / 6.0;
    float idx = round((a - PI * 0.5) / sector);
    float ray_a = PI * 0.5 + idx * sector;
    // Alternate rays lead slightly for organic energy.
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

// 3 iconic Clawban crane-sparks popping upward from the cradled kanban block at the moment of clamp ignition.
static float cradle_sparks(float2 p, float progress) {
    if (progress <= 0.001 || progress >= 0.999) return 0.0;
    float u = clamp(progress * 1.45, 0.0, 1.0);
    if (u <= 0.001 || u >= 0.999) return 0.0;
    float ease = 1.0 - pow(1.0 - u, 2.5);
    float fade = sin(PI * u) * (1.0 - 0.30 * u);
    float2 origin = float2(0.0, -0.105);
    float out_v = 0.0;
    for (int i = -1; i <= 1; i++) {
        float ang = PI * 0.5 + float(i) * 0.56;
        float2 dir = float2(cos(ang), sin(ang));
        float r0 = 0.024 + 0.048 * ease;
        float r1 = r0 + (i == 0 ? 0.080 : 0.066) * sin(PI * u);
        float d = taper_seg(p, origin + dir * r0, origin + dir * r1, 0.011, 0.006);
        out_v = max(out_v, smoothstep(0.010, 0.0, d));
    }
    return out_v * fade;
}

// Signed distance of one symmetric articulated claw prong (mirrored across X) in claw-local space.
static float prong_sdf(float2 cp, float spread) {
    float2 sh = float2(0.112, 0.172);
    float2 mp = float2(abs(cp.x), cp.y);
    float2 rp = turned(mp - sh, -spread);
    float2 elbow = float2(0.285, -0.175);
    float2 tip   = float2(0.088, -0.445);
    float upper = taper_seg(rp, float2(0.0, 0.0), elbow, 0.050, 0.054);
    float lower = taper_seg(rp, elbow, tip, 0.054, 0.026);
    return smin_f(upper, lower, 0.052);
}

// Precision brushed-metal 2.5D bevel shading with top-left softbox catchlight and diagonal ceremony sheen.
static float3 shade_metal(float2 p, float d, float2 grad, constant ForgeLook &l, float tint_lift, float glow_bounce) {
    float2 n2 = length(grad) > 1e-4 ? normalize(grad) : float2(0.0, 1.0);
    // Curved bevel profile across the stroke thickness.
    float bevel = smoothstep(-0.048, -0.002, d);
    float lit = dot(n2, normalize(float2(-0.55, 0.84)));
    float top_grad = smoothstep(-0.38, 0.44, p.y);
    float3 dark_base = l.ink.rgb * mix(0.76, 1.18, top_grad) * tint_lift;
    float3 light_base = l.ink.rgb * mix(0.58, 0.90, top_grad) * tint_lift;
    float3 base = mix(light_base, dark_base, l.dark);
    // Crisp top-left machined edge specular + subtle dark chamfer on underside.
    float spec = max(lit, 0.0) * bevel;
    float shade = max(-lit, 0.0) * bevel;
    float3 hi_col = mix(float3(0.96, 0.97, 1.0), mix(l.ink.rgb, float3(1.0), 0.76), l.dark);
    base = base * (1.0 - shade * mix(0.24, 0.36, l.dark)) + hi_col * spec * mix(0.14, 0.38, l.dark);
    // Subtle warm/vermilion bounce light from the cradled kanban core onto nearby metal edges.
    if (glow_bounce > 0.001) {
        base += l.accent.rgb * glow_bounce * mix(0.24, 0.46, l.dark);
    }
    // Diagonal optical softbox sweep across the machined claw during ceremony.
    if (l.sheen_amp > 0.001) {
        float strip = p.x + 0.57 * p.y - l.sheen_pos;
        float sheen = exp(-strip * strip * 18.0) * l.sheen_amp;
        base += mix(l.accent.rgb, float3(1.0), mix(0.45, 0.72, l.dark)) * sheen * 0.85;
    }
    return base;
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
    float inner_r = 0.56;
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

    // 4. Precision-machined Clawban Crane Claw assembly inside the inner ring.
    float2 block_pos = float2(0.0, -0.245);
    float core_dist = length(p - block_pos);
    float bounce_field = exp(-core_dist * core_dist * 9.5) * clamp(l.core_bloom + l.live * 0.48, 0.0, 1.35);

    // 4a. Vertical hoist cable & top anchor collar on the inner ring.
    float2 cp = p - float2(0.0, l.claw_y);
    float cable_top = 0.558;
    float cable_bot = 0.245 + l.claw_y;
    float cable_d = taper_seg(p, float2(0.0, cable_top), float2(0.0, cable_bot), 0.027, 0.027);
    float collar_d = rbox(p - float2(0.0, 0.548), float2(0.064, 0.023), 0.012);
    float hoist_d = min(cable_d, collar_d);
    float hoist_cov = smoothstep(aa, -aa, hoist_d);
    if (hoist_cov > 0.001) {
        float cyl = clamp(-p.x / 0.027, -1.0, 1.0);
        float3 hcol = l.ink.rgb * mix(mix(0.56, 0.86, 0.5 + 0.5 * cyl), mix(0.70, 1.10, 0.5 + 0.5 * cyl), l.dark);
        if (l.sheen_amp > 0.001) {
            float strip = p.x + 0.57 * p.y - l.sheen_pos;
            hcol += mix(l.accent.rgb, float3(1.0), 0.65) * exp(-strip * strip * 18.0) * l.sheen_amp * 0.7;
        }
        float ha = hoist_cov * 0.92;
        c = hcol * ha + c * (1.0 - ha);
        a = ha + a * (1.0 - ha);
    }

    // 4b. Center actuator knuckle + articulated symmetric pincer prongs.
    float knuckle_d = rbox(cp - float2(0.0, 0.088), float2(0.044, 0.072), 0.036);
    float pr_d = prong_sdf(cp, l.claw_spread);
    float arms_d = smin_f(pr_d, knuckle_d, 0.020);
    float arms_cov = smoothstep(aa, -aa, arms_d);
    if (arms_cov > 0.001) {
        float eps = 0.006;
        float gx = smin_f(prong_sdf(cp + float2(eps, 0.0), l.claw_spread), rbox(cp + float2(eps, 0.0) - float2(0.0, 0.088), float2(0.044, 0.072), 0.036), 0.020) - arms_d;
        float gy = smin_f(prong_sdf(cp + float2(0.0, eps), l.claw_spread), rbox(cp + float2(0.0, eps) - float2(0.0, 0.088), float2(0.044, 0.072), 0.036), 0.020) - arms_d;
        float3 arm_col = shade_metal(p, arms_d, float2(gx, gy), l, 0.96, bounce_field);

        // Subtle recessed mechanical pivot rivet at each elbow joint.
        float2 sh = float2(0.112, 0.172);
        float2 rp = turned(float2(abs(cp.x), cp.y) - sh, -l.claw_spread);
        float rivet = length(rp - float2(0.285, -0.175));
        float pin_ring = smoothstep(0.022 + aa, 0.017 - aa, rivet) - smoothstep(0.011 + aa, 0.006 - aa, rivet);
        arm_col *= (1.0 - pin_ring * mix(0.24, 0.36, l.dark));

        // Subtle drop-crease shadow directly beneath the housing crown for layered 2.5D depth.
        float hd_sh = rbox(cp - float2(0.0, 0.215), float2(0.188, 0.098), 0.076);
        float under_head = smoothstep(0.045, -0.01, hd_sh);
        arm_col *= (1.0 - under_head * mix(0.22, 0.44, l.dark));

        float aa_arm = arms_cov * 0.97;
        c = arm_col * aa_arm + c * (1.0 - aa_arm);
        a = aa_arm + a * (1.0 - aa_arm);
    }

    // 4c. Sculpted Claw Housing (rounded pill head) + recessed luminous horizontal visor slit.
    float2 hp = cp - float2(0.0, 0.228);
    float head_d = rbox(hp, float2(0.180, 0.094), 0.074);
    float head_cov = smoothstep(aa, -aa, head_d);
    if (head_cov > 0.001) {
        float eps = 0.006;
        float2 hgrad = float2(
            rbox(hp + float2(eps, 0.0), float2(0.180, 0.094), 0.074) - head_d,
            rbox(hp + float2(0.0, eps), float2(0.180, 0.094), 0.074) - head_d
        );
        float3 head_col = shade_metal(p, head_d, hgrad, l, 1.05, bounce_field * 0.45);

        // Recessed dark visor bezel & luminous horizontal visor bar.
        float bezel_d = rbox(hp, float2(0.104, 0.029), 0.024);
        float bezel_cov = smoothstep(aa, -aa, bezel_d);
        float3 bezel_col = mix(float3(0.12, 0.125, 0.15), float3(0.022, 0.024, 0.032), l.dark);
        head_col = mix(head_col, bezel_col, bezel_cov * 0.94);

        float visor_d = rbox(hp, float2(0.088, 0.016), 0.015);
        float visor_cov = smoothstep(aa, -aa, visor_d);
        float visor_spill = exp(-max(visor_d, 0.0) * 26.0) * clamp(l.visor_bloom, 0.0, 1.5);
        float3 idle_visor = mix(float3(0.92, 0.93, 0.96), mix(l.ink.rgb, float3(1.0), 0.65), l.dark);
        float3 visor_tint = mix(idle_visor, l.accent.rgb, clamp(l.live + max(l.visor_bloom - 0.28, 0.0) * 0.85, 0.0, 1.0));
        float3 visor_hot = mix(visor_tint, float3(1.0, 0.98, 0.95), clamp(l.visor_bloom * 0.52, 0.18, 0.78));
        head_col += visor_tint * visor_spill * mix(0.18, 0.45, l.dark);
        head_col = mix(head_col, visor_hot * (0.88 + 0.55 * l.visor_bloom), visor_cov);

        float ha_head = head_cov * 0.98;
        c = head_col * ha_head + c * (1.0 - ha_head);
        a = ha_head + a * (1.0 - ha_head);
    }

    // 5. Cradled Kanban Core Tile (beveled rounded-square jewel nestled between the claw pincers) + Gaussian bloom.
    float2 bp = (p - block_pos) / max(l.block_scale, 0.05);
    float block_d = rbox(bp, float2(0.108, 0.108), 0.042);
    float block_cov = smoothstep(aa, -aa, block_d);

    // Soft radial ember/spark halo around the cradled kanban block during live breath or ceremony ignition.
    if (l.core_bloom > 0.001) {
        float halo = exp(-core_dist * core_dist * 14.5) * l.core_bloom * mix(0.32, 0.60, l.dark);
        float3 halo_col = mix(l.accent.rgb, float3(1.0, 0.96, 0.90), 0.34 * exp(-core_dist * core_dist * 32.0));
        c += halo_col * halo;
        a = max(a, clamp(halo * 0.85, 0.0, 1.0));
    }

    if (block_cov > 0.001) {
        float lit_amt = clamp(l.live + l.core_bloom * 0.88, 0.0, 1.0);
        float inner_d = rbox(bp, float2(0.084, 0.084), 0.028);
        float rim_band = smoothstep(aa, -aa, block_d) - smoothstep(aa, -aa, inner_d);
        // Sculpted glass/gemstone gradient across the rounded kanban tile.
        float tile_grad = smoothstep(-0.10, 0.10, bp.y - 0.35 * bp.x);
        float3 rest_fill = mix(
            mix(l.ink.rgb * 0.66, l.ink.rgb * 0.88, tile_grad),
            mix(float3(0.095, 0.100, 0.125), float3(0.175, 0.180, 0.215), tile_grad),
            l.dark
        );
        float3 live_fill = mix(l.accent.rgb * 0.68, mix(l.accent.rgb, float3(1.0, 0.95, 0.88), 0.36), tile_grad);
        float3 tile_fill = mix(rest_fill, live_fill, lit_amt * 0.92);
        // Top-left optical softbox gloss on the convex tile face.
        float gloss = exp(-dot(bp - float2(-0.032, 0.036), bp - float2(-0.032, 0.036)) * 185.0);
        tile_fill += float3(1.0) * gloss * mix(0.34, 0.48, l.dark);
        // Crisp metallic bevel rim around the tile.
        float3 tile_rim = mix(mix(l.ink.rgb * 0.72, l.ink.rgb * 1.18, l.dark), mix(l.accent.rgb, float3(1.0), 0.58), lit_amt * 0.88);
        float3 tile_col = mix(tile_fill, tile_rim, clamp(rim_band, 0.0, 1.0));
        if (l.sheen_amp > 0.001) {
            float strip = p.x + 0.57 * p.y - l.sheen_pos;
            tile_col += mix(l.accent.rgb, float3(1.0), 0.72) * exp(-strip * strip * 18.0) * l.sheen_amp * 0.85;
        }
        float ba = block_cov * 0.98;
        c = tile_col * ba + c * (1.0 - ba);
        a = ba + a * (1.0 - ba);
    }

    // 5b. 3 iconic Clawban crane-sparks popping above the gripped kanban block on clamp ignition.
    if (l.spark_p > 0.001 && l.spark_p < 0.75) {
        float cs = cradle_sparks(p, l.spark_p);
        if (cs > 0.001) {
            float3 cs_col = mix(mix(l.accent.rgb, float3(0.76, 0.46, 0.08), 0.30), mix(l.accent.rgb, float3(1.0, 0.96, 0.86), 0.55), l.dark);
            float cs_a = clamp(cs * 0.95, 0.0, 1.0);
            c = cs_col * cs_a + c * (1.0 - cs_a * mix(0.85, 0.30, l.dark));
            a = clamp(a + cs_a * (1.0 - a), 0.0, 1.0);
        }
    }

    // 6. Expanding Hex-inspired spectral caustic shockwave ring (blooms into the reach margin!).
    if (l.wave_amp > 0.001) {
        float3 wave = spectral_ring(r, l.wave_r, 0.044, l.wave_amp * mix(0.78, 0.88, l.dark), l.dark);
        float wave_a = clamp(max(wave.r, max(wave.g, wave.b)) * mix(1.15, 1.0, l.dark), 0.0, 1.0);
        c = mix(wave + c * (1.0 - wave_a), c + wave, l.dark);
        a = clamp(a + wave_a * (1.0 - a), 0.0, 1.0);
    }

    // 7. 6 tapered radial spark rays bursting outward during the clear ceremony.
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
        double settle = 1.0 - simd_smoothstep(0.92, CEREMONY, t);
        f.disc_scale = (float)(1.0 - 0.14 * exp(-7.0 * t) * cos(7.5 * t) * settle);
        f.tilt = (simd_float2){
            (float)(-0.18 * exp(-4.8 * t) * cos(6.2 * t) * settle),
            (float)(0.24 * exp(-4.5 * t) * cos(5.4 * t) * settle),
        };

        // Phase 1 (0 -> 0.18s): claw drops in on its hoist with prongs wide open.
        // Phase 2 (0.16 -> 0.34s): pincers snap inward to clamp the kanban core, igniting visor + shockwave + sparks.
        // Phase 3 (0.34 -> 1.35s): claw eases back smoothly to its poised resting embrace.
        double drop_u = simd_clamp(t / 0.24, 0.0, 1.0);
        double drop_ease = 1.0 - pow(1.0 - drop_u, 3.0);
        double dip = sin(M_PI * simd_clamp((t - 0.14) / 0.44, 0.0, 1.0));
        f.claw_y = (float)((0.15 * (1.0 - drop_ease) - 0.038 * dip * exp(-2.8 * fmax(t - 0.14, 0.0))) * settle);

        double open_out = 0.34 * (1.0 - simd_smoothstep(0.02, 0.20, t));
        double clamp_in = -0.115 * sin(M_PI * simd_clamp((t - 0.14) / 0.36, 0.0, 1.0)) * exp(-2.0 * fmax(t - 0.18, 0.0));
        double rest_ring = 0.028 * exp(-5.2 * fmax(t - 0.34, 0.0)) * sin(9.5 * fmax(t - 0.34, 0.0)) * simd_smoothstep(0.32, 0.40, t);
        f.claw_spread = (float)((open_out + clamp_in + rest_ring) * settle);

        double hit_t = fmax(t - 0.14, 0.0);
        double block_pop = simd_smoothstep(0.12, 0.18, t) * exp(-6.0 * hit_t) * cos(13.0 * hit_t) * settle;
        f.block_scale = (float)(1.0 + 0.16 * block_pop);

        double visor_flash = sin(M_PI * simd_clamp((t - 0.12) / 0.64, 0.0, 1.0)) * exp(-1.8 * hit_t);
        f.visor_bloom = (float)((live ? 0.55 : 0.22) + 1.18 * visor_flash);

        f.ring_reveal = (float)simd_smoothstep(0.0, 0.46, t);
        double rr = 1.0 - simd_clamp(t / 0.68, 0.0, 1.0);
        f.ring_rot = (float)(-0.72 * rr * rr * rr);
        double ir = 1.0 - simd_clamp(t / 0.62, 0.0, 1.0);
        f.inner_rot = (float)(0.52 * ir * ir * ir);

        double wp = simd_clamp((t - 0.14) / 0.88, 0.0, 1.0);
        double we = 1.0 - pow(1.0 - wp, 3.0);
        f.wave_r = (float)(0.18 + 1.16 * we);
        f.wave_amp = (float)(sin(M_PI * pow(wp, 0.62)) * (1.0 - wp));

        f.spark_p = (float)simd_clamp((t - 0.16) / 0.68, 0.0, 1.0);

        double sp = simd_clamp((t - 0.24) / 0.76, 0.0, 1.0);
        f.sheen_pos = (float)(-1.25 + 2.50 * simd_smoothstep(0.0, 1.0, sp));
        f.sheen_amp = (float)sin(M_PI * sp);

        double cp = simd_clamp((t - 0.10) / 0.78, 0.0, 1.0);
        f.core_bloom = (float)((live ? 0.42 : 0.06) + 1.25 * sin(M_PI * cp) * exp(-1.5 * fmax(t - 0.10, 0.0)));

        double gp = simd_clamp((t - 0.12) / 1.05, 0.0, 1.0);
        f.glint_angle = (float)(M_PI_2 - 2.0 * M_PI * (1.0 - pow(1.0 - gp, 2.2)));
        f.glint_amp = (float)sin(M_PI * gp);
    } else {
        f.disc_scale = 1.0f;
        f.claw_y = 0.0f;
        f.claw_spread = 0.0f;
        f.block_scale = 1.0f;
        f.visor_bloom = live ? 0.52f : 0.22f;
        f.ring_reveal = 1.0f;
        if (live) {
            double p = simd_clamp(live_t / LIVE_MOVES, 0.0, 1.0);
            double breath = 0.5 - 0.5 * cos(2.0 * M_PI * p);
            f.claw_y = (float)(-0.022 * breath);
            f.claw_spread = (float)(-0.055 * breath);
            f.visor_bloom = (float)(0.52 + 0.52 * breath);
            f.core_bloom = (float)(0.34 + 0.38 * breath);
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
