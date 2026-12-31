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

fn sit_and_wait(seed: u64) {
    let (mut w, me) = thief_at(seed, 9);
    let end = w.tick + DAY / 6;
    while w.tick < end && w.people[me].act != Act::Jail { w.step(Input::default()); }
    for e in w.events.iter().filter(|e| e.what.contains("ou ") && e.kind != Note::Work).take(12) { println!("{} {}", World::clock(e.tick), e.what); }
    assert_eq!(w.people[me].act, Act::Jail, "sat in a stolen car for four hours in broad daylight and got away with it");
}
#[test]
fn idiot_thief_gets_caught_a() { sit_and_wait(1) }
#[test]
fn idiot_thief_gets_caught_b() { sit_and_wait(2) }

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
