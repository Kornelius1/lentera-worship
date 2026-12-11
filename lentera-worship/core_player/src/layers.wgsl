struct Draw {
    p01: vec4<f32>,
    p23: vec4<f32>,
    uv: vec4<f32>,
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> draw: Draw;

@group(1) @binding(0) var samp: sampler;
@group(1) @binding(1) var tex_y: texture_2d<f32>;
@group(1) @binding(2) var tex_u: texture_2d<f32>;
@group(1) @binding(3) var tex_v: texture_2d<f32>;
@group(1) @binding(4) var tex_a: texture_2d<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var order = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u);
    var pts = array<vec2<f32>, 4>(draw.p01.xy, draw.p01.zw, draw.p23.xy, draw.p23.zw);
    var tc = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
    );
    let c = order[i];
    var o: VsOut;
    o.pos = vec4<f32>(pts[c], 0.0, 1.0);
    o.uv = mix(draw.uv.xy, draw.uv.zw, tc[c]);
    return o;
}

@fragment
fn fs_solid(inp: VsOut) -> @location(0) vec4<f32> {
    return draw.extra;
}

fn video_tap(uv: vec2<f32>) -> vec4<f32> {
    let yr = textureSampleLevel(tex_y, samp, uv, 0.0).r * 65535.0;
    let ur = textureSampleLevel(tex_u, samp, uv, 0.0).r * 65535.0;
    let vr = textureSampleLevel(tex_v, samp, uv, 0.0).r * 65535.0;
    let ar = textureSampleLevel(tex_a, samp, uv, 0.0).r * 65535.0;
    let y = (yr - 256.0) / 3504.0;
    let cb = (ur - 2048.0) / 3584.0;
    let cr = (vr - 2048.0) / 3584.0;
    let a = clamp(ar / 4095.0, 0.0, 1.0);
    let rgb = clamp(
        vec3<f32>(
            y + 1.5748 * cr,
            y - 0.1873 * cb - 0.4681 * cr,
            y + 1.8556 * cb,
        ),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );

    let valid = select(0.0, 1.0, yr > 0.0);
    var pm = rgb * a;
    var oa = a;
    let m = u32(draw.extra.y);
    if (m == 1u) {
        pm = rgb;
    } else if (m == 2u) {
        pm = rgb;
        oa = 1.0;
    }
    return vec4<f32>(pm * valid, oa * valid);
}

@fragment
fn fs_video(inp: VsOut) -> @location(0) vec4<f32> {
    let op = draw.extra.x;
    let r = draw.extra.zw;
    var acc = video_tap(inp.uv);
    if (r.x > 0.0 || r.y > 0.0) {
        var wsum = 1.0;
        for (var i = 0; i < 12; i = i + 1) {
            let ang = f32(i) * 2.3999632;
            let d = sqrt((f32(i) + 0.5) / 12.0);
            let o = vec2<f32>(cos(ang), sin(ang)) * d * r;
            acc = acc + video_tap(inp.uv + o);
            wsum = wsum + 1.0;
        }
        acc = acc / wsum;
    }
    return acc * op;
}

fn image_tap(uv: vec2<f32>) -> vec4<f32> {
    let c = textureSampleLevel(tex_y, samp, uv, 0.0);
    return vec4<f32>(c.rgb * c.a, c.a);
}

@fragment
fn fs_image(inp: VsOut) -> @location(0) vec4<f32> {
    let op = draw.extra.x;
    let r = draw.extra.zw;
    var acc = image_tap(inp.uv);
    if (r.x > 0.0 || r.y > 0.0) {
        var wsum = 1.0;
        for (var i = 0; i < 12; i = i + 1) {
            let ang = f32(i) * 2.3999632;
            let d = sqrt((f32(i) + 0.5) / 12.0);
            let o = vec2<f32>(cos(ang), sin(ang)) * d * r;
            acc = acc + image_tap(inp.uv + o);
            wsum = wsum + 1.0;
        }
        acc = acc / wsum;
    }
    return acc * op;
}

@fragment
fn fs_live(inp: VsOut) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(tex_y, samp, inp.uv, 0.0);
    let op = draw.extra.x;
    return vec4<f32>(c.rgb * op, op);
}