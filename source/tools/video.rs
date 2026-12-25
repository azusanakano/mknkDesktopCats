//! Generate the demonstration video. FFmpeg receives raw frames through
//! stdin, so a failed encode never replaces the previous preview.
use super::*;
use ab_glyph::{Font, FontArc, ScaleFont, point};
use assets::{CATS, SIDE};
use codec::Codec;
use std::process::Stdio;

const WIDTH: usize = 1440;
const HEIGHT: usize = 520;
const SIZE: usize = 224;
const FLOOR: usize = 391;
const SEGMENT: usize = 72;
const FPS: usize = 30;
type Pixel = [u8; 4];

fn font(bold: bool) -> Result<FontArc> {
    let dir = env::var_os("SystemRoot").unwrap_or_else(|| "C:/Windows".into());
    let choices = [
        Path::new(&dir)
            .join("Fonts")
            .join(if bold { "arialbd.ttf" } else { "arial.ttf" }),
        Path::new("/usr/share/fonts/truetype/dejavu").join(if bold {
            "DejaVuSans-Bold.ttf"
        } else {
            "DejaVuSans.ttf"
        }),
        Path::new("/System/Library/Fonts/Supplemental").join(if bold {
            "Arial Bold.ttf"
        } else {
            "Arial.ttf"
        }),
    ];
    let path = choices
        .iter()
        .find(|p| p.is_file())
        .context("preview requires Arial or DejaVu Sans")?;
    FontArc::try_from_vec(read(path)?).context("invalid font")
}

fn blend(dst: &mut Pixel, src: Pixel) {
    let a = u32::from(src[3]);
    for c in 0..3 {
        dst[c] = ((u32::from(src[c]) * a + u32::from(dst[c]) * (255 - a) + 127) / 255) as u8;
    }
}

struct Canvas(Vec<Pixel>);
impl Canvas {
    fn caption(
        &mut self,
        face: &FontArc,
        px: f32,
        at: (usize, usize),
        align: f32,
        color: [u8; 3],
        text: &str,
    ) {
        let font =
            face.as_scaled(px * face.height_unscaled() / face.units_per_em().unwrap_or(2048.));
        let mut x = 0.;
        let mut prev = None;
        let mut glyphs = vec![];
        for c in text.chars() {
            let mut g = font.scaled_glyph(c);
            if let Some(id) = prev {
                x += font.kern(id, g.id);
            }
            g.position = point(x, at.1 as f32 + font.ascent());
            x += font.h_advance(g.id);
            prev = Some(g.id);
            glyphs.push(g);
        }
        for mut g in glyphs {
            g.position.x += at.0 as f32 - align * x;
            if let Some(outline) = face.outline_glyph(g) {
                let origin = outline.px_bounds().min;
                outline.draw(|dx, dy, a| {
                    let x = (origin.x as i32 + dx as i32) as usize;
                    let y = (origin.y as i32 + dy as i32) as usize;
                    if x < WIDTH && y < HEIGHT {
                        blend(
                            &mut self.0[y * WIDTH + x],
                            [color[0], color[1], color[2], (a * 255.).round() as u8],
                        );
                    }
                })
            }
        }
    }
    fn background(v: &str, bold: &FontArc, regular: &FontArc) -> Self {
        let mut page = Self(vec![[242, 245, 243, 255]; WIDTH * HEIGHT]);
        for y in 81usize..400 {
            for x in 12..=WIDTH - 12 {
                let dx = x.abs_diff(x.clamp(30, WIDTH - 30));
                let dy = y.abs_diff(y.clamp(99, 381));
                if dx * dx + dy * dy <= 18 * 18 {
                    page.0[y * WIDTH + x] = [250, 252, 251, 255];
                }
            }
        }
        for (y, color) in [(FLOOR, [196, 210, 201, 255]), (448, [209, 219, 213, 255])] {
            page.0[y * WIDTH + 28..=(y + 1) * WIDTH - 28].fill(color);
        }
        page.caption(bold, 27., (28, 24), 0., [32, 57, 47], "Yuri & Onyankopon");
        page.caption(
            regular,
            17.,
            (29, 55),
            0.,
            [86, 105, 95],
            "Normal walking and fast running at desktop size",
        );
        page.caption(
            regular,
            17.,
            (29, 466),
            0.,
            [86, 105, 95],
            &format!("v{v} | Walk, run and rest"),
        );
        page
    }
    fn cat(&mut self, frame: &[u8], x: usize, ground: usize) -> Result<()> {
        let offset = (ground * SIZE).div_ceil(SIDE);
        ensure!(
            x + SIZE <= WIDTH && offset <= FLOOR && FLOOR - offset + SIZE <= HEIGHT,
            "pose outside movie"
        );
        for j in 0..SIZE {
            for i in 0..SIZE {
                let k = 4 * ((j * SIDE / SIZE) * SIDE + i * SIDE / SIZE);
                blend(
                    &mut self.0[(FLOOR - offset + j) * WIDTH + x + i],
                    frame[k..k + 4].try_into()?,
                );
            }
        }
        Ok(())
    }
}

fn render(
    api: &Codec,
    v: &str,
    out: &mut impl Write,
    want_sample: bool,
) -> Result<Option<Vec<u8>>> {
    let mut sample = None;
    let asset = json_file("build/assets/asset-report.json")?;
    let reports = [
        json_file("build/assets/reference-import.json")?,
        json_file("build/assets/rest-import.json")?,
    ];
    ensure!(
        asset["version"] == v
            && asset["width"] == SIDE
            && asset["walkingFramesPerCat"] == 8
            && asset["runPosesPerCat"] == 16
    );
    let cycles = |ticks: usize, speed: &str| -> Result<f64> {
        let ms = asset["cycleMs"][speed]
            .as_u64()
            .filter(|&ms| ms > 0)
            .context("invalid cycle duration")?;
        Ok((ticks * 1000) as f64 / (FPS as f64 * ms as f64))
    };
    let run_stride = asset["runStride"].as_u64().context("missing run stride")? as f64;
    let mut frames = vec![];
    for name in CATS {
        let mut poses = vec![];
        for (suffix, n) in [("walk8", 8), ("run_cycle", 16)] {
            let sheet = api.decode(
                &read(format!("build/assets/{name}_{suffix}.png"))?,
                4 * SIDE,
                n / 4 * SIDE,
                false,
            )?;
            for i in 0..n {
                poses.push(assets::crop(
                    &sheet,
                    4 * SIDE,
                    i % 4 * SIDE,
                    i / 4 * SIDE,
                    SIDE,
                    SIDE,
                ));
            }
        }
        for pose in ["sit", "sleep", "stretch"] {
            poses.push(api.decode(
                &read(format!("build/assets/rest/{name}_{pose}.png"))?,
                SIDE,
                SIDE,
                false,
            )?);
        }
        frames.push(poses);
    }
    let bold = font(true)?;
    let base = Canvas::background(v, &bold, &font(false)?);
    let mut canvas = Canvas(base.0.clone());
    for tick in 0..5 * SEGMENT {
        canvas.0.copy_from_slice(&base.0);
        let walk = cycles(tick.min(SEGMENT), "normal")?;
        let run = cycles(tick.saturating_sub(SEGMENT).min(SEGMENT), "fast")?;
        let segment = tick / SEGMENT;
        let (frame, state) = match segment {
            0 => {
                let i = (walk * 8.) as usize % 8;
                (i, format!("Walking | FRAME {:02} / 08", i + 1))
            }
            1 => {
                let i = (run * 16.) as usize % 16;
                (8 + i, format!("Running | FRAME {:02} / 16", i + 1))
            }
            n => (
                24 + n - 2,
                format!(
                    "{} | RESTORED POSE",
                    ["Sitting", "Sleeping", "Stretching"][n - 2]
                ),
            ),
        };
        for (id, (start, stride, label)) in [(40, 48., "Yuri"), (600, 112., "Onyankopon")]
            .into_iter()
            .enumerate()
        {
            let x = start + ((walk * stride + run * run_stride) * SIZE as f64 / 256.) as usize;
            let ground = reports[usize::from(segment >= 2)][CATS[id]]["displayGroundExclusive"]
                .as_u64()
                .filter(|&g| g <= SIDE as u64)
                .context("invalid baseline")?;
            canvas.cat(&frames[id][frame], x, ground as usize)?;
            canvas.caption(&bold, 20., (x + SIZE / 2, 408), 0.5, [53, 84, 72], label);
        }
        canvas.caption(&bold, 18., (WIDTH - 29, 28), 1., [53, 84, 72], &state);
        let bytes = canvas.0.as_flattened();
        if want_sample && tick == FPS * 3 {
            sample = Some(api.png(bytes, WIDTH, HEIGHT, false)?);
        }
        out.write_all(bytes)?;
    }
    Ok(sample)
}

pub fn build(api: &Codec, v: &str, output: &Path, sample: Option<&Path>) -> Result<()> {
    let dir = output.parent().context("missing output directory")?;
    fs::create_dir_all(dir)?;
    let tmp = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile_in(dir)?
        .into_temp_path();
    let mut child = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &format!("{WIDTH}x{HEIGHT}"),
            "-r",
            &FPS.to_string(),
            "-i",
            "pipe:0",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            "-metadata",
            "title=Yuri and Onyankopon walking and running",
            "-metadata",
            "comment=Desktop sprite preview at 224 pixels.",
        ])
        .arg(&tmp)
        .stdin(Stdio::piped())
        .spawn()
        .context("run ffmpeg")?;
    let mut pipe = child.stdin.take().context("FFmpeg input pipe")?;
    let rendered = render(api, v, &mut pipe, sample.is_some());
    drop(pipe);
    let status = child.wait()?;
    let png = rendered?;
    ensure!(
        status.success() && tmp.metadata()?.len() > 0,
        "FFmpeg exited with {status}"
    );
    match sample {
        Some(path) => {
            package::publish_pair(tmp, output, path, png.context("missing sample frame")?)
        }
        None => persist(tmp, output),
    }
}
