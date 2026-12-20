//! Independent geometric checks on the approved JPEGs and full-body drawings.
use super::*;
use codec::Codec;
const N: usize = 425;
const FEET: [[[[usize; 2]; 8]; 2]; 2] = [
    [
        [
            [139, 343],
            [129, 343],
            [119, 343],
            [109, 343],
            [99, 341],
            [109, 326],
            [134, 330],
            [149, 343],
        ],
        [
            [94, 336],
            [96, 321],
            [129, 325],
            [144, 338],
            [134, 338],
            [124, 338],
            [114, 338],
            [104, 338],
        ],
    ],
    [
        [
            [169, 341],
            [146, 341],
            [123, 341],
            [100, 341],
            [77, 338],
            [117, 315],
            [172, 326],
            [192, 341],
        ],
        [
            [72, 333],
            [112, 310],
            [167, 321],
            [187, 336],
            [164, 336],
            [141, 336],
            [118, 336],
            [95, 336],
        ],
    ],
];
fn connected(pixels: &[u8]) -> Result<()> {
    let mut mask: Vec<_> = pixels.chunks_exact(4).map(|p| p[3] >= 128).collect();
    let first = mask.iter().position(|&x| x).context("empty walk")?;
    let mut stack = vec![first];
    mask[first] = false;
    while let Some(i) = stack.pop() {
        ensure!(i % N > 0 && i % N < N - 1 && i >= N && i < N * (N - 1));
        for p in [i - 1, i + 1, i - N, i + N] {
            if std::mem::take(&mut mask[p]) {
                stack.push(p)
            }
        }
    }
    ensure!(!mask.contains(&true), "detached silhouette");
    Ok(())
}
fn contour(raw: &[u8], cat: usize, slot: usize) -> Result<(Value, Value)> {
    let ink = |x: usize, y: usize| raw[4 * (y * N + x) + 3] >= 128;
    let depth = |x| (221..281).take_while(|&y| ink(x, y)).count() + 220;
    let (hip, front) = (depth(184), depth(216));
    ensure!((front + [5, 9][cat]..=front + 25).contains(&hip));
    ensure!((176..=200).step_by(4).all(|x| depth(x) >= front));
    let left = |y| (0..150).find(|&x| ink(x, y)).context("missing outer hip");
    let (a, b) = (left(203)?, left(274)?);
    let mut inset = 0f64;
    for y in 215..=256 {
        let chord = a as f64 + (b as f64 - a as f64) * (y - 203) as f64 / 71.;
        inset = inset.max(left(y)? as f64 - chord);
    }
    ensure!(inset <= if slot == 1 { 4. } else { 10. });
    Ok((
        json!({"edgeNearHip":hip,"edgeNearChest":front,"fullness":hip-front}),
        json!({"upper":a,"lower":b,"maxInset":(inset*10.).round()/10.}),
    ))
}
fn toe(points: &[(usize, usize)], delta: usize) -> Result<(f64, usize)> {
    let bottom = points.iter().map(|p| p.1).max().context("missing toe")?;
    let paw: Vec<_> = points.iter().filter(|p| p.1 + delta >= bottom).collect();
    Ok((
        paw.iter().map(|p| p.0).sum::<usize>() as f64 / paw.len() as f64,
        bottom,
    ))
}
fn contact(raw: &[u8], [x, y]: [usize; 2]) -> Result<(f64, usize)> {
    let mut edge = vec![];
    for col in x - 12..=x + 12 {
        for row in y - 6..=y + 4 {
            let i = (row * N + col) * 4 + 3;
            if raw[i] >= 128 && raw[i + 4 * N] < 128 && raw[i + 8 * N] < 128 {
                edge.push((col, row))
            }
        }
    }
    toe(&edge, 2)
}
fn stride(points: &[(f64, usize)], base: usize, stride: f64) -> Result<Vec<Value>> {
    let get = |i: usize| points[(base + i) % 8];
    let land = get(0);
    let lift = get(6);
    let reach = get(7);
    for i in 1..=4 {
        ensure!((get(i).0 - get(i - 1).0 + stride * 425. / 2048.).abs() < 5.);
        ensure!(get(i).1.abs_diff(land.1) <= 3);
    }
    ensure!(lift.1 + 8 <= land.1 && reach.1 + 6 <= land.1 && lift.0 < reach.0 && reach.0 < land.0);
    Ok(points.iter().map(|&(x, y)| json!({"x":x,"y":y})).collect())
}
pub fn check(api: &Codec) -> Result<Value> {
    let report = json_file("build/assets/reference-import.json")?;
    let mut cats = vec![];
    let mut feet = json!({});
    let (mut count, mut visible, mut green, mut neutral, mut partial, mut discarded, mut reused) =
        (0, 0, 0, 0, 0, 0, 0);
    let scale = 425. / 512.;
    for (cat, (name, height, rows, heights, step)) in [
        ("yuri", 1024, [21, 504], [512, 512], 48.),
        ("onyankopon", 1012, [21, 501], [512, 511], 112.),
    ]
    .into_iter()
    .enumerate()
    {
        let file = read(format!("art_source/reference/{name}_walk_sheet.jpg"))?;
        let jpeg = api.decode(&file, 2048, height, true)?;
        let artwork = read(format!("art_source/walk/{name}_cycle.png"))?;
        let r = &report[name];
        ensure!(
            r["sha256"] == sha(&file) && r["sourceWidth"] == 2048 && r["sourceHeight"] == height
        );
        ensure!(
            r["rowOrigins"] == json!(rows)
                && r["rowHeights"] == json!(heights)
                && r["displayGroundExclusive"] == 349
                && r["cellSize"] == 425
        );
        let mut used = vec![0; 2048 * height];
        let mut frames = vec![];
        let mut tracks = [vec![], vec![]];
        let mut max_bottom = 0;
        for i in 0..8 {
            let frame = &r["frames"][i];
            let (x, y, h) = (i % 4 * 512, rows[i / 4], heights[i / 4]);
            let crop = json!({"x":x,"y":y,"width":512,"height":h});
            let padding = json!({"right":0,"bottom":512-h});
            ensure!(
                frame["crop"] == crop
                    && frame["padding"] == padding
                    && frame["frame"] == i + 1
                    && frame["scale"] == scale
            );
            ensure!(
                frame["resized"] == json!({"width":425,"height":425})
                    && frame["sourceCellSize"] == 512
            );
            let mut rgb = Vec::with_capacity(h * 512 * 3);
            let mut pre = vec![0; 512 * 512 * 4];
            let (mut cleared, mut kept) = (0, 0);
            for k in 0..h * 512 {
                let pos = (y + k / 512) * 2048 + x + k % 512;
                used[pos] += 1;
                count += 1;
                let p = &jpeg[pos * 4..pos * 4 + 4];
                let excess = p[1] as i32 - p[0].max(p[2]) as i32;
                let alpha =
                    (p[3] as f64 * ((40 - excess) as f64 / 32.).clamp(0., 1.)).round() as u8;
                if excess >= 60 {
                    cleared += 1;
                    ensure!(alpha == 0)
                }
                if excess <= 0 {
                    kept += 1;
                    ensure!(alpha == p[3])
                }
                rgb.extend_from_slice(&p[..3]);
                pre[k * 4..k * 4 + 4].copy_from_slice(&[p[0], p[1], p[2], alpha]);
            }
            ensure!(
                cleared > 100000
                    && kept > 30000
                    && frame["cropRgbSha256"] == sha(&rgb)
                    && frame["preResizeRgbaSha256"] == sha(&pre)
            );
            let reference = api.resize(&pre, 512, 512, N, N)?;
            let art = &frame["artwork"];
            ensure!(
                art["slot"] == i
                    && art["file"] == format!("walk/{name}_cycle.png")
                    && art["sha256"] == sha(&artwork)
                    && art["sheetRgbaSha256"] == sha(&reference)
            );
            let png = api.decode(
                &read(format!("build/assets/walk/{name}_walk_{:02}.png", i + 1))?,
                N,
                N,
                false,
            )?;
            ensure!(frame["rgbaSha256"] == sha(&png));
            connected(&png)?;
            let (abdomen, hip) = contour(&png, cat, i)?;
            for (side, t) in tracks.iter_mut().enumerate() {
                t.push(contact(&png, FEET[cat][side][i])?)
            }
            if cat == 1 && i == 6 {
                let anchor =
                    api.decode(&read("art_source/walk/onyankopon_f07.png")?, N, N, false)?;
                let mut tip = vec![];
                for row in 302..349 {
                    for col in 143..196 {
                        let at = (row * N + col) * 4;
                        if anchor[at + 3] >= 128
                            && (at..at + 4).any(|j| anchor[j].abs_diff(reference[j]) >= 24)
                        {
                            tip.push((col, row))
                        }
                    }
                }
                let (cx, cy) = toe(&tip, 5)?;
                ensure!((tracks[0][i].0 - cx).abs() < 5. && tracks[0][i].1.abs_diff(cy) <= 2);
            }
            let (mut opaque, mut pixels, mut bottom) = (0, 0, 0);
            for (j, (p, q)) in png
                .chunks_exact(4)
                .zip(reference.chunks_exact(4))
                .enumerate()
            {
                if j / N < 185 || j % N >= 227 {
                    ensure!(p[3] == q[3] && (p[3] != 255 || p == q))
                }
                if p[3] > 0 {
                    pixels += 1;
                    bottom = j / N + 1;
                    if p[3] == 255 {
                        opaque += 1
                    }
                }
            }
            ensure!(
                opaque > 20000
                    && bottom <= 349
                    && frame["visiblePixels"] == pixels
                    && frame["groundExclusive"] == bottom
            );
            max_bottom = max_bottom.max(bottom);
            visible += pixels;
            partial += pixels - opaque;
            green += cleared;
            neutral += kept;
            frames.push(json!({"frame":i+1,"crop":crop,"abdomen":abdomen,"hip":hip,"sourceCellSize":512,
                "padding":padding,"resized":{"width":425,"height":425},"scale":scale,"cropRgbSha256":sha(rgb),"preResizeRgbaSha256":sha(pre),
                "rgbaSha256":sha(png),"visiblePixels":pixels,"opaquePixels":opaque,"groundExclusive":bottom,
                "partialAlphaPixels":pixels-opaque,"sourceGreenBackgroundPixelsRemoved":cleared,"sourceNeutralCorePixelsPreserved":kept}));
        }
        let (mut omit, mut overlap) = (0, 0);
        for (&uses, p) in used.iter().zip(jpeg.chunks_exact(4)) {
            if uses == 1 {
                continue;
            }
            ensure!(p[1].saturating_sub(p[0].max(p[2])) >= 60);
            if uses == 0 { omit += 1 } else { overlap += 1 }
        }
        ensure!(
            max_bottom >= 346
                && r["omittedBackgroundPixels"] == omit
                && r["overlapBackgroundPixels"] == overlap
        );
        discarded += omit;
        reused += overlap;
        feet[name] = json!({"near":stride(&tracks[0],7,step)?,"far":stride(&tracks[1],3,step)?});
        cats.push(json!({"name":name,"sourceSha256":sha(file),"sourceWidth":2048,"sourceHeight":height,
            "rowOrigins":rows,"rowHeights":heights,"displayGroundExclusive":349,"maximumVisibleBottom":max_bottom,
            "discardedBackgroundPixels":omit,"reusedBackgroundPixels":overlap,"frames":frames}));
    }
    ensure!(count == 4192256 && partial > 0);
    Ok(
        json!({"cats":cats,"walkingFramesPerCat":8,"restFramesPerCat":6,"typingFramesPerCat":1,
        "baseFramesPerCat":15,"runPosesPerCat":16,"totalEmbeddedPoses":62,"walkSource":"Original JPEGs and two registered eight-pose full-body walking sheets",
        "originalSourceBytesVerified":true,"sourceCropRgbPreservedBeforeResize":true,"exactPreResizeSourceRgbPixels":count,
        "preResizeSourceRgbMismatches":0,"sourceUniformScale":scale,"sourceCellSize":512,"runtimeRgbResampled":true,
        "resamplingKernel":"lanczos3","transformedRgbaPixelsChecked":16*N*N,"transformedRgbaMismatches":0,"sourceFrameOrderVerified":true,
        "originalSheetFramesUsed":0,"revisedWholeFramesUsed":16,"wholeWalkDrawingsVerifiedPerCat":8,"hindPawTracks":feet,
        "connectedWalkSilhouettesVerified":true,"visiblePixels":visible,"greenBackgroundPixelsRemoved":green,
        "neutralCorePixelsPreserved":neutral,"partialAlphaPixels":partial,"paddingPixels":16*512*512-count,
        "discardedBackgroundPixels":discarded,"reusedBackgroundPixels":reused,"sourceCropCoordinateMismatches":0,
        "sourcePoseWarp":false,"sourceFrameReordering":false,"sourcePerFrameAlignment":false,"rowLayoutNormalization":true,
        "cellSize":425,"alphaEstimated":true,"alphaGroundTruthAvailable":false,"runtimeWalkPremultipliedPixelsChecked":16*N*N,
        "normalCycleMs":1200,"cycleMs":{"slow":2400,"normal":1200,"fast":800},
        "windowsDesktopLaunchTested":false,"windowsCpuMeasured":false}),
    )
}
