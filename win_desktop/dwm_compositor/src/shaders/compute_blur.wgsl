// Offscreen GPU Compute Shader for Dual-Kawase / Box Filter on Wallpaper / Thumbnails

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var dst_tex: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8, 1)
fn cs_blur(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = textureDimensions(src_tex);
    if gid.x >= dims.x || gid.y >= dims.y {
        return;
    }
    let c = vec2<i32>(gid.xy);
    var acc = vec4<f32>(0.0);
    for (var dy = -2; dy <= 2; dy = dy + 1) {
        for (var dx = -2; dx <= 2; dx = dx + 1) {
            let p = clamp(c + vec2<i32>(dx, dy), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
            acc = acc + textureLoad(src_tex, p, 0);
        }
    }
    textureStore(dst_tex, c, acc / 25.0);
}
