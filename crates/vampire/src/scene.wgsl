// Same paint and lamp tables the witnesses use. If the car looks gray, it is because it does.
struct View {
    cam: vec2f, half: vec2f,      // world centre, world half extents
    screen: vec2f, sun: f32, time: f32,
    adapt: f32, exposure: f32, size: f32, pad: f32,
};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> paint: array<array<vec4f, 6>>;
@group(0) @binding(2) var<storage, read> white: array<vec4f, 6>;
@group(0) @binding(3) var lamps: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;
@group(0) @binding(5) var tiles: texture_2d<u32>;
@group(0) @binding(6) var font: texture_2d<f32>;
@group(1) @binding(0) var beams: texture_2d<f32>;

struct Inst {
    @location(0) ab: vec4f, @location(1) cd: vec4f,
    @location(2) lit: vec4f, @location(3) col: vec4f, @location(4) info: vec4u, // paint, shape, arg, space
};
struct V {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f, @location(1) world: vec2f, @location(2) lp: vec2f,
    @location(3) col: vec4f, @location(4) @interpolate(flat) info: vec4u,
};
@vertex fn vs(@builtin(vertex_index) i: u32, q: Inst) -> V {
    var o: V;
    let u = array(vec2f(0.,0.), vec2f(1.,0.), vec2f(1.,1.), vec2f(0.,0.), vec2f(1.,1.), vec2f(0.,1.))[i];
    let p = mix(mix(q.ab.xy, q.ab.zw, u.x), mix(q.cd.zw, q.cd.xy, u.x), u.y);
    var n = (p - view.cam) / view.half;
    if q.info.w == 1u { n = p / view.screen * 2.0 - 1.0; }
    o.pos = vec4f(n.x, -n.y, 0., 1.);
    o.uv = u; o.world = p; o.col = q.col; o.info = q.info;
    o.lp = select(p, mix(q.lit.xy, q.lit.zw, u.x), q.lit.x != 0.0);
    return o;
}
fn hash(p: vec2f) -> f32 { return fract(sin(dot(floor(p), vec2f(12.9898, 78.233))) * 43758.547); }

// paint x light -> XYZ -> an eye that has only partly given up on the lamp being orange
fn lit(id: u32, at: vec2f, frag: vec2f, beam: f32) -> vec3f {
    let l = textureSampleLevel(lamps, samp, at / view.size, 0.0).rgb * (1.0 - smoothstep(0.1, 0.5, view.sun));
    let h = textureLoad(beams, vec2i(frag), 0).r * beam;
    var w = array<f32, 6>(view.sun, 0.002, l.r, l.g, l.b, h);
    var c = vec4f(0.); var n = vec4f(0.);
    for (var i = 0u; i < 6u; i++) { c += paint[id][i] * w[i]; n += white[i] * w[i]; }
    let ref_w = mix(vec3f(n.y), n.xyz, view.adapt) / max(n.y, 1e-5);
    let xyz = c.xyz / max(ref_w, vec3f(0.02)) * vec3f(0.9505, 1.0, 1.089) * view.exposure;
    // rods: a bit of blue-gray nothing so you can find the kerb
    let rod = paint[id][1].w / white[1].w * 0.03 * (1.0 - view.sun);
    return max(mat3x3f(3.2406,-0.9689,0.0557, -1.5372,1.8758,-0.2040, -0.4986,0.0415,1.0570) * xyz, vec3f(0.)) + rod * vec3f(0.55, 0.75, 1.1);
}
fn box(p: vec2f, c: vec2f, h: vec2f) -> bool { let d = abs(p - c); return d.x < h.x && d.y < h.y; }

@fragment fn fs(v: V) -> @location(0) vec4f {
    let shape = v.info.y;
    let px = v.pos.xy;
    if shape == 3u {
        let g = vec2i(i32(v.info.z % 16u) * 8, i32(v.info.z / 16u) * 8) + vec2i(v.uv * 8.0);
        if textureLoad(font, g, 0).r < 0.5 { discard; }
        return v.col;
    }
    if shape == 9u { return v.col; }                                  // flat, unlit
    if shape == 8u { let d = length(v.uv - 0.5) * 2.0; return vec4f(v.col.rgb, v.col.a * pow(max(1.0 - d, 0.0), 2.0)); }
    if shape == 7u { // the ground
        if any(v.world < vec2f(0.)) || any(v.world >= vec2f(view.size)) { return vec4f(0.004, 0.006, 0.01, 1.); }
        let t = textureLoad(tiles, vec2i(v.world / 2.0), 0).r;
        let m = v.world - 72.0 * floor(v.world / 72.0); // junction pitch
        var id = 11u; var k = 0.9 + 0.2 * hash(v.world * 4.0);
        let rx = m.x < 12.0; let ry = m.y < 12.0;
        if t == 1u { let s = select(m.x, m.y, ry); if fract(s * 0.6) < 0.5 && s > 1.0 && s < 11.0 { id = 3u; k *= 0.8; } }
        else if t == 0u && rx != ry {
            let s = select(m.x, m.y, ry); let a = select(m.y, m.x, ry);
            if abs(s - 6.0) < 0.09 && fract(a / 4.0) < 0.5 { id = 6u; }
            if (abs(s - 2.05) < 0.05 || abs(s - 9.95) < 0.05) && a > 24.0 - 12.0 && fract(a / 6.0) < 0.6 { id = 1u; }
        }
        else if t == 2u { id = 12u; let e = fract(v.world / 2.0); if e.x < 0.03 || e.y < 0.03 { k *= 0.75; } }
        else if t == 3u { id = 12u; k *= 0.45 + 0.12 * hash(v.world); }
        else if t == 4u { id = 13u; k *= 0.7 + 0.7 * hash(v.world * 3.0); }
        return vec4f(lit(id, v.world, px, 1.0) * k, 1.);
    }
    var id = v.info.x; var k = 1.0; var beam = 1.0;
    if shape == 1u { let d = length(v.uv - 0.5); if d > 0.5 { discard; } k = 1.0 - d * 0.7; }
    if shape == 4u { // roof
        beam = 0.0;
        let e = min(min(v.uv.x, 1. - v.uv.x) * v.col.x, min(v.uv.y, 1. - v.uv.y) * v.col.y);
        k = select(0.8 + 0.12 * hash(v.uv * v.col.xy * 1.5), 1.35, e < 0.35);
        let r = hash(v.col.xy + vec2f(f32(v.info.z)));
        if box(v.uv, vec2f(0.3 + 0.4 * r, 0.35), vec2f(1.4, 1.0) / v.col.xy) { k = 1.5; }
        if box(v.uv, vec2f(0.7, 0.4 + 0.35 * r), vec2f(0.8, 0.8) / v.col.xy) { k = 0.5; }
    }
    if shape == 5u { // wall, with windows. somebody is up late.
        beam = 0.4; k = v.col.z;
        let c = vec2f(v.uv.x * v.col.x / 2.6, v.uv.y * 3.0);
        if box(fract(c), vec2f(0.5), vec2f(0.28, 0.3)) {
            let on = hash(floor(c) + vec2f(f32(v.info.z) * 7.0, 3.0)) < v.col.w;
            if on { return vec4f(vec3f(0.75, 0.42, 0.16) * (0.4 + 0.5 * hash(floor(c) * 3.0)), 1.); }
            k *= 0.25;
        }
    }
    if shape == 2u { // a car, nose at u=1
        let p = v.uv * 2.0 - 1.0; let a = abs(p); let b = v.info.z;
        let cr = max(a - vec2f(0.86, 0.72), vec2f(0.)) / vec2f(0.14, 0.28);
        if length(cr) > 1.0 { discard; }
        k = 1.05 - 0.25 * a.y;
        var cab = vec2f(-0.65, 0.35);                                  // hatch, sedan
        if b == 1u { cab = vec2f(-0.55, 0.35); } if b == 2u { cab = vec2f(-0.6, 0.15); }
        if b == 3u { cab = vec2f(-0.95, 0.65); } if b == 4u { cab = vec2f(-0.15, 0.5); }
        if p.x > cab.x && p.x < cab.y && a.y < 0.8 {
            let roof = p.x > cab.x + select(0.2, 0.05, b >= 3u) && p.x < cab.y - 0.28 && a.y < 0.64;
            if roof { k = 1.25; } else { id = 0u; k = 1.4; }
        }
        if b == 4u && p.x < -0.2 && p.x > -0.92 && a.y < 0.74 { k = 0.4; }
        if b == 2u && a.y < 0.12 && p.x > 0.2 { k = 0.7; }
        if p.x > 0.9 && a.y > 0.45 { if v.col.x > 0.5 { return vec4f(1.6, 1.5, 1.2, 1.); } id = 3u; }
        if p.x < -0.92 && a.y > 0.45 { return vec4f(lit(4u, v.lp, px, 1.0) + vec3f(0.6 * v.col.y + 0.12 * v.col.x, 0., 0.), 1.); }
        if v.col.z > 0.5 && abs(p.x) < 0.35 && a.y < 0.74 { id = select(0u, 3u, a.y < 0.3); k = 1.2; }
    }
    return vec4f(lit(id, v.lp, px, beam) * k, 1.0);
}

// headlight cones, additive, into their own little buffer
@fragment fn beam(v: V) -> @location(0) vec4f {
    let x = v.uv.x; let y = abs(v.uv.y - 0.5) * 2.0;
    let spread = 0.12 + 0.88 * x;
    let e = 1.0 - smoothstep(spread * 0.55, spread, y);
    return vec4f(e * 0.55 * pow(1.0 - x, 1.5) * smoothstep(0.0, 0.05, x), 0., 0., 1.);
}
