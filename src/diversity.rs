//! Penalise both frequent characters and clusters of the same character.
const RADIUS: i32 = 32;

pub struct Diversity {
    strength: f32,
    columns: i32,
    cells: Vec<Vec<(i32, i32)>>,
    counts: Vec<usize>,
    total: usize,
}

impl Diversity {
    pub fn new((w, h): (u32, u32), alphabet: usize, strength: f32) -> Self {
        // Two padding cells accommodate off-canvas centres and their neighbours.
        let columns = w.div_ceil(RADIUS as u32) + 4;
        let rows = h.div_ceil(RADIUS as u32) + 4;
        Self {
            strength,
            columns: columns as i32,
            cells: vec![Vec::new(); (rows * columns) as usize * alphabet],
            counts: vec![0; alphabet],
            total: 0,
        }
    }
    fn index(&self, k: usize, x: i32, y: i32) -> usize {
        ((y + 2 * RADIUS).div_euclid(RADIUS) * self.columns + (x + 2 * RADIUS).div_euclid(RADIUS))
            as usize
            * self.counts.len()
            + k
    }

    pub fn record(&mut self, k: usize, x: i32, y: i32) {
        if self.strength == 0. {
            return;
        }
        let index = self.index(k, x, y);
        self.cells[index].push((x, y));
        self.total += 1;
        self.counts[k] += 1;
    }

    pub fn penalty(&self, k: usize, x: i32, y: i32) -> f32 {
        if self.strength == 0. || self.counts[k] == 0 {
            return 1.;
        }
        let mean = self.total as f32 / self.counts.len() as f32;
        let global = self.counts[k] as f32 / (2. + mean);
        let mut local = 0.;
        for dy in [-RADIUS, 0, RADIUS] {
            for dx in [-RADIUS, 0, RADIUS] {
                let cell = &self.cells[self.index(k, x + dx, y + dy)];
                for &(a, b) in cell {
                    let d2 = (x - a).pow(2) + (y - b).pow(2);
                    local += (1. - d2 as f32 / (RADIUS * RADIUS) as f32).max(0.);
                }
            }
        }
        1. + self.strength * (global + 2. * local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_cost_falls_with_distance_across_a_cell_boundary() {
        let mut d = Diversity::new((128, 64), 2, 0.2);
        d.record(0, 31, 20);
        let far = d.penalty(0, 95, 20);
        assert!(far > 1.);
        assert!(d.penalty(0, 32, 20) > d.penalty(0, 47, 20));
        assert!(d.penalty(0, 47, 20) > far);
        assert_eq!(d.penalty(1, 31, 20), 1.);
    }

    #[test]
    fn clipped_marks_still_count_and_zero_disables_both_costs() {
        for strength in [0., 0.2] {
            let mut d = Diversity::new((32, 32), 1, strength);
            for edge in [-8, 39] {
                d.record(0, edge, edge);
                assert_eq!(d.penalty(0, edge, edge) > 1., strength > 0.);
            }
        }
    }
}
