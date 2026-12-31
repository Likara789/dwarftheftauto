//! Light, paint and eyes. Paint is a reflectance curve, a lamp is an emission curve,
//! an eye integrates the product. Light is linear, so every paint x lamp pair is
//! precomputed and a scene is just a weighted sum of table rows.
use std::sync::OnceLock;

pub const BANDS: usize = 31; // 400..=700nm in 10nm steps

fn nm(i: usize) -> f32 {
    400.0 + 10.0 * i as f32
}
fn bump(l: f32, mu: f32, lo: f32, hi: f32) -> f32 {
    let t = (l - mu) / if l < mu { lo } else { hi };
    (-0.5 * t * t).exp()
}
/// smooth step up around `mu`
fn rise(l: f32, mu: f32, w: f32) -> f32 {
    1.0 / (1.0 + (-(l - mu) / w).exp())
}
fn planck(l: f32, k: f32) -> f32 {
    let f = |l: f32| (560.0 / l).powi(5) / ((1.4388e7 / (l * k)).exp() - 1.0);
    f(l) / f(560.0)
}

/// CIE 1931 observer, multi-lobe gaussian fit (Wyman, Sloan, Shirley 2013),
/// plus the scotopic (rod) curve in the last slot.
fn observer(l: f32) -> [f32; 4] {
    [
        1.056 * bump(l, 599.8, 37.9, 31.0) + 0.362 * bump(l, 442.0, 16.0, 26.7)
            - 0.065 * bump(l, 501.1, 20.4, 26.2),
        0.821 * bump(l, 568.8, 46.9, 40.5) + 0.286 * bump(l, 530.9, 16.3, 31.1),
        1.217 * bump(l, 437.0, 11.8, 36.0) + 0.681 * bump(l, 459.0, 26.0, 13.8),
        bump(l, 507.0, 40.0, 38.0),
    ]
}

pub const LAMPS: usize = 6;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lamp {
    Day,
    Moon,
    /// low pressure sodium: one wavelength, zero hue, maximum crime
    Lps,
    /// high pressure sodium: leaks a little colour
    Hps,
    Led,
    Halogen,
}
pub const ALL_LAMPS: [Lamp; LAMPS] =
    [Lamp::Day, Lamp::Moon, Lamp::Lps, Lamp::Hps, Lamp::Led, Lamp::Halogen];

impl Lamp {
    pub fn name(self) -> &'static str {
        ["daylight", "moonlight", "low-pressure sodium", "high-pressure sodium", "white LED", "headlights"]
            [self as usize]
    }
    fn emit(self, l: f32) -> f32 {
        match self {
            Lamp::Day => planck(l, 6200.0),
            Lamp::Moon => planck(l, 4200.0),
            Lamp::Lps => if (l - 590.0).abs() < 1.0 { 1.0 } else { 0.0 },
            Lamp::Hps => {
                0.05 + 0.75 * bump(l, 569.0, 6.0, 6.0) + bump(l, 598.0, 12.0, 14.0)
                    + 0.18 * bump(l, 498.0, 5.0, 5.0) + 0.15 * bump(l, 620.0, 20.0, 45.0)
            }
            Lamp::Led => bump(l, 452.0, 9.0, 11.0) + 0.75 * bump(l, 560.0, 45.0, 62.0),
            Lamp::Halogen => planck(l, 3100.0),
        }
    }
}

macro_rules! paints {
    ($($id:ident $name:literal $f:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Paint { $($id),* }
        pub const ALL_PAINTS: &[Paint] = &[$(Paint::$id),*];
        impl Paint {
            pub fn name(self) -> &'static str { match self { $(Paint::$id => $name),* } }
            fn reflect(self, l: f32) -> f32 { let f: fn(f32) -> f32 = match self { $(Paint::$id => $f),* }; f(l) }
        }
    };
}
paints! {
    // cars and shirts
    Black "black" |_| 0.03;
    Gray "gray" |_| 0.20;
    Silver "silver" |_| 0.48;
    White "white" |_| 0.86;
    Red "red" |l| 0.03 + 0.62 * rise(l, 608.0, 7.0);
    Orange "orange" |l| 0.04 + 0.72 * rise(l, 575.0, 9.0);
    Yellow "yellow" |l| 0.05 + 0.78 * rise(l, 515.0, 10.0);
    Green "green" |l| 0.04 + 0.36 * bump(l, 530.0, 28.0, 26.0);
    Blue "blue" |l| 0.05 + 0.50 * bump(l, 468.0, 45.0, 26.0);
    Purple "purple" |l| 0.08 + 0.40 * bump(l, 430.0, 40.0, 28.0) + 0.42 * rise(l, 635.0, 9.0);
    Brown "brown" |l| 0.03 + 0.16 * rise(l, 585.0, 16.0);
    // the city itself
    Asphalt "asphalt" |l| 0.07 + 0.01 * rise(l, 560.0, 60.0);
    Concrete "concrete" |l| 0.27 + 0.06 * rise(l, 540.0, 50.0);
    Grass "grass" |l| 0.03 + 0.12 * bump(l, 550.0, 28.0, 30.0) + 0.25 * rise(l, 695.0, 8.0);
    Brick "brick" |l| 0.06 + 0.24 * rise(l, 592.0, 14.0);
    Tar "roof tar" |_| 0.11;
    Tin "tin roof" |l| 0.32 - 0.05 * rise(l, 560.0, 40.0);
    SkinA "light skin" |l| 0.28 + 0.34 * rise(l, 585.0, 22.0);
    SkinB "brown skin" |l| 0.10 + 0.20 * rise(l, 595.0, 25.0);
    SkinC "dark skin" |l| 0.04 + 0.09 * rise(l, 600.0, 28.0);
}
pub const CAR_PAINTS: &[Paint] = &[
    Paint::Black, Paint::Gray, Paint::Silver, Paint::White, Paint::Red, Paint::Orange,
    Paint::Yellow, Paint::Green, Paint::Blue, Paint::Purple, Paint::Brown,
];

/// XYZ + scotopic, for one paint under one unit of one lamp.
pub type Resp = [f32; 4];
pub struct Tables {
    pub paint: Vec<[Resp; LAMPS]>,
    /// a perfect white card under each lamp: what the eye adapts to
    pub white: [Resp; LAMPS],
}

pub fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let integrate = |lamp: Lamp, refl: &dyn Fn(f32) -> f32| {
            let mut out = [0.0; 4];
            let mut lum = 0.0;
            for i in 0..BANDS {
                let l = nm(i);
                let o = observer(l);
                let e = lamp.emit(l);
                lum += e * o[1];
                for k in 0..4 {
                    out[k] += e * refl(l) * o[k];
                }
            }
            // one unit of any lamp = white card at Y 1
            out.map(|v| v / lum)
        };
        Tables {
            paint: ALL_PAINTS
                .iter()
                .map(|p| ALL_LAMPS.map(|l| integrate(l, &|x| p.reflect(x))))
                .collect(),
            white: ALL_LAMPS.map(|l| integrate(l, &|_| 1.0)),
        }
    })
}

/// How much of each lamp is landing somewhere.
pub type Light = [f32; LAMPS];

fn mix(rows: &[Resp; LAMPS], light: &Light) -> Resp {
    let mut o = [0.0; 4];
    for (r, w) in rows.iter().zip(light) {
        for k in 0..4 {
            o[k] += r[k] * w;
        }
    }
    o
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Eyes {
    Normal,
    Deuteranope,
    Protanope,
}

fn cones(c: &Resp) -> [f32; 3] {
    let [x, y, z, _] = *c;
    [
        0.38971 * x + 0.68898 * y - 0.07868 * z,
        -0.22981 * x + 1.18340 * y + 0.04641 * z,
        z,
    ]
}

/// What a brain reports: lightness 0..100, a/b opponent axes.
#[derive(Clone, Copy, Debug)]
pub struct Percept {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

/// Look at `paint` lit by `light` with an eye adapted to that light.
/// Nothing here special-cases sodium: a single wavelength excites the cones in one
/// fixed ratio whatever it bounced off, so adaptation divides the hue out by itself.
pub fn perceive(paint: Paint, light: &Light, eyes: Eyes) -> Percept {
    let t = tables();
    let c = mix(&t.paint[paint as usize], light);
    let w = mix(&t.white, light);
    let (cc, wc) = (cones(&c), cones(&w));
    let mut r = [0.0; 3];
    for k in 0..3 {
        // a sliver of neural noise floor, so a starved cone reads as "no idea", not as blue
        let floor = 0.05 * w[1].max(1e-6);
        r[k] = (cc[k].max(0.0) + floor * c[1] / w[1].max(1e-6)) / (wc[k].max(0.0) + floor);
    }
    match eyes {
        Eyes::Normal => {}
        Eyes::Deuteranope => r[1] = r[0],
        Eyes::Protanope => r[0] = r[1],
    }
    // cones -> XYZ relative to white (inverse Hunt-Pointer-Estevez)
    let x = 1.91020 * r[0] - 1.11212 * r[1] + 0.20191 * r[2];
    let y = 0.37095 * r[0] + 0.62905 * r[1];
    let z = r[2];
    // below ~street-light levels the rods take over: no hue, and reds die first
    let photopic = (w[1] / (w[1] + 0.02)).powi(2);
    let rod = c[3] / w[3].max(1e-6);
    let f = |t: f32| {
        let t = t.max(0.0);
        if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 }
    };
    let yy = y * photopic + rod * (1.0 - photopic);
    // two cone types means one hue axis
    let red_green = if eyes == Eyes::Normal { 500.0 } else { 0.0 };
    Percept {
        l: 116.0 * f(yy) - 16.0,
        a: red_green * (f(x) - f(y)) * photopic,
        b: 200.0 * (f(y) - f(z)) * photopic,
    }
}

impl Percept {
    /// The word that comes out of the witness's mouth.
    pub fn word(&self) -> Paint {
        let chroma = self.a.hypot(self.b);
        if chroma < 13.0 {
            return match self.l {
                l if l < 27.0 => Paint::Black,
                l if l < 62.0 => Paint::Gray,
                l if l < 84.0 => Paint::Silver,
                _ => Paint::White,
            };
        }
        let hue = self.b.atan2(self.a).to_degrees().rem_euclid(360.0);
        match hue {
            h if h < 45.0 => if self.l < 34.0 && chroma < 34.0 { Paint::Brown } else { Paint::Red },
            h if h < 78.0 => if self.l < 45.0 { Paint::Brown } else { Paint::Orange },
            h if h < 112.0 => if self.l < 38.0 { Paint::Brown } else { Paint::Yellow },
            h if h < 205.0 => Paint::Green,
            h if h < 299.0 => Paint::Blue,
            h if h < 345.0 => Paint::Purple,
            _ => Paint::Red,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(l: Lamp, k: f32) -> Light {
        let mut o = [0.0; LAMPS];
        o[l as usize] = k;
        o
    }

    #[test]
    fn chart() {
        for p in CAR_PAINTS {
            print!("{:8}", p.name());
            for l in ALL_LAMPS {
                let q = perceive(*p, &only(l, 1.0), Eyes::Normal);
                print!(" | {:7}{:4.0}{:5.0}{:5.0}", q.word().name(), q.l, q.a, q.b);
            }
            println!(" | deut {}", perceive(*p, &only(Lamp::Day, 1.0), Eyes::Deuteranope).word().name());
        }
    }

    #[test]
    fn paints_are_themselves_in_daylight() {
        for p in CAR_PAINTS {
            assert_eq!(perceive(*p, &only(Lamp::Day, 1.0), Eyes::Normal).word(), *p);
        }
    }

    #[test]
    fn sodium_kills_hue_and_purple_goes_gray() {
        for p in CAR_PAINTS {
            let q = perceive(*p, &only(Lamp::Lps, 1.0), Eyes::Normal);
            assert!(q.a.hypot(q.b) < 3.0, "{} kept its hue: {q:?}", p.name());
        }
        let w = perceive(Paint::Purple, &only(Lamp::Lps, 1.0), Eyes::Normal).word();
        assert!(matches!(w, Paint::Gray | Paint::Black), "{w:?}");
    }

    #[test]
    fn moonlight_does_not_rescue_sodium() {
        for k in [0.02, 0.1, 0.4] {
            let mut l = only(Lamp::Lps, k);
            l[Lamp::Moon as usize] = 0.002;
            let q = perceive(Paint::Purple, &l, Eyes::Normal);
            println!("lps {k}: {} {q:?}", q.word().name());
            assert!(matches!(q.word(), Paint::Gray | Paint::Black), "{k} {q:?}");
        }
    }

    #[test]
    fn nobody_sees_colour_by_moonlight() {
        let q = perceive(Paint::Red, &only(Lamp::Moon, 0.002), Eyes::Normal);
        assert!(q.a.hypot(q.b) < 13.0, "{q:?}");
    }
}
