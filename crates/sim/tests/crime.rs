//! Commit crimes, check there are consequences.
use sim::{DAY, HOUR, Input, Note, World, geom::V2, life::Act};

fn thief_at(seed: u64, hour: u64) -> (World, usize) {
    let mut w = World::new(seed, true);
    while w.tick < hour * HOUR { w.step(Input::default()); }
    let me = w.player.unwrap();
    let at = w.people[me].pos;
    let c = (0..w.cars.len()).filter(|&c| w.cars[c].spot.is_some()).min_by(|&a, &b| w.cars[a].pos.dist(at).total_cmp(&w.cars[b].pos.dist(at))).unwrap();
    w.people[me].pos = w.cars[c].pos + V2::from_angle(w.cars[c].heading).right() * 2.0;
    w.step(Input { act: true, ..Default::default() });
    assert_eq!(w.people[me].act, Act::Drive(c), "could not even steal a parked car");
    (w, me)
}

fn sit_and_wait(seed: u64) -> bool {
    let (mut w, me) = thief_at(seed, 9);
    let end = w.tick + DAY / 6;
    while w.tick < end && w.people[me].act != Act::Jail { w.step(Input::default()); }
    w.people[me].act == Act::Jail
}
/// Sitting in the car you just stole, in daylight, for four hours. Vague witnesses can
/// still save you ("a yellow car"), so not every city has to manage it. Most should.
#[test]
fn idiot_thieves_mostly_get_caught() {
    let r = std::thread::scope(|s| [1, 2, 3, 4, 5, 6, 7, 8].map(|n| s.spawn(move || sit_and_wait(n))).map(|t| t.join().unwrap()));
    println!("caught: {r:?}");
    assert!(r.iter().filter(|c| **c).count() >= 5);
}

#[test]
fn car_drives() {
    let (mut w, me) = thief_at(3, 6);
    let c = w.people[me].driving().unwrap();
    let from = w.cars[c].pos;
    let mut top = 0.0f32;
    for _ in 0..80 { w.step(Input { y: -1.0, ..Default::default() }); top = top.max(w.cars[c].vel.len()); }
    println!("4s flat out: {:.0}m, {:.0} km/h", w.cars[c].pos.dist(from), top * 3.6);
    assert!(top > 8.0);
}

/// Everyone who gets arrested must actually have been driving something stolen,
/// and the same colour mistakes that make the game must keep happening.
fn week(seed: u64) -> (usize, usize) {
    let mut w = World::new(seed, false);
    for _ in 0..DAY * 5 / 2 { w.step(Input::default()); }
    let arrests: Vec<_> = (0..w.events.len()).filter(|&i| w.events[i].kind == Note::Arrest).collect();
    for &a in &arrests { assert!(w.blame(a as u32).iter().any(|&e| w.events[e as usize].kind == Note::Theft), "arrest with no theft behind it"); }
    let wrong = w.events.iter().filter(|e| e.kind == Note::Witness && e.what.contains("[it was")).count();
    // parking bookkeeping: every parked car agrees with its spot
    for (i, c) in w.cars.iter().enumerate() { if let Some(s) = c.spot { assert_eq!(w.map.spots[s].car, Some(i), "car {i} thinks it is parked in someone else's spot"); } }
    (arrests.len(), wrong)
}
#[test]
fn thieves_get_caught_and_witnesses_get_it_wrong() {
    let r = std::thread::scope(|s| [1, 2, 3, 4].map(|n| s.spawn(move || week(n))).map(|t| t.join().unwrap()));
    println!("(arrests, wrong colours) per seed: {r:?}");
    assert!(r.iter().map(|x| x.0).sum::<usize>() > 0, "perfect criminals");
    assert!(r.iter().all(|x| x.1 > 0), "perfect eyewitnesses");
}

/// A monkey at the keyboard for six hours. Nothing may panic, go NaN or leave the map.
#[test]
fn monkey() {
    std::thread::scope(|s| for seed in 10..16 { s.spawn(move || {
        let mut w = World::new(seed, true);
        let mut r = sim::rng::Rng::new(seed);
        let me = w.player.unwrap();
        let (mut input, mut thefts) = (Input::default(), 0);
        for t in 0..DAY / 2 {
            if t % 25 == 0 { input = Input { x: r.below(3) as f32 - 1.0, y: if r.chance(0.7) { -1.0 } else { 1.0 }, brake: r.chance(0.1), sprint: true, act: false, lights: r.chance(0.05) }; }
            input.act = r.chance(if w.people[me].driving().is_some() { 0.0005 } else { 0.05 });
            w.step(input);
            let p = w.people[me].pos;
            assert!(p.x.is_finite() && p.y.is_finite(), "seed {seed}: player went to NaN");
            if !matches!(w.people[me].act, Act::Jail | Act::Hospital) { assert!(p.x > -3.0 && p.y > -3.0 && p.x < sim::map::SIZE + 3.0 && p.y < sim::map::SIZE + 3.0, "seed {seed}: escaped the map at {p:?}"); }
        }
        for e in &w.events { if e.what.starts_with("You smash") || e.what.starts_with("You drag") { thefts += 1; } }
        let n = |k| w.events.iter().filter(|e| e.kind == k && e.what.contains("you")).count();
        println!("monkey {seed}: {thefts} thefts, {} arrests, {} deaths in town", n(Note::Arrest), w.events.iter().filter(|e| e.kind == Note::Death).count());
    }); });
}

#[test]
fn speeding_kills() {
    let (mut w, me) = thief_at(1, 9);
    let c = w.people[me].driving().unwrap();
    let v = (0..w.people.len()).find(|&p| p != me && w.people[p].partner.is_some() && matches!(w.people[p].act, Act::Inside(_))).unwrap();
    // middle of a junction, nothing to hide behind
    let at = sim::map::node_pos((2, 2));
    w.cars[c].pos = at;
    w.cars[c].heading = 0.0;
    w.cars[c].vel = sim::geom::v2(28.0, 0.0);
    w.people[v].pos = at + sim::geom::v2(6.0, 0.0);
    w.people[v].act = Act::Walk;
    for _ in 0..10 { w.step(Input { y: -1.0, ..Default::default() }); }
    assert_eq!(w.people[v].act, Act::Dead);
    assert!(w.events.iter().any(|e| e.kind == Note::Life && e.what.contains("widowed")));
}

/// The pitch: steal a car, ruin a life.
#[test]
fn theft_makes_people_late() {
    let r = std::thread::scope(|s| [1, 2, 3, 4, 5, 6].map(|seed| s.spawn(move || {
        let mut w = World::new(seed, false);
        for _ in 0..DAY * 4 { w.step(Input::default()); }
        let hit: Vec<u32> = (0..w.events.len() as u32).filter(|&e| w.events[e as usize].kind == Note::Work && w.blame(e).iter().any(|&b| w.events[b as usize].kind == Note::Theft)).collect();
        for &e in hit.iter().take(2) { println!("--{}", w.blame(e).iter().map(|&b| format!("\n  {} {}", World::clock(w.events[b as usize].tick), w.events[b as usize].what)).collect::<String>()); }
        for e in w.events.iter().filter(|e| e.what.contains("finds an empty")) { assert!(e.cause.is_some(), "seed {seed}: a car evaporated: {} {}", World::clock(e.tick), e.what); }
        (hit.len(), hit.iter().filter(|&&e| w.events[e as usize].what.contains("fires")).count())
    })).map(|t| t.join().unwrap()));
    println!("(late, fired) because of a theft: {r:?}");
    assert!(r.iter().map(|x| x.0).sum::<usize>() > 0);
}

/// Killing somebody has to matter more than the car you did it with.
#[test]
fn murder_is_noticed() {
    let (mut w, me) = thief_at(2, 9);
    let c = w.people[me].driving().unwrap();
    let at = sim::map::node_pos((3, 3));
    for k in 0..3 {
        let v = (0..w.people.len()).find(|&p| p != me && matches!(w.people[p].act, Act::Inside(_))).unwrap();
        w.cars[c].pos = at;
        w.cars[c].heading = 0.0;
        w.cars[c].vel = sim::geom::v2(28.0, 0.0);
        w.people[v].pos = at + sim::geom::v2(6.0, 0.0);
        w.people[v].act = Act::Walk;
        for _ in 0..10 { w.step(Input::default()); }
        assert_eq!(w.people[v].act, Act::Dead, "victim {k} walked it off");
    }
    let end = w.tick + DAY / 6;
    while w.tick < end && w.people[me].act != Act::Jail { w.step(Input::default()); }
    let e = w.events.iter().find(|e| e.kind == Note::Arrest && e.what.contains("arrests you")).expect("three murders and nobody came");
    println!("{}", e.what);
    // bystanders are welcome to join in, so at least the three
    let n: u32 = e.what.split("with ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).expect("no bodies on the charge sheet");
    assert!(n >= 3);
    let plate = w.cars[c].plate;
    assert!(w.cases.iter().all(|q| q.closed || q.plate != Some(plate)), "owner is about to be fined for your murders");
}
