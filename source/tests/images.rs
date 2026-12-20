//! Derive runtime pixels from PNGs, decode the packed runs independently,
//! and compare them with the decoder that the desktop and viewer share.
use super::*;
use assets::{CATS, REST};
use codec::Codec;
use sprites::{COUNT, FRAME_BYTES, SIDE, Sprites};
use std::collections::HashSet;
const N: usize = 425;
fn long(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize
}
fn frame(data: &[u8], slot: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_BYTES);
    for y in 0..N {
        let at = 4 * ((slot / 4 * N + y) * 1700 + slot % 4 * N);
        out.extend_from_slice(&data[at..at + N * 4]);
    }
    out
}

fn verify_ranges(blob: &[u8]) -> Result<Vec<u8>> {
    let invalid = |data: &[u8]| match Sprites::parse(data) {
        Err(_) => true,
        Ok(parsed) => parsed
            .decode_all(&mut vec![0; COUNT * FRAME_BYTES])
            .is_err(),
    };
    let parsed = Sprites::parse(blob).map_err(anyhow::Error::msg)?;
    ensure!(parsed.decode(COUNT, &mut vec![0; FRAME_BYTES]).is_err());
    ensure!(invalid(&blob[..27]) && invalid(&blob[..blob.len() - 1]));
    let mut corrupt = blob.to_vec();
    corrupt.insert(long(blob, 28 + 9 * 8), 0);
    for i in std::iter::once(32 + 8 * 8).chain((9..COUNT).map(|i| 28 + i * 8)) {
        corrupt[i..i + 4].copy_from_slice(&((long(blob, i) + 1) as u32).to_le_bytes());
    }
    ensure!(invalid(&corrupt));
    corrupt[36..40].copy_from_slice(&blob[28..32]);
    ensure!(Sprites::parse(&corrupt).is_err());
    let mut actual = vec![0; COUNT * FRAME_BYTES];
    parsed.decode_all(&mut actual).map_err(anyhow::Error::msg)?;
    let mut preserved = Sha256::new();
    for i in [8, 23] {
        preserved.update(&blob[long(blob, 28 + 8 * i)..long(blob, 28 + 8 * (i + 6))]);
    }
    ensure!(
        format!("{:x}", preserved.finalize())
            == "71102789a9154c0245a66dfc9b3c98c610c79e2f3f4a72acc32da1314d960443"
    );
    let mut seen = HashSet::new();
    let mut next = 28 + 8 * COUNT;
    for (index, pixels) in actual.chunks_exact(FRAME_BYTES).enumerate() {
        ensure!(seen.insert(sha(pixels)), "duplicate frame {index}");
        let start = long(blob, 28 + 8 * index);
        let end = start + long(blob, 32 + 8 * index);
        ensure!(start == next && end > start && end <= blob.len());
        next = end;
        let mut raw = vec![0; FRAME_BYTES];
        let (mut at, mut n) = (start, 0);
        while at < end {
            let code = blob[at];
            at += 1;
            let bytes = (code & 127) as usize * 4;
            ensure!(bytes > 0 && n + bytes <= FRAME_BYTES);
            if code < 128 {
                ensure!(at + bytes <= end);
                raw[n..n + bytes].copy_from_slice(&blob[at..at + bytes]);
                at += bytes
            }
            n += bytes;
        }
        ensure!(n == FRAME_BYTES && raw == pixels, "bad RLE at {index}");
    }
    ensure!(next == blob.len());
    Ok(actual)
}
fn templates(api: &Codec, blob: &[u8]) -> Result<()> {
    let raw = verify_ranges(blob)?;
    for (cat, name) in CATS.into_iter().enumerate() {
        let png =
            |key: &str, w, h| api.decode(&read(format!("build/assets/{key}.png"))?, w, h, false);
        let all = png(&format!("{name}_all"), 1700, 3400)?;
        ensure!(frame(&all, 15).iter().all(|&x| x == 0));
        let gallop = png(&format!("{name}_run_cycle"), 1700, 1700)?;
        let walk = png(&format!("{name}_walk8"), 1700, 850)?;
        let drawings = api.decode(
            &read(format!("art_source/walk/{name}_cycle.png"))?,
            1700,
            850,
            false,
        )?;
        ensure!(drawings == walk, "contact sheet differs from walk atlas");
        let mut runs = Sha256::new();
        let mut bottoms = vec![];
        let mut spans = vec![];
        for i in 0..31 {
            let index = if i < 15 {
                cat * 15 + i
            } else {
                30 + cat * 16 + i - 15
            };
            let sheet = frame(&all, if i < 15 { i } else { i + 1 });
            let pixels = match i {
                0..8 => {
                    let p = png(&format!("walk/{name}_walk_{:02}", i + 1), N, N)?;
                    ensure!(p == frame(&walk, i));
                    p
                }
                8..14 => png(&format!("rest/{name}_{}", REST[i - 8]), N, N)?,
                14 => api.decode(&read(format!("art_source/typing/{name}.png"))?, N, N, false)?,
                _ => frame(&gallop, i - 15),
            };
            ensure!(pixels == sheet, "wrong template cell {index}");
            let runtime = &raw[index * FRAME_BYTES..(index + 1) * FRAME_BYTES];
            let (mut visible, mut left, mut right, mut bottom) = (0, N, 0, 0);
            for (j, (rgba, bgra)) in pixels
                .chunks_exact(4)
                .zip(runtime.chunks_exact(4))
                .enumerate()
            {
                let a = rgba[3];
                let mul = |v: u8| (v as f64 * a as f64 / 255.).round() as u8;
                ensure!(
                    bgra == [mul(rgba[2]), mul(rgba[1]), mul(rgba[0]), a],
                    "pixel {j} of frame {index}"
                );
                let (x, y) = (j % N, j / N);
                if a != 0 {
                    visible += 1;
                    ensure!(
                        x > 0 && y > 0 && x < N - 1 && y < N - 1,
                        "clipped frame {index}"
                    )
                }
                if y >= 275 && a >= 128 {
                    bottom = y;
                    left = left.min(x);
                    right = right.max(x)
                }
            }
            ensure!(
                visible > N * N * if (8..15).contains(&i) { 3 } else { 15 } / 100
                    && visible < N * N * 60 / 100
            );
            if i >= 15 {
                ensure!(right >= left);
                runs.update(runtime);
                bottoms.push(bottom);
                spans.push(right - left)
            }
        }
        let expected = [
            "0337db226ea676bc192f122756d75409c89b036d428883043d6229b1986318bf",
            "81dac2ada1c4ae8305bf43eff0c6181e6e60fb72a431ced8cfb6b6799dd4015c",
        ];
        ensure!(
            format!("{:x}", runs.finalize()) == expected[cat],
            "run cycle {name}"
        );
        for half in bottoms.chunks_exact(8) {
            let hi = *half.iter().max().unwrap();
            let lo = *half.iter().min().unwrap();
            ensure!(hi.abs_diff(348) <= 6 && hi >= lo + 8);
        }
        ensure!(spans.iter().max().unwrap() - spans.iter().min().unwrap() >= 75);
    }
    Ok(())
}
fn number(v: &Value, key: &str) -> Result<usize> {
    Ok(v[key].as_u64().with_context(|| format!("expected {key}"))? as usize)
}
fn rest(api: &Codec, v: &str) -> Result<()> {
    let baseline = json_file("tests/preserved-v1.9.0.json")?;
    let report = json_file("build/assets/rest-import.json")?;
    ensure!(report == baseline["restRgba"], "rest import changed");
    let (mut total, mut margins) = (0, 0);
    let mut cats = vec![];
    for name in CATS {
        let source = api.decode(
            &read(format!("art_source/rest/{name}_green.png"))?,
            1448,
            1086,
            true,
        )?;
        let mut records = vec![];
        for (i, action) in REST.into_iter().enumerate() {
            let item = &report[name]["frames"][i];
            let file = format!("{name}_{action}.png");
            let bytes = read(format!("build/assets/rest/{file}"))?;
            ensure!(
                sha(&bytes) == baseline["restPng"][&file],
                "historical PNG changed: {file}"
            );
            let data = api.decode(&bytes, N, N, false)?;
            ensure!(sha(&data) == item["rgbaSha256"]);
            let r = &item["sourceRect"];
            let place = &item["outputPlacement"];
            let (x, y, w, h) = (
                number(r, "left")?,
                number(r, "top")?,
                number(r, "width")?,
                number(r, "height")?,
            );
            let (dx, dy, dw, dh) = (
                number(place, "left")?,
                number(place, "top")?,
                number(place, "width")?,
                number(place, "height")?,
            );
            let mut green = 0;
            for row in y..y + h {
                for col in x..x + w {
                    if row == y || row + 1 == y + h || col == x || col + 1 == x + w {
                        let p = &source[4 * (row * 1448 + col)..];
                        if p[1] > 150 && p[1].saturating_sub(p[0].max(p[2])) >= 125 {
                            green += 1
                        }
                    }
                }
            }
            ensure!(green * 100 >= (2 * (w + h) - 4) * 99);
            margins += green;
            let mut samples = 0;
            let b = &item["sourceBounds"];
            for sy in (number(b, "minY")? + 5..=number(b, "maxY")? - 5).step_by(4) {
                'point: for sx in (number(b, "minX")? + 5..=number(b, "maxX")? - 5).step_by(4) {
                    let mut low = [255u8; 3];
                    let mut high = [0u8; 3];
                    for row in y + sy - 4..=y + sy + 4 {
                        for col in x + sx - 4..=x + sx + 4 {
                            let p = &source[4 * (row * 1448 + col)..];
                            if p[1] > 115 && p[1].saturating_sub(p[0].max(p[2])) > 38 {
                                continue 'point;
                            }
                            for c in 0..3 {
                                low[c] = low[c].min(p[c]);
                                high[c] = high[c].max(p[c]);
                                if high[c] - low[c] > 64 {
                                    continue 'point;
                                }
                            }
                        }
                    }
                    let q = 4
                        * ((dy + (2 * sy + 1) * dh / (2 * h)) * N
                            + dx
                            + (2 * sx + 1) * dw / (2 * w));
                    ensure!(
                        data[q + 3] == 255
                            && (0..3)
                                .all(|c| (low[c].saturating_sub(2)..=high[c].saturating_add(2))
                                    .contains(&data[q + c]))
                    );
                    samples += 1;
                }
            }
            ensure!(
                samples > 20
                    && data.chunks_exact(4).rposition(|p| p[3] > 0).map(|p| p / N) == Some(348)
            );
            total += samples;
            records.push(json!({"action":action,"runtimeFrame":i+8,"rgbaSha256":sha(data),"coreSamples":samples,"groundExclusive":349}));
        }
        cats.push(json!({"name":name,"sourceSha256":report[name]["sha256"],"sourceVersion":"1.3.1","frames":records}));
    }
    ensure!(total == 6353);
    write(
        "build/rest-validation.json",
        serde_json::to_vec_pretty(
            &json!({"result":"PASS","version":v,"cats":cats,"restoredFrames":12,
        "pixelsChecked":12*N*N,"independentSourceCoreSamples":total,"historicalCropGreenMarginPixels":margins,
        "sourcePoseWarp":false,"groundExclusive":349,"windowsDesktopLaunchTested":false}),
        )?,
    )
}
pub fn check(api: &Codec, v: &str, blob: &[u8]) -> Result<Value> {
    let hashes = assets::approved()?;
    ensure!(sha(blob) == hashes["build/assets/sprites.rle"]);
    ensure!(
        sha(read("art_source/icon/mknkDesktopCats.ico")?)
            == hashes["art_source/icon/mknkDesktopCats.ico"]
    );
    for (dir, n) in [("walk", 16), ("rest", 12)] {
        let files = fs::read_dir(format!("build/assets/{dir}"))?.collect::<Result<Vec<_>, _>>()?;
        ensure!(
            files
                .iter()
                .filter(|p| p.path().extension().is_some_and(|x| x == "png"))
                .count()
                == n
        );
    }
    ensure!(SIDE == 425 && COUNT == 62);
    templates(api, blob)?;
    rest(api, v)?;
    let mut result = reference::check(api)?;
    result["embeddedAssetBytesVerified"] = json!(blob.len());
    result["premultipliedPixelsChecked"] = json!(COUNT * SIDE * SIDE);
    println!(
        "62 frames, {} pixels, 6353 historical color samples passed",
        COUNT * SIDE * SIDE
    );
    Ok(result)
}
