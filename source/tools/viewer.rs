//! Self-contained offline viewer. Use the app renderer directly, including
//! the BGRA to straight-alpha conversion for every distinct gesture.
use super::*;
use assets::{ASSETS, CATS, REST, SIDE};
use base64::{Engine, engine::general_purpose::STANDARD};
use behavior::*;
use codec::Codec;
use sprites::Sprites;
use std::collections::HashMap;

fn uri(kind: &str, bytes: impl AsRef<[u8]>) -> String {
    format!("data:image/{kind};base64,{}", STANDARD.encode(bytes))
}
fn png(name: &str) -> Result<String> {
    Ok(uri("png", read(format!("{ASSETS}/{name}.png"))?))
}
fn gestures(api: &Codec, sprites: &Sprites<'_>, cat: usize) -> Result<Value> {
    const SIZE: usize = 224;
    let mut frames = vec![];
    let mut indexes = HashMap::new();
    let mut actions = json!({});
    let mut src = vec![[0; 4]; SIDE * SIDE];
    let mut canvas = vec![[0; 4]; SIZE * SIZE];
    for (label, state) in [
        ("sit", SIT),
        ("paw", PAW),
        ("tilt", TILT),
        ("bow", BOW),
        ("look", LOOK),
        ("review", REVIEW),
        ("type", TYPE),
        ("computer", COMPUTER),
    ] {
        let mut action = Behavior::default();
        action.begin(state);
        sprites
            .decode(cat * 15 + action.frame(0) as usize, src.as_flattened_mut())
            .map_err(anyhow::Error::msg)?;
        let mut sequence = vec![];
        for tick in 0..action.remaining {
            let pose = gesture::gesture_pose(state, tick);
            gesture::render(&src, SIZE, false, cat == 1, pose, |i, p| canvas[i] = p);
            let index = indexes
                .entry(sha(canvas.as_flattened()))
                .or_insert_with(|| {
                    let mut rgba = Vec::with_capacity(SIZE * SIZE * 4);
                    for &[b, g, r, a] in &canvas {
                        let straight = |v: u8| {
                            if a == 0 {
                                0
                            } else {
                                ((v as u32 * 255 + a as u32 / 2) / a as u32) as u8
                            }
                        };
                        rgba.extend([straight(r), straight(g), straight(b), a]);
                    }
                    frames.push(rgba);
                    frames.len() - 1
                });
            sequence.push(*index);
        }
        actions[label] = json!(sequence);
    }
    let cols = (frames.len() as f64).sqrt().ceil() as usize;
    let sheet = assets::sheet(&frames, cols, SIZE);
    let webp = api.webp(&sheet, cols * SIZE, frames.len().div_ceil(cols) * SIZE)?;
    Ok(json!({"side":SIZE,"columns":cols,"actions":actions,"image":uri("webp",webp)}))
}
pub fn build(api: &Codec, version: &str, output: &Path) -> Result<()> {
    let asset = json_file("build/assets/asset-report.json")?;
    ensure!(
        asset["version"] == version
            && asset["framesPerCat"] == 15
            && asset["walkingFramesPerCat"] == 8
            && asset["typingFramesPerCat"] == 1
            && asset["runPosesPerCat"] == 16
            && asset["runCycleColumns"] == 4
    );
    let report = json_file("build/assets/reference-import.json")?;
    let rest = json_file("build/assets/rest-import.json")?;
    let blob = read("build/assets/sprites.rle")?;
    ensure!(assets::approved()?["build/assets/sprites.rle"] == sha(&blob));
    let sprites = Sprites::parse(&blob).map_err(anyhow::Error::msg)?;
    let mut cats = vec![];
    for (i, name) in CATS.into_iter().enumerate() {
        let r = &report[name];
        let s = &rest[name];
        let original = read(format!("art_source/reference/{name}_walk_sheet.jpg"))?;
        ensure!(r["sha256"] == sha(&original) && r["cellSize"] == SIDE && s["cellSize"] == SIDE);
        let mut poses = json!({});
        for action in REST {
            poses[action] = json!(png(&format!("rest/{name}_{action}"))?)
        }
        let crops: Vec<_> = r["frames"]
            .as_array()
            .context("missing walk frames")?
            .iter()
            .map(|f| &f["crop"])
            .collect();
        ensure!(crops.len() == 8);
        cats.push(json!({"name":name,"groundExclusive":r["displayGroundExclusive"],"restGroundExclusive":s["displayGroundExclusive"],
            "rest":poses,"gestures":gestures(api,&sprites,i)?,"sourceWidth":r["sourceWidth"],"sourceHeight":r["sourceHeight"],
            "sourceCellSize":r["sourceCellSize"],"columns":4,"rows":2,"crops":crops,
            "run":png(&format!("{name}_run_cycle"))?,"original":uri("jpeg",original),"sheet":png(&format!("{name}_walk8"))?}));
    }
    let config = json!({"cellSize":SIDE,"frames":8,"restActions":REST,"cycleMs":asset["cycleMs"],
        "jumpTicks":JUMP_TICKS,"runFrames":16,"runColumns":4,"commonGround":349});
    let template = fs::read_to_string("tools/walk_viewer_template.html")?.replace("\r\n", "\n");
    let html = template
        .replace("__APP_VERSION__", version)
        .replace(
            "__APP_ICON__",
            &STANDARD.encode(read("art_source/icon/mknkDesktopCats.ico")?),
        )
        .replace("__VIEWER_CONFIG__", &config.to_string())
        .replace(
            "__IMAGE_DATA__",
            &serde_json::to_string(&cats)?.replace('<', "\\u003c"),
        );
    ensure!(
        html.contains(&format!("v{version}<"))
            && html.matches("data:image/webp;base64,").count() == 2
    );
    write(output, html)
}
