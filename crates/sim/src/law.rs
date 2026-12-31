//! Witnesses and the police. No wanted level: only what somebody saw, said, and got wrong.
//! Nothing in here may look at a car's true colour or its `hot` flag until an officer
//! is standing next to it reading the plate.
use crate::{eyes::*, geom::*, map::*, spectrum::*, *};

/// Something made a noise and this person is turning round to look.
pub struct Look { pub who: usize, pub at: u64, pub tries: u8, pub car: usize, pub best: Option<Sighting>, pub cause: EventId, pub window: Option<V2> }
/// A phone call on its way to the precinct.
pub struct Call { pub who: usize, pub at: u64, pub saw: Sighting, pub cause: EventId, pub owner: bool }

pub struct Case {
    pub opened: u64, pub updated: u64, pub cause: EventId, pub report: EventId,
    /// colours the police are currently looking for
    pub colours: Vec<Paint>,
    pub body: Option<Body>, pub plate: Option<u32>,
    /// (what was said, under which lamp)
    pub claims: Vec<(Option<Paint>, Lamp)>,
    pub last: V2, pub dir: V2,
    /** somebody got run over, rather than something got stolen */ pub hit: bool,
    pub closed: bool, pub clever: bool,
    /// plates already checked and apologised to
    pub cleared: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Duty {
    Patrol,
    Respond(usize),
    Chase { case: usize, car: usize, foot: Option<usize>, last: V2, lost: u32, close: u32 },
}
pub struct Unit { pub car: usize, pub officer: usize, pub duty: Duty, /** has noticed that streetlights lie */ pub sharp: bool, pub think: u64 }

/// "gray or purple sports car, plate 1234"
pub fn wording(colours: &[Paint], body: Option<Body>, plate: Option<u32>) -> String {
    let c: Vec<&str> = colours.iter().map(|p| p.name()).collect();
    let mut s = if c.is_empty() { "some kind of".to_string() } else { c.join(" or ") };
    s += " ";
    s += body.map_or("car", |b| b.name());
    if let Some(p) = plate { s += &format!(", plate {p}"); }
    s
}

impl World {
    /// Glass, tyres, screaming. Everyone in earshot gets a chance to turn round.
    pub(crate) fn noise(&mut self, pos: V2, r: f32, car: usize, cause: EventId) {
        for i in 0..self.people.len() {
            if self.cars[car].driver == Some(i) || Some(i) == self.player || self.looks.iter().any(|l| l.who == i) { continue; }
            let p = &self.people[i];
            let window = match p.act {
                Act::Inside(b) if self.map.buildings[b].door.dist(pos) < r * 0.8 => Some(self.map.buildings[b].door),
                Act::Walk | Act::ToCar(_) if p.pos.dist(pos) < r => None,
                _ => continue,
            };
            // most people indoors are not at the window. most people at the window mind their own business.
            if window.is_some() && !self.rng.chance(0.06) { continue; }
            let at = self.tick + 8 + self.rng.below(30) as u64;
            self.looks.push(Look { who: i, at, tries: 4, car, best: None, cause, window });
        }
    }

    pub(crate) fn witness(&mut self) {
        let mut k = 0;
        while k < self.looks.len() {
            if self.looks[k].at > self.tick { k += 1; continue; }
            let (who, car, window) = (self.looks[k].who, self.looks[k].car, self.looks[k].window);
            let mut v = self.viewer(who);
            if let Some(w) = window { v.pos = w; }
            v.facing = (self.cars[car].pos - v.pos).angle();
            if window.is_none() { self.people[who].facing = v.facing; }
            if v.pos.dist(self.cars[car].pos) < RANGE {
                let strip = self.look(&v, false);
                if let Some(mut s) = self.describe(&v, &strip, car) {
                    if let Some(b) = self.looks[k].best {
                        // keep the clearest look, but any plate is a plate
                        let plate = s.plate.or(b.plate);
                        if b.rays > s.rays { s = Sighting { pos: s.pos, dir: s.dir, ..b }; }
                        s.plate = plate;
                    }
                    self.looks[k].best = Some(s);
                }
            }
            let l = &mut self.looks[k];
            l.tries -= 1;
            l.at = self.tick + 15;
            if l.tries > 0 { k += 1; continue; }
            let l = self.looks.swap_remove(k);
            if self.events[l.cause as usize].kind == Note::Death && l.best.is_some() { let p = &mut self.people[l.who]; p.shock = (p.shock + 0.35).min(1.0); }
            let Some(s) = l.best else { continue };
            if s.colour.is_none() && s.body.is_none() { continue; }
            let from = if l.window.is_some() { " from a window" } else { "" };
            let mut text = format!("{} sees a {} under {}{from}", self.people[who].name, wording(s.colour.as_slice(), s.body, s.plate), s.lamp.name());
            let truth = self.cars[car].paint;
            if s.colour.is_some_and(|c| c != truth) { text += &format!(" [it was {}]", truth.name()); }
            let e = self.note(Note::Witness, s.pos, Some(l.cause), text);
            if self.rng.chance(self.people[who].civic) {
                let at = self.tick + 60 + self.rng.below(240) as u64;
                self.calls.push(Call { who, at, saw: s, cause: e, owner: false });
            }
        }
        let mut k = 0;
        while k < self.calls.len() {
            if self.calls[k].at > self.tick { k += 1; continue; }
            let c = self.calls.swap_remove(k);
            if !self.gone(c.who) { self.report(c); }
        }
    }

    fn report(&mut self, c: Call) {
        let s = c.saw;
        let window = if c.owner { 6 * HOUR } else { 1800 };
        let old = (0..self.cases.len()).rev().find(|&k| {
            let q = &self.cases[k];
            let same = q.plate.is_none() || s.plate.is_none() || q.plate == s.plate;
            let body = q.body.is_none() || s.body.is_none() || q.body == s.body;
            // same plate, same bastard, wherever it happened
            if !q.closed && q.plate.is_some() && q.plate == s.plate { return true; }
            !q.closed && same && body && q.last.dist(s.pos) < 130.0 && self.tick - q.updated < window
        });
        let name = self.people[c.who].name.clone();
        let text = wording(s.colour.as_slice(), s.body, s.plate);
        let e = self.note(Note::Report, s.pos, Some(c.cause), format!("{name} calls the police: \"{text}\""));
        let root = self.blame(c.cause).iter().rev().map(|&e| self.events[e as usize].kind).find(|k| matches!(k, Note::Hurt | Note::Death | Note::Theft)).unwrap_or(Note::Theft);
        let k = old.unwrap_or_else(|| {
            self.cases.push(Case { opened: self.tick, updated: self.tick, cause: c.cause, report: e, colours: vec![], body: None, plate: None, claims: vec![], last: s.pos, dir: s.dir, hit: root == Note::Hurt || root == Note::Death, closed: false, clever: false, cleared: vec![] });
            self.cases.len() - 1
        });
        let q = &mut self.cases[k];
        q.updated = self.tick;
        q.last = s.pos;
        q.dir = s.dir;
        q.body = q.body.or(s.body);
        q.plate = q.plate.or(s.plate);
        q.claims.push((s.colour, s.lamp));
        // the owner knows what colour their own car is. everybody else is guessing.
        if c.owner { q.colours = s.colour.into_iter().collect(); q.clever = true; }
        else if let Some(p) = s.colour { if !q.clever && !q.colours.contains(&p) { q.colours.push(p); } }
    }

    fn matches(&self, k: usize, s: &Sighting) -> bool {
        let q = &self.cases[k];
        if q.closed { return false; }
        if let (Some(a), Some(b)) = (q.plate, s.plate) { return a == b; }
        if s.plate.is_some_and(|p| q.cleared.contains(&p)) { return false; }
        // a hunch needs a colour AND a shape, nearby, recently
        self.tick - q.updated < 2400 && q.last.dist(s.pos) < 260.0
            && s.colour.is_some_and(|c| q.colours.contains(&c)) && s.body.is_some() && s.body == q.body
    }

    pub(crate) fn police(&mut self) {
        if self.tick % 20 == 0 { self.dispatch(); }
        for u in 0..self.units.len() {
            match self.units[u].duty {
                Duty::Chase { .. } => self.chase(u),
                _ => {
                    let c = self.units[u].car;
                    // the last waypoint is a parking space; police are above parking
                    if self.cars[c].way.len() <= 1 { self.roam(u); }
                    let cap = if self.units[u].duty == Duty::Patrol { 9.0 } else { 14.0 };
                    self.follow_way(c, cap, true);
                    if (self.tick + u as u64 * 3) % 12 == 0 { self.scan(u); }
                }
            }
        }
    }

    fn roam(&mut self, u: usize) {
        let c = self.units[u].car;
        let pick = match self.units[u].duty {
            Duty::Respond(k) => {
                let q = &self.cases[k];
                let far = self.cars[c].pos.dist(q.last) > 60.0;
                let aim = if far { q.last } else { q.last + q.dir * 70.0 };
                let r = if far { 25.0 } else { 130.0 };
                let near: Vec<usize> = (0..self.map.spots.len()).filter(|&s| self.map.spots[s].pos.dist(aim) < r).collect();
                if near.is_empty() { self.rng.below(self.map.spots.len()) } else { *self.rng.pick(&near) }
            }
            _ => self.rng.below(self.map.spots.len()),
        };
        self.cars[c].way = self.map.route(self.cars[c].pos, V2::from_angle(self.cars[c].heading), pick);
    }

    fn dispatch(&mut self) {
        for k in 0..self.cases.len() {
            if self.cases[k].closed { continue; }
            let age = self.tick - self.cases[k].updated;
            let on = |w: &World| (0..w.units.len()).filter(|&u| matches!(w.units[u].duty, Duty::Respond(c) | Duty::Chase { case: c, .. } if c == k)).collect::<Vec<_>>();
            let crew = on(self);
            let chasing = crew.iter().any(|&u| matches!(self.units[u].duty, Duty::Chase { .. }));
            if age > 3 * HOUR / 2 && !chasing {
                for u in crew { self.units[u].duty = Duty::Patrol; }
                // without a plate a cold case is just a story
                if self.cases[k].plate.is_none() || age > 3 * DAY {
                    self.cases[k].closed = true;
                    let (r, p) = (self.cases[k].report, self.cases[k].last);
                    self.note(Note::Police, p, Some(r), "the case goes cold".into());
                }
                continue;
            }
            // a stolen hatchback gets two cars. a phone that will not stop ringing gets everybody.
            if crew.len() < 2 + self.cases[k].claims.len() / 5 && age < HOUR {
                let at = self.cases[k].last;
                let free = (0..self.units.len()).filter(|&u| self.units[u].duty == Duty::Patrol)
                    .min_by(|&a, &b| self.cars[self.units[a].car].pos.dist(at).total_cmp(&self.cars[self.units[b].car].pos.dist(at)));
                if let Some(u) = free { self.units[u].duty = Duty::Respond(k); self.roam(u); }
            }
            // somebody bright looks up at the streetlight
            let q = &self.cases[k];
            if !q.clever && self.tick - q.opened > 300 {
                if let Some(&u) = crew.iter().find(|&&u| self.units[u].sharp) {
                    let mut wide = q.colours.clone();
                    for &(said, lamp) in &q.claims {
                        if lamp == Lamp::Day { continue; }
                        let mut l = [0.0; LAMPS];
                        l[lamp as usize] = 0.4;
                        for &p in CAR_PAINTS {
                            if Some(perceive(p, &l, Eyes::Normal).word()) == said && !wide.contains(&p) { wide.push(p); }
                        }
                    }
                    let grew = wide.len() > q.colours.len();
                    self.cases[k].clever = true;
                    if grew {
                        let lamp = q_lamp(&self.cases[k]);
                        let text = format!("Officer {} looks up at the {} and widens the search: {}", self.people[self.units[u].officer].name, lamp.name(), wording(&wide, self.cases[k].body, None));
                        let (r, pos) = (self.cases[k].report, self.cars[self.units[u].car].pos);
                        self.note(Note::Police, pos, Some(r), text);
                        self.cases[k].colours = wide;
                    }
                }
            }
        }
    }

    /// Look out of the windscreen and compare what is there with what was reported.
    fn scan(&mut self, u: usize) {
        let wanted = |c: &Case| !c.closed && (c.plate.is_some() || self.tick - c.updated < 2400);
        if !self.cases.iter().rev().take(40).any(wanted) { return; }
        let mut v = self.viewer(self.units[u].officer);
        v.fov = 2.6;
        let strip = self.look(&v, false);
        let mut seen = vec![];
        for r in &strip { if let Seen::Car { id, .. } = r.seen { if !seen.contains(&id) && !self.cars[id].police { seen.push(id); } } }
        for id in seen {
            let Some(s) = self.describe(&v, &strip, id) else { continue };
            // they do remember a car they already apologised to
            let sorry = |k: usize| self.cases[k].cleared.contains(&self.cars[id].plate);
            let Some(k) = (0..self.cases.len()).rev().take(40).find(|&k| self.matches(k, &s) && !sorry(k)) else { continue };
            if self.units.iter().any(|x| matches!(x.duty, Duty::Chase { car, .. } if car == id)) { continue; }
            if self.cars[id].driver.is_none() {
                if s.plate.is_some() && s.plate == self.cases[k].plate { self.recover(id, k); }
                continue;
            }
            if let Duty::Respond(old) = self.units[u].duty { if old != k && self.cases[old].plate.is_some() && (s.plate.is_none() || s.plate != self.cases[k].plate) { continue; } }
            self.units[u].duty = Duty::Chase { case: k, car: id, foot: None, last: s.pos, lost: 0, close: 0 };
            let text = format!("Officer {} lights up a {}", self.people[self.units[u].officer].name, wording(s.colour.as_slice(), s.body, s.plate));
            let r = self.cases[k].report;
            self.note(Note::Police, s.pos, Some(r), text);
            return;
        }
    }

    fn recover(&mut self, car: usize, k: usize) {
        self.cases[k].closed = true;
        let owner = self.cars[car].owner;
        if self.cases[k].hit && self.cars[car].hot.is_none() { self.fine(owner, car, k); return; }
        let text = format!("police recover {}'s {}", self.people[owner].name, wording(&[self.cars[car].paint], Some(self.cars[car].body), None));
        let (r, pos) = (self.cases[k].report, self.cars[car].pos);
        self.note(Note::Police, pos, Some(r), text);
        self.give_back(car);
    }
    /// Hit and run, plate matched. Costs money and a job, usually.
    fn fine(&mut self, who: usize, car: usize, k: usize) {
        let text = format!("{} is fined for running somebody over in their {} {}", self.people[who].name, self.cars[car].paint.name(), self.cars[car].body.name());
        let (r, pos) = (self.cases[k].report, self.cars[car].pos);
        let e = self.note(Note::Police, pos, Some(r), text);
        self.cases[k].closed = true;
        let p = &mut self.people[who];
        p.cash -= 300.0;
        p.why_late = Some(e);
        p.grudges.push(heart::Grudge { who: heart::Foe::Police, heat: 0.15, cause: e });
        let blood = std::mem::take(&mut self.cars[car].blood);
        self.name_named(&blood, who);
    }
    fn give_back(&mut self, car: usize) {
        if self.cars[car].driver.is_some() { self.leave(car); }
        if let Some(s) = self.cars[car].spot.take() { self.map.spots[s].car = None; }
        let owner = self.cars[car].owner;
        let home = self.map.buildings[self.people[owner].home].door;
        let Some(s) = self.map.free_spot(home) else { return };
        self.map.spots[s].car = Some(car);
        let c = &mut self.cars[car];
        c.spot = Some(s);
        c.pos = self.map.spots[s].pos;
        c.heading = DIRS[self.map.spots[s].dir].angle();
        c.vel = V2::default();
        c.hot = None;
        c.bodies = 0;
        c.blood.clear();
        c.flee = false;
        if !self.gone(owner) && Some(owner) != self.player { self.people[owner].car = Some(car); self.people[owner].left_car = Some(s); self.people[owner].robbed = None; }
    }

    fn chase(&mut self, u: usize) {
        let Duty::Chase { case, car, mut foot, mut last, mut lost, mut close } = self.units[u].duty else { return };
        let me = self.units[u].car;
        let mypos = self.cars[me].pos;
        let target = foot.map_or(self.cars[car].pos, |p| self.people[p].pos);
        let sees = target.dist(mypos) < 85.0 && self.map.clear(mypos, target);
        if sees { last = target; lost = 0; } else { lost += 1; }
        if self.cases[case].closed { self.units[u].duty = Duty::Patrol; self.cars[me].way.clear(); return; }
        // the driver bails: follow the driver, not the car. only if somebody saw it happen.
        if foot.is_none() && self.cars[car].driver.is_none() {
            let runner = (0..self.people.len()).filter(|&p| self.people[p].outside() && self.people[p].pos.dist(target) < 5.0)
                .min_by(|&a, &b| self.people[a].pos.dist(target).total_cmp(&self.people[b].pos.dist(target)));
            if sees && runner.is_some() { foot = runner; } else { lost = lost.max(300); }
        }
        if let Some(p) = foot {
            if let Act::Drive(c) = self.people[p].act { self.units[u].duty = Duty::Chase { case, car: c, foot: None, last, lost, close: 0 }; return; }
            if !self.people[p].outside() { lost = 500; }
        }
        if lost > 420 {
            let q = &mut self.cases[case];
            q.last = last;
            q.updated = self.tick;
            let r = q.report;
            self.units[u].duty = Duty::Respond(case);
            self.cars[me].way.clear();
            self.note(Note::Police, last, Some(r), format!("Officer {} loses them", self.people[self.units[u].officer].name));
            return;
        }
        let d = target.dist(mypos);
        // blue lights: the innocent pull over, the guilty do some thinking
        if sees && d < 32.0 && foot.is_none() {
            if let Some(who) = self.cars[car].driver { if Some(who) != self.player {
                if self.cars[car].hot.is_some() { self.cars[car].flee = true; } else { self.cars[car].hold = self.cars[car].hold.max(self.tick + 40); }
            } }
        }
        // enough tailgating. nudge the back corner and let physics do the paperwork
        if sees && foot.is_none() && d < 6.0 && self.cars[car].vel.len() > 5.0 && self.cars[car].flee | (self.cars[car].driver == self.player) && self.rng.chance(0.008) {
            let side = if self.rng.chance(0.5) { 1.0 } else { -1.0 };
            let q = &mut self.cars[car];
            q.heading = wrap(q.heading + 1.3 * side);
            q.vel = q.vel * 0.35;
            q.dents += 2;
            q.hold = self.tick + 90;
            let (r, cop) = (self.cases[case].report, self.people[self.units[u].officer].name.clone());
            let what = format!("Officer {cop} spins the {} {} out", self.cars[car].paint.name(), self.cars[car].body.name());
            self.note(Note::Police, target, Some(r), what);
        }
        let quarry = if foot.is_some() { 0.0 } else { self.cars[car].vel.len() };
        let (reach, slow) = if foot.is_some() { (4.5, 30.0) } else { (10.5, 2.0) };
        if sees && d < reach && quarry < slow { close += 1 } else { close = close.saturating_sub(1) }
        self.units[u].duty = Duty::Chase { case, car, foot, last, lost, close };
        if close > if foot.is_some() { 14 } else { 34 } { self.verdict(u, case, car, foot); return; }

        if sees && d < 60.0 {
            let lead = target + if foot.is_none() { self.cars[car].vel * 0.35 } else { V2::default() };
            let c = &mut self.cars[me];
            c.way.clear();
            let v = c.vel.len();
            let turn = wrap((lead - c.pos).angle() - c.heading);
            let want = if d < 9.0 && quarry < 4.0 { 0.0 } else { (quarry + d * 0.45).min(34.0) * if turn.abs() > 0.7 { 0.4 } else { 1.0 } };
            c.steer = (turn * 2.5).clamp(-1.0, 1.0);
            c.throttle = ((want.max(if d > 9.0 { 5.0 } else { 0.0 }) - v) * 0.6).clamp(-1.0, 1.0);
        } else {
            if self.cars[me].way.len() <= 1 || self.tick % 60 == 0 {
                let s = (0..self.map.spots.len()).min_by(|&a, &b| self.map.spots[a].pos.dist(last).total_cmp(&self.map.spots[b].pos.dist(last))).unwrap();
                self.cars[me].way = self.map.route(mypos, V2::from_angle(self.cars[me].heading), s);
            }
            self.follow_way(me, 24.0, false);
        }
    }

    /// Standing at the driver's window. The only place the truth is allowed in.
    fn verdict(&mut self, u: usize, case: usize, car: usize, foot: Option<usize>) {
        let r = self.cases[case].report;
        let cop = self.people[self.units[u].officer].name.clone();
        let who = foot.or(self.cars[car].driver);
        let Some(who) = who else { self.units[u].duty = Duty::Respond(case); return };
        let pos = self.cars[car].pos;
        let name = self.people[who].name.clone();
        self.cars[self.units[u].car].way.clear();
        let bodies = self.cars[car].bodies;
        if self.cars[car].hot.is_some() || bodies > 0 {
            let mut charge = format!("{} {}", self.cars[car].paint.name(), self.cars[car].body.name());
            if self.cars[car].hot.is_some() { charge = format!("stolen {charge}"); }
            if bodies > 0 { charge += &format!(" with {bodies} dead {} worth of blood on it", if bodies == 1 { "person's" } else { "people's" }); }
            let e = self.note(Note::Arrest, pos, Some(r), format!("Officer {cop} arrests {name} over a {charge}"));
            // it is in the paper by morning
            let blood = std::mem::take(&mut self.cars[car].blood);
            self.name_named(&blood, who);
            let owner = self.cars[car].owner;
            if self.cars[car].hot.is_some() && owner != who { self.blame_on(owner, heart::Foe::Person(who), 0.2, e); }
            // everything this plate did is solved, so the owner does not get the bill
            let plate = self.cars[car].plate;
            for (i, q) in self.cases.iter_mut().enumerate() { if i == case || q.plate == Some(plate) { q.closed = true; } }
            self.give_back(car);
            let me = Some(who) == self.player;
            let term = if me { 200 + (bodies as u64 * 100).min(1000) } else { 8 * HOUR + self.rng.below(48) as u64 * HOUR + bodies as u64 * 30 * DAY };
            let p = &mut self.people[who];
            p.act = Act::Jail;
            p.stash = None;
            p.pos = heart::NOWHERE;
            p.until = self.tick + term;
            p.why_late = Some(e);
            self.units[u].duty = Duty::Patrol;
        } else if self.cases[case].hit && self.cases[case].plate == Some(self.cars[car].plate) {
            self.fine(who, car, case);
            self.cars[car].hold = self.tick + 1800;
            self.units[u].duty = Duty::Patrol;
        } else {
            let said = wording(&self.cases[case].colours.clone(), self.cases[case].body, None);
            let e = self.note(Note::Innocent, pos, Some(r), format!("Officer {cop} pulls {name} out of their own {} {}. The report said {said}", self.cars[car].paint.name(), self.cars[car].body.name()));
            let plate = self.cars[car].plate;
            self.cases[case].cleared.push(plate);
            self.cars[car].hold = self.tick + 900;
            let p = &mut self.people[who];
            p.why_late = Some(e);
            p.grudges.push(heart::Grudge { who: heart::Foe::Police, heat: 0.5, cause: e });
            p.civic *= 0.6;
            self.units[u].duty = Duty::Respond(case);
        }
    }
}

fn q_lamp(q: &Case) -> Lamp {
    q.claims.iter().map(|c| c.1).find(|&l| l != Lamp::Day).unwrap_or(Lamp::Day)
}
