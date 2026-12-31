//! The city. No window, no GPU, no wall clock. It does not know it is being watched.
//! One tick is one game second and 1/20 of a real one.
pub mod butcher;
pub mod eyes;
pub mod geom;
pub mod grid;
pub mod heart;
pub mod law;
pub mod life;
pub mod map;
pub mod rng;
pub mod spectrum;
pub mod weather;
pub mod wheels;
mod birth;

use geom::*;
use grid::Grid;
use law::*;
use life::*;
use map::Map;
use rng::Rng;
use wheels::*;

pub const DT: f32 = 0.05;
pub const HOUR: u64 = 3600;
pub const DAY: u64 = 24 * HOUR;

pub type EventId = u32;
/// Everything that matters gets written down, with what caused it.
pub struct Event { pub tick: u64, pub what: String, pub cause: Option<EventId>, pub pos: V2, pub kind: Note }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Note { Theft, Witness, Report, Police, Innocent, Arrest, Work, Money, Hurt, Death, Life }

/// The only way in from outside. The player is one more idiot with a steering wheel.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Input { pub x: f32, pub y: f32, pub brake: bool, pub sprint: bool, pub act: bool, pub lights: bool }

pub struct World {
    pub seed: u64,
    pub tick: u64,
    pub rng: Rng,
    pub map: Map,
    pub people: Vec<Person>,
    pub cars: Vec<Car>,
    pub units: Vec<Unit>,
    pub cases: Vec<Case>,
    pub events: Vec<Event>,
    pub player: Option<usize>,
    pub vacancies: Vec<Job>,
    /// by building
    pub firms: Vec<Option<heart::Firm>>,
    /// recent violence, fading
    pub dread: f32,
    /// cars with somebody in them, rebuilt every tick
    pub moving: Vec<usize>,
    pub car_grid: Grid,
    pub foot_grid: Grid,
    pub looks: Vec<Look>,
    pub calls: Vec<Call>,
    next_plate: u32,
}

impl World {
    pub fn hour(&self) -> f32 { (self.tick % DAY) as f32 / HOUR as f32 }
    pub fn clock(tick: u64) -> String {
        format!("day {:>2} {:02}:{:02}", tick / DAY + 1, tick % DAY / HOUR, tick % HOUR / 60)
    }
    pub fn note(&mut self, kind: Note, pos: V2, cause: Option<EventId>, mut what: String) -> EventId {
        if self.player.is_some() && what.contains("You") {
            for (a, b) in [("You smashes", "You smash"), ("and takes", "and take"), ("You drags", "You drag"), ("You is", "You are"), ("You's", "your"), ("their own", "your own"), (" You", " you")] { what = what.replace(a, b); }
        }
        self.events.push(Event { tick: self.tick, what, cause, pos, kind });
        self.events.len() as EventId - 1
    }
    /// Follow the blame back to where it started.
    pub fn blame(&self, mut e: EventId) -> Vec<EventId> {
        let mut out = vec![e];
        while let Some(c) = self.events[e as usize].cause { out.push(c); e = c; }
        out.reverse();
        out
    }

    pub fn step(&mut self, input: Input) {
        self.tick += 1;
        self.regrid();
        self.live();
        self.drive(input);
        self.walk_player(input);
        self.witness();
        self.police();
    }

    fn regrid(&mut self) {
        self.moving.clear();
        self.car_grid.clear();
        self.foot_grid.clear();
        for (i, c) in self.cars.iter().enumerate() {
            self.car_grid.put(c.pos, i);
            if c.driver.is_some() { self.moving.push(i); }
        }
        for (i, p) in self.people.iter().enumerate() {
            if p.outside() { self.foot_grid.put(p.pos, i); }
        }
    }

    /// Fingerprint of everything that moves. Two runs disagreeing means somebody cheated.
    pub fn hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        let mut eat = |v: u64| h = (h ^ v).wrapping_mul(0x100_0000_01b3);
        eat(self.tick);
        eat(self.rng.clone().next());
        for p in &self.people { eat(p.pos.x.to_bits() as u64); eat(p.pos.y.to_bits() as u64); eat(p.cash.to_bits() as u64); }
        for c in &self.cars { eat(c.pos.x.to_bits() as u64); eat(c.pos.y.to_bits() as u64); eat(c.paint as u64); }
        for e in &self.events { eat(e.tick); for b in e.what.bytes() { eat(b as u64); } }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_seed_same_misery() {
        let run = |seed| { let mut w = World::new(seed, false); for _ in 0..DAY / 2 { w.step(Input::default()); } w.hash() };
        let [a, b, c] = std::thread::scope(|s| [7, 7, 8].map(|n| s.spawn(move || run(n))).map(|t| t.join().unwrap()));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
