//! Streets, buildings, lamps, parking, and how to get between them.
use crate::{geom::*, rng::Rng, spectrum::{Lamp, Paint}};
use std::{cmp::Reverse, collections::{BinaryHeap, VecDeque}};

pub const TILE: f32 = 2.0;
pub const BLOCKS: usize = 6;
pub const NODES: usize = BLOCKS + 1;
pub const PITCH: usize = 36;
pub const ROAD: usize = 6;
pub const N: usize = BLOCKS * PITCH + ROAD;
pub const SIZE: f32 = N as f32 * TILE;
pub const LANE: f32 = 2.0;
const CURB: f32 = 5.0;
pub const DIRS: [V2; 4] = [v2(1.0, 0.0), v2(0.0, 1.0), v2(-1.0, 0.0), v2(0.0, -1.0)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tile { Road, Crossing, Walk, Yard, Grass, Building }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Home, Office, Factory, Shop, Diner, Bar, Police, ChopShop, Park }

pub struct Building {
    pub kind: Kind,
    pub name: String,
    pub x: usize, pub y: usize, pub w: usize, pub h: usize,
    pub door: V2,
    pub roof: Paint,
    /// walking field: for each tile, which neighbour gets you closer to the door
    field: Vec<u8>,
}
pub struct Spot { pub pos: V2, pub node: (usize, usize), pub dir: usize, pub car: Option<usize> }
pub struct StreetLamp { pub pos: V2, pub lamp: Lamp }
#[derive(Clone, Copy, Debug)]
pub struct Way { pub pos: V2, /** stop line for traffic heading this way */ pub light: Option<usize> }

pub struct Map {
    pub tiles: Vec<Tile>,
    pub buildings: Vec<Building>,
    pub spots: Vec<Spot>,
    pub lamps: Vec<StreetLamp>,
    /// baked [LPS, HPS, LED] per tile, shadows included
    pub lightmap: Vec<[f32; 3]>,
}

pub fn node_pos(n: (usize, usize)) -> V2 {
    let c = |i: usize| (i * PITCH) as f32 * TILE + ROAD as f32 * TILE * 0.5;
    v2(c(n.0), c(n.1))
}
fn step(n: (usize, usize), d: usize) -> Option<(usize, usize)> {
    let x = n.0 as i32 + DIRS[d].x as i32;
    let y = n.1 as i32 + DIRS[d].y as i32;
    (x >= 0 && y >= 0 && x < NODES as i32 && y < NODES as i32).then_some((x as usize, y as usize))
}
pub fn idx(p: V2) -> usize {
    let c = |v: f32| ((v / TILE) as i32).clamp(0, N as i32 - 1) as usize;
    c(p.y) * N + c(p.x)
}
pub fn centre(i: usize) -> V2 {
    v2((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) * TILE
}
const NEIGH: [(i32, i32); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];

/// Green for traffic heading along `dir`? 12s each way, 2s of everybody hesitating.
pub fn green(tick: u64, dir: usize) -> bool {
    let t = tick % 560;
    if dir % 2 == 0 { t < 240 } else { (280..520).contains(&t) }
}

impl Map {
    pub fn new(rng: &mut Rng) -> Map {
        let mut tiles = vec![Tile::Yard; N * N];
        for y in 0..N {
            for x in 0..N {
                let (lx, ly) = (x % PITCH, y % PITCH);
                let (rx, ry) = (lx < ROAD, ly < ROAD);
                let edge = |v: usize| v == ROAD || v == PITCH - 1;
                tiles[y * N + x] = if rx && ry { Tile::Road }
                    else if rx && edge(ly) || ry && edge(lx) { Tile::Crossing }
                    else if rx || ry { Tile::Road }
                    else if edge(lx) || edge(ly) { Tile::Walk }
                    else { Tile::Yard };
            }
        }
        let mut m = Map { tiles, buildings: vec![], spots: vec![], lamps: vec![], lightmap: vec![] };
        let mut lots = vec![];
        for by in 0..BLOCKS { for bx in 0..BLOCKS { for q in 0..4 { lots.push((bx, by, q % 2, q / 2)); } } }
        for i in (1..lots.len()).rev() { lots.swap(i, rng.below(i + 1)); }
        const STREET: [&str; 12] = ["Mill", "Harrow", "Cope", "Lantern", "Dock", "Quarry", "Vine", "Gallows", "Tern", "Ash", "Pewter", "Low"];
        for (i, (bx, by, qx, qy)) in lots.into_iter().enumerate() {
            let kind = match i {
                0 => Kind::Police, 1 => Kind::ChopShop, 2..=9 => Kind::Bar, 10..=17 => Kind::Diner,
                18..=29 => Kind::Shop, 30..=45 => Kind::Office, 46..=57 => Kind::Factory, 58..=67 => Kind::Park,
                _ => Kind::Home,
            };
            let ox = bx * PITCH + ROAD + 1 + qx * 14;
            let oy = by * PITCH + ROAD + 1 + qy * 14;
            let (w, h) = if kind == Kind::Park { (13, 13) } else { (9 + rng.below(4), 9 + rng.below(4)) };
            // hug the street, leave an alley in the middle of the block
            let x = if qx == 0 { ox } else { ox + 14 - w };
            let y = if qy == 0 { oy } else { oy + 14 - h };
            for ty in y..y + h { for tx in x..x + w {
                m.tiles[ty * N + tx] = if kind == Kind::Park { Tile::Grass } else { Tile::Building };
            } }
            let along = 2 + rng.below(5);
            let door = if rng.chance(0.5) {
                ((x + along) as f32, if qy == 0 { y as f32 - 1.0 } else { (y + h) as f32 })
            } else {
                (if qx == 0 { x as f32 - 1.0 } else { (x + w) as f32 }, (y + along) as f32)
            };
            let door = v2(door.0 + 0.5, door.1 + 0.5) * TILE;
            let st = *rng.pick(&STREET);
            let name = match kind {
                Kind::Home => format!("{} {st} St", 1 + rng.below(98)),
                Kind::Office => format!("{st} Insurance"), Kind::Factory => format!("{st} Works"),
                Kind::Shop => format!("{st} Grocery"), Kind::Diner => format!("{st} Diner"),
                Kind::Bar => format!("The {st} Arms"), Kind::Police => "the precinct".into(),
                Kind::ChopShop => format!("{st} Auto Body"), Kind::Park => format!("{st} Green"),
            };
            let roof = match kind {
                Kind::Home => *rng.pick(&[Paint::Brick, Paint::Brick, Paint::Tar]),
                Kind::Factory | Kind::ChopShop => Paint::Tin,
                Kind::Police => Paint::Blue, Kind::Bar => Paint::Brown, _ => Paint::Tar,
            };
            m.buildings.push(Building { kind, name, x, y, w, h, door, roof, field: vec![] });
        }
        for i in 0..m.buildings.len() {
            let f = m.flow(idx(m.buildings[i].door));
            m.buildings[i].field = f;
        }
        for y in 0..NODES { for x in 0..NODES { for dir in 0..4 {
            if step((x, y), dir).is_none() { continue; }
            let (d, a) = (DIRS[dir], node_pos((x, y)));
            for k in 0..8 {
                m.spots.push(Spot { pos: a + d * (15.0 + 6.0 * k as f32) + d.right() * CURB, node: (x, y), dir, car: None });
            }
            for k in 0..3 {
                let pos = a + d * (12.0 + 24.0 * k as f32) + d.right() * 7.0;
                // money lives in the east. so do white LEDs.
                let e = pos.x / SIZE + rng.range(-0.08, 0.08);
                let lamp = if e < 0.42 { Lamp::Lps } else if e < 0.72 { Lamp::Hps } else { Lamp::Led };
                if !rng.chance(0.08) && pos.x > 0.0 && pos.y > 0.0 && pos.x < SIZE && pos.y < SIZE { m.lamps.push(StreetLamp { pos, lamp }); }
            }
        } } }
        m.bake();
        m
    }

    fn bake(&mut self) {
        let mut lm = vec![[0.0; 3]; N * N];
        for l in &self.lamps {
            let ch = l.lamp as usize - Lamp::Lps as usize;
            let (cx, cy) = ((l.pos.x / TILE) as i32, (l.pos.y / TILE) as i32);
            for y in (cy - 12).max(0)..(cy + 13).min(N as i32) { for x in (cx - 12).max(0)..(cx + 13).min(N as i32) {
                let i = y as usize * N + x as usize;
                let p = centre(i);
                let d = p.dist(l.pos);
                // roofs sit under the lamp's cutoff shade and only get spill
                let k = if self.tiles[i] == Tile::Building { 0.12 } else if self.clear(l.pos, p) { 1.0 } else { 0.0 };
                lm[i][ch] += k * 0.45 * 216.0 / (d * d + 36.0).powf(1.5) * (1.0 - d / 25.0).max(0.0);
            } }
        }
        self.lightmap = lm;
    }

    pub fn solid(&self, p: V2) -> bool {
        p.x < 0.0 || p.y < 0.0 || p.x >= SIZE || p.y >= SIZE || self.tiles[idx(p)] == Tile::Building
    }
    /// Distance along `d` (unit) until a wall, capped at `max`. Returns the building tile hit.
    pub fn cast(&self, o: V2, d: V2, max: f32) -> (f32, Option<usize>) {
        let (mut x, mut y) = ((o.x / TILE).floor() as i32, (o.y / TILE).floor() as i32);
        let axis = |o: f32, d: f32, c: i32| {
            if d.abs() < 1e-9 { return (0, f32::INFINITY, f32::INFINITY); }
            let edge = (c + (d > 0.0) as i32) as f32 * TILE;
            (d.signum() as i32, (edge - o) / d, TILE / d.abs())
        };
        let (sx, mut tx, dx) = axis(o.x, d.x, x);
        let (sy, mut ty, dy) = axis(o.y, d.y, y);
        loop {
            let t;
            if tx < ty { t = tx; tx += dx; x += sx } else { t = ty; ty += dy; y += sy }
            if t >= max || x < 0 || y < 0 || x >= N as i32 || y >= N as i32 { return (t.min(max), None); }
            let i = y as usize * N + x as usize;
            if self.tiles[i] == Tile::Building { return (t, Some(i)); }
        }
    }
    pub fn clear(&self, a: V2, b: V2) -> bool {
        let d = a.dist(b);
        d < 0.01 || self.cast(a, (b - a).norm(), d).1.is_none()
    }

    fn cost(&self, i: usize) -> Option<u32> {
        Some(match self.tiles[i] { Tile::Building => return None, Tile::Road => 50, Tile::Crossing => 14, Tile::Walk => 10, _ => 13 })
    }
    fn neighbours(&self, i: usize) -> impl Iterator<Item = (u8, usize, u32)> + '_ {
        let (x, y) = ((i % N) as i32, (i / N) as i32);
        NEIGH.iter().enumerate().filter_map(move |(k, (dx, dy))| {
            let at = |x: i32, y: i32| (x >= 0 && y >= 0 && x < N as i32 && y < N as i32).then(|| y as usize * N + x as usize);
            let j = at(x + dx, y + dy)?;
            let c = self.cost(j)?;
            if k >= 4 { self.cost(at(x + dx, y)?)?; self.cost(at(x, y + dy)?)?; }
            Some((k as u8, j, if k >= 4 { c * 14 / 10 } else { c }))
        })
    }
    fn flow(&self, goal: usize) -> Vec<u8> {
        let mut dist = vec![u32::MAX; N * N];
        let mut dir = vec![255u8; N * N];
        let mut q = BinaryHeap::from([Reverse((0u32, goal))]);
        dist[goal] = 0;
        while let Some(Reverse((d, i))) = q.pop() {
            if d > dist[i] { continue; }
            for (k, j, c) in self.neighbours(i) {
                if d + c < dist[j] {
                    dist[j] = d + c;
                    dir[j] = if k < 4 { (k + 2) % 4 } else { 4 + (k - 4 + 2) % 4 };
                    q.push(Reverse((d + c, j)));
                }
            }
        }
        dir
    }
    /// Next tile on the way to a building's door. None = there.
    pub fn toward(&self, b: usize, from: V2) -> Option<V2> {
        let i = idx(from);
        let k = self.buildings[b].field[i];
        if k == 255 { return None; }
        let (dx, dy) = NEIGH[k as usize];
        Some(centre((i as i32 + dy * N as i32 + dx) as usize))
    }
    /// One-off footpath to anywhere (a car, usually). Stored reversed; pop from the end.
    pub fn footpath(&self, a: V2, b: V2) -> Vec<V2> {
        let (s, g) = (idx(a), idx(b));
        let h = |i: usize| (centre(i).dist(centre(g)) / TILE * 10.0) as u32;
        let mut best = std::collections::BTreeMap::from([(s, (0u32, s))]);
        let mut q = BinaryHeap::from([Reverse((h(s), 0u32, s))]);
        while let Some(Reverse((_, d, i))) = q.pop() {
            if i == g { break; }
            if d > best[&i].0 { continue; }
            for (_, j, c) in self.neighbours(i) {
                let nd = d + c;
                if best.get(&j).is_none_or(|b| nd < b.0) {
                    best.insert(j, (nd, i));
                    q.push(Reverse((nd + h(j), nd, j)));
                }
            }
        }
        let mut out = vec![b];
        let mut i = g;
        while let Some(&(_, p)) = best.get(&i) {
            if p == i { break; }
            i = p;
            out.push(centre(i));
        }
        out
    }

    pub fn free_spot(&self, near: V2) -> Option<usize> {
        (0..self.spots.len()).filter(|&i| self.spots[i].car.is_none())
            .min_by(|&a, &b| self.spots[a].pos.dist(near).total_cmp(&self.spots[b].pos.dist(near)))
    }

    /// Which way traffic at `p` is going, and the junction it reaches next.
    fn locate(&self, p: V2, heading: V2) -> (usize, (usize, usize)) {
        let g = |v: f32| (v - ROAD as f32) / (PITCH as f32 * TILE);
        let (fx, fy) = (g(p.x), g(p.y));
        let top = NODES as f32 - 1.0;
        let on_vertical = (fx - fx.round()).abs() < (fy - fy.round()).abs();
        let (f, fixed, sign) = if on_vertical { (fy, fx, heading.y) } else { (fx, fy, heading.x) };
        let f = f.clamp(0.02, top - 0.02);
        let next = if sign >= 0.0 { f.ceil() } else { f.floor() } as usize;
        let fixed = fixed.round().clamp(0.0, top) as usize;
        let dir = on_vertical as usize + if sign >= 0.0 { 0 } else { 2 };
        (dir, if on_vertical { (fixed, next) } else { (next, fixed) })
    }

    /// Drive from `p` to a parking spot, in lane, on the correct side, like a citizen.
    pub fn route(&self, p: V2, heading: V2, spot: usize) -> VecDeque<Way> {
        let s = &self.spots[spot];
        let (d0, n0) = self.locate(p, heading);
        let mut out = VecDeque::new();
        let sd = DIRS[s.dir];
        let finish = |out: &mut VecDeque<Way>| {
            out.push_back(Way { pos: s.pos - sd * 8.0 - sd.right() * (CURB - LANE), light: None });
            out.push_back(Way { pos: s.pos, light: None });
        };
        if d0 == s.dir && step(s.node, s.dir) == Some(n0) && (s.pos - p).dot(sd) > 14.0 {
            finish(&mut out);
            return out;
        }
        // breadth-first over (junction, direction of travel); no U-turns
        let key = |n: (usize, usize), d: usize| (n.1 * NODES + n.0) * 4 + d;
        let mut from = vec![usize::MAX; NODES * NODES * 4];
        let start = key(n0, d0);
        from[start] = start;
        let mut q = VecDeque::from([(n0, d0)]);
        let mut end = start;
        while let Some((n, d)) = q.pop_front() {
            if n == s.node && s.dir != (d + 2) % 4 { end = key(n, d); break; }
            for d2 in [d, (d + 1) % 4, (d + 3) % 4] {
                if let Some(m) = step(n, d2) {
                    if from[key(m, d2)] == usize::MAX { from[key(m, d2)] = key(n, d); q.push_back((m, d2)); }
                }
            }
        }
        let mut dirs = vec![s.dir];
        let mut k = end;
        loop { dirs.push(k % 4); if from[k] == k { break; } k = from[k]; }
        dirs.reverse();
        let mut n = n0;
        for w in dirs.windows(2) {
            let (a, b) = (DIRS[w[0]], DIRS[w[1]]);
            let c = node_pos(n);
            out.push_back(Way { pos: c - a * 11.0 + a.right() * LANE, light: Some(w[0]) });
            if w[0] != w[1] { out.push_back(Way { pos: c + a.right() * LANE + b.right() * LANE, light: None }); }
            out.push_back(Way { pos: c + b * 9.0 + b.right() * LANE, light: None });
            if let Some(m) = step(n, w[1]) { n = m; }
        }
        finish(&mut out);
        out
    }
}
