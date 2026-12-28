use image::{GrayImage, Luma};
use std::{fs, process::Command};

#[test]
fn a_route_can_change_without_changing_the_picture() {
    let dir = std::env::temp_dir().join(format!("glyphroute-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let run = |name: &str, travel: &str, loss: &str| {
        let image = dir.join(format!("{name}.png"));
        let csv = dir.join(format!("{name}.csv"));
        let status = Command::new(env!("CARGO_BIN_EXE_glyphroute"))
            .arg(dir.join("input.png"))
            .arg(&image)
            .args(["--loss", loss])
            .args(["--size", "80", "--limit", "48", "--travel", travel, "--csv"])
            .arg(&csv)
            .status()
            .unwrap();
        assert!(status.success());
        let text = fs::read_to_string(csv).unwrap();
        let mut last = 0.;
        let marks: Vec<_> = text
            .lines()
            .skip(1)
            .map(|line| {
                let (mark, t) = line.rsplit_once(',').unwrap();
                let time = t.parse::<f64>().unwrap();
                assert!(time >= last + 1.);
                last = time;
                mark.to_owned()
            })
            .collect();
        (image::open(image).unwrap().into_luma8(), marks)
    };
    GrayImage::from_fn(80, 48, |x, y| {
        Luma([if (x / 16 + y / 12) % 2 == 0 { 30 } else { 140 }])
    })
    .save(dir.join("input.png"))
    .unwrap();
    let (a, mut first) = run("plain", "0", "contrast");
    let (b, mut second) = run("travel", "0.1", "contrast");
    assert_eq!(a.dimensions(), (320, 192));
    assert_eq!(first.len(), 48);
    assert_ne!(first, second);
    first.sort();
    second.sort();
    assert_eq!(first, second);
    assert!(a.iter().zip(b.iter()).all(|(x, y)| x.abs_diff(*y) <= 1));
    let (c, mut dct) = run("dct", "0.1", "dct");
    dct.sort();
    assert_eq!(dct, first);
    assert!(a.iter().zip(c.iter()).all(|(x, y)| x.abs_diff(*y) <= 1));
    GrayImage::from_pixel(80, 48, Luma([255]))
        .save(dir.join("input.png"))
        .unwrap();
    let (blank, marks) = run("blank", "0.01", "dct");
    assert!(marks.is_empty());
    assert!(blank.iter().all(|&v| v == 255));
    fs::remove_dir_all(dir).unwrap();
}
