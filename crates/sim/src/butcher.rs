//! A very bad person. Sees `&World`, presses buttons, nothing else.
use crate::{Input, World, geom::*, life::Act};

#[derive(Default)]
pub struct Butcher { path: Vec<V2>, prey: Option<usize>, think: u64, jam: u32, back: u32, turn: f32 }

impl Butcher {
    pub fn play(&mut self, w: &World) -> Input {
        let Some(me) = w.player else { return Input::default() };
        let p = &w.people[me];
        match p.act {
            Act::Player => self.walk(w, p.pos),
            Act::Drive(c) => self.hunt(w, me, c),
            _ => { *self = Self::default(); Input::default() }
        }
    }

    /// Find some wheels. Anyone's.
    fn walk(&mut self, w: &World, pos: V2) -> Input {
        self.prey = None;
        let near = (0..w.cars.len()).filter(|&c| !w.cars[c].police && w.cars[c].vel.len() < 4.0)
            .min_by(|&a, &b| w.cars[a].pos.dist(pos).total_cmp(&w.cars[b].pos.dist(pos)));
        let Some(c) = near else { return Input::default() };
        if w.cars[c].pos.dist(pos) < 3.8 { return Input { act: w.tick % 5 == 0, ..Default::default() }; }
        if w.tick >= self.think { self.path = w.map.footpath(pos, w.cars[c].pos); self.think = w.tick + 60; }
        let d = self.next(pos, 0.6) - pos;
        Input { x: d.x, y: d.y, sprint: true, ..Default::default() }
    }

    fn next(&mut self, pos: V2, r: f32) -> V2 {
        while self.path.len() > 1 && self.path.last().unwrap().dist(pos) < r { self.path.pop(); }
        self.path.last().copied().unwrap_or(pos)
    }

    fn hunt(&mut self, w: &World, me: usize, c: usize) -> Input {
        let car = &w.cars[c];
        let h = V2::from_angle(car.heading);
        let v = car.vel.dot(h);
        if self.back > 0 {
            self.back -= 1;
            return Input { x: self.turn, y: 1.0, ..Default::default() };
        }
        if v.abs() < 1.0 && car.hold <= w.tick { self.jam += 1 } else { self.jam = 0 }
        if self.jam > 25 { self.jam = 0; self.back = 35; self.turn = -self.turn.signum(); }
        let alive = |i: usize| i != me && w.people[i].outside() && w.people[i].act != Act::Dead;
        if w.tick >= self.think || self.prey.is_none_or(|i| !alive(i)) {
            // close, visible and roughly ahead beats close
            let score = |i: usize| {
                let r = w.people[i].pos - car.pos;
                let turn = wrap(r.angle() - car.heading).abs();
                r.len() + turn * 14.0 + if w.map.clear(car.pos, w.people[i].pos) { 0.0 } else { 60.0 }
            };
            self.prey = (0..w.people.len()).filter(|&i| alive(i)).min_by(|&a, &b| score(a).total_cmp(&score(b)));
            self.path.clear();
            if let Some(i) = self.prey { if !w.map.clear(car.pos, w.people[i].pos) { self.path = w.map.footpath(car.pos, w.people[i].pos); } }
            self.think = w.tick + 40;
        }
        let Some(i) = self.prey else { return Input::default() };
        let q = &w.people[i];
        let straight = w.map.clear(car.pos, q.pos);
        let aim = if straight { q.pos } else { self.next(car.pos, 7.0) };
        let r = aim - car.pos;
        let turn = wrap(r.angle() - car.heading);
        // too close to turn into: back off and take a run-up
        if r.len() < 9.0 && turn.abs() > 0.9 && v.abs() < 5.0 { self.back = 40; self.turn = -turn.signum(); }
        let want = if turn.abs() > 0.7 { 6.0 } else if straight { 40.0 } else { 14.0 };
        if self.turn == 0.0 { self.turn = 1.0; }
        Input { x: (turn * 2.5).clamp(-1.0, 1.0), y: if v < want { -1.0 } else { 0.6 }, ..Default::default() }
    }
}
