//! Generate the same ICO, DLGTEMPLATEs and AMD64 .rsrc object as v1.15.0.
//! Resource offsets are section-relative until the linker resolves ADDR32NB.
use super::*;

type Bytes = Vec<u8>;
fn words(b: &mut Bytes, values: &[u16]) {
    b.extend(values.iter().flat_map(|v| v.to_le_bytes()))
}
fn longs(b: &mut Bytes, values: &[u32]) {
    b.extend(values.iter().flat_map(|v| v.to_le_bytes()))
}
fn wide(s: &str) -> Bytes {
    s.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}
fn align(b: &mut Bytes) {
    b.resize(b.len().next_multiple_of(4), 0)
}
fn put(b: &mut [u8], offset: usize, n: u32) {
    b[offset..offset + 4].copy_from_slice(&n.to_le_bytes())
}

fn block(name: &str, val: &[u8], text: bool, children: Vec<Bytes>) -> Bytes {
    let mut b = vec![];
    words(
        &mut b,
        &[0, (val.len() >> usize::from(text)) as u16, text as u16],
    );
    b.extend(wide(name));
    align(&mut b);
    b.extend_from_slice(val);
    for c in children {
        align(&mut b);
        b.extend(c)
    }
    let len = u16::try_from(b.len()).expect("VERSIONINFO length");
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}
fn version_info(v: &str) -> Bytes {
    let nums: Vec<u32> = v.split('.').map(|p| p.parse().unwrap()).collect();
    let (ms, ls) = (nums[0] << 16 | nums[1], nums[2] << 16);
    let mut fixed = vec![];
    longs(
        &mut fixed,
        &[
            0xfeef04bd, 65536, ms, ls, ms, ls, 63, 0, 0x40004, 1, 0, 0, 0,
        ],
    );
    let title = "ゆりちゃん ＆ オニャンコポン";
    let strings = [
        ("CompanyName", "ネコシステム社"),
        ("FileDescription", title),
        ("FileVersion", &format!("{v}.0")),
        ("InternalName", "mknkDesktopCats"),
        ("OriginalFilename", "mknkDesktopCats.exe"),
        ("ProductName", title),
        ("ProductVersion", v),
    ]
    .into_iter()
    .map(|(k, s)| block(k, &wide(s), true, vec![]))
    .collect();
    let table = block("041104B0", &[], true, strings);
    let translation = block("Translation", &[0x11, 4, 0xb0, 4], false, vec![]);
    block(
        "VS_VERSION_INFO",
        &fixed,
        false,
        vec![
            block("StringFileInfo", &[], true, vec![table]),
            block("VarFileInfo", &[], true, vec![translation]),
        ],
    )
}

// Class, control ID, style, font-relative bounds, caption.
type Control = (u16, u16, u32, [u16; 4], &'static str);
fn dialog(title: &str, width: u16, height: u16, controls: &[Control]) -> Bytes {
    let mut b = vec![];
    longs(&mut b, &[0x80c808c0, 0]);
    words(&mut b, &[controls.len() as u16, 0, 0, width, height, 0, 0]);
    b.extend(wide(title));
    words(&mut b, &[10]);
    b.extend(wide("Yu Gothic UI"));
    for &(kind, id, flags, rect, text) in controls {
        align(&mut b);
        longs(&mut b, &[0x50000000 | flags, 0]);
        words(&mut b, &rect);
        words(&mut b, &[id, 0xffff, kind]);
        b.extend(wide(text));
        words(&mut b, &[0]);
    }
    b
}
fn rename() -> Bytes {
    dialog(
        "猫の名前を変更",
        256,
        96,
        &[
            (0x82, 101, 0, [12, 10, 232, 13], ""),
            (0x81, 100, 0x810080, [12, 26, 232, 16], ""),
            (0x82, 102, 0, [12, 47, 232, 14], ""),
            (0x80, 1, 0x10001, [104, 68, 56, 17], "保存"),
            (0x80, 2, 0x10000, [166, 68, 78, 17], "キャンセル"),
        ],
    )
}
fn gallery(rows: u16, cols: u16) -> Bytes {
    let bottom = 41 + rows * 77;
    let w = if cols == 4 { 327 } else { 276 };
    let step = 110.min((w - 15) / cols);
    let left = (w - (step * cols - 5)) / 2;
    let mut controls = vec![
        (0x82, 202, 0, [10, 8, w - 20, 12], "切り替える猫"),
        (0x80, 200, 0x30009, [10, 21, w / 2 - 12, 14], "1匹目"),
        (0x80, 201, 9, [w / 2 + 2, 21, w / 2 - 12, 14], "2匹目"),
    ];
    for i in 0..rows * cols {
        let flags = if i == 0 { 0x3000b } else { 0x1000b };
        controls.push((
            0x80,
            300 + i,
            flags,
            [left + step * (i % cols), 41 + 77 * (i / cols), step - 5, 72],
            "",
        ));
    }
    controls.extend([
        (
            0x82,
            203,
            0,
            [10, bottom + 5, w - 82, 14],
            "画像をクリックすると名前も一緒に切り替わります。",
        ),
        (0x80, 2, 0x30000, [w - 66, bottom + 2, 56, 17], "閉じる"),
    ]);
    dialog("保存した猫の一覧", w, bottom + 28, &controls)
}

struct Resource {
    path: [u32; 3],
    codepage: u32,
    data: Bytes,
}
impl Resource {
    fn new(kind: u32, id: u32, data: Bytes) -> Self {
        let language = if kind == 16 { 0x411 } else { 0 };
        Self {
            path: [kind, id, language],
            codepage: if matches!(kind, 5 | 16) { 1200 } else { 0 },
            data,
        }
    }
}
fn icons(api: &codec::Codec, tree: &mut Vec<Resource>) -> Result<Bytes> {
    let original = read("art_source/icon/mknkDesktopCats.png")?;
    let raw = api.decode(&original, 256, 256, false)?;
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut ico = vec![];
    words(&mut ico, &[0, 1, sizes.len() as u16]);
    let mut group = ico.clone();
    let mut payload = vec![];
    for (idx, size) in sizes.into_iter().enumerate() {
        let center = |i: usize| (2 * i + 1) * 128 / size;
        let png = if size == 256 {
            original.clone()
        } else {
            let mut pixels = Vec::with_capacity(size * size * 4);
            for y in 0..size {
                for x in 0..size {
                    let pos = (center(y) * 256 + center(x)) * 4;
                    pixels.extend_from_slice(&raw[pos..pos + 4]);
                }
            }
            api.png(&pixels, size, size, false)?
        };
        let mut entry = vec![size as u8, size as u8, 0, 0];
        words(&mut entry, &[1, 32]);
        longs(&mut entry, &[png.len() as u32]);
        ico.extend(&entry);
        longs(&mut ico, &[(6 + sizes.len() * 16 + payload.len()) as u32]);
        group.extend(entry);
        words(&mut group, &[idx as u16 + 1]);
        payload.extend_from_slice(&png);
        tree.push(Resource::new(3, idx as u32 + 1, png));
    }
    tree.push(Resource::new(14, 1, group));
    ico.extend(payload);
    Ok(ico)
}

fn directory(
    items: &[Resource],
    level: usize,
    section: &mut Bytes,
    leaves: &mut Vec<usize>,
) -> u32 {
    let groups = || items.chunk_by(|a, b| a.path[level] == b.path[level]);
    let start = section.len();
    let count = groups().count();
    section.resize(start + 16 + 8 * count, 0);
    section[start + 14..start + 16].copy_from_slice(&(count as u16).to_le_bytes());
    for (i, group) in groups().enumerate() {
        let pos = start + 16 + i * 8;
        put(section, pos, group[0].path[level]);
        if level == 2 {
            assert_eq!(group.len(), 1);
            leaves.push(pos + 4);
        } else {
            let child = directory(group, level + 1, section, leaves);
            put(section, pos + 4, child | 0x80000000);
        }
    }
    start as u32
}
fn coff(mut tree: Vec<Resource>) -> Bytes {
    tree.sort_by_key(|v| v.path);
    let mut section = vec![];
    let mut leaves = vec![];
    directory(&tree, 0, &mut section, &mut leaves);
    let base = section.len() + 16 * leaves.len();
    let mut payload = vec![];
    let mut reloc = vec![];
    for (at, r) in leaves.iter().zip(tree) {
        let entry = section.len() as u32;
        put(&mut section, *at, entry);
        longs(
            &mut section,
            &[
                (base + payload.len()) as u32,
                r.data.len() as u32,
                r.codepage,
                0,
            ],
        );
        longs(&mut reloc, &[entry, 0]);
        words(&mut reloc, &[3]);
        payload.extend(r.data);
        align(&mut payload);
    }
    section.extend(payload);
    let offset = 60 + section.len() as u32;
    let mut b = vec![];
    words(&mut b, &[0x8664, 1]);
    longs(&mut b, &[0, offset + reloc.len() as u32, 1, 0]);
    b.extend(b".rsrc\0\0\0");
    longs(
        &mut b,
        &[
            0,
            0,
            section.len() as u32,
            60,
            offset,
            0,
            leaves.len() as u32,
            0x40300040,
        ],
    );
    b.extend(section);
    b.extend(reloc);
    b.extend(b".rsrc\0\0\0");
    longs(&mut b, &[0, 1]);
    words(&mut b, &[3]);
    longs(&mut b, &[4]);
    b
}
pub fn build(api: &codec::Codec, v: &str) -> Result<()> {
    let mut tree = vec![
        Resource::new(5, 101, rename()),
        Resource::new(16, 1, version_info(v)),
    ];
    for n in 1..=3 {
        tree.push(Resource::new(5, 101 + n, gallery(n as u16, 4)));
        tree.push(Resource::new(5, 104 + n, gallery(1, n as u16)));
    }
    let ico = icons(api, &mut tree)?;
    let file = "art_source/icon/mknkDesktopCats.ico";
    ensure!(
        json_file("tests/approved-v1.15.0.json")?[file] == sha(&ico),
        "icon encoding changed"
    );
    write(file, ico)?;
    write("build/version_resource.o", coff(tree))?;
    write("../VERSION.txt", format!("{v}\n"))
}
