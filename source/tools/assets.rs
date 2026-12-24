//! Import approved whole drawings without altering their registration.
use super::*;
use codec::Codec;
pub const SIDE: usize = 425;
pub const CATS: [&str; 2] = ["yuri", "onyankopon"];
pub const REST: [&str; 6] = ["sit", "sleep", "stretch", "paw", "jump", "alert"];
pub const SOURCE: &str = "art_source";
pub const ASSETS: &str = "build/assets";
const GROUND: usize = 349;
const STRIDE: usize = 144;
type Frame = Vec<u8>;

pub fn crop(src: &[u8], pitch: usize, x: usize, y: usize, w: usize, h: usize) -> Frame {
    assert!(x + w <= pitch && (y + h) * pitch * 4 <= src.len());
    let mut data = Vec::with_capacity(w * h * 4);
    for row in y..y + h {
        let start = (row * pitch + x) * 4;
        data.extend_from_slice(&src[start..start + w * 4]);
    }
    data
}
pub fn paste(dest: &mut [u8], pitch: usize, src: &[u8], width: usize, x: usize, y: usize) {
    assert!(x + width <= pitch && src.len() % (4 * width) == 0);
    for (i, row) in src.chunks_exact(width * 4).enumerate() {
        let at = ((i + y) * pitch + x) * 4;
        dest[at..at + width * 4].copy_from_slice(row);
    }
}
pub fn sheet(frames: &[Frame], columns: usize, side: usize) -> Frame {
    let mut pixels = vec![0; frames.len().div_ceil(columns) * columns * side * side * 4];
    for (i, src) in frames.iter().enumerate() {
        paste(
            &mut pixels,
            columns * side,
            src,
            side,
            i % columns * side,
            i / columns * side,
        );
    }
    pixels
}
struct Bounds {
    x: usize,
    y: usize,
    right: usize,
    bottom: usize,
    visible: usize,
    opaque: usize,
}
impl Bounds {
    fn measure(data: &[u8], w: usize) -> Result<Self> {
        let mut b = Self {
            x: w,
            y: data.len() / 4 / w,
            right: 0,
            bottom: 0,
            visible: 0,
            opaque: 0,
        };
        for (i, p) in data.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 0) {
            b.x = b.x.min(i % w);
            b.y = b.y.min(i / w);
            b.right = b.right.max(i % w + 1);
            b.bottom = b.bottom.max(i / w + 1);
            b.visible += 1;
            b.opaque += usize::from(p[3] == 255);
        }
        ensure!(b.visible > 0, "empty frame");
        Ok(b)
    }
    fn rect(&self) -> Value {
        json!({"minX":self.x,"minY":self.y,"maxX":self.right-1,"maxY":self.bottom-1})
    }
    fn record(&self) -> Value {
        let mut v = self.rect();
        v["width"] = json!(self.right - self.x);
        v["height"] = json!(self.bottom - self.y);
        v["visiblePixels"] = json!(self.visible);
        v
    }
}
fn cycle() -> Value {
    json!({"slow":2400,"normal":1200,"fast":800})
}

fn walk(api: &Codec, cat: usize) -> Result<(Vec<Frame>, Value)> {
    let name = CATS[cat];
    let file = format!("{name}_walk_sheet.jpg");
    let input = read(format!("{SOURCE}/reference/{file}"))?;
    let (height, origins, heights) =
        [(1024, [21, 504], [512, 512]), (1012, [21, 501], [512, 511])][cat];
    let source = api.decode(&input, 2048, height, true)?;
    let drawing = format!("walk/{name}_cycle.png");
    let art = read(format!("{SOURCE}/{drawing}"))?;
    let atlas = api.decode(&art, 4 * SIDE, 2 * SIDE, false)?;
    let matte = |p: &[u8]| {
        let excess = i32::from(p[1]) - i32::from(p[0].max(p[2]));
        ((i32::from(p[3]) * (40 - excess).clamp(0, 32) + 16) / 32) as u8
    };
    let mut margin = [0usize; 3];
    for (y, row) in source.chunks_exact(2048 * 4).enumerate() {
        let used = (0..2)
            .filter(|&r| (origins[r]..origins[r] + heights[r]).contains(&y))
            .count();
        if used != 1 {
            ensure!(
                row.chunks_exact(4).all(|p| matte(p) == 0),
                "{name} nonempty JPEG margin at row {y}"
            )
        }
        margin[used] += 2048;
    }
    let scale = SIDE as f64 / 512.0;
    let mut frames = vec![];
    let mut records = vec![];
    for slot in 0..8 {
        let (col, row) = (slot % 4, slot / 4);
        let (x, y, h) = (col * 512, origins[row], heights[row]);
        let mut pre = crop(&source, 2048, x, y, 512, h);
        let mut rgb = Sha256::new();
        for p in pre.chunks_exact_mut(4) {
            rgb.update(&p[..3]);
            p[3] = matte(p)
        }
        pre.resize(512 * 512 * 4, 0);
        let orig = Bounds::measure(&pre, 512)?;
        ensure!(
            (50000..=90000).contains(&orig.visible)
                && orig.x >= 2
                && orig.y >= 2
                && orig.right <= 510
                && orig.bottom <= h - 2,
            "clipped reference {name}/{slot}"
        );
        let resized = api.resize(&pre, 512, 512, SIDE, SIDE)?;
        let cell = crop(&atlas, SIDE * 4, col * SIDE, row * SIDE, SIDE, SIDE);
        let b = Bounds::measure(&cell, SIDE)?;
        ensure!(
            (30000..=65000).contains(&b.visible) && b.bottom <= GROUND,
            "unexpected walking drawing {name}/{slot}"
        );
        records.push(json!({
            "frame":slot+1,"crop":{"x":x,"y":y,"width":512,"height":h},"sourceCellSize":512,
            "padding":{"right":0,"bottom":512-h},"resized":{"width":SIDE,"height":SIDE},"scale":scale,
            "resampling":{"kernel":"lanczos3","scaleX":scale,"scaleY":scale,"alphaAware":true},
            "cropRgbSha256":format!("{:x}",rgb.finalize()),"preResizeRgbaSha256":sha(&pre),"preResizeRgbPreserved":true,
            "sourceBounds":orig.rect(),"sourceGroundExclusive":orig.bottom,"visiblePixels":b.visible,"opaquePixels":b.opaque,
            "partialAlphaPixels":b.visible-b.opaque,"bounds":b.rect(),"groundExclusive":b.bottom,"rgbaSha256":sha(&cell),
            "artwork":{"file":drawing,"sha256":sha(&art),"slot":slot,"sheetRgbaSha256":sha(resized)}
        }));
        frames.push(cell);
    }
    Ok((
        frames,
        json!({
            "name":name,"source":file,"sha256":sha(input),"sourceWidth":2048,"sourceHeight":height,
            "sourceFormat":"jpeg","sourceBytesPreserved":true,"columns":4,"rows":2,"columnBounds":[0,512,1024,1536,2048],
            "rowOrigins":origins,"rowHeights":heights,"sourceCellSize":512,"cellSize":SIDE,"rowLayoutNormalization":true,
            "rowLayoutNote":"Fixed row origins per supplied sheet; omitted and overlapping margins verified green. Shared source columns and uniform whole-frame 425/512 scaling. Revised whole drawings are identified on the corresponding frame.",
            "omittedBackgroundPixels":margin[0],"omittedForegroundPixels":0,"overlapBackgroundPixels":margin[2],"overlapForegroundPixels":0,
            "frames":records,"order":"row-major: F01..F08","perFrameTranslation":false,"poseWarp":false,"interpolation":false,
            "temporalInterpolation":false,"spatialResampling":true,"resampling":{"kernel":"lanczos3","width":SIDE,"height":SIDE,"scaleX":scale,"scaleY":scale,"alphaAware":true},
            "preResizeRgbPreserved":true,"sourceRgbPreserved":false,"rgbModified":true,
            "rgbModificationNote":"Decoded source RGB is copied exactly during crop/keying; the resized reference is recorded separately from the finished full-body artwork.","alphaMethod":"Before resizing, alpha-only green chroma key: excess = G - max(R,B); preserve source alpha at excess <= 8, zero at >= 40, linear coverage between. Decoded source RGB stays unchanged until the whole RGBA cell is uniformly resampled.",
            "alphaKey":{"excessOpaqueMax":8,"excessTransparentMin":40,"sourceAlphaPreservedOrReduced":true},
            "alphaGroundTruthAvailable":false,"sourceHasTiming":false,"defaultCycleMs":1200,"cycleMs":cycle(),"displayGroundExclusive":GROUND
        }),
    ))
}

// Restore the green-screen poses using the original matte and de-spill rules.
fn clean(data: &mut [u8], w: usize, h: usize) -> usize {
    for p in data.chunks_exact_mut(4) {
        let (r, g, b) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        let excess = g - r.max(b);
        let a = if g > 150. && excess >= 125. {
            0.
        } else if g > 115. && excess > 38. {
            ((125. - excess) * 255. / 87.).round()
        } else {
            255.
        };
        if a <= 0. {
            p.fill(0);
            continue;
        }
        let t = a / 255.;
        p.copy_from_slice(&[r / t, (g - (1. - t) * 255.) / t, b / t, a].map(|v| v.round() as u8));
    }
    let neighbors = |i: usize, d: usize| {
        let (x, y) = (i % w, i / w);
        (y.saturating_sub(d)..=(y + d).min(h - 1)).flat_map(move |row| {
            (x.saturating_sub(d)..=(x + d).min(w - 1)).map(move |col| row * w + col)
        })
    };
    let mut labels = vec![0; w * h];
    let mut largest = (0, 0);
    let mut queue = Vec::new();
    for i in 0..w * h {
        if labels[i] != 0 || data[i * 4 + 3] <= 8 {
            continue;
        }
        queue.clear();
        queue.push(i);
        labels[i] = i + 1;
        let mut head = 0;
        while head < queue.len() {
            for n in neighbors(queue[head], 1) {
                if labels[n] == 0 && data[n * 4 + 3] > 8 {
                    labels[n] = i + 1;
                    queue.push(n)
                }
            }
            head += 1;
        }
        if queue.len() > largest.1 {
            largest = (i + 1, queue.len())
        }
    }
    let mut removed = 0;
    for (label, p) in labels.iter().zip(data.chunks_exact_mut(4)) {
        if *label != 0 && *label != largest.0 {
            p.fill(0);
            removed += 1;
        }
    }
    for i in 0..w * h {
        let a = data[i * 4 + 3];
        if a > 0 && (a < 250 || neighbors(i, 2).any(|n| data[n * 4 + 3] < 12)) {
            let p = &mut data[i * 4..];
            p[1] = p[1].min(p[0].max(p[2]).saturating_add(3));
        }
    }
    removed
}

fn rest(api: &Codec, cat: usize) -> Result<(Vec<Frame>, Value)> {
    const RECTS: [[[usize; 4]; 6]; 2] = [
        [
            [106, 377, 306, 671],
            [364, 474, 671, 659],
            [677, 373, 1041, 685],
            [1118, 428, 1390, 673],
            [24, 718, 310, 982],
            [322, 721, 636, 999],
        ],
        [
            [103, 365, 282, 660],
            [374, 488, 658, 655],
            [691, 371, 1073, 674],
            [1123, 432, 1421, 660],
            [47, 701, 311, 950],
            [422, 704, 645, 992],
        ],
    ];
    let name = CATS[cat];
    let file = format!("{name}_green.png");
    let data = read(format!("{SOURCE}/rest/{file}"))?;
    let source = api.decode(&data, 1448, 1086, true)?;
    let scale = [1.025, 1.08][cat];
    let mut frames = vec![];
    let mut records = vec![];
    for (i, [x, y, r, b]) in RECTS[cat].into_iter().enumerate() {
        let (w, h) = (r - x, b - y);
        let mut keyed = crop(&source, 1448, x, y, w, h);
        let removed = clean(&mut keyed, w, h);
        let orig = Bounds::measure(&keyed, w)?;
        ensure!(
            orig.x > 0 && orig.y > 0 && orig.right < w && orig.bottom < h,
            "rest crop clipped"
        );
        let [width, height] = [w, h].map(|v| (v as f64 * scale).round() as usize);
        let scaled = api.resize(&keyed, w, h, width, height)?;
        let bounds = Bounds::measure(&scaled, width)?;
        let left = ((SIDE - (bounds.right - bounds.x)).div_ceil(2))
            .checked_sub(bounds.x)
            .context("rest width")?;
        let top = GROUND.checked_sub(bounds.bottom).context("rest height")?;
        ensure!(left + width <= SIDE && top + height <= SIDE);
        let mut cell = vec![0; SIDE * SIDE * 4];
        paste(&mut cell, SIDE, &scaled, width, left, top);
        let out = Bounds::measure(&cell, SIDE)?;
        ensure!(out.x > 0 && out.y > 0 && out.right < SIDE && out.bottom == GROUND);
        records.push(
            json!({"action":REST[i],"legacyFrame":i+4,"runtimeFrame":i+8,
            "sourceRect":{"left":x,"top":y,"width":w,"height":h},"sourceBounds":orig.record(),
            "removedDetachedPixels":removed,"keyedCropRgbaSha256":sha(&keyed),
            "outputPlacement":{"left":left,"top":top,"width":width,"height":height},
            "outputBounds":out.record(),"groundExclusive":out.bottom,"rgbaSha256":sha(&cell)}),
        );
        frames.push(cell);
    }
    Ok((
        frames,
        json!({"name":name,"source":file,"sha256":sha(data),"sourceVersion":"1.3.1",
        "sourceWidth":1448,"sourceHeight":1086,"cellSize":SIDE,"displayGroundExclusive":GROUND,
        "wholeImageScale":scale,"sourcePosePreserved":true,"wholeImagePlacement":true,"poseWarp":false,
        "newArtwork":false,"originalRuntimeCropTruncationCorrected":true,"alphaGroundTruthAvailable":false,
        "alphaMethod":"Original v1.3.1 green-screen key, largest foreground component cleanup, and edge green decontamination.","displayScaleNote":"Fixed per-cat whole-body scale approximates current walk body height; historical artwork retains its original fur pattern and drawing style.","frames":records}),
    ))
}

fn gallop(api: &Codec, cat: usize) -> Result<Vec<Frame>> {
    let bytes = read(format!("{SOURCE}/run/{}_run_sheet.png", CATS[cat]))?;
    let mut data = api.decode(&bytes, 1254, 1254, false)?;
    for a in data.iter_mut().skip(3).step_by(4) {
        *a = ((u32::from(a.saturating_sub(4)) * 255 + 124) / 249).min(255) as u8;
    }
    let order = [
        [1, 2, 13, 14, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 15, 16],
        [2, 16, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 1, 15],
    ][cat];
    let origins = [0, 314, 627, 941];
    let mut frames = vec![];
    for index in order.map(|n: usize| n - 1) {
        let raw = crop(
            &data,
            1254,
            origins[index % 4],
            origins[index / 4] + 32,
            312,
            249,
        );
        let scaled = api.resize(&raw, 312, 249, 416, 332)?;
        let mut frame = vec![0; SIDE * SIDE * 4];
        paste(&mut frame, SIDE, &scaled, 416, 4, [40, 32][cat]);
        frames.push(frame);
    }
    Ok(frames)
}

fn bundle(frames: &[Frame]) -> Vec<u8> {
    let mut data = b"MKCT".to_vec();
    for word in [2, SIDE as u32, SIDE as u32, 2, 15, 32] {
        data.extend(word.to_le_bytes())
    }
    data.resize(28 + 8 * frames.len(), 0);
    for (index, rgba) in frames.iter().enumerate() {
        let start = data.len();
        let mut pos = 0;
        while pos < rgba.len() {
            let clear = rgba[pos + 3] == 0;
            let mut next = pos + 4;
            while next < rgba.len() && next - pos < 127 * 4 && (rgba[next + 3] == 0) == clear {
                next += 4
            }
            data.push(((next - pos) / 4) as u8 | if clear { 128 } else { 0 });
            if !clear {
                for p in rgba[pos..next].chunks_exact(4) {
                    let channel = |v: u8| ((u16::from(v) * u16::from(p[3]) + 127) / 255) as u8;
                    data.extend([channel(p[2]), channel(p[1]), channel(p[0]), p[3]]);
                }
            }
            pos = next;
        }
        let entry = 28 + index * 8;
        let len = data.len() - start;
        data[entry..entry + 4].copy_from_slice(&(start as u32).to_le_bytes());
        data[entry + 4..entry + 8].copy_from_slice(&(len as u32).to_le_bytes());
    }
    data
}

// v2.2.0 layers are embedded separately from the original v1.15.0 sprite bundle.
pub const COMPUTER_ART: [(&str, &str); 2] = [
    (
        "art_source/typing/desk.bgra",
        "e6ae71ff947ea83a46c6fdf979f83cb6f890d2c1a7f6c04ab199123325731afc",
    ),
    (
        "art_source/typing/mouse.bgra",
        "eb6bc894be780cdb800f1061d248ca6bfaead24f3ab4819e6383af984ae36c1f",
    ),
];

pub fn approved() -> Result<Value> {
    let mut hashes = json_file("tests/approved-v1.15.0.json")?;
    let files = hashes.as_object_mut().context("artwork hashes")?;
    for (file, expected) in COMPUTER_ART {
        files.insert(file.to_owned(), json!(expected));
    }
    for (file, expected) in files.iter() {
        if file.starts_with("art_source/") && !file.ends_with(".ico") {
            ensure!(sha(read(file)?) == *expected, "unapproved artwork {file}");
        }
    }
    Ok(hashes)
}
pub fn build(api: &Codec, dir: &Path, v: &str) -> Result<()> {
    let hashes = approved()?;
    let mut references = json!({});
    let mut rests = json!({});
    let mut base = vec![];
    let mut runs = vec![];
    for (cat, name) in CATS.into_iter().enumerate() {
        let (mut frames, report) = walk(api, cat)?;
        references[name] = report;
        let (rest, report) = rest(api, cat)?;
        rests[name] = report;
        let run = gallop(api, cat)?;
        let save = |suffix: &str, cells: &[Frame]| -> Result<()> {
            let bytes = api.png(
                &sheet(cells, 4, SIDE),
                4 * SIDE,
                cells.len() / 4 * SIDE,
                true,
            )?;
            write(dir.join(format!("{name}_{suffix}.png")), bytes)
        };
        for (i, f) in frames.iter().enumerate() {
            write(
                dir.join(format!("walk/{name}_walk_{:02}.png", i + 1)),
                api.png(f, SIDE, SIDE, true)?,
            )?;
        }
        for (action, f) in REST.into_iter().zip(&rest) {
            write(
                dir.join(format!("rest/{name}_{action}.png")),
                api.png(f, SIDE, SIDE, true)?,
            )?;
        }
        save("walk8", &frames)?;
        save("run_cycle", &run)?;
        frames.extend(rest);
        frames.push(api.decode(
            &read(format!("{SOURCE}/typing/{name}.png"))?,
            SIDE,
            SIDE,
            false,
        )?);
        frames.push(vec![0; SIDE * SIDE * 4]);
        frames.extend(run);
        save("all", &frames)?;
        runs.extend(frames.split_off(16));
        frames.pop();
        base.extend(frames);
    }
    base.extend(runs);
    let blob = bundle(&base);
    let report = json!({"version":v,"width":SIDE,"height":SIDE,"cats":2,"framesPerCat":15,
        "walkingFramesPerCat":8,"restingFramesPerCat":6,"typingFramesPerCat":1,"runPosesPerCat":16,
        "runCycleColumns":4,"runStride":STRIDE,"restActions":REST,"frameOrder":"F01..F08, sit, sleep, stretch, paw, jump, alert, type for each cat; then Yuri run, Onyankopon run",
        "normalCycleMs":1200,"cycleMs":cycle(),"encodedBytes":blob.len(),"uncompressedBytes":base.len()*SIDE*SIDE*4,
        "originalSourceBytesPreserved":true,"sourceRgbPreserved":false,"wholeFrameUniformResampling":true,
        "alphaEstimated":true,"displayFormat":"premultiplied BGRA"});
    for (name, value) in [
        ("asset-report", report),
        ("reference-import", references),
        ("rest-import", rests),
    ] {
        write(
            dir.join(format!("{name}.json")),
            serde_json::to_vec_pretty(&value)?,
        )?;
    }
    ensure!(
        sha(&blob) == hashes["build/assets/sprites.rle"],
        "sprite bundle differs from v1.15.0: {}",
        sha(&blob)
    );
    println!(
        "{} embedded frames, {} bytes, identical to v1.15.0",
        base.len(),
        blob.len()
    );
    write(dir.join("sprites.rle"), blob)
}
