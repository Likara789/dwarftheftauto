//! Day zero: hand out names, jobs, cars and defects.
use crate::{eyes::Body, geom::*, grid::Grid, law::*, life::*, map::*, rng::Rng, spectrum::*, wheels::*, World, HOUR};
use std::collections::VecDeque;

const FIRST: [&str; 40] = ["Mabel", "Oskar", "Dina", "Ruben", "Ingrid", "Tomas", "Priya", "Leon", "Greta", "Yusuf", "Nadia", "Walt", "Bruna", "Cyril", "Hana", "Milo", "Vera", "Sami", "Edda", "Paulo", "Rosa", "Kofi", "Lena", "Boris", "Anouk", "Felix", "Zora", "Ivan", "Marta", "Dov", "Selma", "Hugo", "Tess", "Omar", "Judit", "Nils", "Carla", "Ezra", "Olga", "Pim"];
const LAST: [&str; 40] = ["Stroud", "Okafor", "Lindqvist", "Marsh", "Petrov", "Haddad", "Crane", "Duarte", "Voss", "Tanaka", "Bell", "Kowalski", "Reyes", "Finch", "Adeyemi", "Gruber", "Pike", "Sorensen", "Malik", "Thorne", "Vance", "Costa", "Drummond", "Ilves", "Moreau", "Hask", "Quill", "Barros", "Nowak", "Shaw", "Beck", "Rask", "Ferro", "Lund", "Osei", "Webb", "Zeman", "Holt", "Ibarra", "Crowe"];

impl World {
    pub fn new(seed: u64, with_player: bool) -> World {
        let mut rng = Rng::new(seed);
        let map = Map::new(&mut rng);
        let mut w = World {
            seed, tick: 5 * HOUR, rng, map, people: vec![], cars: vec![], units: vec![], cases: vec![], events: vec![],
            player: None, vacancies: vec![], firms: vec![], dread: 0.0, moving: vec![], car_grid: Grid::default(), foot_grid: Grid::default(),
            looks: vec![], calls: vec![], next_plate: 1000,
        };
        let of = |w: &World, k: &[Kind]| -> Vec<usize> { (0..w.map.buildings.len()).filter(|&i| k.contains(&w.map.buildings[i].kind)).collect() };
        let homes = of(&w, &[Kind::Home]);
        let jobs = of(&w, &[Kind::Office, Kind::Office, Kind::Factory, Kind::Shop, Kind::Diner, Kind::Bar]);
        for &home in &homes {
            for _ in 0..10 + w.rng.below(6) {
                let r = &mut w.rng;
                let job = r.chance(0.9).then(|| Job { at: *r.pick(&jobs), shift: *r.pick(&[6, 7, 8, 8, 9, 9, 10, 14, 16, 22]) });
                let eyes = if r.chance(0.05) { Eyes::Deuteranope } else if r.chance(0.01) { Eyes::Protanope } else { Eyes::Normal };
                let p = Person {
                    name: format!("{} {}", r.pick(&FIRST), r.pick(&LAST)),
                    home, job, eyes, act: Act::Inside(home), pos: w.map.buildings[home].door, facing: 0.0,
                    next: 5 * HOUR + r.below(1800) as u64, dest: home, path: vec![],
                    shirt: *r.pick(CAR_PAINTS), skin: *r.pick(&[Paint::SkinA, Paint::SkinB, Paint::SkinC]),
                    drunk: 0.0, cash: r.range(20.0, 1500.0), crooked: r.f().powi(3), civic: r.range(0.1, 1.0),
                    stash: None, robbed: None, car: None, left_car: None, body: [1.0; 6], partner: None, friends: vec![], grudges: vec![],
                    timid: r.f(), temper: r.f().powi(3), shock: 0.0, grief: 0.0, off_until: 0, plan: None, strikes: 0, why_late: None, jitter: v2(r.range(-0.6, 0.6), r.range(-0.6, 0.6)), until: 0, day_job: 0,
                };
                w.people.push(p);
            }
        }
        let n = w.people.len();
        for i in 0..n {
            for _ in 0..3 { let f = w.rng.below(n); if f != i { w.people[i].friends.push(f); } }
            if i + 1 < n && w.people[i].partner.is_none() && w.people[i + 1].home == w.people[i].home && w.rng.chance(0.3) {
                w.people[i].partner = Some(i + 1);
                w.people[i + 1].partner = Some(i);
            }
            if w.rng.chance(0.4) { w.buy_car(i); }
        }
        // the precinct
        let hq = of(&w, &[Kind::Police])[0];
        for k in 0..8 {
            let officer = w.rng.below(n);
            let officer = (officer..n).chain(0..officer).find(|&o| w.people[o].car.is_none() && !w.units.iter().any(|u| u.officer == o)).unwrap();
            let Some(spot) = w.map.free_spot(w.map.buildings[hq].door) else { break };
            let car = w.new_car(Body::Sedan, Paint::White, officer, spot);
            w.map.spots[spot].car = None;
            w.cars[car].spot = None;
            w.cars[car].police = true;
            w.cars[car].driver = Some(officer);
            let p = &mut w.people[officer];
            p.act = Act::Drive(car);
            p.job = None;
            p.crooked = 0.0;
            p.eyes = Eyes::Normal;
            w.units.push(Unit { car, officer, duty: Duty::Patrol, sharp: k % 3 == 0, think: 0 });
        }
        w.hire_firms();
        if with_player {
            let me = (0..n).filter(|&i| w.people[i].car.is_none() && matches!(w.people[i].act, Act::Inside(_)))
                .min_by(|&a, &b| w.people[a].pos.dist(v2(90.0, SIZE * 0.5)).total_cmp(&w.people[b].pos.dist(v2(90.0, SIZE * 0.5)))).unwrap();
            // let the city wake up and have a whole day before you ruin its night
            w.player = Some(me);
            let p = &mut w.people[me];
            p.name = "You".into();
            p.act = Act::Player;
            p.job = None;
            p.crooked = 0.0;
        }
        w
    }

    pub(crate) fn new_car(&mut self, body: Body, paint: Paint, owner: usize, spot: usize) -> usize {
        self.next_plate += 1 + self.rng.below(40) as u32;
        let s = &mut self.map.spots[spot];
        s.car = Some(self.cars.len());
        self.cars.push(Car {
            pos: s.pos, vel: V2::default(), heading: DIRS[s.dir].angle(), body, paint, plate: self.next_plate, owner,
            spot: Some(spot), driver: None, way: VecDeque::new(), dest_spot: None, hot: None, police: false,
            stuck: 0, throttle: 0.0, steer: 0.0, slide: false, flee: false, dark: false, hold: 0, dents: 0, bodies: 0, blood: vec![],
        });
        self.cars.len() - 1
    }
    pub(crate) fn buy_car(&mut self, who: usize) {
        let door = self.map.buildings[self.people[who].home].door;
        let Some(spot) = self.map.free_spot(door) else { return };
        let body = *self.rng.pick(&[Body::Hatch, Body::Hatch, Body::Sedan, Body::Sedan, Body::Sedan, Body::Van, Body::Pickup, Body::Sports]);
        let paint = *self.rng.pick(CAR_PAINTS);
        let c = self.new_car(body, paint, who, spot);
        self.people[who].car = Some(c);
        self.people[who].left_car = Some(spot);
    }
}
