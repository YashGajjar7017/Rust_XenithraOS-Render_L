// DWM Unified Render Shader:
// - Image Wallpaper Texture with Ken Burns / Parallax Pan
// - SDF Rounded Corners, 1px Specular Rim, Multi-Stop Drop Shadows, Mica/Acrylic Tint

struct Uniforms {
    screen_size: vec2<f32>,
    parallax: vec2<f32>,
    time_sec: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var wallpaper_tex: texture_2d<f32>;
@group(0) @binding(2) var wallpaper_samp: sampler;

struct QuadInstance {
    @location(2) rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) rim_color: vec4<f32>,
    @location(5) params: vec4<f32>, // radius, spread, blur_mix, kind (0=glass, 1=shadow, 2=wallpaper)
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
fn vs_main(@location(0) unit_pos: vec2<f32>, inst: QuadInstance) -> VsOut {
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

fn sdf_box(p: vec2<f32>, half_sz: vec2<f32>, r: f32) -> f32 {
    let rad = min(r, min(half_sz.x, half_sz.y));
    let q = abs(p) - half_sz + vec2<f32>(rad, rad);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - rad;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = in.params.w;

    // Kind 2: Real Image Wallpaper with subtle Ken Burns zoom + mouse parallax
    if kind > 1.5 {
        let uv = in.local_px / max(in.size_px, vec2<f32>(1.0));
        let zoom = 0.94 - sin(u.time_sec * 0.08) * 0.02;
        let pan = vec2<f32>(0.5, 0.5) + u.parallax * 0.015;
        let sample_uv = clamp((uv - 0.5) * zoom + pan, vec2<f32>(0.0), vec2<f32>(1.0));
        let tex_col = textureSample(wallpaper_tex, wallpaper_samp, sample_uv);
        return vec4<f32>(tex_col.rgb, 1.0);
    }

    let half_sz = in.size_px * 0.5;
    let dist = sdf_box(in.local_px - half_sz, half_sz, in.params.x);

    if kind > 0.5 {
        let spread = max(in.params.y, 1.0);
        let a = (1.0 - smoothstep(-2.0, spread, dist)) * in.color.a;
        return vec4<f32>(in.color.rgb * a, a);
    }

    let body_a = 1.0 - smoothstep(-0.75, 0.75, dist);
    if body_a <= 0.001 {
        discard;
    }
    let rim = smoothstep(-1.6, -0.4, dist) * (1.0 - smoothstep(-0.4, 0.75, dist));
    let rim_a = in.rim_color.a * rim;
    let col = mix(in.color.rgb, in.rim_color.rgb, rim_a);
    let a = max(in.color.a * body_a, rim_a * body_a);
    return vec4<f32>(col * a, a);
}
