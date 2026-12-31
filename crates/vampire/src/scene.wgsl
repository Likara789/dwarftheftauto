// Same paint and lamp tables the witnesses use. If the car looks gray, it is because it does.
struct View {
    cam: vec2f, half: vec2f,      // world centre, world half extents
    screen: vec2f, sun: f32, time: f32,
    adapt: f32, exposure: f32, size: f32, late: f32,
    wet: f32, rain: f32, lens: f32, pad: f32,
    shut: array<vec4u, 2>,
};
struct House { rect: vec4f, tall: f32, wall: f32, a: f32, b: f32 };
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> paint: array<array<vec4f, 6>>;
@group(0) @binding(2) var<storage, read> white: array<vec4f, 6>;
@group(0) @binding(3) var lamps: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;
@group(0) @binding(5) var tiles: texture_2d<u32>;
@group(0) @binding(6) var font: texture_2d<f32>;
@group(0) @binding(7) var<storage, read> houses: array<House>;
@group(0) @binding(8) var works: texture_2d_array<f32>;
@group(0) @binding(9) var brush: sampler;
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
fn lit(id: u32, at: vec2f, frag: vec2f, beam: f32) -> vec3f { return lit2(id, id, 0.0, at, frag, beam); }
fn lit2(id: u32, other: u32, share: f32, at: vec2f, frag: vec2f, beam: f32) -> vec3f {
    let l = textureSampleLevel(lamps, samp, at / view.size, 0.0).rgb * (1.0 - smoothstep(0.1, 0.5, view.sun));
    let h = textureLoad(beams, vec2i(frag), 0).r * beam;
    var w = array<f32, 6>(view.sun, 0.002, l.r, l.g, l.b, h);
    var c = vec4f(0.); var n = vec4f(0.);
    for (var i = 0u; i < 6u; i++) { c += mix(paint[id][i], paint[other][i], share) * w[i]; n += white[i] * w[i]; }
    let ref_w = mix(vec3f(n.y), n.xyz, view.adapt) / max(n.y, 1e-5);
    let xyz = c.xyz / max(ref_w, vec3f(0.02)) * vec3f(0.9505, 1.0, 1.089) * view.exposure;
    // rods: a bit of blue-gray nothing so you can find the kerb
    let rod = mix(paint[id][1].w, paint[other][1].w, share) / white[1].w * 0.03 * (1.0 - view.sun);
    return max(mat3x3f(3.2406,-0.9689,0.0557, -1.5372,1.8758,-0.2040, -0.4986,0.0415,1.0570) * xyz, vec3f(0.)) + rod * vec3f(0.55, 0.75, 1.1);
}
fn box(p: vec2f, c: vec2f, h: vec2f) -> bool { let d = abs(p - c); return d.x < h.x && d.y < h.y; }

// Painted surfaces. x = tone, y = how much of the second material shows. `m` is in metres.
const ASPHALT = 0u; const PAVEMENT = 1u; const YARD = 2u; const GRASS = 3u; const BRICK = 4u; const RENDER = 5u; const FELT = 6u; const TIN = 7u;
fn art(layer: u32, m: vec2f) -> vec2f {
    let metres = array(24., 16., 20., 12., 8., 8., 20., 16.)[layer];
    let lod = log2(2048.0 / metres * view.half.x * 2.0 / view.screen.x);
    let t = textureSampleLevel(works, brush, m / metres, layer, max(lod - 0.4, 0.0)).rg;
    return vec2f(t.x * 255.0 / 128.0, t.y);
}
// Same, for the ground: two places on the canvas, swapped by noise, so the repeats do not line up.
// The offset is a whole number of paving slabs.
fn earth(layer: u32, m: vec2f) -> vec2f {
    let pick = smoothstep(0.47, 0.53, noise(m * 0.09 + 40.0));
    return mix(art(layer, m), art(layer, m.yx + vec2f(6.0, 10.0)), pick);
}
fn noise(p: vec2f) -> f32 {
    let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2f(1., 0.)), u.x), mix(hash(i + vec2f(0., 1.)), hash(i + vec2f(1., 1.)), u.x), u.y);
}

// One wall, shared by the houses and by their reflections, so the same person is up late in both.
fn wall(paint_id: u32, side: u32, along: f32, down: f32, at: vec2f, late: f32, frag: vec2f, beam: f32) -> vec3f {
    let c = vec2f(along / 2.6, down * 3.0);
    var k = array(0.7, 0.85, 1.0, 0.6)[side % 4u];
    let red = paint_id == 14u;
    let a = art(select(RENDER, BRICK, red), vec2f(along + f32(side) * 3.1, down * houses[side / 4u].tall));
    if box(fract(c), vec2f(0.5), vec2f(0.28, 0.3)) {
        if hash(floor(c) + vec2f(f32(side) * 7.0, 3.0)) < late { return vec3f(0.75, 0.42, 0.16) * (0.4 + 0.5 * hash(floor(c) * 3.0)); }
        k *= 0.25;
    }
    return lit2(paint_id, select(10u, 12u, red), a.y, at, frag, beam) * k * a.x;
}

// Up out of a puddle. `d` is metres sideways per metre climbed, so the ray parameter is height.
fn trace(o: vec2f, d: vec2f, frag: vec2f) -> vec3f {
    let sun = view.sun;
    let cloud = noise(o * 0.05 + d * 1.5 + view.time * 0.002) * 0.6 + noise(o * 0.13 + d * 4.0) * 0.4;
    let day = mix(mix(vec3f(0.10, 0.17, 0.30), vec3f(0.42, 0.45, 0.48), smoothstep(0.4, 0.75, cloud)), vec3f(0.24, 0.26, 0.29) * (0.7 + 0.6 * cloud), clamp(view.rain * 2.0, 0., 1.));
    var col = mix(vec3f(0.012, 0.010, 0.010) * (0.5 + cloud), day, sun);
    let s = select(vec2f(-1.), vec2f(1.), d >= vec2f(0.));
    let inv = 1.0 / max(abs(d), vec2f(1e-5));
    var cell = floor(o / 2.0);
    var next = abs((cell + max(s, vec2f(0.))) * 2.0 - o) * inv;
    var hit = 1e9;
    for (var i = 0; i < 56; i++) {
        let x = next.x < next.y;
        let z = select(next.y, next.x, x);
        if z > 14.0 { break; }
        if x { cell.x += s.x; next.x += 2.0 * inv.x; } else { cell.y += s.y; next.y += 2.0 * inv.y; }
        if any(cell < vec2f(0.)) || any(cell * 2.0 >= vec2f(view.size)) { break; }
        let n = textureLoad(tiles, vec2i(cell), 0).g;
        if n == 0u { continue; }
        let h = houses[n - 1u];
        if z >= h.tall { continue; }                                  // sailed over the roof
        let p = o + d * z;
        var side = 0u; var along = p.x - h.rect.x; var out = vec2f(0., -1.5);
        if x && s.x < 0. { side = 1u; along = p.y - h.rect.y; out = vec2f(1.5, 0.); }
        else if x { side = 3u; along = h.rect.w - p.y; out = vec2f(-1.5, 0.); }
        else if s.y < 0. { side = 2u; along = h.rect.z - p.x; out = vec2f(0., 1.5); }
        let b = n - 1u;
        let shut = (view.shut[b / 128u][(b / 32u) % 4u] >> (b % 32u)) & 1u;
        col = wall(u32(h.wall), b * 4u + side, along, 1.0 - z / h.tall, p + out, select(view.late, 0.0, shut == 1u), frag, 0.0);
        hit = z;
        break;
    }
    // streetlamps, if no house got in the way first
    let bulb = 3.4;
    if sun < 0.25 && hit > bulb {
        let p = o + d * bulb;
        for (var j = -1; j <= 1; j++) { for (var i = -1; i <= 1; i++) {
            let c = vec2i(floor(p / 2.0)) + vec2i(i, j);
            if any(c < vec2i(0)) || any(vec2f(c) * 2.0 >= vec2f(view.size)) { continue; }
            let l = textureLoad(tiles, c, 0).b;
            if l == 0u { continue; }
            let at = vec2f(c) * 2.0 + select(vec2f(0., 1.), vec2f(1., 0.), l >= 4u);
            let r = length(p - at);
            let kind = array(vec3f(0.), vec3f(1., .5, .02), vec3f(1., .62, .22), vec3f(.8, .9, 1.))[l % 4u];
            col += kind * (3.0 * smoothstep(0.5, 0.25, r) + 0.5 * exp(-r * 1.6));
        } }
    }
    return col;
}

// 0 = road, 1 = water. Water finds the gutters and the broken bits.
fn puddle(p: vec2f, t: u32, gutter: f32) -> f32 {
    if t == 4u || t == 5u || view.wet <= 0.0 { return 0.0; }
    let n = noise(p * 0.16 + 7.0) * 0.6 + noise(p * 0.45) * 0.28 + noise(p * 1.7) * 0.12;
    let edge = 0.78 - 0.20 * view.wet - 0.10 * gutter + select(0.0, 0.05, t == 2u);
    return smoothstep(edge, edge + 0.025, n);
}
fn ground(c: vec3f, p: vec2f, t: u32, gutter: f32, frag: vec2f) -> vec3f {
    let base = c * (1.0 - 0.35 * view.wet * select(1.0, 0.3, t == 4u)); // wet things are darker
    let w = puddle(p, t, gutter);
    if w <= 0.0 { return base; }
    let q = p * 1.3 + view.time * vec2f(0.021, 0.013);
    var tilt = (vec2f(noise(q), noise(q + 31.0)) - 0.5) * 0.05;
    if view.rain > 0.0 { // drops: a ring per cell, each on its own clock
        for (var k = 0; k < 2; k++) {
            let g = p * (1.6 + f32(k) * 0.7) + f32(k) * 11.0; let id = floor(g);
            let clock = view.time * 0.045 + hash(id) * 9.0;
            if hash(id + floor(clock) * 17.0) > view.rain { continue; }
            let r = fract(g) - 0.5 - (vec2f(hash(id + 3.0 + floor(clock)), hash(id + 5.0 + floor(clock))) - 0.5) * 0.4;
            let a = fract(clock); let l = length(r);
            tilt += r / max(l, 0.01) * sin((l - a * 0.4) * 60.0) * smoothstep(0.09, 0.0, abs(l - a * 0.4)) * (1.0 - a) * 0.22;
        }
    }
    // from up here an honest puddle shows you sky and nothing else.
    // so puddles are looked at by somebody shorter, who can see the houses.
    let up = (p - view.cam) / 13.0 + tilt * 1.3;
    let glance = clamp(length(up) * 0.12, 0.0, 0.3);
    // straight down, real water reflects about 2%. nobody ever screenshotted 2%.
    let shine = 0.55 + glance;
    return mix(base, base * 0.35 + trace(p, up, frag) * shine, w);
}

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
        var gutter = 0.0;
        var id = 11u; var other = 0u; var a = earth(ASPHALT, v.world); var k = 1.0;
        let rx = m.x < 12.0; let ry = m.y < 12.0;
        if t == 1u { let s = select(m.x, m.y, ry); if fract(s * 0.6) < 0.5 && s > 1.0 && s < 11.0 { id = 3u; k *= 0.8; } }
        else if t == 0u && rx != ry {
            let s = select(m.x, m.y, ry); let a = select(m.y, m.x, ry);
            gutter = smoothstep(4.0, 5.8, abs(s - 6.0));
            if abs(s - 6.0) < 0.09 && fract(a / 4.0) < 0.5 { id = 6u; }
            if (abs(s - 2.05) < 0.05 || abs(s - 9.95) < 0.05) && a > 24.0 - 12.0 && fract(a / 6.0) < 0.6 { id = 1u; }
        }
        else if t == 2u { id = 12u; other = 13u; a = earth(PAVEMENT, v.world); }
        else if t == 3u { id = 12u; other = 13u; a = earth(YARD, v.world); k *= 0.52; }
        else if t == 4u { id = 13u; other = 10u; a = art(GRASS, v.world); a.y *= smoothstep(0.55, 0.75, noise(v.world * 0.17 + 9.0)); }
        return vec4f(ground(lit2(id, other, a.y, v.world, px, 1.0) * k * a.x, v.world, t, gutter, px), 1.);
    }
    var id = v.info.x; var k = 1.0; var beam = 1.0;
    if shape == 1u { let d = length(v.uv - 0.5); if d > 0.5 { discard; } k = 1.0 - d * 0.7; }
    if shape == 4u { // roof
        beam = 0.0;
        let e = min(min(v.uv.x, 1. - v.uv.x) * v.col.x, min(v.uv.y, 1. - v.uv.y) * v.col.y);
        let a = art(select(FELT, TIN, id == 16u), v.uv * v.col.xy + f32(v.info.z) * 3.7);
        k = select(0.86, 1.3, e < 0.35) * a.x;
        let r = hash(v.col.xy + vec2f(f32(v.info.z)));
        if box(v.uv, vec2f(0.3 + 0.4 * r, 0.35), vec2f(1.4, 1.0) / v.col.xy) { k *= 1.7; }
        if box(v.uv, vec2f(0.7, 0.4 + 0.35 * r), vec2f(0.8, 0.8) / v.col.xy) { k *= 0.55; }
        return vec4f(lit2(id, select(12u, 10u, id == 16u), a.y * 0.7, v.lp, px, 0.0) * k, 1.);
    }
    if shape == 5u { return vec4f(wall(id, v.info.z, v.uv.x * v.col.x, v.uv.y, v.lp, v.col.w, px, 0.4), 1.); }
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
