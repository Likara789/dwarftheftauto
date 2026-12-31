//! Drains a `&World` into a pile of quads. Takes nothing, gives nothing back.
use sim::{Note, World, eyes::*, geom::*, law::wording, life::Act, map::*, spectrum::*};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad { pub p: [f32; 8], pub lit: [f32; 4], pub col: [f32; 4], pub info: [u32; 4] }

const SOLID: u32 = 0; const DISC: u32 = 1; const CAR: u32 = 2; const GLYPH: u32 = 3;
const ROOF: u32 = 4; const WALL: u32 = 5; const GROUND: u32 = 7; const GLOW: u32 = 8; const FLAT: u32 = 9;

/// Positions from the previous tick, so 20 Hz looks like more than 20 Hz.
#[derive(Default, Clone)]
pub struct Ghost { pub cars: Vec<(V2, f32)>, pub people: Vec<V2> }
impl Ghost {
    pub fn of(w: &World) -> Ghost {
        Ghost { cars: w.cars.iter().map(|c| (c.pos, c.heading)).collect(), people: w.people.iter().map(|p| p.pos).collect() }
    }
}
/// Metres from the road to the lens. Decides how far buildings lean, and what puddles can see.
pub const LENS: f32 = 60.0;
fn lift(i: usize) -> f32 { 1.1 + 0.05 * ((i * 7) % 4) as f32 }
pub fn tall(i: usize) -> f32 { LENS * (1.0 - 1.0 / lift(i)) }
pub fn wall_of(k: Kind) -> Paint { if k == Kind::Home { Paint::Brick } else { Paint::Concrete } }
/// Share of windows with somebody still up.
pub fn late(w: &World) -> f32 { if w.sun() > 0.5 { 0.0 } else { let h = w.hour(); if h > 17.0 && h < 23.0 { 0.5 } else { 0.12 } } }
fn lerp(a: V2, b: V2, t: f32) -> V2 { if a.dist(b) > 6.0 { b } else { a + (b - a) * t } }

pub struct Look { pub cam: V2, pub zoom: f32, pub screen: V2, pub alpha: f32, pub eye: Option<usize>, pub help: bool, pub speed: u32 }
#[derive(Default)]
pub struct Frame { pub quads: Vec<Quad>, pub beams: Vec<Quad> }

impl Frame {
    fn quad(&mut self, c: [V2; 4], paint: u32, shape: u32, arg: u32, col: [f32; 4], space: u32) {
        self.quads.push(Quad { p: [c[0].x, c[0].y, c[1].x, c[1].y, c[2].x, c[2].y, c[3].x, c[3].y], lit: [0.0; 4], col, info: [paint, shape, arg, space] });
    }
    fn rect(&mut self, c: V2, h: V2, a: f32, paint: Paint, shape: u32, arg: u32, col: [f32; 4]) {
        self.quad(corners(c, h, a), paint as u32, shape, arg, col, 0);
    }
    fn ui(&mut self, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
        self.quad([v2(x, y), v2(x + w, y), v2(x + w, y + h), v2(x, y + h)], 0, FLAT, 0, col, 1);
    }
    fn text(&mut self, x: f32, y: f32, px: f32, s: &str, col: [f32; 4]) {
        for (pass, col) in [(px / 8.0, [0.0, 0.0, 0.0, 0.8]), (0.0, col)] {
            for (i, b) in s.bytes().enumerate() {
                if b <= 32 || b > 126 { continue; }
                let (x, y) = (x + i as f32 * px + pass, y + pass);
                self.quad([v2(x, y), v2(x + px, y), v2(x + px, y + px), v2(x, y + px)], 0, GLYPH, b as u32, col, 1);
            }
        }
    }
}
fn corners(c: V2, h: V2, a: f32) -> [V2; 4] {
    let (f, r) = (V2::from_angle(a) * h.x, V2::from_angle(a).right() * h.y);
    [c - f - r, c + f - r, c + f + r, c - f + r]
}
fn lamp_rgb(l: Lamp) -> [f32; 3] {
    match l { Lamp::Lps => [1.0, 0.5, 0.02], Lamp::Hps => [1.0, 0.62, 0.22], _ => [0.8, 0.9, 1.0] }
}
/// What a brain thinks it saw, back to something a monitor can show.
pub fn percept_rgb(p: &Percept) -> [f32; 3] {
    let f = |t: f32| if t > 0.2069 { t.powi(3) } else { (t - 16.0 / 116.0) / 7.787 };
    let fy = (p.l + 16.0) / 116.0;
    let (x, y, z) = (f(fy + p.a / 500.0) * 0.9505, f(fy), f(fy - p.b / 200.0) * 1.089);
    [3.2406 * x - 1.5372 * y - 0.4986 * z, -0.9689 * x + 1.8758 * y + 0.0415 * z, 0.0557 * x - 0.2040 * y + 1.0570 * z].map(|v| v.clamp(0.0, 1.0))
}

pub fn drain(w: &World, old: &Ghost, k: &Look) -> Frame {
    let mut f = Frame::default();
    let half = k.screen * (0.5 / k.zoom);
    let vis = |p: V2, m: f32| (p.x - k.cam.x).abs() < half.x + m && (p.y - k.cam.y).abs() < half.y + m;
    let (sun, night) = (w.sun(), w.night());
    f.quad([k.cam - half, k.cam + v2(half.x, -half.y), k.cam + half, k.cam + v2(-half.x, half.y)], 0, GROUND, 0, [1.0; 4], 0);

    // building shadows follow the sun around, more or less
    if sun > 0.05 {
        let s = v2(-(w.hour() - 12.5) * 1.1, 3.0);
        for b in &w.map.buildings {
            if b.kind == Kind::Park { continue; }
            let c = v2(b.x as f32 * TILE + b.w as f32, b.y as f32 * TILE + b.h as f32);
            if vis(c, 25.0) { f.rect(c + s, v2(b.w as f32, b.h as f32), 0.0, Paint::Black, FLAT, 0, [0.0, 0.0, 0.0, 0.45 * sun]); }
        }
    }
    for (i, p) in w.people.iter().enumerate() {
        if p.act == Act::Dead && vis(p.pos, 2.0) {
            f.rect(p.pos, v2(0.9, 0.7), i as f32, Paint::Red, DISC, 0, [0.4; 4]);
            f.rect(p.pos, v2(0.75, 0.25), i as f32, p.shirt, SOLID, 0, [1.0; 4]);
            f.rect(p.pos + V2::from_angle(i as f32) * 0.85, v2(0.2, 0.2), 0.0, p.skin, DISC, 0, [1.0; 4]);
        }
    }
    for (i, c) in w.cars.iter().enumerate() {
        let (p0, h0) = old.cars.get(i).copied().unwrap_or((c.pos, c.heading));
        let pos = lerp(p0, c.pos, k.alpha);
        if !vis(pos, 30.0) { continue; }
        let a = h0 + wrap(c.heading - h0) * k.alpha;
        let (hl, hw, ..) = c.body.spec();
        let on = night && c.driver.is_some() && !c.dark;
        f.rect(pos + v2(0.15, 0.25), v2(hl, hw), a, Paint::Black, FLAT, 0, [0.0, 0.0, 0.0, 0.4]);
        let braking = c.driver.is_some() && (c.throttle < -0.1 || c.vel.len() < 0.3);
        f.rect(pos, v2(hl, hw), a, c.paint, CAR, c.body as u32, [on as u8 as f32, braking as u8 as f32, c.police as u8 as f32, 1.0]);
        if on {
            let d = V2::from_angle(a);
            let q = corners(pos + d * (hl + 12.0), v2(12.0, 7.5), a);
            f.beams.push(Quad { p: [q[0].x, q[0].y, q[1].x, q[1].y, q[2].x, q[2].y, q[3].x, q[3].y], lit: [0.0; 4], col: [1.0; 4], info: [0, 0, 0, 0] });
        }
        let hunting = w.units.iter().any(|u| u.car == i && matches!(u.duty, sim::law::Duty::Chase { .. }));
        if hunting {
            let blink = w.tick / 4 % 2 == 0;
            for (side, col, lit) in [(0.45, [0.1, 0.2, 1.0], blink), (-0.45, [1.0, 0.05, 0.05], !blink)] {
                let p = pos + V2::from_angle(a).right() * side;
                f.rect(p, v2(0.2, 0.3), a, Paint::Black, FLAT, 0, [col[0], col[1], col[2], 1.0]);
                if lit { f.rect(p, v2(9.0, 9.0), 0.0, Paint::Black, GLOW, 0, [col[0], col[1], col[2], 0.55]); }
            }
        }
    }
    for (i, p) in w.people.iter().enumerate() {
        if !p.outside() || p.act == Act::Dead { continue; }
        let pos = lerp(old.people.get(i).copied().unwrap_or(p.pos), p.pos, k.alpha);
        if !vis(pos, 2.0) { continue; }
        f.rect(pos + v2(0.08, 0.14), v2(0.24, 0.42), p.facing, Paint::Black, FLAT, 0, [0.0, 0.0, 0.0, 0.35]);
        let stride = (w.tick as f32 * 0.5 + i as f32).sin() * 0.16;
        for s in [-1.0f32, 1.0] { f.rect(pos + V2::from_angle(p.facing) * (stride * s) + V2::from_angle(p.facing).right() * (0.14 * s), v2(0.16, 0.08), p.facing, Paint::Black, SOLID, 0, [1.0; 4]); }
        f.rect(pos, v2(0.2, 0.42), p.facing, p.shirt, DISC, 0, [1.0; 4]);
        f.rect(pos + V2::from_angle(p.facing) * 0.05, v2(0.19, 0.19), p.facing, p.skin, DISC, 0, [1.0; 4]);
        if Some(i) == w.player { f.rect(pos, v2(0.95, 0.95), 0.0, Paint::Black, GLOW, 0, [0.3, 1.0, 0.5, 0.35]); }
    }
    // whoever is turning round to look at something, you get to see that they are
    for l in &w.looks {
        let p = l.window.unwrap_or(w.people[l.who].pos);
        if vis(p, 2.0) { f.rect(p + v2(0.0, -1.3), v2(0.1, 0.35), 0.0, Paint::Black, FLAT, 0, [1.0, 0.75, 0.1, 1.0]); f.rect(p + v2(0.0, -0.75), v2(0.1, 0.1), 0.0, Paint::Black, FLAT, 0, [1.0, 0.75, 0.1, 1.0]); }
    }
    // somebody has something to say to somebody
    for p in &w.people {
        if matches!(p.act, Act::Confront(_)) && vis(p.pos, 2.0) { f.rect(p.pos + v2(0.0, -1.3), v2(0.12, 0.4), 0.0, Paint::Black, FLAT, 0, [1.0, 0.15, 0.1, 1.0]); f.rect(p.pos + v2(0.0, -0.7), v2(0.12, 0.12), 0.0, Paint::Black, FLAT, 0, [1.0, 0.15, 0.1, 1.0]); }
    }
    if let Some(e) = k.eye {
        let v = w.viewer(e);
        for s in [-0.5, 0.5] {
            let d = V2::from_angle(v.facing + v.fov * s);
            let (t, _) = w.map.cast(v.pos, d, 40.0);
            f.rect(v.pos + d * (t * 0.5), v2(t * 0.5, 0.06), d.angle(), Paint::Black, FLAT, 0, [0.4, 1.0, 0.9, 0.35]);
        }
    }

    // buildings lean away from the camera, as is tradition
    let mut order: Vec<usize> = (0..w.map.buildings.len()).filter(|&i| w.map.buildings[i].kind != Kind::Park).collect();
    let mid = |i: usize| { let b = &w.map.buildings[i]; v2(b.x as f32 * TILE + b.w as f32, b.y as f32 * TILE + b.h as f32) };
    order.retain(|&i| vis(mid(i), 20.0));
    order.sort_by(|&a, &b| mid(b).dist(k.cam).total_cmp(&mid(a).dist(k.cam)));
    let late = late(w);
    for i in order {
        let b = &w.map.buildings[i];
        let late = if w.firms[i].as_ref().is_some_and(|f| f.closed) { 0.0 } else { late };
        let (x0, y0) = (b.x as f32 * TILE, b.y as f32 * TILE);
        let (x1, y1) = (x0 + b.w as f32 * TILE, y0 + b.h as f32 * TILE);
        let g = [v2(x0, y0), v2(x1, y0), v2(x1, y1), v2(x0, y1)];
        let lift = lift(i);
        let r = g.map(|p| k.cam + (p - k.cam) * lift);
        let out = [v2(0.0, -1.5), v2(1.5, 0.0), v2(0.0, 1.5), v2(-1.5, 0.0)];
        for s in 0..4 {
            let (a, c) = (g[s], g[(s + 1) % 4]);
            if (k.cam - a).dot(out[s]) <= 0.0 { continue; }
            let wall = wall_of(b.kind);
            f.quad([r[s], r[(s + 1) % 4], c, a], wall as u32, WALL, (i * 4 + s) as u32, [a.dist(c), 0.0, [0.7, 0.85, 1.0, 0.6][s], late], 0);
            let (la, lc) = (a + out[s], c + out[s]);
            f.quads.last_mut().unwrap().lit = [la.x, la.y, lc.x, lc.y];
        }
        f.quad(r, b.roof as u32, ROOF, i as u32, [b.w as f32 * TILE, b.h as f32 * TILE, 0.0, 1.0], 0);
        if b.kind == Kind::Park || !matches!(b.kind, Kind::Bar | Kind::Diner | Kind::Shop | Kind::Police | Kind::ChopShop) { continue; }
        let s = match b.kind { Kind::Police => "POLICE", Kind::ChopShop => "AUTO BODY", Kind::Bar => "BAR", Kind::Diner => "DINER", _ => "SHOP" };
        let c = k.cam + (b.door - k.cam) * 1.0;
        let at = (c - k.cam) * k.zoom + k.screen * 0.5;
        let shut = w.firms[i].as_ref().is_some_and(|f| f.closed);
        let s = if shut { "CLOSED" } else { s };
        f.text(at.x - s.len() as f32 * 4.0, at.y - 22.0, 8.0, s, if shut { [0.4, 0.4, 0.42, 0.9] } else if b.kind == Kind::Police { [0.4, 0.6, 1.0, 1.0] } else { [1.0, 0.5, 0.6, 0.9] });
    }
    for l in &w.map.lamps {
        if !vis(l.pos, 10.0) { continue; }
        let c = lamp_rgb(l.lamp);
        let p = k.cam + (l.pos - k.cam) * 1.06;
        f.rect(p, v2(0.3, 0.3), 0.0, Paint::Tar, DISC, 0, [1.0; 4]);
        if night {
            f.rect(p, v2(0.22, 0.22), 0.0, Paint::Black, FLAT, 0, [c[0] * 1.5, c[1] * 1.5, c[2] * 1.5, 1.0]);
            f.rect(p, v2(3.2, 3.2), 0.0, Paint::Black, GLOW, 0, [c[0], c[1], c[2], 0.4]);
        }
    }
    for x in 0..NODES { for y in 0..NODES {
        let c = node_pos((x, y));
        if !vis(c, 12.0) { continue; }
        for d in 0..4 {
            let col = if green(w.tick, d) { [0.1, 1.0, 0.4, 1.0] } else { [1.0, 0.12, 0.08, 1.0] };
            f.rect(c - DIRS[d] * 7.2 + DIRS[d].right() * 5.6, v2(0.28, 0.28), 0.0, Paint::Black, FLAT, 0, col);
        }
    } }
    // rain, seen from above, falls away from you
    let mut r = sim::rng::Rng::new(w.tick);
    for _ in 0..(w.rain() * 260.0) as u32 {
        let p = v2(r.f() * k.screen.x, r.f() * k.screen.y);
        let d = (p - k.screen * 0.5) * -0.045;
        let n = d.norm().right() * 0.6;
        f.quad([p - n, p + d - n, p + d + n, p + n], 0, FLAT, 0, [0.6, 0.7, 0.8, 0.22], 1);
    }
    hud(w, k, &mut f);
    f
}

fn hud(w: &World, k: &Look, f: &mut Frame) {
    let (sw, sh) = (k.screen.x, k.screen.y);
    let dim = [0.62, 0.64, 0.66, 1.0];
    let bright = [0.95, 0.95, 0.9, 1.0];
    f.text(16.0, 16.0, 16.0, &World::clock(w.tick), bright);
    let news = 1.0 - (-w.dread / w.people.len() as f32 * 40.0).exp();
    let mood = match news { n if n < 0.12 => "", n if n < 0.35 => "people are uneasy", n if n < 0.65 => "people are scared", n if n < 0.9 => "people are staying in", _ => "the streets belong to you, congratulations" };
    f.text(200.0 + 32.0, 22.0, 8.0, mood, [1.0, 0.6, 0.5, 1.0]);
    if k.speed > 1 { f.text(16.0, 38.0, 8.0, &format!("x{}", k.speed), dim); }
    if let Some(me) = w.player {
        let p = &w.people[me];
        let l = w.light_at(p.pos);
        let lamp = ALL_LAMPS[(0..LAMPS).max_by(|&a, &b| l[a].total_cmp(&l[b])).unwrap()];
        let mut y = 44.0;
        match p.act {
            Act::Drive(c) => {
                let c = &w.cars[c];
                let q = perceive(c.paint, &l, Eyes::Normal);
                let rgb = percept_rgb(&q);
                f.ui(16.0, y, 26.0, 26.0, [rgb[0], rgb[1], rgb[2], 1.0]);
                f.text(50.0, y, 12.0, &format!("looks {}", q.word().name()), bright);
                f.text(50.0, y + 17.0, 8.0, &format!("{} {}, under {}", c.paint.name(), c.body.name(), lamp.name()), dim);
                f.text(16.0, y + 34.0, 8.0, &format!("{:3.0} km/h", c.vel.len() * 3.6), dim);
                y += 54.0;
            }
            Act::Jail => { f.text(sw * 0.5 - 96.0, sh * 0.4, 32.0, "BUSTED", [1.0, 0.3, 0.25, 1.0]); }
            Act::Hospital => { f.text(sw * 0.5 - 144.0, sh * 0.4, 32.0, "FLATTENED", [1.0, 0.3, 0.25, 1.0]); }
            _ => { f.text(16.0, y, 8.0, &format!("under {}", lamp.name()), dim); y += 18.0; }
        }
        // what they are looking for, in their words
        let open: Vec<_> = w.cases.iter().rev().filter(|c| !c.closed && w.blame(c.cause).iter().any(|&e| w.events[e as usize].what.starts_with("You "))).take(4).collect();
        if !open.is_empty() { f.text(16.0, y, 8.0, "POLICE ARE LOOKING FOR", [1.0, 0.5, 0.4, 1.0]); y += 14.0; }
        for c in open { f.text(16.0, y, 12.0, &wording(&c.colours, c.body, c.plate), [1.0, 0.75, 0.6, 1.0]); y += 17.0; }
    }
    // the paper trail
    let recent: Vec<_> = w.events.iter().rev().filter(|e| e.kind != Note::Work && w.tick - e.tick < 2400).take(7).collect();
    for (i, e) in recent.iter().enumerate() {
        let col = match e.kind {
            Note::Theft | Note::Death | Note::Hurt => [1.0, 0.55, 0.45, 1.0], Note::Innocent => [1.0, 0.85, 0.3, 1.0],
            Note::Police | Note::Arrest => [0.5, 0.7, 1.0, 1.0], Note::Witness | Note::Report => [0.6, 0.95, 0.85, 1.0], _ => dim,
        };
        let max = ((sw - 32.0) / 8.0) as usize;
        let s: String = e.what.chars().take(max).collect();
        f.ui(12.0, sh - 23.0 - i as f32 * 13.0, s.len() as f32 * 8.0 + 8.0, 13.0, [0.0, 0.0, 0.0, 0.6]);
        f.text(16.0, sh - 20.0 - i as f32 * 13.0, 8.0, &s, col);
    }
    if let Some(e) = k.eye { eye(w, k, f, e); }
    if k.help {
        for (i, s) in ["WASD move/drive   F take car / get out", "SPACE handbrake   SHIFT run   L headlights", "TAB borrow someone's eyes   Q give them back", "V full lamp adaptation   T fast forward", "wheel zoom   P pause   H hide this"].iter().enumerate() {
            f.text(sw - 16.0 - s.len() as f32 * 8.0, 18.0 + i as f32 * 14.0, 8.0, s, dim);
        }
    }
}

/// First person view through a stranger's face. One pixel tall, stretched out of pity.
fn eye(w: &World, k: &Look, f: &mut Frame, who: usize) {
    let v = w.viewer(who);
    let strip = w.retina(&v);
    let (pw, ph) = (512.0, 120.0);
    let (x, y) = (k.screen.x - pw - 16.0, k.screen.y - ph - 40.0);
    f.ui(x - 2.0, y - 2.0, pw + 4.0, ph + 4.0, [0.4, 1.0, 0.9, 0.5]);
    let s = w.sun();
    f.ui(x, y, pw, ph * 0.5, [0.01 + 0.3 * s, 0.012 + 0.5 * s, 0.02 + 0.8 * s, 1.0]);
    f.ui(x, y + ph * 0.5, pw, ph * 0.5, [0.02, 0.02, 0.02, 1.0]);
    let cw = pw / strip.len() as f32;
    for (i, r) in strip.iter().enumerate() {
        let tall = match r.seen { Seen::Nothing => continue, Seen::Wall => 9.0, Seen::Car { .. } => 1.5, Seen::Person(_) => 1.75 };
        let scale = ph * 0.9 / r.dist.max(1.0);
        let (top, bot) = ((ph * 0.5 - (tall - 1.6) * scale).max(0.0), (ph * 0.5 + 1.6 * scale).min(ph));
        let c = percept_rgb(&r.percept);
        let dark = if r.light.iter().sum::<f32>() < 0.01 { 0.25 } else { 1.0 };
        f.ui(x + i as f32 * cw, y + top, cw + 0.5, bot - top, [c[0] * dark, c[1] * dark, c[2] * dark, 1.0]);
    }
    let p = &w.people[who];
    let odd = match p.eyes { Eyes::Normal => "", Eyes::Deuteranope => ", no green cones", Eyes::Protanope => ", no red cones" };
    let drunk = if p.drunk > 0.3 { ", drunk" } else { "" };
    f.text(x, y - 14.0, 8.0, &format!("{}{odd}{drunk}", p.name), [0.6, 1.0, 0.95, 1.0]);
    let mid = strip.iter().filter_map(|r| if let Seen::Car { id, .. } = r.seen { Some(id) } else { None }).fold(std::collections::BTreeMap::new(), |mut m, c| { *m.entry(c).or_insert(0) += 1; m });
    let mine = w.player.and_then(|p| w.people[p].driving());
    if let Some((&c, _)) = mid.iter().max_by_key(|(c, n)| (Some(**c) == mine, **n)) {
        if let Some(s) = w.describe(&v, &strip, c) { f.text(x, y + ph + 6.0, 8.0, &format!("\"{}\"", wording(s.colour.as_slice(), s.body, s.plate)), [0.6, 1.0, 0.95, 1.0]); }
    }
}
