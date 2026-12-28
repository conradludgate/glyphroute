use crate::diversity::Diversity;
use image::GrayImage;
use rand_mt::Mt;

// The letter-only atlas is the first two rows of the ASCII atlas.
pub const GLYPHS: &[u8; 94] = br##"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!"#$%&'()*+,-./:;<=>?@[\]^_`{|}~"##;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Alphabet {
    Ascii,
    Letters,
}

impl Alphabet {
    pub fn len(self) -> usize {
        match self {
            Self::Ascii => GLYPHS.len(),
            Self::Letters => 52,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub letter: usize,
    pub x: i32,
    pub y: i32,
    pub opacity: f64,
}

pub struct Glyph {
    pixels: Vec<(i32, i32, u8)>,
    norm: f32,
}

pub fn atlas(large: bool) -> Vec<Glyph> {
    let bytes: &[u8] = if large {
        include_bytes!("../assets/serif.png")
    } else {
        include_bytes!("../assets/small.png")
    };
    let sheet = image::load_from_memory(bytes)
        .expect("embedded atlas")
        .into_luma8();
    let side = sheet.width() / 26;
    (0..GLYPHS.len() as u32)
        .map(|k| {
            let mut pixels = Vec::new();
            let mut area = 0.0_f32;
            for y in 0..side {
                for x in 0..side {
                    let a = sheet.get_pixel(k % 26 * side + x, k / 26 * side + y)[0];
                    if a > 0 {
                        pixels.push((x as i32 - side as i32 / 2, y as i32 - side as i32 / 2, a));
                        area += a as f32 / 255.;
                    }
                }
            }
            Glyph {
                pixels,
                norm: 1. / area.sqrt(),
            }
        })
        .collect()
}

impl Glyph {
    pub fn stamp(
        &self,
        x: i32,
        y: i32,
        (w, h): (u32, u32),
    ) -> impl Iterator<Item = (usize, u8)> + '_ {
        self.pixels.iter().filter_map(move |&(dx, dy, a)| {
            let u = (x + dx) as u32;
            let v = (y + dy) as u32;
            if u < w && v < h {
                Some(((v * w + u) as usize, a))
            } else {
                None
            }
        })
    }
}

struct Paper<'a> {
    size: (u32, u32),
    brightness: Vec<f32>,
    target: Vec<f32>,
    glyphs: &'a [Glyph],
    diversity: Diversity,
}
#[derive(Default, Copy, Clone)]
struct Candidate {
    x: i32,
    y: i32,
    k: usize,
    opacity: f32,
    score: f32,
}

impl Paper<'_> {
    fn consider(&self, best: &mut Candidate, x: i32, y: i32, k: usize) {
        let glyph = &self.glyphs[k];
        let (mut ec, mut cc) = (0., 0.);
        for (i, alpha) in glyph.stamp(x, y, self.size) {
            let c = self.brightness[i] * (alpha as f32 / 255.);
            ec += (self.brightness[i] - self.target[i]) * c;
            cc += c * c;
        }
        if ec <= 0. || cc == 0. {
            return;
        }
        // Minimise ||residual - opacity * contribution||² along this stamp.
        let opacity = (ec / cc).min(1.);
        let score = opacity * (2. * ec - opacity * cc) * glyph.norm;
        // The penalty is at least one, so skip the lookup for losing candidates.
        if score <= best.score {
            return;
        }
        let score = score / self.diversity.penalty(k, x, y);
        // Ignore sub-roundoff improvements after a nearly exact fit.
        if score > best.score.max(1e-12) {
            *best = Candidate {
                x,
                y,
                k,
                opacity,
                score,
            }
        }
    }

    fn search(&self, cdf: &[f64], rng: &mut Mt) -> Candidate {
        let mut best = Candidate::default();
        let width = self.size.0 as usize;
        for _ in 0..12 {
            let u = rng.next_u32() as f64 / 4294967296.;
            let point = u * cdf[cdf.len() - 1];
            let i = cdf.partition_point(|&x| x <= point).min(cdf.len() - 1);
            for k in 0..self.glyphs.len() {
                self.consider(&mut best, (i % width) as i32, (i / width) as i32, k);
            }
        }
        if best.score == 0. {
            return best;
        }
        for step in [4, 2, 1, 1] {
            let start = best;
            for dx in [-step, 0, step] {
                for dy in [-step, 0, step] {
                    self.consider(&mut best, start.x + dx, start.y + dy, start.k);
                }
            }
            let (x, y) = (best.x, best.y);
            for k in 0..self.glyphs.len() {
                self.consider(&mut best, x, y, k)
            }
        }
        best
    }
}

pub fn fit(
    image: &GrayImage,
    glyphs: &[Glyph],
    seed: u32,
    limit: usize,
    strength: f32,
) -> Vec<Mark> {
    let mut paper = Paper {
        size: image.dimensions(),
        brightness: vec![1.; image.len()],
        target: image.iter().map(|&b| b as f32 / 255.).collect(),
        glyphs,
        diversity: Diversity::new(image.dimensions(), glyphs.len(), strength),
    };
    let mut rng = Mt::new(seed);
    let mut marks = Vec::new();
    let mut cdf = Vec::with_capacity(image.len());
    let mut previous = f64::INFINITY;
    let mut flat = 0;
    let mut misses = 0;
    while marks.len() < limit {
        if marks.len() % 32 == 0 && misses == 0 {
            let mut total = 0.;
            let mut loss = 0.;
            cdf.clear();
            for (&p, &t) in paper.brightness.iter().zip(&paper.target) {
                let e = (p - t) as f64;
                loss += e * e;
                total += e.max(0.).powi(2);
                cdf.push(total);
            }
            if total == 0. {
                break;
            }
            if marks.len() % 256 == 0 {
                flat = if previous - loss < 0.001 * previous {
                    flat + 1
                } else {
                    0
                };
                if flat == 2 {
                    break;
                }
                previous = loss;
            }
        }
        let c = paper.search(&cdf, &mut rng);
        if c.score == 0. {
            misses += 12;
            if misses >= 1024 {
                break;
            }
            continue;
        }
        misses = 0;
        for (i, a) in glyphs[c.k].stamp(c.x, c.y, paper.size) {
            paper.brightness[i] *= 1. - c.opacity * (a as f32 / 255.);
        }
        paper.diversity.record(c.k, c.x, c.y);
        marks.push(Mark {
            letter: c.k,
            x: c.x,
            y: c.y,
            opacity: c.opacity as f64,
        });
    }
    marks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_recovers_a_single_translucent_stroke() {
        let glyphs = [Glyph {
            pixels: vec![(0, 0, 255)],
            norm: 1.,
        }];
        let mut img = GrayImage::from_pixel(8, 8, image::Luma([255]));
        img.put_pixel(0, 7, image::Luma([85]));
        let result = fit(&img, &glyphs, 12, 5, 1.);
        let [m] = result.as_slice() else {
            panic!("expected a single stroke")
        };
        assert_eq!((m.x, m.y), (0, 7));
        assert!((m.opacity - 2. / 3.).abs() < 1e-6);
    }
}

#[cfg(test)]
#[test]
fn both_atlases_cover_visible_ascii() {
    let mut characters = *GLYPHS;
    characters.sort_unstable();
    assert!(characters.into_iter().eq(b'!'..=b'~'));
    assert!(
        GLYPHS[..Alphabet::Letters.len()]
            .iter()
            .copied()
            .eq((b'A'..=b'Z').chain(b'a'..=b'z'))
    );
    for large in [false, true] {
        for (glyph, &character) in atlas(large).iter().zip(GLYPHS) {
            assert!(
                !glyph.pixels.is_empty() && glyph.norm.is_finite(),
                "empty glyph {}",
                character as char
            );
        }
    }
}
