use crate::{geom::V2, map::SIZE};
const CELL: f32 = 16.0;
const W: usize = (SIZE / CELL) as usize + 1;
/// Buckets of ids by position.
pub struct Grid(Vec<Vec<u32>>);
impl Default for Grid { fn default() -> Self { Grid(vec![vec![]; W * W]) } }
fn c(v: f32) -> usize { ((v / CELL).max(0.0) as usize).min(W - 1) }
impl Grid {
    pub fn clear(&mut self) { for b in &mut self.0 { b.clear(); } }
    pub fn put(&mut self, p: V2, id: usize) { self.0[c(p.y) * W + c(p.x)].push(id as u32); }
    /// Everything in buckets touching the radius. Callers check the exact distance.
    pub fn near(&self, p: V2, r: f32, mut f: impl FnMut(usize)) {
        for y in c(p.y - r)..=c(p.y + r) { for x in c(p.x - r)..=c(p.x + r) {
            for &i in &self.0[y * W + x] { f(i as usize); }
        } }
    }
}
