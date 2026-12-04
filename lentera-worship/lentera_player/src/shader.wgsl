struct Params {
    a: vec4<f32>,
    b: vec4<f32>,
};

@group(0) @binding(0) var samp: sampler;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> params: Params;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) screen: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0, 1.0),
    );
    let p = corners[i];
    var o: VsOut;
    o.pos = vec4<f32>(p, 0.0, 1.0);
    o.screen = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return o;
}

fn background(screen: vec2<f32>, kind: u32) -> vec3<f32> {
    if (kind == 1u) {
        return vec3<f32>(0.0, 0.0, 0.0);
    }
    if (kind == 2u) {
        return vec3<f32>(1.0, 1.0, 1.0);
    }
    if (kind == 3u) {
        return vec3<f32>(0.0, 0.6, 0.2);
    }
    let cell = floor(screen * params.b.xy / 24.0);
    let odd = (i32(cell.x) + i32(cell.y)) & 1;
    if (odd == 0) {
        return vec3<f32>(0.35, 0.35, 0.35);
    }
    return vec3<f32>(0.6, 0.6, 0.6);
}

fn dither_noise(p: vec2<f32>) -> f32 {
    let q = p + vec2<f32>(params.b.w * 5.588238, params.b.w * 5.588238);
    let n1 = fract(52.9829189 * fract(dot(q, vec2<f32>(0.06711056, 0.00583715))));
    let n2 = fract(52.9829189 * fract(dot(q + vec2<f32>(37.0, 91.0), vec2<f32>(0.06711056, 0.00583715))));
    return n1 + n2 - 1.0;
}

@fragment
fn fs(inp: VsOut) -> @location(0) vec4<f32> {
    let mode = u32(params.a.x);
    let kind = u32(params.a.y);
    let scale = params.a.zw;
    let bg = background(inp.screen, kind);
    let uv = (inp.screen - vec2<f32>(0.5, 0.5)) / scale + vec2<f32>(0.5, 0.5);
    let c = textureSampleLevel(tex, samp, clamp(uv, vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0)), 0.0);
    let inside = uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0;
    if (!inside) {
        return vec4<f32>(bg * 0.4, 1.0);
    }
    var rgb: vec3<f32>;
    if (mode == 0u) {
        rgb = c.rgb * c.a + bg * (1.0 - c.a);
    } else if (mode == 1u) {
        rgb = c.rgb + bg * (1.0 - c.a);
    } else if (mode == 2u) {
        rgb = c.rgb;
    } else {
        rgb = vec3<f32>(c.a, c.a, c.a);
    }
    let d = dither_noise(inp.pos.xy);
    let out_rgb = rgb + vec3<f32>(d, d, d) * params.b.z / 255.0;
    return vec4<f32>(out_rgb, 1.0);
}