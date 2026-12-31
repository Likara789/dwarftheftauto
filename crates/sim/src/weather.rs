//! Rain. A pure function of seed and time, so it costs the city no luck and no memory.
use crate::{HOUR, World, rng::Rng};

const SLOT: u64 = 8 * HOUR;
/// how long a proper puddle takes to vanish
const DRY: f32 = 10.0 * HOUR as f32;

/// (start, end, how hard) of the shower in this third of a day, if there is one
fn shower(seed: u64, slot: u64) -> Option<(f32, f32, f32)> {
    let mut r = Rng::new(seed ^ slot.wrapping_mul(0xA24B_AED4_963E_E407) ^ 0x5EA);
    if !r.chance(0.4) { return None; }
    let start = (slot * SLOT) as f32 + r.range(0.0, 3.5) * HOUR as f32;
    Some((start, start + r.range(1.0, 4.5) * HOUR as f32, r.range(0.4, 1.0)))
}

impl World {
    /// 0 = dry sky, 1 = biblical
    pub fn rain(&self) -> f32 {
        let t = self.tick as f32;
        shower(self.seed, self.tick / SLOT).map_or(0.0, |(a, b, k)| if t < a || t > b { 0.0 } else { k * ((t - a).min(b - t) / 900.0).min(1.0) })
    }
    /// How much of it is still lying in the road.
    pub fn wet(&self) -> f32 {
        let (t, now) = (self.tick as f32, self.tick / SLOT);
        (now.saturating_sub(2)..=now).filter_map(|s| shower(self.seed, s)).map(|(a, b, k)| {
            let full = k * ((t.min(b) - a) / HOUR as f32).clamp(0.0, 1.0);
            full * (1.0 - (t - b).max(0.0) / DRY).max(0.0)
        }).fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    #[test]
    fn it_rains_and_then_it_stops() {
        for seed in 1..5 {
            let mut w = World::new(seed, false);
            let (mut rained, mut dry, mut line) = (0, 0, String::new());
            for h in 0..24 * 20 {
                w.tick = h * HOUR;
                let (r, p) = (w.rain(), w.wet());
                assert!((0.0..=1.0).contains(&p) && (0.0..=1.0).contains(&r));
                rained += (r > 0.0) as u32;
                dry += (p == 0.0) as u32;
                if h < 48 { line.push(if r > 0.0 { '|' } else if p > 0.3 { 'o' } else if p > 0.0 { '.' } else { ' ' }); }
            }
            println!("seed {seed} [{line}] raining {rained}h, bone dry {dry}h of 480");
            assert!(rained > 20 && dry > 40);
        }
    }
}
