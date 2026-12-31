//! Eyes. A 2D world has a 1D retina: a strip of rays, each one carrying light
//! from a lamp, off some paint, into a cone cell. This is all a witness ever gets.
use crate::{geom::*, map::*, spectrum::*, World};

pub const RAYS: usize = 128;
pub const RANGE: f32 = 70.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen { Nothing, Wall, Car { id: usize, plate_side: bool }, Person(usize) }

#[derive(Clone, Copy, Debug)]
pub struct Ray { pub dist: f32, pub seen: Seen, pub paint: Paint, pub light: Light, pub percept: Percept }

#[derive(Clone, Copy, Debug)]
pub struct Viewer { pub pos: V2, pub facing: f32, pub fov: f32, pub eyes: Eyes, pub drunk: f32, pub skip_person: usize, pub skip_car: Option<usize> }

/// What survives the trip from retina to mouth. Never contains the car's identity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sighting {
    pub colour: Option<Paint>,
    pub body: Option<Body>,
    pub plate: Option<u32>,
    pub pos: V2,
    pub dir: V2,
    pub lamp: Lamp,
    pub rays: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Body { Hatch, Sedan, Sports, Van, Pickup }
impl Body {
    pub const ALL: [Body; 5] = [Body::Hatch, Body::Sedan, Body::Sports, Body::Van, Body::Pickup];
    pub fn name(self) -> &'static str { ["hatchback", "sedan", "sports car", "van", "pickup"][self as usize] }
    /// half length, half width, top speed, acceleration
    pub fn spec(self) -> (f32, f32, f32, f32) {
        [(1.9, 0.85, 27.0, 6.0), (2.3, 0.9, 30.0, 6.5), (2.2, 0.95, 42.0, 11.0), (2.6, 1.05, 24.0, 4.5), (2.7, 1.0, 27.0, 5.5)][self as usize]
    }
}

/// ray vs oriented box; returns distance and whether it hit a bumper
pub fn ray_box(o: V2, d: V2, pos: V2, heading: V2, hl: f32, hw: f32) -> Option<(f32, bool)> {
    let r = o - pos;
    let (ox, oy) = (r.dot(heading), r.dot(heading.right()));
    let (dx, dy) = (d.dot(heading), d.dot(heading.right()));
    let slab = |o: f32, d: f32, h: f32| {
        let d = if d.abs() < 1e-6 { 1e-6 } else { d };
        let (a, b) = ((-h - o) / d, (h - o) / d);
        (a.min(b), a.max(b))
    };
    let (ax, bx) = slab(ox, dx, hl);
    let (ay, by) = slab(oy, dy, hw);
    let (near, far) = (ax.max(ay), bx.min(by));
    (near > 0.0 && near < far).then_some((near, ax > ay))
}

impl World {
    pub fn sun(&self) -> f32 {
        let h = self.hour();
        let s = |a: f32, b: f32| { let t = ((h - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        s(5.5, 7.5) * (1.0 - s(18.0, 20.0))
    }
    pub fn night(&self) -> bool { self.sun() < 0.25 }

    /// Every photon source that reaches `p`, by lamp type.
    pub fn light_at(&self, p: V2) -> Light {
        let sun = self.sun();
        let mut l = [0.0; LAMPS];
        l[Lamp::Day as usize] = sun;
        l[Lamp::Moon as usize] = 0.002;
        if self.night() {
            let b = self.map.lightmap[idx(p)];
            l[Lamp::Lps as usize] = b[0];
            l[Lamp::Hps as usize] = b[1];
            l[Lamp::Led as usize] = b[2];
            for &c in &self.moving {
                let c = &self.cars[c];
                if c.dark { continue; }
                let r = p - c.pos;
                let (d, h) = (r.len(), V2::from_angle(c.heading));
                if d > 3.0 && d < 26.0 && r.dot(h) > 0.9 * d && self.map.clear(c.pos, p) {
                    l[Lamp::Halogen as usize] += 0.5 * (1.0 - d / 26.0).powi(2);
                }
            }
        }
        l
    }

    pub fn viewer(&self, who: usize) -> Viewer {
        let p = &self.people[who];
        Viewer { pos: p.pos, facing: p.facing, fov: 1.95, eyes: p.eyes, drunk: p.drunk, skip_person: who, skip_car: p.driving() }
    }

    pub fn retina(&self, v: &Viewer) -> Vec<Ray> { self.look(v, true) }
    /// `all` false skips lighting anything that is not a car. Nobody files a report about a wall.
    pub(crate) fn look(&self, v: &Viewer, all: bool) -> Vec<Ray> {
        let mut cars = vec![];
        let front = V2::from_angle(v.facing);
        self.car_grid.near(v.pos, RANGE + 3.0, |c| {
            let r = self.cars[c].pos - v.pos;
            if Some(c) != v.skip_car && r.len() < RANGE + 3.0 && (v.fov > 3.0 || r.dot(front) > -3.0) { cars.push(c) }
        });
        let mut folk = vec![];
        self.foot_grid.near(v.pos, 35.0, |p| if p != v.skip_person { folk.push(p) });
        (0..RAYS).map(|i| {
            let a = v.facing + v.fov * ((i as f32 + 0.5) / RAYS as f32 - 0.5);
            let d = V2::from_angle(a);
            let (mut dist, wall) = self.map.cast(v.pos, d, RANGE);
            let mut seen = if wall.is_some() { Seen::Wall } else { Seen::Nothing };
            let mut paint = match wall { Some(_) => Paint::Concrete, None => Paint::Black };
            for &c in &cars {
                let car = &self.cars[c];
                let (hl, hw, ..) = car.body.spec();
                let r = car.pos - v.pos;
                if r.cross(d).abs() > 3.0 || r.dot(d) < -3.0 { continue; }
                if let Some((t, bumper)) = ray_box(v.pos, d, car.pos, V2::from_angle(car.heading), hl, hw) {
                    if t < dist { dist = t; seen = Seen::Car { id: c, plate_side: bumper }; paint = car.paint; }
                }
            }
            for &p in &folk {
                let r = self.people[p].pos - v.pos;
                let along = r.dot(d);
                if along > 0.2 && along < dist && r.cross(d).abs() < 0.3 { dist = along; seen = Seen::Person(p); paint = self.people[p].shirt; }
            }
            // sample the light a hair in front of the surface, not inside the wall
            if !all && !matches!(seen, Seen::Car { .. }) {
                return Ray { dist, seen, paint, light: [0.0; LAMPS], percept: Percept { l: 0.0, a: 0.0, b: 0.0 } };
            }
            let light = self.light_at(v.pos + d * (dist - 0.15).max(0.0));
            Ray { dist, seen, paint, light, percept: perceive(paint, &light, v.eyes) }
        }).collect()
    }

    /// Boil a retina down to what this person would say about the car they were staring at.
    pub fn describe(&self, v: &Viewer, strip: &[Ray], car: usize) -> Option<Sighting> {
        let hits: Vec<&Ray> = strip.iter().filter(|r| matches!(r.seen, Seen::Car { id, .. } if id == car)).collect();
        if hits.len() < 2 { return None; }
        let n = hits.len() as f32;
        let sum = hits.iter().fold(Percept { l: 0.0, a: 0.0, b: 0.0 }, |s, r| Percept { l: s.l + r.percept.l / n, a: s.a + r.percept.a / n, b: s.b + r.percept.b / n });
        let mut light = [0.0; LAMPS];
        for r in &hits { for k in 0..LAMPS { light[k] += r.light[k] / n; } }
        let bright: f32 = light.iter().sum();
        let lamp = ALL_LAMPS[(0..LAMPS).max_by(|&a, &b| light[a].total_cmp(&light[b])).unwrap()];
        let blur = 1.0 + 2.0 * v.drunk;
        let near = hits.iter().map(|r| r.dist).fold(f32::MAX, f32::min);
        let plate_rays = hits.iter().filter(|r| matches!(r.seen, Seen::Car { plate_side: true, .. })).count();
        let c = &self.cars[car];
        Some(Sighting {
            colour: (bright > 0.006 && n >= 2.0 * blur).then(|| sum.word()),
            body: (bright > 0.0015 && n >= 5.0 * blur).then_some(c.body),
            plate: (bright > 0.05 && plate_rays >= 5 && near * blur < 16.0).then_some(c.plate),
            pos: c.pos,
            dir: V2::from_angle(c.heading),
            lamp,
            rays: hits.len(),
        })
    }
}
