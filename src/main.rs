mod dct;
mod diversity;
mod layout;
mod render;
mod route;
use anyhow::{Context, Result, ensure};
use clap::Parser;
use image::imageops::FilterType;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
};

/// Turn a photograph into a drawing made of overlapping glyphs.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// PNG, JPEG or WebP photograph.
    input: PathBuf,
    /// New MP4 animation or PNG still.
    output: PathBuf,
    /// Long edge in layout pixels. Output is four times larger.
    #[arg(long, default_value_t = 320, value_parser = clap::value_parser!(u32).range(16..=1024))]
    size: u32,
    /// Maximum number of glyphs. Fitting may converge earlier.
    #[arg(long, default_value_t = 24000, value_parser = clap::value_parser!(u32).range(1..=50000))]
    limit: u32,
    /// Writing time, followed by a two-second hold.
    #[arg(long, default_value_t = 34, value_parser = clap::value_parser!(u32).range(1..=3600))]
    seconds: u32,
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=120))]
    fps: u32,
    /// Use all visible ASCII characters or just A-Z and a-z.
    #[arg(long, value_enum, default_value_t = layout::Alphabet::Ascii)]
    alphabet: layout::Alphabet,
    /// Discourage frequent glyphs and local repeats. Zero restores the original fit.
    #[arg(long, default_value_t = 0.2)]
    diversity: f32,
    /// Error metric used to order the fitted glyphs.
    #[arg(long, value_enum, default_value_t = route::Loss::Contrast)]
    loss: route::Loss,
    /// Travel cost per layout pixel, in units of one keystroke.
    #[arg(long, default_value_t = 0.01)]
    travel: f64,
    #[arg(long, default_value_t = 1234)]
    seed: u32,
    /// Also save the ordered glyphs and completion times to a new CSV.
    #[arg(long)]
    csv: Option<PathBuf>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    ensure!(
        args.travel.is_finite() && (0.0..=1e6).contains(&args.travel),
        "invalid travel cost"
    );
    ensure!(
        (0.0..=10.0).contains(&args.diversity),
        "diversity must be between 0 and 10"
    );
    let ext = args
        .output
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    ensure!(matches!(ext, "png" | "mp4"), "expected .png or .mp4 output");
    ensure!(!args.output.exists(), "output already exists");
    if let Some(file) = &args.csv {
        ensure!(
            !file.exists() && *file != args.output,
            "choose a new, distinct CSV path"
        )
    }
    let img = image::open(&args.input).context("open input photograph")?;
    let mut target = img
        .resize(args.size, args.size, FilterType::Lanczos3)
        .into_luma_alpha8();
    // Composite transparency onto the white paper.
    for pixel in target.pixels_mut() {
        let [y, a] = pixel.0;
        pixel.0 = [255 - (((255 - y) as u16 * a as u16 + 127) / 255) as u8, 255];
    }
    let target = image::DynamicImage::ImageLumaA8(target).into_luma8();
    let mut glyphs = layout::atlas(false);
    glyphs.truncate(args.alphabet.len());
    let marks = layout::fit(
        &target,
        &glyphs,
        args.seed,
        args.limit as usize,
        args.diversity,
    );
    eprintln!(
        "{} glyphs on {} × {} pixels",
        marks.len(),
        target.width(),
        target.height()
    );
    let path = route::plan(
        &target,
        &marks,
        &glyphs,
        args.travel,
        args.loss,
        args.diversity,
    );
    if let Some(file) = args.csv {
        let mut csv = BufWriter::new(File::create_new(file)?);
        writeln!(csv, "letter,x,y,opacity,time")?;
        for s in &path {
            let m = s.mark;
            writeln!(
                csv,
                "{},{},{},{},{}",
                csv_glyph(layout::GLYPHS[m.letter]),
                m.x,
                m.y,
                m.opacity,
                s.time
            )?;
        }
        csv.flush()?;
    }
    if ext == "png" {
        let file = File::create_new(args.output)?;
        let mut writer = BufWriter::new(file);
        render::still(target.dimensions(), &path).write_to(&mut writer, image::ImageFormat::Png)?;
        writer.flush()?;
    } else {
        render::movie(
            target.dimensions(),
            &path,
            &args.output,
            args.seconds,
            args.fps,
        )?;
    }
    Ok(())
}

// An ASCII glyph is one byte. Only comma and double quote need CSV quoting.
fn csv_glyph(glyph: u8) -> String {
    match glyph {
        b',' => "\",\"".into(),
        b'"' => "\"\"\"\"".into(),
        other => (other as char).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punctuation_is_one_csv_field() {
        assert_eq!(csv_glyph(b','), "\",\"");
        assert_eq!(csv_glyph(b'"'), "\"\"\"\"");
        assert_eq!(csv_glyph(b'@'), "@");
    }
}
