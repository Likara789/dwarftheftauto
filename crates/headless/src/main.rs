//! Run the city with nobody watching: headless [days] [seed]
use sim::{DAY, Input, Note, World, law::Duty, life::Act};
use std::{collections::BTreeMap, time::Instant};

fn main() {
    let arg = |n: usize, d: u64| std::env::args().nth(n).and_then(|a| a.parse().ok()).unwrap_or(d);
    let (days, seed) = (arg(1, 3), arg(2, 1));
    let mut w = World::new(seed, false);
    println!("seed {seed}: {} people, {} cars, {} buildings", w.people.len(), w.cars.len(), w.map.buildings.len());
    let t = Instant::now();
    let (mut peak, mut stuck) = (0, 0u64);
    for _ in 0..days * DAY {
        w.step(Input::default());
        peak = peak.max(w.moving.len());
        stuck += w.moving.iter().filter(|&&c| w.cars[c].stuck > 400).count() as u64;
    }
    let el = t.elapsed().as_secs_f32();
    let mut kinds: BTreeMap<Note, u32> = BTreeMap::new();
    for e in &w.events { *kinds.entry(e.kind).or_default() += 1; }
    println!("{days} days in {el:.1}s ({:.0}x real time), peak traffic {peak}, stuck car-ticks {stuck}", days as f32 * DAY as f32 * sim::DT / el);
    println!("{kinds:?}");
    let count = |f: &dyn Fn(&Act) -> bool| w.people.iter().filter(|p| f(&p.act)).count();
    println!("dead {} jail {} hospital {} jobless {} carless-owners-of-hot {} chasing {}", count(&|a| *a == Act::Dead), count(&|a| *a == Act::Jail), count(&|a| *a == Act::Hospital),
        w.people.iter().filter(|p| p.job.is_none()).count(), w.cars.iter().filter(|c| c.hot.is_some()).count(), w.units.iter().filter(|u| matches!(u.duty, Duty::Chase { .. })).count());
    let lied = w.events.iter().filter(|e| e.kind == Note::Witness && e.what.contains("[it was")).count();
    println!("witnesses who got the colour wrong: {lied}");
    println!("hash {:016x}", w.hash());
    // longest chains of blame
    let mut chains: Vec<_> = (0..w.events.len() as u32).map(|e| w.blame(e)).collect();
    let juicy = |c: &Vec<u32>| c.iter().map(|&e| match w.events[e as usize].kind { Note::Innocent | Note::Arrest => 4, Note::Work | Note::Theft | Note::Money => 2, Note::Hurt => 0, _ => 1 }).sum::<usize>();
    chains.sort_by_key(|c| std::cmp::Reverse(juicy(c)));
    let mut used = std::collections::BTreeSet::new();
    let mut shown = 0;
    for c in chains {
        if !used.insert(c[0]) { continue; }
        println!("---");
        for e in c { let e = &w.events[e as usize]; println!("  {}  {}", World::clock(e.tick), e.what); }
        shown += 1;
        if shown == 6 { break; }
    }
}
