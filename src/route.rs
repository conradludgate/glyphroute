use crate::layout::{Glyph, Mark};
use image::GrayImage;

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

pub fn plan(image: &GrayImage, marks: &[Mark], glyphs: &[Glyph], travel: f64) -> Vec<Step> {
    let target: Vec<_> = image.iter().map(|&b| 1. - b as f64 / 255.).collect();
    let weight = weights(&target, image.width() as usize);
    let mut ink = vec![0.; target.len()];
    let mut touching = vec![Vec::new(); target.len()];
    let stamps: Vec<Vec<_>> = marks
        .iter()
        .enumerate()
        .map(|(j, m)| {
            glyphs[m.letter]
                .stamp(m.x, m.y, image.dimensions())
                .map(|(i, a)| {
                    touching[i].push(j);
                    (i, a as f64 / 255. * m.opacity)
                })
                .collect()
        })
        .collect();
    let gain = |j: usize, ink: &[f64]| -> f64 {
        stamps[j]
            .iter()
            .map(|&(i, a)| {
                let c = (1. - ink[i]) * a;
                weight[i] * c * (2. * (target[i] - ink[i]) - c)
            })
            .sum()
    };
    let mut gains: Vec<_> = (0..marks.len()).map(|j| Some(gain(j, &ink))).collect();
    let mut updated = vec![usize::MAX; marks.len()];
    let mut path = Vec::with_capacity(marks.len());
    let mut x = image.width() as f64 / 2.;
    let mut y = image.height() as f64 / 2.;
    let mut time = 0.;
    for step in 0..marks.len() {
        let mut best = f64::NEG_INFINITY;
        let mut chosen = 0;
        for (j, &g) in gains.iter().enumerate() {
            let Some(g) = g else { continue };
            let m = marks[j];
            let distance = ((m.x as f64 - x).powi(2) + (m.y as f64 - y).powi(2)).sqrt();
            let cost = travel * distance;
            // For a negative gain, do not reward a longer trip.
            let score = g - cost * g.abs() / (1. + cost);
            if score > best {
                best = score;
                chosen = j
            }
        }
        let mark = marks[chosen];
        time += 1. + travel * (mark.x as f64 - x).hypot(mark.y as f64 - y);
        x = mark.x as f64;
        y = mark.y as f64;
        path.push(Step { mark, time });
        gains[chosen] = None;
        for &(i, a) in &stamps[chosen] {
            ink[i] += (1. - ink[i]) * a
        }
        // Only intersections with the new stroke can invalidate a gain.
        for &(i, _) in &stamps[chosen] {
            for &j in &touching[i] {
                if gains[j].is_some() && updated[j] != step {
                    gains[j] = Some(gain(j, &ink));
                    updated[j] = step;
                }
            }
        }
    }
    path
}
