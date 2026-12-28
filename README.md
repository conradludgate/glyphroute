# glyphroute

Draw a photograph by typing one character at a time. The glyphs can overlap and vary in opacity. They all use the same size and orientation.

![Chelsea taking shape as 6,400 letters appear](assets/demo.gif)

## Run it

Use stable Rust and Cargo. MP4 output also requires FFmpeg with libx264 on your PATH. The two glyph atlases are embedded in the binary.

```sh
cargo run --release -- assets/chelsea.png chelsea.mp4 --alphabet letters --diversity 0
```

This reproduces the letter-only example above as a silent 1280 × 1280 video at 60 fps. The typing gradually speeds up for 34 seconds, then the camera holds on the finished picture for two seconds.

Omit both flags to use all 94 visible ASCII characters. Space and control codes do not draw ink. Punctuation provides small strokes that can fill gaps between letters. This often improves fine detail and increases the number of placements.

For a still and a machine-readable route, use a PNG output path and pass `--csv`. This works without FFmpeg.

```sh
cargo run --release -- photo.jpg drawing.png --csv route.csv
cargo run --release -- photo.jpg short.mp4 --seconds 12 --fps 30 --limit 2000
cargo run --release -- --help
```

Inputs can be PNG, JPEG or WebP. Choose fresh output filenames. The CSV records each glyph (with standard CSV escaping for commas and double quotes), its centre in layout pixels from the top left, its opacity and its simulated completion time. Stamps may extend past the canvas edge.

| Option | Default | Effect |
| --- | ---: | --- |
| `--size` | 320 | Long edge of the fitting canvas. The output is four times larger on both axes. |
| `--alphabet` | ascii | All 94 visible ASCII characters, or `letters` for A–Z and a–z. |
| `--limit` | 24000 | Maximum number of glyphs. The fitter can stop earlier. |
| `--seed` | 1234 | Random seed for candidate locations. |
| `--diversity` | 0.2 | Strength of penalties for frequent, nearby and consecutive repeats. Set to 0 for the original behaviour. |
| `--loss` | contrast | Routing objective, either `contrast` or `dct`. |
| `--travel` | 0.01 | Time per layout pixel travelled. Zero ignores distance. |
| `--seconds` | 34 | Drawing duration before the hold. |
| `--fps` | 60 | Video frame rate. |

## How it works

1. **Fit the glyphs.** Sample twelve locations, favouring pixels that need more ink. Try every glyph in the selected alphabet at each location, then refine the position in steps of 4, 2, 1 and 1 pixels. Given the residual `e` and the extra ink `c` from a full-strength stamp, the optimal opacity is `clamp(dot(e, c) / dot(c, c), 0, 1)`. Divide the reduction in squared error by the square root of the glyph's ink area to temper the preference for wide letters.
2. **Choose the order.** Start in the centre. Give extra weight to pixels darker than their surroundings, measured with a Gaussian blur of σ = 9 pixels. Rank improvements by error reduction per unit of time. Typing costs one unit and moving 100 pixels costs another at the default speed. With the default contrast loss, only overlapping strokes need their gains recalculated after a placement.
3. **Render.** Each mark multiplies the remaining paper brightness by `1 - opacity × coverage`. The factors commute, so the route can change without changing the finished composition. Rust streams greyscale frames to FFmpeg without storing a frame sequence on disk.

The fitter stops after two consecutive blocks of 256 glyphs each reduce squared error by less than 0.1%, when it runs out of useful candidates, or at the requested limit. The router scans all remaining glyphs per step, so its selection cost grows quadratically with the number of glyphs. The seed is repeatable on the same build, but floating-point differences can affect later placements.

## Reducing repetition

The default `--diversity 0.2` discourages repeats while still allowing the best-fitting glyph to win. Use `--diversity 0` to disable all three penalties, or try `--diversity 0.6` for stronger variation. Accepted values range from 0 to 10.

During fitting, divide each proposed gain by `1 + diversity × (global + 2 × local)`. The global term counts previous uses of that glyph divided by the mean count across the alphabet plus two. The local term sums `1 − (distance / 32)²` over identical glyphs within 32 layout pixels. Neighbouring repeats therefore cost more than distant ones.

During routing, an immediate repeat adds `15 × diversity` to the cost used to rank candidates. It adds no time to the actual animation. The same rules apply with either routing loss.

## Prioritising shape with the DCT

```sh
cargo run --release -- assets/chelsea.png shape.mp4 --loss dct
```

The layout and travel costs stay fixed. The DCT option changes which strokes come first. It divides the residual into 32 × 32 pixel tiles, keeps the lowest 6 × 6 orthonormal DCT-II coefficients per tile, and scores the drop in weighted squared error per unit of travel and typing time. Short edge tiles use their actual dimensions.

An unweighted, complete transform would preserve pixel squared error. Here the mean brightness (DC) receives weight 0.08. The other retained modes use `exp(-32 ((u/w)² + (v/h)²))` for frequency indices u, v and tile dimensions w, h. This favours shapes over solid fills and fine letter texture. These weights are experimental. Tile boundaries can affect the route.

For each proposed mark, only the ink visible after overlap is transformed. The router caches the weighted residual coefficients and subtracts the chosen contribution. Every remaining mark in the affected tiles is rescored, even if its strokes do not overlap. This costs more CPU than the contrast route.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release
```

The tests cover fitting a translucent stroke, drawing on a rectangular canvas, changing travel cost without changing the final composition, and blank inputs.

## Assets

The example is a cropped greyscale version of [Chelsea from scikit-image](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.chelsea). The DejaVu Serif masks use a 12 pt em at 96 dpi and a 4× render scale. Both atlases store uppercase A–Z in the first row and lowercase a–z in the second. The next two rows contain digits followed by ASCII punctuation in code-point order, with ten unused tiles at the end. See the [font licence](assets/FONT-LICENSE).
