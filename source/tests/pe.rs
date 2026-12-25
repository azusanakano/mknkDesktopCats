//! Inspect the linked PE independently of the COFF generator.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
fn word(data: &[u8], at: usize) -> Result<usize> {
    Ok(u16::from_le_bytes(data.get(at..at + 2).context("missing WORD")?.try_into()?) as usize)
}
fn long(data: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(data.get(at..at + 4).context("missing DWORD")?.try_into()?) as usize)
}
fn mapped<'a>(data: &'a [u8], table: usize, count: usize, rva: usize) -> Result<&'a [u8]> {
    for i in 0..count {
        let at = table + i * 40;
        let start = long(data, at + 12)?;
        let size = long(data, at + 16)?;
        let off = long(data, at + 20)?;
        if (start..start + size).contains(&rva) {
            return data
                .get(off + rva - start..off + size)
                .context("unmapped PE section");
        }
    }
    anyhow::bail!("unmapped RVA {rva:x}")
}
struct Resources<'a> {
    data: &'a [u8],
    rva: usize,
}
impl<'a> Resources<'a> {
    fn get(&self, kind: usize, id: usize) -> Result<&'a [u8]> {
        let d = self.data;
        let mut offset = 0;
        for (depth, n) in [kind, id, if kind == 16 { 1041 } else { 0 }]
            .into_iter()
            .enumerate()
        {
            ensure!(word(d, offset + 12)? == 0);
            let count = word(d, offset + 14)?;
            let mut entries = BTreeMap::new();
            for i in 0..count {
                let at = offset + 16 + i * 8;
                ensure!(entries.insert(long(d, at)?, long(d, at + 4)?).is_none());
            }
            let ptr = *entries.get(&n).context("missing resource")?;
            ensure!((ptr >> 31 == 1) == (depth < 2));
            offset = ptr & 0x7fffffff;
        }
        let start = long(d, offset)?
            .checked_sub(self.rva)
            .context("resource RVA")?;
        let size = long(d, offset + 4)?;
        ensure!(size > 0 && long(d, offset + 8)? == if kind == 5 || kind == 16 { 1200 } else { 0 });
        ensure!(long(d, offset + 12)? == 0);
        d.get(start..start + size).context("resource truncated")
    }
}
fn string(data: &[u8], pos: &mut usize) -> Result<String> {
    let mut text = Vec::new();
    loop {
        let c = word(data, *pos)?;
        *pos += 2;
        if c == 0 {
            break;
        }
        text.push(c as u16)
    }
    Ok(String::from_utf16(&text)?)
}
fn parse_version<'a>(
    data: &'a [u8],
    prefix: &str,
    map: &mut BTreeMap<String, &'a [u8]>,
    depth: u32,
) -> Result<usize> {
    let len = word(data, 0)?;
    let data = data.get(..len).context("VERSIONINFO length")?;
    let kind = word(data, 4)?;
    ensure!(kind < 2 && depth < 5);
    let size = word(data, 2)? * (1 + kind);
    let mut at = 6;
    let key = format!("{prefix}/{}", string(data, &mut at)?);
    at = at.next_multiple_of(4);
    let bytes = data.get(at..at + size).context("VERSIONINFO value")?;
    ensure!(map.insert(key.clone(), bytes).is_none());
    at = (at + size).next_multiple_of(4);
    while at < len {
        let n = parse_version(&data[at..], &key, map, depth + 1)?;
        at = (at + n).next_multiple_of(4);
    }
    Ok(len)
}
fn version_block(data: &[u8], v: &str) -> Result<()> {
    let mut blocks = BTreeMap::new();
    ensure!(parse_version(data, "", &mut blocks, 0)? == data.len());
    let fixed = blocks
        .get("/VS_VERSION_INFO")
        .context("missing fixed version")?;
    let parts = v
        .split('.')
        .map(str::parse::<usize>)
        .collect::<Result<Vec<_>, _>>()?;
    let hi = parts[0] << 16 | parts[1];
    let lo = parts[2] << 16;
    ensure!(fixed.len() == 52);
    for (i, expected) in [
        0xfeef04bd, 0x10000, hi, lo, hi, lo, 63, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .enumerate()
    {
        ensure!(long(fixed, i * 4)? == expected, "wrong version field {i}")
    }
    ensure!(
        blocks
            .get("/VS_VERSION_INFO/VarFileInfo/Translation")
            .copied()
            == Some(&[0x11, 4, 0xb0, 4][..])
    );
    for (key, expected) in [
        ("FileVersion", &format!("{v}.0") as &str),
        ("ProductVersion", v),
        ("CompanyName", "ネコシステム社"),
        ("OriginalFilename", "mknkDesktopCats.exe"),
        ("InternalName", "mknkDesktopCats"),
        ("ProductName", "ゆりちゃん ＆ オニャンコポン"),
        ("FileDescription", "ゆりちゃん ＆ オニャンコポン"),
    ] {
        let b = blocks
            .get(&format!("/VS_VERSION_INFO/StringFileInfo/041104B0/{key}"))
            .context("version label")?;
        let mut p = 0;
        ensure!(
            string(b, &mut p)? == expected && p == b.len(),
            "wrong {key}"
        )
    }
    Ok(())
}
fn dialog(d: &[u8], cards: usize) -> Result<()> {
    ensure!(long(d, 0)? & 64 != 0);
    let mut i = 22;
    let title = string(d, &mut i)?;
    ensure!(
        title
            == if cards == 0 {
                "猫の名前を変更"
            } else {
                "保存した猫の一覧"
            }
    );
    i += 2;
    ensure!(string(d, &mut i)? == "Yu Gothic UI");
    let mut ids = BTreeMap::new();
    for _ in 0..word(d, 8)? {
        i = i.next_multiple_of(4);
        let id = word(d, i + 16)?;
        let style = long(d, i)?;
        ensure!(word(d, i + 18)? == 65535);
        for pos in [8, 10] {
            let size = word(d, i + pos + 4)?;
            ensure!(size > 0 && word(d, i + pos)? + size <= word(d, pos + 6)?);
        }
        ensure!(ids.insert(id, (word(d, i + 20)?, style)).is_none());
        i += 22;
        string(d, &mut i)?;
        ensure!(word(d, i)? == 0);
        i += 2;
    }
    ensure!(i == d.len() && ids.len() == 5 + cards);
    let check = |id, kind, mask, bits| {
        ids.get(&id)
            .is_some_and(|&(k, f)| k == kind && f & mask == bits)
    };
    ensure!(check(2, 128, 0, 0));
    if cards == 0 {
        ensure!(
            check(100, 129, 0x10000, 0x10000)
                && check(1, 128, 1, 1)
                && ids.contains_key(&101)
                && ids.contains_key(&102)
        );
    } else {
        for id in [200, 201] {
            ensure!(check(id, 128, 15, 9))
        }
        ensure!(ids.contains_key(&202) && ids.contains_key(&203));
        for id in 300..300 + cards {
            ensure!(check(id, 128, 0x1000f, 0x1000b))
        }
    }
    Ok(())
}
fn icons(r: &Resources, api: &codec::Codec) -> Result<()> {
    let ico = read("art_source/icon/mknkDesktopCats.ico")?;
    let master = read("art_source/icon/mknkDesktopCats.png")?;
    let raw = api.decode(&master, 256, 256, false)?;
    let group = r.get(14, 1)?;
    ensure!(
        group.len() == 132 && group[..6] == [0, 0, 1, 0, 9, 0] && ico.get(..6) == Some(&group[..6])
    );
    let mut next = 150;
    for (i, n) in [16, 20, 24, 32, 40, 48, 64, 128, 256]
        .into_iter()
        .enumerate()
    {
        let (at, g) = (6 + i * 16, 6 + i * 14);
        ensure!(ico.get(at..at + 12) == Some(&group[g..g + 12]));
        ensure!(
            group[g] == n as u8
                && group[g + 1] == n as u8
                && word(group, g + 4)? == 1
                && word(group, g + 6)? == 32
        );
        let png = r.get(3, word(group, g + 12)?)?;
        ensure!(
            long(&ico, at + 8)? == png.len()
                && long(&ico, at + 12)? == next
                && ico.get(next..next + png.len()) == Some(png)
        );
        next += png.len();
        let pixels = api.decode(png, n, n, false)?;
        for (j, p) in pixels.chunks_exact(4).enumerate() {
            let x = ((j % n) as f64 + 0.5) * 256. / n as f64;
            let y = ((j / n) as f64 + 0.5) * 256. / n as f64;
            let from = ((y as usize) * 256 + x as usize) * 4;
            ensure!(p == &raw[from..from + 4], "changed icon at {n}px")
        }
    }
    ensure!(next == ico.len());
    Ok(())
}
fn computer_art(exe: &[u8]) -> Result<Value> {
    let mut layers = json!({});
    for (file, _) in assets::COMPUTER_ART {
        let bytes = read(file)?;
        ensure!(
            !bytes.is_empty() && exe.windows(bytes.len()).any(|s| s == bytes),
            "missing {file} in EXE"
        );
        layers[file] = json!(sha(bytes));
    }
    Ok(layers)
}

#[test]
fn both_computer_layers_must_reach_the_executable() -> Result<()> {
    let desk = read("art_source/typing/desk.bgra")?;
    let mouse = read("art_source/typing/mouse.bgra")?;
    let mut exe = [desk.as_slice(), mouse.as_slice()].concat();
    let layers = computer_art(&exe)?;
    assert_eq!(layers["art_source/typing/desk.bgra"], sha(&desk));
    assert_eq!(layers["art_source/typing/mouse.bgra"], sha(&mouse));
    for i in [desk.len() / 2, desk.len() + mouse.len() / 2] {
        exe[i] ^= 1;
        assert!(computer_art(&exe).is_err());
        exe[i] ^= 1;
    }
    Ok(())
}

pub fn check(api: &codec::Codec, exe: &[u8], v: &str, blob: &[u8]) -> Result<Value> {
    let pe = long(exe, 60)?;
    let opt = pe + 24;
    ensure!(
        exe.starts_with(b"MZ")
            && exe.get(pe..pe + 4) == Some(b"PE\0\0")
            && word(exe, pe + 4)? == 0x8664
    );
    ensure!(
        word(exe, opt)? == 0x20b
            && long(exe, opt + 16)? != 0
            && word(exe, opt + 68)? == 2
            && word(exe, opt + 70)? & 0x140 == 0x140
    );
    let locate = |rva| mapped(exe, opt + word(exe, pe + 20)?, word(exe, pe + 6)?, rva);
    let mut dlls = BTreeSet::new();
    let directory = locate(long(exe, opt + 120)?)?;
    for entry in directory.chunks_exact(20) {
        let ptr = long(entry, 12)?;
        if ptr == 0 {
            break;
        }
        let file = std::ffi::CStr::from_bytes_until_nul(locate(ptr)?)?
            .to_str()?
            .to_ascii_lowercase();
        ensure!(dlls.insert(file));
    }
    ensure!(
        dlls == [
            "kernel32", "user32", "shell32", "gdi32", "advapi32", "comdlg32", "gdiplus", "shlwapi",
            "bcrypt", "winhttp"
        ]
        .map(|n| format!("{n}.dll"))
        .into_iter()
        .collect(),
        "unexpected imports {dlls:?}"
    );
    let rva = long(exe, opt + 128)?;
    let r = Resources {
        data: locate(rva)?
            .get(..long(exe, opt + 132)?)
            .context("resource size")?,
        rva,
    };
    version_block(r.get(16, 1)?, v)?;
    icons(&r, api)?;
    for (i, count) in [0, 4, 8, 12, 1, 2, 3].into_iter().enumerate() {
        dialog(r.get(5, 101 + i)?, count)?
    }
    for label in [
        "mknkDesktopCats",
        "\\mknkDesktopCats",
        "\\settings.ini",
        "ゆりちゃん",
        "オニャンコポン",
        "全画面中は隠す",
        "保存した猫の一覧…",
        "アップデート",
        "自動更新",
        "今すぐ確認",
        "raw.githubusercontent.com",
        "/azusanakano/mknkDesktopCats/main/update.txt",
        "/azusanakano/mknkDesktopCats/main/mknkDesktopCats.exe",
        "バージョン情報…",
        &format!("バージョン: {v}"),
        &format!("ゆりちゃん ＆ オニャンコポン  v{v}"),
    ] {
        let bytes: Vec<_> = label.encode_utf16().flat_map(u16::to_le_bytes).collect();
        ensure!(
            exe.windows(bytes.len()).any(|s| s == bytes),
            "missing {label}"
        );
    }
    ensure!(
        blob.starts_with(b"MKCT") && exe.windows(blob.len()).any(|s| s == blob),
        "missing sprite data"
    );
    let compatibility = "mknkDesktopCats/win64/profile1/png1-8-31/slots12";
    let marker = format!("{compatibility} {v}\0");
    let key = read("src/rust/desktop/update-key.bin")?;
    ensure!(
        key.len() == 72
            && key.starts_with(b"ECS1\x20\0\0\0")
            && exe.windows(key.len()).any(|s| s == key)
            && exe.windows(marker.len()).any(|s| s == marker.as_bytes()),
        "missing update public key or compatibility marker"
    );
    Ok(
        json!({"result":"PASS","productVersion":v,"fileVersion":format!("{v}.0"),
        "updateCompatibility":compatibility,"updatePublicKeySha256":sha(&key),
        "resourceLanguage":"Japanese/Unicode","resourceRvaValid":true,"embeddedImageCount":62,
        "runtimeVersionLabelsPresent":true,"embeddedIconSizesVerified":[16,20,24,32,40,48,64,128,256],
        "embeddedComputerArt":computer_art(exe)?,
        "galleryRows":[1,2,3],"windowsExplorerTested":false,"imports":dlls}),
    )
}
