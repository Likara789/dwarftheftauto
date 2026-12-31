//! People: where they are, where they should be, and why they aren't.
use crate::{geom::*, map::*, spectrum::*, *};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Job { pub at: usize, pub shift: u64 }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Inside(usize),
    Walk,
    ToCar(usize),
    /// casing a car that is not theirs
    Prowl(usize),
    Drive(usize),
    Jail,
    Hospital,
    /// on their way to have it out with somebody
    Confront(usize),
    /// moved away
    Gone,
    Dead,
    Player,
}

pub const PARTS: [&str; 6] = ["head", "chest", "left arm", "right arm", "left leg", "right leg"];

pub struct Person {
    pub name: String,
    pub home: usize, pub job: Option<Job>, pub act: Act,
    pub pos: V2, pub facing: f32, pub next: u64, pub dest: usize, pub path: Vec<V2>, pub jitter: V2,
    pub eyes: Eyes, pub shirt: Paint, pub skin: Paint, pub drunk: f32,
    pub cash: f32, pub crooked: f32, pub civic: f32,
    /** a hot car cooling off on some quiet street */ pub stash: Option<usize>,
    pub car: Option<usize>, pub left_car: Option<usize>,
    /// their car as they remember it (paint, plate), and the theft they have not noticed yet
    pub robbed: Option<(Paint, u32, EventId)>,
    pub body: [f32; 6],
    pub partner: Option<usize>, pub friends: Vec<usize>,
    pub grudges: Vec<heart::Grudge>,
    pub timid: f32, pub temper: f32,
    /// what they saw with their own eyes, on top of what everyone heard
    pub shock: f32, pub grief: f32,
    /// not coming in today, and nobody will hold it against them
    pub off_until: u64,
    /// somebody they intend to have a word with
    pub plan: Option<usize>,
    pub strikes: u8, pub why_late: Option<EventId>, pub until: u64, pub day_job: u64,
}
impl Person {
    pub fn outside(&self) -> bool { matches!(self.act, Act::Walk | Act::ToCar(_) | Act::Prowl(_) | Act::Confront(_) | Act::Dead | Act::Player) }
    pub fn driving(&self) -> Option<usize> { if let Act::Drive(c) = self.act { Some(c) } else { None } }
    pub fn pace(&self) -> f32 { 1.7 * (0.3 + 0.7 * self.body[4].min(self.body[5])) }
}

impl World {
    pub(crate) fn live(&mut self) {
        let tod = self.tick % DAY;
        for i in 0..self.people.len() {
            if Some(i) == self.player {
                if self.people[i].act == Act::Jail && self.tick >= self.people[i].until { self.release(i); }
                if self.people[i].act == Act::Hospital && self.tick >= self.people[i].until { self.heal(i); }
                continue;
            }
            match self.people[i].act {
                Act::Inside(b) => {
                    let p = &mut self.people[i];
                    p.drunk = (p.drunk - 0.00006).max(0.0);
                    if self.tick >= p.next { self.decide(i, b, tod); }
                }
                Act::Walk => {
                    let (d, pos) = (self.people[i].dest, self.people[i].pos);
                    match self.map.toward(d, pos) { Some(t) => self.stroll(i, t), None => self.arrive(i, d) }
                }
                Act::ToCar(spot) => if self.follow(i) { self.at_car(i, spot); },
                Act::Prowl(car) => if self.follow(i) {
                    let near = self.cars[car].pos.dist(self.people[i].pos) < 5.0;
                    if self.cars[car].driver.is_none() && near && self.people[i].stash == Some(car) && self.cars[car].hot.is_some() {
                        self.people[i].stash = None;
                        self.enter(i, car);
                        self.fence(i, car);
                    } else if self.people[i].stash.take().is_some() {
                        let (n, pos) = (self.people[i].name.clone(), self.people[i].pos);
                        self.note(Note::Theft, pos, self.people[i].why_late, format!("{n} comes back for a stolen car and somebody has taken it. The nerve"));
                        self.go(i, self.people[i].home);
                    } else if self.cars[car].driver.is_none() && near { self.steal(i, car); self.stash(i, car); } else { self.go(i, self.people[i].home); }
                },
                Act::Jail => if self.tick >= self.people[i].until { self.release(i); },
                Act::Hospital => if self.tick >= self.people[i].until { self.heal(i); },
                Act::Confront(t) => self.confront(i, t),
                Act::Drive(_) | Act::Dead | Act::Gone | Act::Player => {}
            }
        }
        if tod % HOUR == 1800 { self.roll_call(tod / HOUR); }
        if tod == 12 * HOUR { self.noon(); self.feelings(); }
    }

    fn stroll(&mut self, i: usize, to: V2) {
        let on_road = |q: V2| matches!(self.map.tiles[idx(q)], Tile::Road | Tile::Crossing);
        let here = self.people[i].pos;
        if on_road(to) && !on_road(here) && self.people[i].drunk < 0.8 {
            // look both ways, like your mother said
            let mut danger = false;
            self.car_grid.near(here, 26.0, |c| {
                let c = &self.cars[c];
                let r = to - c.pos;
                if c.driver.is_some() && c.vel.len() > 1.0 && r.len() < 5.0 + c.vel.len() * 1.8 && r.dot(c.vel) > -2.0 { danger = true; }
            });
            if danger { return; }
        }
        let p = &mut self.people[i];
        let d = to + p.jitter - p.pos;
        let wobble = p.drunk * 0.8 * ((self.tick as f32) * 0.05 + i as f32).sin();
        p.facing = d.angle() + wobble;
        let next = p.pos + d.norm() * (p.pace() * DT).min(d.len());
        p.pos = if self.map.solid(next) { p.pos + (to - p.pos).norm() * (p.pace() * DT) } else { next };
    }
    pub(crate) fn follow(&mut self, i: usize) -> bool {
        let Some(&t) = self.people[i].path.last() else { return true };
        if self.people[i].pos.dist(t + self.people[i].jitter) < 0.3 || self.map.solid(t + self.people[i].jitter) && self.people[i].pos.dist(t) < 1.2 {
            self.people[i].path.pop();
            return self.people[i].path.is_empty();
        }
        self.stroll(i, t);
        false
    }

    fn arrive(&mut self, i: usize, b: usize) {
        let stay = match self.map.buildings[b].kind {
            Kind::Home => 1800, Kind::Bar => 2 * HOUR, Kind::Shop => 1500, _ => HOUR,
        } + self.rng.below(2400) as u64;
        let kind = self.map.buildings[b].kind;
        let p = &mut self.people[i];
        p.act = Act::Inside(b);
        p.pos = self.map.buildings[b].door;
        p.next = self.tick + stay;
        match kind {
            Kind::Bar if p.job.is_none_or(|j| j.at != b) => { p.drunk = (p.drunk + 0.6).min(1.2); p.cash -= 18.0; }
            Kind::Shop | Kind::Diner if p.job.is_none_or(|j| j.at != b) => p.cash -= 14.0,
            _ => {}
        }
    }

    fn decide(&mut self, i: usize, here: usize, tod: u64) {
        let (home, job, cash, crooked) = { let p = &self.people[i]; (p.home, p.job, p.cash, p.crooked) };
        let job = job.filter(|_| self.people[i].off_until < self.tick);
        let shift = job.map_or(10, |j| j.shift) * HOUR;
        let since = (tod + DAY - shift) % DAY;
        let until = DAY - since;
        if let Some(j) = job {
            let far = self.map.buildings[here].door.dist(self.map.buildings[j.at].door) * 1.4;
            let trip = if self.people[i].car.is_some() && far > 150.0 { 900 + (far * 3.0) as u64 } else { (far / 1.7 * 20.0) as u64 + 300 };
            if since < 8 * HOUR - 600 {
                if here == j.at { self.people[i].next = self.tick + (8 * HOUR - since); return; }
                return self.go(i, j.at);
            }
            if until < trip + 900 { return self.go(i, j.at); }
        }
        let night = self.hour() < 4.5 || self.hour() > 21.5;
        if let (true, Some(c)) = (night && self.rng.chance(0.3), self.people[i].stash) {
            // they go back to where they left it. whether it is still there is another matter
            self.people[i].path = self.map.footpath(self.people[i].pos, self.cars[c].pos);
            self.people[i].act = Act::Prowl(c);
            return;
        }
        if night && self.people[i].stash.is_none() && crooked > 0.55 && cash < 200.0 && self.people[i].car.is_none() && self.rng.chance(0.25) && self.prowl(i) { return; }
        if until < 9 * HOUR {
            if here != home { return self.go(i, home); }
            self.people[i].next = self.tick + 900 + self.rng.below(900) as u64;
            return;
        }
        if let Some(t) = self.people[i].plan.take() {
            self.people[i].act = Act::Confront(t);
            self.people[i].path.clear();
            self.people[i].until = self.tick + 3 * HOUR / 2;
            return;
        }
        let brave = 1.0 - self.fear(i);
        if self.rng.chance(1.0 - brave * brave * (1.0 - 0.5 * self.people[i].grief)) {
            if here == home { self.people[i].next = self.tick + 2 * HOUR } else { self.go(i, home) }
            return;
        }
        let glum = if self.people[i].job.is_none() { 0.25 } else { 0.0 } + 0.2 * self.people[i].grief;
        let roll = self.rng.f();
        let want = if cash < 5.0 || roll < 0.3 { Kind::Home }
            else if roll < 0.5 + glum { Kind::Bar } else if roll < 0.62 + glum { Kind::Diner }
            else if roll < 0.78 { Kind::Shop } else if roll < 0.9 { Kind::Park }
            else {
                let f = self.people[i].friends.clone();
                let f = f.into_iter().find(|&f| !self.gone(f)).unwrap_or(i);
                return self.go(i, self.people[f].home);
            };
        if want == Kind::Home { return if here == home { self.people[i].next = self.tick + HOUR } else { self.go(i, home) }; }
        let opts: Vec<usize> = (0..self.map.buildings.len()).filter(|&b| self.map.buildings[b].kind == want && self.firms[b].as_ref().is_none_or(|f| !f.closed)).collect();
        if opts.is_empty() { self.people[i].next = self.tick + HOUR; if here != home { self.go(i, home); } return; }
        let b = *self.rng.pick(&opts);
        self.go(i, b);
    }

    pub(crate) fn go(&mut self, i: usize, b: usize) {
        if let Act::Inside(h) = self.people[i].act { if h == b { self.people[i].next = self.tick + 1200; return; } }
        let from = self.people[i].pos;
        self.people[i].dest = b;
        self.people[i].act = Act::Walk;
        if let (Some(_), Some(spot)) = (self.people[i].car, self.people[i].left_car) {
            let to_car = self.map.spots[spot].pos.dist(from);
            if from.dist(self.map.buildings[b].door) > 110.0 && to_car < 160.0 && self.people[i].drunk < 0.9 {
                self.people[i].path = self.map.footpath(from, self.map.spots[spot].pos);
                self.people[i].act = Act::ToCar(spot);
            }
        }
    }

    /// Reached the place they parked. The car may have other ideas.
    fn at_car(&mut self, i: usize, spot: usize) {
        let Some(car) = self.people[i].car else { self.people[i].act = Act::Walk; return };
        if self.map.spots[spot].car == Some(car) {
            let thief = self.cars[car].owner;
            if thief != i {
                // stolen, resprayed, and parked right back where it was taken from. the key still fits.
                let (was, cause) = self.people[i].robbed.take().map_or((None, None), |r| (Some(r.0), Some(r.2)));
                let c = &self.cars[car];
                let (now, plate, body, pos) = (c.paint, c.plate, c.body.name(), c.pos);
                let colour = if was.is_some_and(|w| w != now) { format!(". It is {} now. They decide not to ask", now.name()) } else { ". The plates look odd".into() };
                let e = self.note(Note::Theft, pos, cause, format!("{} finds their {body} exactly where they left it{colour}", self.people[i].name));
                self.cars[car].owner = i;
                if self.people[thief].car == Some(car) { self.people[thief].robbed = Some((now, plate, e)); }
            }
            let door = self.map.buildings[self.people[i].dest].door;
            self.enter(i, car);
            if let Some(s) = self.map.free_spot(door) { self.send(car, s); } else { self.leave(car); self.people[i].act = Act::Walk; }
            return;
        }
        if self.people[i].left_car != Some(spot) {
            // police brought it home while they were walking to where it used to be
            let d = self.people[i].dest;
            return self.go(i, d);
        }
        let c = &self.cars[car];
        // it may have a new colour and new plates by now. they are not to know that.
        let (paint, plate, cause) = self.people[i].robbed.take().map_or((c.paint, c.plate, c.hot), |(p, n, e)| (p, n, Some(e)));
        let desc = format!("{} {}", paint.name(), c.body.name());
        let truth = eyes::Sighting { colour: Some(paint), body: Some(c.body), plate: Some(plate), pos: self.map.spots[spot].pos, dir: DIRS[self.map.spots[spot].dir], lamp: Lamp::Day, rays: 0 };
        let name = self.people[i].name.clone();
        let e = self.note(Note::Theft, truth.pos, cause, format!("{name} finds an empty parking spot where their {desc} was"));
        let p = &mut self.people[i];
        p.car = None;
        p.left_car = None;
        p.why_late = Some(e);
        p.act = Act::Walk;
        self.calls.push(Call { who: i, at: self.tick + 120, saw: truth, cause: e, owner: true });
    }

    fn prowl(&mut self, i: usize) -> bool {
        let pos = self.people[i].pos;
        // thieves like the dark, and they have noticed which streetlights make everything gray
        let score = |w: &World, c: usize| {
            let l = w.map.lightmap[idx(w.cars[c].pos)];
            w.cars[c].pos.dist(pos) * 0.01 + l[1] * 3.0 + l[2] * 5.0 + l[0] * 0.5
        };
        let pick = (0..self.cars.len())
            .filter(|&c| { let c = &self.cars[c]; c.spot.is_some() && c.owner != i && c.pos.dist(pos) < 140.0 })
            .min_by(|&a, &b| score(self, a).total_cmp(&score(self, b)));
        let Some(c) = pick else { return false };
        self.people[i].path = self.map.footpath(pos, self.cars[c].pos);
        self.people[i].act = Act::Prowl(c);
        true
    }
    /// Drive it across town and leave it there until nobody is looking.
    fn stash(&mut self, i: usize, car: usize) {
        let pos = self.cars[car].pos;
        let far: Vec<usize> = (0..self.map.spots.len()).filter(|&s| self.map.spots[s].car.is_none() && self.map.spots[s].pos.dist(pos) > 180.0).collect();
        let s = *self.rng.pick(&far);
        self.people[i].stash = Some(car);
        self.people[i].dest = self.people[i].home;
        self.send(car, s);
    }
    fn fence(&mut self, i: usize, car: usize) {
        let shop = (0..self.map.buildings.len()).find(|&b| self.map.buildings[b].kind == Kind::ChopShop).unwrap();
        self.people[i].dest = shop;
        if let Some(s) = self.map.free_spot(self.map.buildings[shop].door) { self.send(car, s); }
    }

    /// Half past the hour: who didn't show up?
    fn roll_call(&mut self, h: u64) {
        for i in 0..self.people.len() {
            let Some(j) = self.people[i].job else { continue };
            if j.shift != h || Some(i) == self.player || self.people[i].off_until > self.tick { continue; }
            let p = &mut self.people[i];
            if p.act == Act::Inside(j.at) {
                p.cash += 78.0;
                p.day_job += 1;
                p.why_late = None;
                if p.day_job % 5 == 0 { p.strikes = p.strikes.saturating_sub(1); }
                continue;
            }
            p.strikes += 1;
            let (why, name, n, pos) = (p.why_late, p.name.clone(), p.strikes, p.pos);
            let at = self.map.buildings[j.at].name.clone();
            if n < 3 {
                let e = self.note(Note::Work, pos, why, format!("{name} misses the start of their shift at {at} (strike {n})"));
                self.people[i].why_late = why.or(Some(e));
            } else {
                let e = self.note(Note::Work, pos, why, format!("{at} fires {name}"));
                let p = &mut self.people[i];
                p.job = None;
                p.strikes = 0;
                p.crooked = (p.crooked + 0.15).min(1.0);
                p.why_late = Some(e);
                self.open_post(j);
            }
        }
    }

    /// Once a day: rent, job hunting, car shopping, burying people.
    fn noon(&mut self) {
        for i in 0..self.people.len() {
            if Some(i) == self.player { continue; }
            if self.people[i].act == Act::Dead {
                // the city collects its dead once a day, which says a lot about the city
                if self.people[i].until != 0 && self.tick > self.people[i].until { self.people[i].pos = heart::NOWHERE; }
                continue;
            }
            if self.people[i].act == Act::Gone { continue; }
            let cop = self.units.iter().any(|u| u.officer == i);
            self.people[i].cash -= 32.0;
            if self.people[i].cash < 0.0 { let p = &mut self.people[i]; p.crooked = (p.crooked + 0.03).min(1.0); }
            if self.people[i].job.is_none() && !cop && !self.vacancies.is_empty() && self.rng.chance(0.1 * (1.0 - 0.7 * self.people[i].grief)) {
                let k = self.rng.below(self.vacancies.len());
                let j = self.vacancies.swap_remove(k);
                self.people[i].job = Some(j);
                let s = format!("{} gets a job at {}", self.people[i].name, self.map.buildings[j.at].name);
                self.note(Note::Work, self.people[i].pos, None, s);
            }
            if self.people[i].car.is_none() && !cop && self.people[i].cash > 2200.0 && self.rng.chance(0.3) {
                self.buy_car(i);
                if let Some(c) = self.people[i].car {
                    self.people[i].cash -= 1900.0;
                    let s = format!("{} buys a {} {}", self.people[i].name, self.cars[c].paint.name(), self.cars[c].body.name());
                    self.note(Note::Money, self.people[i].pos, None, s);
                }
            }
        }
    }

    pub(crate) fn hurt(&mut self, i: usize, speed: f32, car: usize) {
        let part = self.rng.below(6);
        let p = &mut self.people[i];
        if p.act == Act::Dead { return; }
        let dmg = (speed / 14.0).powi(2) * self.rng.range(0.6, 1.5);
        p.body[part] = (p.body[part] - dmg).max(0.0);
        let dead = p.body[0] <= 0.0 || p.body[1] <= 0.0 || speed > 17.0;
        let (name, pos) = (p.name.clone(), p.pos);
        let c = &self.cars[car];
        let what = format!("a {} {}", c.paint.name(), c.body.name());
        let cause = c.hot;
        if dead {
            let e = self.die(i, format!("is killed by {what}"), cause);
            self.cars[car].bodies += 1;
            self.cars[car].blood.push(e);
            self.noise(pos, 60.0, car, e);
        } else {
            let how = if self.people[i].body[part] < 0.5 { "broken" } else { "bruised" };
            let e = self.note(Note::Hurt, pos, cause, format!("{name} is hit by {what}: {} {how}", PARTS[part]));
            self.cars[car].blood.push(e);
            self.dread += 0.02;
            self.people[i].shock = (self.people[i].shock + 0.25).min(1.0);
            self.blame_on(i, heart::Foe::Unknown, if how == "broken" { 0.35 } else { 0.15 }, e);
            self.noise(pos, 45.0, car, e);
            if Some(i) != self.player || self.people[i].body[part] <= 0.0 {
                let p = &mut self.people[i];
                p.act = Act::Hospital;
                p.why_late = Some(e);
                p.until = self.tick + if Some(i) == self.player { 200 } else { 10 * HOUR };
            }
        }
    }
    fn heal(&mut self, i: usize) {
        for b in &mut self.people[i].body { *b = b.max(0.6); }
        let h = self.people[i].home;
        let p = &mut self.people[i];
        p.pos = self.map.buildings[h].door;
        p.act = if Some(i) == self.player { Act::Player } else { Act::Inside(h) };
        p.next = self.tick + 60;
    }
    fn release(&mut self, i: usize) {
        let hq = (0..self.map.buildings.len()).find(|&b| self.map.buildings[b].kind == Kind::Police).unwrap();
        let p = &mut self.people[i];
        p.pos = self.map.buildings[hq].door;
        p.act = if Some(i) == self.player { Act::Player } else { Act::Inside(hq) };
        p.next = self.tick + 60;
    }

    pub(crate) fn walk_player(&mut self, input: Input) {
        let Some(me) = self.player else { return };
        match self.people[me].act {
            Act::Player => {
                let d = v2(input.x, input.y);
                if d.len() > 0.1 {
                    let p = &mut self.people[me];
                    let v = d.norm() * (if input.sprint { 7.0 } else { 3.2 } * DT * p.pace() / 1.7);
                    p.facing = d.angle();
                    let r = 0.35;
                    let nx = p.pos + v2(v.x, 0.0);
                    if !self.map.solid(nx + v2(r * v.x.signum(), 0.0)) { p.pos = nx; }
                    let ny = p.pos + v2(0.0, v.y);
                    if !self.map.solid(ny + v2(0.0, r * v.y.signum())) { p.pos = ny; }
                }
                if input.act {
                    let pos = self.people[me].pos;
                    let near = (0..self.cars.len()).filter(|&c| !self.cars[c].police && self.cars[c].pos.dist(pos) < 4.0)
                        .min_by(|&a, &b| self.cars[a].pos.dist(pos).total_cmp(&self.cars[b].pos.dist(pos)));
                    if let Some(c) = near { if self.cars[c].owner == me || self.cars[c].hot.is_some() && self.cars[c].driver.is_none() { self.enter(me, c); } else { self.steal(me, c); } }
                }
            }
            Act::Drive(c) if input.act && self.cars[c].vel.len() < 6.0 => {
                self.leave(c);
                self.people[me].act = Act::Player;
            }
            _ => {}
        }
    }
}
