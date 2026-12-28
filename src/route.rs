use crate::layout::{Glyph, Mark};
use image::GrayImage;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Loss {
    Contrast,
    Dct,
}

pub struct Step {
    pub mark: Mark,
    pub time: f64,
}

fn weights(ink: &[f64], width: usize) -> Vec<f64> {
    let kernel: Vec<_> = (-36..=36)
        .map(|i| (-0.5 * (i as f64 / 9.).powi(2)).exp())
        .collect();
    let sum = kernel.iter().sum::<f64>();
    let mut input = ink.to_vec();
    for (stride, len) in [(width, ink.len() / width), (1, width)] {
        let mut out = vec![0.; ink.len()];
        for (i, value) in out.iter_mut().enumerate() {
            let pos = i / stride % len;
            let base = i - pos * stride;
            for (j, k) in kernel.iter().enumerate() {
                // Half-sample symmetric boundary, including small images.
                let t = (pos as isize + j as isize - 36).rem_euclid(2 * len as isize) as usize;
                *value += k * input[base + t.min(2 * len - 1 - t) * stride];
            }
            *value /= sum;
        }
        input = out;
    }
    ink.iter()
        .zip(input)
        .map(|(&t, b)| 0.01 + (t - b).max(0.).powi(2))
        .collect()
}

pub fn plan(
    image: &GrayImage,
    marks: &[Mark],
    glyphs: &[Glyph],
    travel: f64,
    loss: Loss,
    diversity: f32,
) -> Vec<Step> {
    let target: Vec<_> = image.iter().map(|&b| 1. - b as f64 / 255.).collect();
    let mut ink = vec![0.; target.len()];
    let stamps: Vec<Vec<_>> = marks
        .iter()
        .map(|m| {
            glyphs[m.letter]
                .stamp(m.x, m.y, image.dimensions())
                .map(|(i, a)| (i, a as f64 / 255. * m.opacity))
                .collect()
        })
        .collect();
    let width = image.width() as usize;
    let mut objective = match loss {
        Loss::Contrast => {
            let mut touching = vec![Vec::new(); target.len()];
            for (j, stamp) in stamps.iter().enumerate() {
                for &(i, _) in stamp {
                    touching[i].push(j)
                }
            }
            Objective::Contrast {
                weight: weights(&target, width),
                target,
                touching,
            }
        }
        Loss::Dct => Objective::Dct(crate::dct::Dct::new(&target, width, &stamps)),
    };
    let mut dirty = Vec::new();
    let mut gains: Vec<_> = stamps
        .iter()
        .map(|s| Some(objective.gain(s, &ink)))
        .collect();
    let mut updated = vec![usize::MAX; marks.len()];
    let mut path = Vec::with_capacity(marks.len());
    let mut x = image.width() as f64 / 2.;
    let mut y = image.height() as f64 / 2.;
    let mut time = 0.;
    let mut previous = None;
    for step in 0..marks.len() {
        let mut best = f64::NEG_INFINITY;
        let mut chosen = 0;
        for (j, &g) in gains.iter().enumerate() {
            let Some(g) = g else { continue };
            let m = marks[j];
            let distance = ((m.x as f64 - x).powi(2) + (m.y as f64 - y).powi(2)).sqrt();
            // A repeat costs extra for ranking only. Do not charge the playback clock.
            let repeat = if Some(m.letter) == previous {
                15. * f64::from(diversity)
            } else {
                0.
            };
            let cost = travel * distance + repeat;
            // For a negative gain, do not reward a longer trip.
            let score = g - cost * g.abs() / (1. + cost);
            if score > best {
                best = score;
                chosen = j
            }
        }
        let mark = marks[chosen];
        previous = Some(mark.letter);
        time += 1. + travel * (mark.x as f64 - x).hypot(mark.y as f64 - y);
        x = mark.x as f64;
        y = mark.y as f64;
        path.push(Step { mark, time });
        gains[chosen] = None;
        dirty.clear();
        objective.commit(&stamps[chosen], &ink, &mut dirty);
        for &(i, a) in &stamps[chosen] {
            ink[i] += (1. - ink[i]) * a
        }
        for &j in &dirty {
            if gains[j].is_some() && updated[j] != step {
                gains[j] = Some(objective.gain(&stamps[j], &ink));
                updated[j] = step;
            }
        }
    }
    path
}

enum Objective {
    Contrast {
        weight: Vec<f64>,
        target: Vec<f64>,
        touching: Vec<Vec<usize>>,
    },
    Dct(crate::dct::Dct),
}
impl Objective {
    fn gain(&self, stamp: &[(usize, f64)], ink: &[f64]) -> f64 {
        match self {
            Self::Dct(d) => d.gain(stamp, ink),
            Self::Contrast { weight, target, .. } => stamp
                .iter()
                .map(|&(i, a)| {
                    let c = (1. - ink[i]) * a;
                    weight[i] * c * (2. * (target[i] - ink[i]) - c)
                })
                .sum(),
        }
    }
    // DCT coefficients couple even disjoint strokes in the same tile.
    fn commit(&mut self, stamp: &[(usize, f64)], ink: &[f64], dirty: &mut Vec<usize>) {
        match self {
            Self::Dct(d) => d.commit(stamp, ink, dirty),
            Self::Contrast { touching, .. } => {
                for &(i, _) in stamp {
                    dirty.extend_from_slice(&touching[i])
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeat_cost_changes_the_order_but_not_the_clock() {
        let target = GrayImage::from_pixel(120, 40, image::Luma([0]));
        // Equal masks isolate the repeat cost from differences in ink coverage.
        let glyphs = std::array::from_fn::<_, 2, _>(|_| crate::layout::atlas(false).remove(0));
        let marks = [(0, 20), (0, 60), (1, 100)].map(|(letter, x)| Mark {
            letter,
            x,
            y: 20,
            opacity: 1.,
        });
        let path = plan(&target, &marks, &glyphs, 0., Loss::Contrast, 0.2);
        assert_eq!(
            path.iter().map(|s| s.time).collect::<Vec<_>>(),
            [1., 2., 3.]
        );
        assert_eq!(
            path.iter().map(|s| s.mark.letter).collect::<Vec<_>>(),
            [0, 1, 0]
        );
    }
}
