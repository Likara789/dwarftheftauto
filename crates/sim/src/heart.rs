//! What people do about it. Mostly: stay in, drink, miss work, move away.
//! Almost never: revenge. The rates in here are per person per day and small on purpose.
use crate::{geom::*, life::*, map::Kind, *};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Foe { Unknown, Police, Person(usize) }

#[derive(Clone, Copy, Debug)]
pub struct Grudge { pub who: Foe, /** 1 = you killed my partner. 0.1 = you dented me */ pub heat: f32, pub cause: EventId }

/// A place that needs staff to stay open.
pub struct Firm { pub staff: usize, pub bad_days: u32, pub closed: bool }

impl World {
    /// 0 = whistling, 1 = not opening the door. News scales with how many of us are left to count.
    pub fn fear(&self, i: usize) -> f32 {
        let p = &self.people[i];
        let news = 1.0 - (-self.dread / self.people.len() as f32 * 40.0).exp();
        (news * (0.5 + 0.5 * p.timid) + p.shock).min(1.0)
    }
    pub fn gone(&self, i: usize) -> bool { matches!(self.people[i].act, Act::Dead | Act::Gone) }

    pub(crate) fn blame_on(&mut self, i: usize, who: Foe, heat: f32, cause: EventId) {
        if !self.gone(i) { self.people[i].grudges.push(Grudge { who, heat, cause }); }
    }

    /// Everything that follows from a person stopping.
    pub(crate) fn die(&mut self, i: usize, how: String, cause: Option<EventId>) -> EventId {
        let (name, pos) = (self.people[i].name.clone(), self.people[i].pos);
        let e = self.note(Note::Death, pos, cause, format!("{name} {how}"));
        self.dread += 1.0;
        if Some(i) == self.player {
            // the hospital is very good and asks no questions
            let p = &mut self.people[i];
            p.act = Act::Hospital;
            p.until = self.tick + 300;
            return e;
        }
        let p = &mut self.people[i];
        p.act = Act::Dead;
        p.until = self.tick + 4 * HOUR;
        let job = p.job.take();
        if let Some(j) = job { self.open_post(j); }
        if let Some(q) = self.people[i].partner {
            let days = 3 + self.rng.below(5) as u64;
            let w = &mut self.people[q];
            w.partner = None;
            w.grief = 1.0;
            w.why_late = Some(e);
            w.off_until = self.tick + days * DAY;
            let s = format!("{} is widowed", w.name);
            self.note(Note::Life, pos, Some(e), s);
            self.blame_on(q, Foe::Unknown, 1.0, e);
        }
        for q in 0..self.people.len() {
            if self.gone(q) || !self.people[q].friends.contains(&i) { continue; }
            let funeral = self.rng.chance(0.5);
            let f = &mut self.people[q];
            f.grief = (f.grief + 0.35).min(1.0);
            if funeral { f.off_until = f.off_until.max(self.tick + DAY); f.why_late = f.why_late.or(Some(e)); }
            self.blame_on(q, Foe::Unknown, 0.4, e);
        }
        e
    }

    /// A name got attached to these events. Everyone who cared about them now knows it.
    pub(crate) fn name_named(&mut self, events: &[EventId], who: usize) {
        for (i, p) in self.people.iter_mut().enumerate() {
            if i == who { continue; }
            for g in &mut p.grudges { if g.who == Foe::Unknown && events.contains(&g.cause) { g.who = Foe::Person(who); } }
        }
    }

    pub(crate) fn open_post(&mut self, j: Job) {
        if self.firms[j.at].as_ref().is_some_and(|f| !f.closed) { self.vacancies.push(j); }
    }

    /// Noon: feelings, removals vans, shutters.
    pub(crate) fn feelings(&mut self) {
        self.dread *= 0.72;
        for i in 0..self.people.len() {
            if self.gone(i) || Some(i) == self.player || self.units.iter().any(|u| u.officer == i) { continue; }
            let fear = self.fear(i);
            let p = &mut self.people[i];
            p.shock *= 0.85;
            p.grief *= 0.985; // half of it is still there after a month and a half
            for g in &mut p.grudges { g.heat *= if g.heat > 0.6 { 0.985 } else { 0.93 }; }
            p.grudges.retain(|g| g.heat > 0.04);
            let (timid, temper, grief) = (p.timid, p.temper, p.grief);

            // too scared to go in
            if p.job.is_some() && p.off_until < self.tick && self.rng.chance((fear - 0.45).max(0.0) * (0.5 + timid)) {
                self.people[i].off_until = self.tick + DAY;
            }
            // too sad to keep going in
            if self.people[i].job.is_some() && self.rng.chance(0.004 * grief * grief) {
                let j = self.people[i].job.take().unwrap();
                self.open_post(j);
                let (s, why) = (format!("{} stops going to work and nobody asks why", self.people[i].name), self.people[i].grudges.iter().max_by(|a, b| a.heat.total_cmp(&b.heat)).map(|g| g.cause));
                self.note(Note::Work, self.people[i].pos, why, s);
            }
            if self.rng.chance(0.0001 + 0.07 * (fear - 0.55).max(0.0) + 0.004 * grief * grief) { self.move_away(i, fear); continue; }

            // and very occasionally, somebody decides to do something about it
            let p = &self.people[i];
            let Some(g) = p.grudges.iter().copied().filter(|g| g.who != Foe::Unknown).max_by(|a, b| a.heat.total_cmp(&b.heat)) else { continue };
            match g.who {
                Foe::Police => if self.rng.chance(0.06 * self.people[i].civic * g.heat) {
                    let s = format!("{} files a complaint about the police. It is placed in a drawer", self.people[i].name);
                    self.note(Note::Life, self.people[i].pos, Some(g.cause), s);
                    self.people[i].grudges.retain(|g| g.who != Foe::Police);
                },
                Foe::Person(t) if !self.gone(t) && self.rng.chance(if g.heat > 0.6 { 0.012 } else { 0.004 } * g.heat * temper) => self.people[i].plan = Some(t),
                _ => {}
            }
        }
        self.shutters();
    }

    fn move_away(&mut self, i: usize, fear: f32) {
        let who: Vec<usize> = std::iter::once(i).chain(self.people[i].partner).filter(|&q| Some(q) != self.player && !self.units.iter().any(|u| u.officer == q) && matches!(self.people[q].act, Act::Inside(_))).collect();
        if !who.contains(&i) { return; }
        let names: Vec<_> = who.iter().map(|&q| self.people[q].name.clone()).collect();
        let why = if fear > 0.6 { "It isn't safe here" } else if self.people[i].grief > 0.4 { "Too many memories" } else { "Better job upriver" };
        let cause = self.people[i].grudges.iter().max_by(|a, b| a.heat.total_cmp(&b.heat)).map(|g| g.cause);
        let s = format!("{} {} town. \"{why}\"", names.join(" and "), if who.len() > 1 { "leave" } else { "leaves" });
        self.note(Note::Life, self.people[i].pos, cause, s);
        for q in who {
            if let Some(j) = self.people[q].job.take() { self.open_post(j); }
            if let Some(c) = self.people[q].car.take() {
                // only if it is actually theirs and actually there
                if self.cars[c].driver.is_none() && self.cars[c].hot.is_none() && self.cars[c].owner == q {
                    if let Some(s) = self.cars[c].spot.take() { self.map.spots[s].car = None; }
                    self.cars[c].pos = NOWHERE;
                }
            }
            let p = &mut self.people[q];
            p.act = Act::Gone;
            p.pos = NOWHERE;
            p.partner = None;
        }
    }

    fn shutters(&mut self) {
        let mut at_work = vec![0usize; self.firms.len()];
        for p in &self.people { if let Some(j) = p.job { if p.off_until < self.tick { at_work[j.at] += 1; } } }
        let calm = self.dread / (self.people.len() as f32) < 0.01;
        for b in 0..self.firms.len() {
            let Some(f) = &mut self.firms[b] else { continue };
            let staffed = at_work[b] as f32 / f.staff.max(1) as f32;
            let (name, pos) = (self.map.buildings[b].name.clone(), self.map.buildings[b].door);
            if f.closed {
                if calm && self.rng.chance(0.02) {
                    f.closed = false;
                    f.bad_days = 0;
                    f.staff = (f.staff / 2).max(2);
                    for k in 0..f.staff { self.vacancies.push(Job { at: b, shift: [8, 9, 14, 7][k % 4] }); }
                    self.note(Note::Work, pos, None, format!("{name} reopens with half the lights on"));
                }
                continue;
            }
            f.bad_days = if staffed < 0.6 { f.bad_days + 1 } else { 0 };
            if f.bad_days < 3 || !self.rng.chance(0.12 * (1.0 - staffed / 0.6)) { continue; }
            f.closed = true;
            let had = f.staff;
            self.vacancies.retain(|j| j.at != b);
            let e = self.note(Note::Work, pos, None, format!("{name} closes. {} of {} staff were still turning up", at_work[b], had));
            for p in &mut self.people { if p.job.is_some_and(|j| j.at == b) { p.job = None; p.strikes = 0; p.why_late = Some(e); } }
        }
    }

    /// Walking over there to have it out. Most of the walk is spent losing their nerve.
    pub(crate) fn confront(&mut self, i: usize, t: usize) {
        let quit = match self.people[t].act { Act::Dead | Act::Gone | Act::Jail | Act::Hospital => true, _ => self.tick > self.people[i].until };
        if quit { self.people[i].path.clear(); let h = self.people[i].home; self.go(i, h); return; }
        let at = self.people[t].pos;
        let near = self.people[i].pos.dist(at) < 2.0;
        let moving = self.people[t].driving().is_some_and(|c| self.cars[c].vel.len() > 1.0);
        if near && !moving { self.have_it_out(i, t); return; }
        if self.people[i].path.is_empty() || self.tick % 100 == i as u64 % 100 { self.people[i].path = self.map.footpath(self.people[i].pos, at); }
        self.follow(i);
    }

    fn have_it_out(&mut self, i: usize, t: usize) {
        let g = self.people[i].grudges.iter().copied().filter(|g| g.who == Foe::Person(t)).max_by(|a, b| a.heat.total_cmp(&b.heat));
        let (heat, cause) = g.map_or((0.1, None), |g| (g.heat, Some(g.cause)));
        for g in &mut self.people[i].grudges { if g.who == Foe::Person(t) { g.heat *= 0.3; } }
        let temper = self.people[i].temper;
        let (a, b, pos) = (self.people[i].name.clone(), self.people[t].name.clone(), self.people[i].pos);
        let home = self.people[i].home;
        self.people[i].path.clear();
        let hits = self.rng.chance(if heat > 0.6 { 0.12 + 0.5 * temper } else { 0.15 * temper });
        if !hits {
            let s = if heat > 0.6 { format!("{a} finds {b}, shouts until there is nothing left to shout, and goes home") } else { format!("{a} has words with {b} in the street") };
            self.note(Note::Life, pos, cause, s);
        } else if heat > 0.8 && self.rng.chance(0.05) {
            let e = self.die(t, format!("is stabbed by {a}"), cause);
            self.people[i].why_late = Some(e);
        } else {
            let part = self.rng.below(6);
            let dmg = self.rng.range(0.1, 0.45);
            let p = &mut self.people[t];
            p.body[part] = (p.body[part] - dmg).max(0.05);
            let bad = p.body[part] < 0.4;
            let e = self.note(Note::Hurt, pos, cause, format!("{a} hits {b}: {} {}", PARTS[part], if bad { "broken" } else { "bruised" }));
            self.blame_on(t, Foe::Person(i), 0.35, e);
            if bad && Some(t) != self.player && self.people[t].driving().is_none() {
                let p = &mut self.people[t];
                p.act = Act::Hospital;
                p.until = self.tick + 10 * HOUR;
                p.why_late = Some(e);
            }
        }
        self.go(i, home);
    }

    pub(crate) fn hire_firms(&mut self) {
        self.firms = self.map.buildings.iter().enumerate().map(|(b, x)| {
            let staff = self.people.iter().filter(|p| p.job.is_some_and(|j| j.at == b)).count();
            (staff > 0 && !matches!(x.kind, Kind::Police)).then_some(Firm { staff, bad_days: 0, closed: false })
        }).collect();
    }
}

pub const NOWHERE: V2 = v2(-500.0, -500.0);

#[cfg(test)]
mod tests {
    use super::*;
    /// (left town, closed, confrontations, violence, mean fear)
    fn aftermath(seed: u64, dead: usize, days: u64) -> (usize, usize, usize, usize, f32) {
        let mut w = World::new(seed, false);
        let killer = (0..w.people.len()).find(|&i| !w.units.iter().any(|u| u.officer == i)).unwrap();
        let mut deaths = vec![];
        for k in 0..dead {
            let v = (killer + 1 + k * 3) % w.people.len();
            if !w.gone(v) && w.people[v].driving().is_none() { let e = w.die(v, "is killed for science".into(), None); deaths.push(e); }
        }
        w.name_named(&deaths, killer);
        let from = w.events.len();
        for _ in 0..days * DAY { w.step(Input::default()); }
        let n = |s: &str| w.events[from..].iter().filter(|e| e.what.contains(s)).count();
        let alive: Vec<_> = (0..w.people.len()).filter(|&i| !w.gone(i)).collect();
        let fear = alive.iter().map(|&i| w.fear(i)).sum::<f32>() / alive.len() as f32;
        (w.people.iter().filter(|p| p.act == Act::Gone).count(), w.firms.iter().flatten().filter(|f| f.closed).count(), n("shouts until") + n("has words"), n(" hits ") + n("stabbed"), fear)
    }
    #[test]
    fn grief_is_quiet() {
        let r = std::thread::scope(|s| [(1, 0), (2, 0), (1, 250), (2, 250)].map(|(n, d)| s.spawn(move || aftermath(n, d, 5))).map(|t| t.join().unwrap()));
        println!("(left, closed, words, violence, fear) peace, peace, 250 dead, 250 dead: {r:?}");
        for p in &r[..2] { assert!(p.0 < 8 && p.1 == 0 && p.2 + p.3 <= 3 && p.4 < 0.2, "peacetime is too exciting: {p:?}"); }
        for m in &r[2..] { assert!(m.0 > 10, "nobody left: {m:?}"); assert!(m.2 + m.3 <= 12, "that is a manhunt: {m:?}"); }
    }
}
