use crate::{
    layout::{self, Glyph, Mark},
    route::Step,
};
use anyhow::{Context, Result, ensure};
use image::GrayImage;
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

struct Canvas {
    glyphs: Vec<Glyph>,
    paper: Vec<f64>,
    frame: GrayImage,
}
impl Canvas {
    fn new(size: (u32, u32)) -> Self {
        let frame = GrayImage::from_pixel(size.0 * 4, size.1 * 4, image::Luma([255]));
        Self {
            glyphs: layout::atlas(true),
            paper: vec![255.; frame.len()],
            frame,
        }
    }
    fn draw(&mut self, m: Mark) {
        for (i, a) in self.glyphs[m.letter].stamp(m.x * 4, m.y * 4, self.frame.dimensions()) {
            self.paper[i] *= 1. - m.opacity * (a as f64 / 255.);
            self.frame.as_mut()[i] = self.paper[i].round_ties_even() as u8;
        }
    }
}

pub fn still(size: (u32, u32), path: &[Step]) -> GrayImage {
    let mut canvas = Canvas::new(size);
    for s in path {
        canvas.draw(s.mark)
    }
    canvas.frame
}

pub fn movie(size: (u32, u32), path: &[Step], output: &Path, seconds: u32, fps: u32) -> Result<()> {
    let mut canvas = Canvas::new(size);
    let resolution = format!("{}x{}", canvas.frame.width(), canvas.frame.height());
    let mut child = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-n",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "gray",
            "-s",
            &resolution,
            "-r",
            &fps.to_string(),
            "-i",
            "-",
            "-an",
            "-c:v",
            "libx264",
            "-threads",
            "7",
            "-preset",
            "veryfast",
            "-crf",
            "14",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(std::path::absolute(output)?)
        .stdin(Stdio::piped())
        .spawn()
        .context("start ffmpeg (requires libx264)")?;
    let mut write_frames = || -> Result<()> {
        let mut pipe = child.stdin.take().expect("piped stdin");
        let end = path.last().map_or(0., |s| s.time);
        let mut steps = path.iter().peekable();
        for frame in 0..(seconds + 2) * fps {
            let u = (frame as f64 / (seconds * fps) as f64).min(1.);
            let time = end * (0.2 * u + 0.8 * u * u);
            while let Some(s) = steps.next_if(|s| s.time <= time) {
                canvas.draw(s.mark)
            }
            pipe.write_all(canvas.frame.as_raw())?;
        }
        Ok(())
    };
    let result = write_frames();
    let status = child.wait()?;
    ensure!(status.success(), "ffmpeg exited with {status}");
    result
}
