//! Run the city with nobody watching: headless [days] [seed]
//! headless massacre [days] [seed]   the butcher kills half the city, then it gets [days] to cope
//! headless control [days] [seed] [head start in days]   same city, player stands still
use sim::{DAY, Input, Note, World, law::Duty, life::Act};
use std::{collections::BTreeMap, time::Instant};

fn census(w: &World, label: &str, from: usize) {
    let n = |f: &dyn Fn(&sim::life::Person) -> bool| w.people.iter().filter(|p| f(p)).count();
    let ev = |k: Note| w.events[from..].iter().filter(|e| e.kind == k).count();
    let alive = |p: &sim::life::Person| !matches!(p.act, Act::Dead | Act::Gone);
    let said = |s: &str| w.events[from..].iter().filter(|e| e.what.contains(s)).count();
    println!("{} {label:9} alive {:3} | working {:3} vacancies {:3} | widowed {:3} | thefts {:3} reports {:4} fired {:3} hired {:3} | arrests {:3} innocent {:3} | broke {:3} avg ${:.0} | fear {:.2} left {:3} closed {:2} words {:2} blows {:2} complaints {:2}",
        World::clock(w.tick), n(&|p| alive(p)), n(&|p| alive(p) && p.job.is_some()), w.vacancies.len(), w.events.iter().filter(|e| e.what.ends_with("is widowed")).count(),
        ev(Note::Theft), ev(Note::Report), w.events[from..].iter().filter(|e| e.kind == Note::Work && e.what.contains(" fires ")).count(),
        w.events[from..].iter().filter(|e| e.what.contains("gets a job")).count(), ev(Note::Arrest), ev(Note::Innocent),
        n(&|p| alive(p) && p.cash < 0.0), w.people.iter().filter(|p| alive(p)).map(|p| p.cash).sum::<f32>() / n(&|p| alive(p)).max(1) as f32,
        (0..w.people.len()).filter(|&i| !w.gone(i)).map(|i| w.fear(i)).sum::<f32>() / n(&|p| alive(p)).max(1) as f32, n(&|p| p.act == Act::Gone),
        w.firms.iter().flatten().filter(|f| f.closed).count(), said("shouts until") + said("has words"), said(" hits ") + said("stabbed"), said("files a complaint"));
}

fn massacre(days: u64, seed: u64, head: Option<u64>) {
    let mut w = World::new(seed, true);
    let total = w.people.len();
    let mut bot = sim::butcher::Butcher::default();
    let dead = |w: &World| w.people.iter().filter(|p| p.act == Act::Dead).count();
    let start = w.tick;
    let mut from = 0;
    let (mut jail, mut wheels) = (0u64, 0u64);
    loop {
        let input = if head.is_none() { bot.play(&w) } else { Input::default() };
        w.step(input);
        let me = &w.people[w.player.unwrap()];
        jail += (me.act == Act::Jail) as u64;
        wheels += me.driving().is_some() as u64;
        let t = w.tick - start;
        if t % DAY == 0 { census(&w, "killing", from); from = w.events.len(); }
        if head.map_or(dead(&w) * 2 >= total || t > 12 * DAY, |h| t >= h) { break; }
    }
    let me = |s: &str| w.events.iter().filter(|e| e.what.starts_with(s)).count();
    println!("== seed {seed}: {} of {total} dead after {:.1} days ({} ticks). stole {} cars, arrested {} times, {:.0}% of the time at the wheel, {:.0}% in a cell", dead(&w), (w.tick - start) as f32 / DAY as f32, w.tick - start,
        me("You smash") + me("You drag"), w.events.iter().filter(|e| e.kind == Note::Arrest && e.what.contains("arrests you")).count(), wheels as f32 * 100.0 / (w.tick - start) as f32, jail as f32 * 100.0 / (w.tick - start) as f32);
    from = w.events.len();
    let mark = from;
    for _ in 0..days {
        for _ in 0..DAY { w.step(Input::default()); }
        census(&w, "after", from);
        from = w.events.len();
    }
    let mut kinds: BTreeMap<Note, u32> = BTreeMap::new();
    for e in &w.events[mark..] { *kinds.entry(e.kind).or_default() += 1; }
    println!("week after: {kinds:?}");
    if let Ok(path) = std::env::var("LOG") {
        let lines: Vec<String> = w.events.iter().enumerate().map(|(i, e)| format!("{i} <{}> {} [{:?}] {}", e.cause.map_or("-".into(), |c| c.to_string()), World::clock(e.tick), e.kind, e.what)).collect();
        std::fs::write(path, lines.join("\n")).unwrap();
    }
}

fn main() {
    let word = std::env::args().nth(1).unwrap_or_default();
    if word == "massacre" || word == "control" {
        let a = |n: usize| std::env::args().nth(n).and_then(|a| a.parse().ok());
        return massacre(a(2).unwrap_or(7), a(3).unwrap_or(1), (word == "control").then(|| a(4).unwrap_or(DAY)));
    }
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
