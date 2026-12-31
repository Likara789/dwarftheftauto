use std::ops::*;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}
pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}
impl Add for V2 { type Output = V2; fn add(self, o: V2) -> V2 { v2(self.x + o.x, self.y + o.y) } }
impl Sub for V2 { type Output = V2; fn sub(self, o: V2) -> V2 { v2(self.x - o.x, self.y - o.y) } }
impl Mul<f32> for V2 { type Output = V2; fn mul(self, k: f32) -> V2 { v2(self.x * k, self.y * k) } }
impl AddAssign for V2 { fn add_assign(&mut self, o: V2) { *self = *self + o } }
impl V2 {
    pub fn len(self) -> f32 { self.x.hypot(self.y) }
    pub fn dot(self, o: V2) -> f32 { self.x * o.x + self.y * o.y }
    pub fn cross(self, o: V2) -> f32 { self.x * o.y - self.y * o.x }
    pub fn dist(self, o: V2) -> f32 { (self - o).len() }
    pub fn norm(self) -> V2 { let l = self.len(); if l > 1e-6 { self * (1.0 / l) } else { V2::default() } }
    /// y is down, so this is the driver's right hand
    pub fn right(self) -> V2 { v2(-self.y, self.x) }
    pub fn angle(self) -> f32 { self.y.atan2(self.x) }
    pub fn from_angle(a: f32) -> V2 { v2(a.cos(), a.sin()) }
}
/// wrap to -pi..pi
pub fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}
