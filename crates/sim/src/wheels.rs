//! Cars: one set of physics for everybody, driven by whoever has the wheel.
use crate::{eyes::Body, geom::*, map::*, spectrum::Paint, *};
use std::collections::VecDeque;

pub struct Car {
    pub pos: V2, pub vel: V2, pub heading: f32,
    pub body: Body, pub paint: Paint, pub plate: u32,
    /// who the paperwork says
    pub owner: usize,
    pub spot: Option<usize>, pub driver: Option<usize>,
    pub way: VecDeque<Way>, pub dest_spot: Option<usize>,
    /// smashed window and a hotwired ignition, courtesy of this event
    pub hot: Option<EventId>,
    pub police: bool,
    pub stuck: u32,
    pub throttle: f32, pub steer: f32, pub slide: bool,
    pub flee: bool,
    /// headlights off. good for crime, bad for pedestrians
    pub dark: bool,
    /// pulled over until this tick
    pub hold: u64,
    pub dents: u32,
    /// people killed with it since anybody last washed it
    pub bodies: u32,
    /// the events those came from, for when somebody reads the plate
    pub blood: Vec<EventId>,
}

impl World {
    pub(crate) fn enter(&mut self, who: usize, car: usize) {
        if let Some(s) = self.cars[car].spot.take() { self.map.spots[s].car = None; }
        self.cars[car].driver = Some(who);
        self.cars[car].stuck = 0;
        self.people[who].act = Act::Drive(car);
        self.people[who].pos = self.cars[car].pos;
    }
    /// Driver steps out onto something they can stand on.
    pub(crate) fn leave(&mut self, car: usize) {
        let c = &mut self.cars[car];
        c.throttle = 0.0;
        c.steer = 0.0;
        c.way.clear();
        let Some(who) = c.driver.take() else { return };
        let (pos, side) = (c.pos, V2::from_angle(c.heading).right() * 2.0);
        self.people[who].pos = if !self.map.solid(pos + side) { pos + side } else if !self.map.solid(pos - side) { pos - side } else { pos };
        self.people[who].act = Act::Walk;
        if let Some(s) = self.cars[car].dest_spot.take() { if self.cars[car].spot.is_none() { self.map.spots[s].car = None; } }
    }
    pub(crate) fn send(&mut self, car: usize, spot: usize) {
        if let Some(old) = self.cars[car].dest_spot.replace(spot) { self.map.spots[old].car = None; }
        self.map.spots[spot].car = Some(car);
        self.cars[car].way = self.map.route(self.cars[car].pos, V2::from_angle(self.cars[car].heading), spot);
    }

    pub(crate) fn steal(&mut self, who: usize, car: usize) {
        let pos = self.cars[car].pos;
        let (paint, body) = (self.cars[car].paint.name(), self.cars[car].body.name());
        let (thief, owner) = (self.people[who].name.clone(), self.people[self.cars[car].owner].name.clone());
        let victim = self.cars[car].driver;
        let cause = self.people[who].why_late;
        let e = if let Some(v) = victim {
            self.leave(car);
            let vn = self.people[v].name.clone();
            let e = self.note(Note::Theft, pos, cause, format!("{thief} drags {vn} out of a {paint} {body}"));
            let truth = eyes::Sighting { colour: Some(self.cars[car].paint), body: Some(self.cars[car].body), plate: Some(self.cars[car].plate), pos, dir: V2::from_angle(self.cars[car].heading), lamp: spectrum::Lamp::Day, rays: 0 };
            self.calls.push(Call { who: v, at: self.tick + 100, saw: truth, cause: e, owner: true });
            let p = &mut self.people[v];
            p.why_late = Some(e);
            p.grudges.push(heart::Grudge { who: heart::Foe::Person(who), heat: 0.35, cause: e }); // saw the face, up close
            if p.car == Some(car) { p.car = None; p.left_car = None; }
            if self.people[v].act != Act::Player { self.people[v].act = Act::Walk; }
            e
        } else {
            self.note(Note::Theft, pos, cause, format!("{thief} smashes a window and takes {owner}'s {paint} {body}"))
        };
        let owner = self.cars[car].owner;
        if self.people[owner].car == Some(car) { self.people[owner].robbed = Some((self.cars[car].paint, self.cars[car].plate, e)); }
        self.cars[car].hot = Some(e);
        self.cars[car].hold = 0;
        self.enter(who, car);
        self.noise(pos, 45.0, car, e);
    }

    fn park(&mut self, car: usize) {
        let Some(s) = self.cars[car].dest_spot else { return };
        let Some(who) = self.cars[car].driver else { return };
        let c = &mut self.cars[car];
        c.spot = Some(s);
        c.dest_spot = None;
        c.pos = self.map.spots[s].pos;
        c.heading = DIRS[self.map.spots[s].dir].angle();
        c.vel = V2::default();
        self.leave(car);
        if self.cars[car].owner == who { self.people[who].left_car = Some(s); }
        else if let (Some(e), None) = (self.cars[car].hot, self.people[who].stash) {
            // a stolen car reaches the body shop and stops being evidence
            let old = self.cars[car].paint;
            let new = *self.rng.pick(spectrum::CAR_PAINTS);
            self.next_plate += 1 + self.rng.below(40) as u32;
            let c = &mut self.cars[car];
            c.paint = new;
            c.plate = self.next_plate;
            c.owner = who;
            c.hot = None;
            c.flee = false;
            let (pos, body) = (c.pos, c.body.name());
            let shop = &self.map.buildings[self.people[who].dest].name;
            let s2 = format!("{shop} turns a {} {body} into a {} {body} with papers in {}'s name", old.name(), new.name(), self.people[who].name);
            self.note(Note::Money, pos, Some(e), s2);
            let p = &mut self.people[who];
            p.cash += 150.0;
            p.car = Some(car);
            p.left_car = Some(s);
        }
    }

    pub(crate) fn drive(&mut self, input: Input) {
        let list = self.moving.clone();
        for &c in &list {
            let Some(who) = self.cars[c].driver else { continue };
            if Some(who) == self.player {
                let car = &mut self.cars[c];
                // a spun car takes a moment to restart
                car.throttle = if car.hold > self.tick { 0.0 } else { -input.y };
                car.steer = input.x;
                car.dark ^= input.lights;
                car.slide = input.brake;
            } else if !self.cars[c].police {
                self.commute(c);
            }
        }
        for &c in &list { self.physics(c); }
        // a player abandoning a rolling car
        for c in 0..self.cars.len() {
            if self.cars[c].driver.is_none() && self.cars[c].spot.is_none() && self.cars[c].vel.len() > 0.05 { self.physics(c); }
        }
        self.crashes();
    }

    fn commute(&mut self, c: usize) {
        if self.cars[c].flee {
            let chased = self.units.iter().any(|u| matches!(u.duty, law::Duty::Chase { car, .. } if car == c));
            if !chased { self.cars[c].flee = false; }
            else if self.cars[c].way.len() <= 2 {
                // no parallel parking during a police chase
                let s = self.rng.below(self.map.spots.len());
                if self.map.spots[s].car.is_none() { self.send(c, s); }
            }
        }
        if self.cars[c].way.is_empty() { self.park(c); return; }
        if self.cars[c].hold > self.tick { self.brake(c); return; }
        let cap = if self.cars[c].flee { 17.0 } else { 11.0 };
        self.follow_way(c, cap, !self.cars[c].flee);
        let car = &self.cars[c];
        if car.way.len() == 1 && car.pos.dist(car.way[0].pos) < 2.2 { self.park(c); }
    }
    pub(crate) fn brake(&mut self, c: usize) {
        let car = &mut self.cars[c];
        car.throttle = -(car.vel.dot(V2::from_angle(car.heading)) * 0.5).clamp(0.0, 1.0);
        car.steer = 0.0;
    }

    /// Head for the next waypoint without murdering anyone who can be avoided.
    pub(crate) fn follow_way(&mut self, c: usize, cap: f32, polite: bool) {
        let car = &self.cars[c];
        let h = V2::from_angle(car.heading);
        let v = car.vel.dot(h);
        let last = car.way.len() == 1;
        let Some(&w) = car.way.front() else { return };
        let to = w.pos - car.pos;
        if !last && (to.len() < 3.0 || to.len() < 8.0 && to.dot(h) < 0.0) { self.cars[c].way.pop_front(); return; }
        let mut want = if last { 3.5 } else { cap };
        // slow for the corner after this waypoint
        if let Some(n) = car.way.get(1) {
            let bend = wrap((n.pos - w.pos).angle() - to.angle()).abs();
            if bend > 0.3 { want = want.min(5.0 + to.len() * 0.5); }
        }
        if wrap(to.angle() - car.heading).abs() > 0.5 { want = want.min(5.0); }
        if polite {
            if let Some(dir) = w.light {
                if !green(self.tick, dir) && to.len() < 4.0 + v * v / 9.0 { want = if to.len() < 5.0 { 0.0 } else { want.min(3.0) }; }
            }
            let reach = 6.5 + v * 1.1;
            let blocked = |p: V2, wide: f32| { let r = p - car.pos; let a = r.dot(h); a > 0.5 && a < reach && r.cross(h).abs() < wide };
            let mut stop = false;
            self.car_grid.near(car.pos, reach, |o| {
                let other = &self.cars[o];
                if o != c && other.spot.is_none() && blocked(other.pos, 1.7) { stop = true; }
            });
            // after four seconds of staring at a bumper, go around. physics will understand.
            if stop && car.stuck < 80 { want = 0.0; }
            let aim = to.norm();
            self.foot_grid.near(car.pos, reach, |p| {
                let r = self.people[p].pos - car.pos;
                let ahead = r.dot(aim) > 0.0 && r.dot(aim) < reach && r.cross(aim).abs() < 1.7;
                if self.people[p].act != Act::Dead && (ahead || blocked(self.people[p].pos, 1.6)) && car.stuck < 160 { want = 0.0; }
            });
        }
        let waiting = want == 0.0 && w.light.is_none_or(|d| green(self.tick, d));
        let car = &mut self.cars[c];
        if waiting && v < 0.5 { car.stuck += 1 } else if v > 3.0 { car.stuck = 0 }
        car.steer = (wrap(to.angle() - car.heading) * 2.2).clamp(-1.0, 1.0);
        car.throttle = ((want - v) * 0.7).clamp(-1.0, 1.0);
    }

    fn physics(&mut self, c: usize) {
        let car = &mut self.cars[c];
        let (.., top, acc) = car.body.spec();
        let (top, acc) = if car.police { (36.0, 10.0) } else { (top, acc) };
        let h = V2::from_angle(car.heading);
        let (mut f, mut s) = (car.vel.dot(h), car.vel.dot(h.right()));
        let braking = car.throttle * f < 0.0;
        f += car.throttle * if braking { 16.0 } else { acc * (1.0 - (f.abs() / top).min(1.0)) } * DT;
        if car.driver.is_none() { f *= 0.95; }
        f *= 0.998;
        f = f.max(-8.0);
        // the back end only lets go if you ask it to
        s *= if car.slide { 0.97 } else { 0.72 };
        if car.slide { f *= 0.985; }
        let turn = car.steer * (f / 5.0).clamp(-1.0, 1.0) * if car.slide { 3.0 } else { 2.3 / (1.0 + f.abs() * 0.035) };
        car.heading = wrap(car.heading + turn * DT);
        car.vel = h * f + h.right() * s;
        car.pos += car.vel * DT;
        let (hl, ..) = car.body.spec();
        for k in [-0.55, 0.55] {
            let p = car.pos + V2::from_angle(car.heading) * (hl * k);
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let d = v2(dx, dy);
                if self.map.solid(p + d) {
                    let edge = p + d;
                    let g = |v: f32, s: f32| if s > 0.0 { v - (v / TILE).floor() * TILE } else { (v / TILE).ceil() * TILE - v };
                    let depth = if dx != 0.0 { g(edge.x, dx) } else { g(edge.y, dy) };
                    car.pos += d * -depth.min(1.0);
                    let into = car.vel.dot(d);
                    if into > 0.0 {
                        if into > 5.0 { car.dents += 1; }
                        car.vel += d * (-into * 1.25);
                        car.vel = car.vel * 0.96;
                    }
                }
            }
        }
        if let Some(who) = car.driver { self.people[who].pos = car.pos; self.people[who].facing = car.heading; }
    }

    fn crashes(&mut self) {
        let rough: Vec<usize> = self.moving.iter().copied().filter(|&c| {
            let car = &self.cars[c];
            car.flee || car.driver == self.player && car.driver.is_some()
                || self.units.iter().any(|u| u.car == c && matches!(u.duty, Duty::Chase { .. }))
        }).collect();
        for c in rough {
            let mut near = vec![];
            self.car_grid.near(self.cars[c].pos, 8.0, |o| if o != c { near.push(o) });
            for o in near {
                for a in [-0.5, 0.5] { for b in [-0.5, 0.5] {
                    let pa = self.cars[c].pos + V2::from_angle(self.cars[c].heading) * (self.cars[c].body.spec().0 * a);
                    let pb = self.cars[o].pos + V2::from_angle(self.cars[o].heading) * (self.cars[o].body.spec().0 * b);
                    let d = pb - pa;
                    let gap = 1.9 - d.len();
                    if gap <= 0.0 { continue; }
                    let n = if d.len() > 0.01 { d.norm() } else { v2(1.0, 0.0) };
                    let parked = self.cars[o].driver.is_none();
                    let share = if parked { 0.15 } else { 0.5 };
                    self.cars[c].pos += n * (-gap * (1.0 - share));
                    self.cars[o].pos += n * (gap * share);
                    let hit = (self.cars[c].vel - self.cars[o].vel).dot(n);
                    if hit > 0.0 {
                        self.cars[c].vel += n * (-hit * 0.6);
                        self.cars[o].vel += n * (hit * 0.5);
                        if hit > 4.0 { self.cars[c].dents += 1; self.cars[o].dents += 1; }
                    }
                } }
            }
        }
        for k in 0..self.moving.len() {
            let c = self.moving[k];
            let car = &self.cars[c];
            let v = car.vel.len();
            if v < 3.5 { continue; }
            let h = V2::from_angle(car.heading);
            let (hl, hw, ..) = car.body.spec();
            let mut hit = vec![];
            self.foot_grid.near(car.pos, 4.0, |p| {
                let r = self.people[p].pos - car.pos;
                // the front of the car hits you. you hit the side of the car.
                let m = car.vel.norm();
                let struck = r.dot(m) > hl * 0.5 || r.cross(h).signum() != 0.0 && m.cross(h).abs() > 0.4;
                if struck && r.dot(h).abs() < hl + 0.2 && r.cross(h).abs() < hw + 0.05 && self.people[p].outside() && self.people[p].act != Act::Dead { hit.push(p); }
            });
            for p in hit { self.hurt(p, v, c); self.cars[c].vel = self.cars[c].vel * 0.85; }
        }
    }
}
