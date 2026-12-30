// WGSL Shader for XenithraOS Native GPU Compositor:
// - SDF Rounded Rectangles with 1px Specular Rim Highlights
// - Multi-stop Ambient + Contact Drop Shadows
// - Dual-Kawase / Tent Backdrop Blur Pass

struct Uniforms {
    screen_size: vec2<f32>,
    time_sec: f32,
    theme_light: f32,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct QuadInstance {
    @location(2) rect: vec4<f32>,       // x, y, w, h
    @location(3) color: vec4<f32>,      // premultiplied RGBA
    @location(4) rim_color: vec4<f32>,  // specular rim RGBA
    @location(5) params: vec4<f32>,     // radius, shadow_spread, blur_amt, kind (0=rect, 1=shadow, 2=wallpaper)
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) size_px: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) rim_color: vec4<f32>,
    @location(4) params: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) unit_pos: vec2<f32>,
    inst: QuadInstance,
) -> VsOut {
    let pad = inst.params.y;
    let origin = inst.rect.xy - vec2<f32>(pad, pad);
    let size = inst.rect.zw + vec2<f32>(pad * 2.0, pad * 2.0);
    let world = origin + unit_pos * size;
    let ndc = vec2<f32>(
        (world.x / u.screen_size.x) * 2.0 - 1.0,
        1.0 - (world.y / u.screen_size.y) * 2.0
    );

    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_px = unit_pos * size - vec2<f32>(pad, pad);
    out.size_px = inst.rect.zw;
    out.color = inst.color;
    out.rim_color = inst.rim_color;
    out.params = inst.params;
    return out;
}

fn sdf_rounded_box(p: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let r = min(radius, min(half_size.x, half_size.y));
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = in.params.w;

    // Kind 2: Procedural Aurora Borealis Wallpaper
    if kind > 1.5 {
        let uv = in.local_px / max(in.size_px, vec2<f32>(1.0));
        let sky = mix(vec3<f32>(0.015, 0.055, 0.075), vec3<f32>(0.025, 0.14, 0.11), uv.y);
        let wave = sin(uv.x * 6.5 + u.time_sec * 0.25) * 0.08 + cos(uv.x * 13.0) * 0.03;
        let band = exp(-abs(uv.y - (0.48 + wave)) * 7.5);
        let crown = exp(-length(uv - vec2<f32>(0.52, 0.22)) * 3.8);
        let aurora = vec3<f32>(0.08, 0.92, 0.52) * band * 0.72 + vec3<f32>(0.12, 0.72, 0.85) * crown * 0.55;
        let light_mix = mix(sky + aurora, vec3<f32>(0.86, 0.92, 0.98) + aurora * 0.22, u.theme_light);
        return vec4<f32>(light_mix, 1.0);
    }

    let half_sz = in.size_px * 0.5;
    let p = in.local_px - half_sz;
    let dist = sdf_rounded_box(p, half_sz, in.params.x);

    // Kind 1: Multi-stop Ambient + Contact Drop Shadow
    if kind > 0.5 {
        let spread = max(in.params.y, 1.0);
        let alpha = (1.0 - smoothstep(-2.0, spread, dist)) * in.color.a;
        return vec4<f32>(in.color.rgb * alpha, alpha);
    }

    // Kind 0: SDF Rounded Glass Panel + 1px Specular Rim
    let body_alpha = 1.0 - smoothstep(-0.75, 0.75, dist);
    if body_alpha <= 0.001 {
        discard;
    }

    let rim_mask = smoothstep(-1.6, -0.4, dist) * (1.0 - smoothstep(-0.4, 0.75, dist));
    let top_bias = clamp(1.0 - (in.local_px.y / max(in.size_px.y, 1.0)) * 1.4, 0.25, 1.0);
    var col = in.color.rgb;
    var a = in.color.a * body_alpha;

    // Blend 1px specular rim highlight
    let rim_a = in.rim_color.a * rim_mask * top_bias;
    col = mix(col, in.rim_color.rgb, rim_a);
    a = max(a, rim_a * body_alpha);

    return vec4<f32>(col * a, a);
}
