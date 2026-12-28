//! Weighted orthonormal DCT-II on 32 px tiles. Each candidate changes only
//! the tiles containing its visible ink. The residual lives in coefficient space.
use std::f64::consts::PI;

const SIDE: usize = 32;
const BAND: usize = 6;
const MODES: usize = BAND * BAND;
type Spectrum = [f64; MODES];
type Stamp = [(usize, f64)];

pub struct Dct {
    blocks: Vec<Vec<usize>>,
    residual: Vec<Spectrum>,
    // Each pixel contributes one precomputed column of the weighted DCT.
    columns: Vec<Spectrum>,
    address: Vec<(usize, usize)>,
}

impl Dct {
    pub fn new(target: &[f64], width: usize, stamps: &[Vec<(usize, f64)>]) -> Self {
        let height = target.len() / width;
        let across = width.div_ceil(SIDE);
        let count = across * height.div_ceil(SIDE);
        let mut residual = vec![[0.; MODES]; count];
        let mut columns = Vec::new();
        let mut address = vec![(0, 0); target.len()];
        // At most four tile shapes, even when both edges are partial.
        let mut shapes = std::collections::HashMap::new();
        for (b, block) in residual.iter_mut().enumerate() {
            let x0 = b % across * SIDE;
            let y0 = b / across * SIDE;
            let w = SIDE.min(width - x0);
            let h = SIDE.min(height - y0);
            let start = *shapes.entry((w, h)).or_insert_with(|| {
                let offset = columns.len();
                columns.extend((0..w * h).map(|i| basis(i % w, i / w, w, h)));
                offset
            });
            for y in 0..h {
                for x in 0..w {
                    let i = (y0 + y) * width + x0 + x;
                    let index = start + y * w + x;
                    address[i] = (b, index);
                    let column = &columns[index];
                    for (r, c) in block.iter_mut().zip(column) {
                        *r += target[i] * c;
                    }
                }
            }
        }
        let mut blocks = vec![Vec::new(); count];
        for (j, stamp) in stamps.iter().enumerate() {
            for &(i, _) in stamp {
                let ids = &mut blocks[address[i].0];
                if ids.last() != Some(&j) {
                    ids.push(j);
                }
            }
        }
        Self {
            blocks,
            residual,
            columns,
            address,
        }
    }

    fn contribution(&self, stamp: &Stamp, ink: &[f64]) -> Delta {
        let mut delta = Delta::default();
        for &(i, alpha) in stamp {
            let (b, p) = self.address[i];
            let d = delta.tile(b);
            let a = alpha * (1. - ink[i]);
            for (v, c) in d.iter_mut().zip(&self.columns[p]) {
                *v += a * c;
            }
        }
        delta
    }

    pub fn gain(&self, stamp: &Stamp, ink: &[f64]) -> f64 {
        let delta = self.contribution(stamp, ink);
        // ||r||² - ||r - c||², including cross terms within each tile.
        let mut gain = 0.;
        for (b, s) in delta.tiles() {
            for (&r, &c) in self.residual[*b].iter().zip(s) {
                gain += c * (2. * r - c);
            }
        }
        gain
    }

    pub fn commit(&mut self, stamp: &Stamp, ink: &[f64], dirty: &mut Vec<usize>) {
        let delta = self.contribution(stamp, ink);
        for (b, s) in delta.tiles() {
            for (r, c) in self.residual[*b].iter_mut().zip(s) {
                *r -= c;
            }
            dirty.extend_from_slice(&self.blocks[*b]);
        }
    }
}

fn cosine(x: usize, k: usize, n: usize) -> f64 {
    if k >= n {
        return 0.;
    }
    let scale = if k == 0 { 1. } else { 2. };
    (scale / n as f64).sqrt() * (PI * (x as f64 + 0.5) * k as f64 / n as f64).cos()
}

fn basis(x: usize, y: usize, w: usize, h: usize) -> Spectrum {
    std::array::from_fn(|i| {
        let (u, v) = (i % BAND, i / BAND);
        let f2 = (u as f64 / w as f64).powi(2) + (v as f64 / h as f64).powi(2);
        let weight = if i == 0 { 0.08 } else { (-32. * f2).exp() };
        weight.sqrt() * cosine(x, u, w) * cosine(y, v, h)
    })
}

// A 24×24 glyph intersects at most four tiles.
#[derive(Default)]
struct Delta {
    ids: [usize; 4],
    values: [Option<Spectrum>; 4],
    len: usize,
}
impl Delta {
    fn tile(&mut self, b: usize) -> &mut Spectrum {
        let slot = self.ids[..self.len]
            .iter()
            .position(|&id| id == b)
            .unwrap_or_else(|| {
                let slot = self.len;
                self.ids[slot] = b;
                self.len += 1;
                slot
            });
        self.values[slot].get_or_insert([0.; MODES])
    }
    fn tiles(&self) -> impl Iterator<Item = (&usize, &Spectrum)> {
        self.ids[..self.len]
            .iter()
            .zip(self.values.iter().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A direct transform of the whole residual, including partial edge tiles.
    fn loss(residual: &[f64], width: usize) -> f64 {
        let height = residual.len() / width;
        let mut total = 0.;
        for y0 in (0..height).step_by(SIDE) {
            for x0 in (0..width).step_by(SIDE) {
                let w = SIDE.min(width - x0);
                let h = SIDE.min(height - y0);
                for v in 0..h.min(BAND) {
                    for u in 0..w.min(BAND) {
                        let mut coeff = 0.;
                        for y in 0..h {
                            for x in 0..w {
                                coeff += residual[(y0 + y) * width + x0 + x]
                                    * cosine(x, u, w)
                                    * cosine(y, v, h);
                            }
                        }
                        let f2 = (u as f64 / w as f64).powi(2) + (v as f64 / h as f64).powi(2);
                        let weight = if u + v == 0 { 0.08 } else { (-32. * f2).exp() };
                        total += weight * coeff.powi(2);
                    }
                }
            }
        }
        total
    }

    #[test]
    fn overlapping_stamps_across_four_tiles_match_full_transform() {
        let width = 35;
        let target: Vec<_> = (0..width * 39).map(|i| (i % 19) as f64 / 19.).collect();
        let mut ink = vec![0.; target.len()];
        let stamps = vec![
            vec![
                (31 * width + 31, 0.4),
                (31 * width + 32, 0.3),
                (32 * width + 30, 1.),
                (33 * width + 32, 0.65),
            ],
            vec![(31 * width + 31, 0.5), (33 * width + 33, 0.9)],
            vec![(0, 0.25)],
        ];
        let mut dct = Dct::new(&target, width, &stamps);
        let mut residual = target.clone();
        for (j, stamp) in stamps.iter().enumerate() {
            let before = loss(&residual, width);
            let gain = dct.gain(stamp, &ink);
            let mut dirty = Vec::new();
            dct.commit(stamp, &ink, &mut dirty);
            if j == 0 {
                assert!(
                    dirty.contains(&2),
                    "even a disjoint mark shares the first tile"
                );
            }
            for &(i, a) in stamp {
                ink[i] += (1. - ink[i]) * a;
                residual[i] = target[i] - ink[i];
            }
            assert!((before - loss(&residual, width) - gain).abs() < 1e-10);
        }
    }
}
