//! Construct a reproducible ZIP from explicit inputs. Never recurse into a
//! user's checkout or include local cat profiles, temporary files, or old ZIPs.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::PathBuf,
};
use tempfile::NamedTempFile;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

const FILES: &str = include_str!("release-files.txt");
const MANIFEST: &str = "SHA256SUMS.txt";
const README: &str = "README.md";
const GUIDE: &str = "はじめに.txt";
const PROMPT: &str = "猫の着せ替え/全動作/AIに渡す文.txt";
const EXE: &str = "mknkDesktopCats.exe";
// This separate application ships unchanged, including its own checksum.
const COMPANION: &str = "mknkKotaroChako_1.0.0/mknkKotaroChako.exe";
const COMPANION_LIST: &str = "mknkKotaroChako_1.0.0/SHA256SUMS.txt";
const COMPANION_SHA256: &str = "c3d638e1fcf809bee6c82eb2f663cd83aecda397a86e5f68638d480440089986";

/// The PNG templates ship with the release, but the preview command must
/// never overwrite a template that someone may have edited locally.
fn copies() -> BTreeMap<String, String> {
    let mut pairs = BTreeMap::new();
    for file in [
        "asset-report.json",
        "rest-import.json",
        "reference-import.json",
    ] {
        pairs.insert(format!("preview/{file}"), file.to_owned());
    }
    for (name, label) in assets::CATS
        .into_iter()
        .zip(["ゆりちゃん", "オニャンコポン"])
    {
        pairs.insert(
            format!("preview/{name}_walk8.png"),
            format!("{name}_walk8.png"),
        );
        pairs.insert(
            format!("猫の着せ替え/全動作/{label}.png"),
            format!("{name}_all.png"),
        );
        for i in 1..=8 {
            let file = format!("{name}_walk_{i:02}.png");
            pairs.insert(
                format!("preview/walk_frames/{file}"),
                format!("walk/{file}"),
            );
        }
        for action in assets::REST {
            let file = format!("{name}_{action}.png");
            pairs.insert(
                format!("preview/rest_frames/{file}"),
                format!("rest/{file}"),
            );
        }
    }
    pairs
}

// The preview also uses the run atlases and the embedded sprite bundle.
// Always hash the same set for validation, preview and packaging.
type Assets = BTreeMap<String, String>;
fn asset_hash(name: &str, data: &[u8]) -> Result<String> {
    if name.ends_with(".json") {
        return Ok(sha(std::str::from_utf8(data)?.replace("\r\n", "\n")));
    }
    Ok(sha(data))
}
fn verify_copy(name: &str, data: &[u8], expected: &str) -> Result<()> {
    ensure!(asset_hash(name, data)? == expected, "stale copy of {name}");
    Ok(())
}
fn generated(root: &Path) -> Result<Assets> {
    let dir = root.join("source").join(assets::ASSETS);
    let mut names: BTreeSet<_> = copies().into_values().collect();
    names.extend(assets::CATS.map(|cat| format!("{cat}_run_cycle.png")));
    names.insert("sprites.rle".to_owned());
    names
        .into_iter()
        .map(|name| {
            let digest = asset_hash(&name, &read(dir.join(&name))?)?;
            Ok((name, digest))
        })
        .collect()
}
fn stamp(hashes: &Assets) -> Result<String> {
    Ok(sha(serde_json::to_vec(hashes)?))
}
pub fn asset_stamp(root: &Path) -> Result<String> {
    stamp(&generated(root)?)
}

// The version alone cannot distinguish two builds from the same checkout.
// Keep generated reports out of their own fingerprints. The package step
// hashes the bytes it actually placed in the ZIP, not a second disk read.
const REFERENCE: &str = "source/build/reference-validation.json";
const REPORT: &str = "source/tests/validation-report.json";
const PREVIEW_RECORD: &str = "source/build/preview-validation.json";
const VIEWER: &str = "preview/walk-check.html";
const VIDEO: &str = "preview/walk-preview.mp4";
const COMPILED: &str = "build/compiled.json";

fn release_file(root: &Path, name: &str) -> Result<Vec<u8>> {
    ensure!(
        !name.is_empty()
            && name != MANIFEST
            && name
                .split('/')
                .all(|s| !matches!(s, "" | "." | "..") && !s.contains(['\\', ':'])),
        "unsafe release path {name}"
    );
    let path = root.join(name);
    ensure!(
        path.is_file() && path.canonicalize()? == path,
        "expected a regular file at {name}"
    );
    read(path)
}

fn input(name: &str) -> bool {
    name.starts_with("source/") && !name.ends_with(".md") && name != REPORT
}
fn fingerprint(entries: &BTreeMap<&str, String>) -> String {
    let mut hash = Sha256::new();
    for (path, digest) in entries.iter().filter(|(p, _)| input(p)) {
        hash.update(path.as_bytes());
        hash.update([0]);
        hash.update(digest.as_bytes());
    }
    format!("{:x}", hash.finalize())
}
pub fn inputs(root: &Path, include_tests: bool) -> Result<String> {
    let root = root.canonicalize()?;
    let mut files = BTreeMap::new();
    for name in FILES.lines().filter(|p| input(p)) {
        if !include_tests
            && (name.starts_with("source/tests/")
                || name == "source/art_source/icon/mknkDesktopCats.ico")
        {
            continue;
        }
        files.insert(name, sha(release_file(&root, name)?));
    }
    Ok(fingerprint(&files))
}
pub fn record_build(before: &str) -> Result<()> {
    ensure!(
        inputs(Path::new(".."), false)? == before,
        "sources changed during build"
    );
    let exe = sha(read(Path::new("dist").join(EXE))?);
    let assets = asset_stamp(Path::new(".."))?;
    write(
        COMPILED,
        json!({"inputs":before, "exe":exe, "assets":assets}).to_string(),
    )
}
// Keep the exact inputs used by check and preview until publication.
pub struct VerifiedBuild {
    pub exe: Vec<u8>,
    pub sources: String,
    pub assets: String,
}

impl VerifiedBuild {
    pub fn ensure_current(&self, root: &Path) -> Result<Assets> {
        ensure!(
            inputs(root, true)? == self.sources,
            "sources changed during processing"
        );
        let hashes = generated(root)?;
        ensure!(
            stamp(&hashes)? == self.assets,
            "assets changed during processing"
        );
        ensure!(
            read(root.join("source/dist").join(EXE))? == self.exe,
            "EXE changed during processing, run build again"
        );
        Ok(hashes)
    }
}

pub fn verify_build(root: &Path) -> Result<VerifiedBuild> {
    let sources = inputs(root, true)?;
    let source = root.join("source");
    let record = json_file(source.join(COMPILED)).context("run build before check or preview")?;
    let exe = read(source.join("dist").join(EXE))?;
    ensure!(
        record["inputs"] == inputs(root, false)? && record["exe"] == sha(&exe),
        "source or EXE changed since compilation, run build again"
    );
    let actual = asset_stamp(root)?;
    ensure!(
        record["assets"] == actual,
        "generated assets changed, run build again"
    );
    Ok(VerifiedBuild {
        exe,
        sources,
        assets: actual,
    })
}

fn preview_record(sources: &str, assets: &str, html: &[u8], video: &[u8]) -> String {
    json!({"inputs":sources, "assets":assets, "html":sha(html), "video":sha(video)}).to_string()
}

pub fn preview(api: &codec::Codec, v: &str) -> Result<()> {
    let root = Path::new("..");
    let build = verify_build(root)?;
    // Keep the last working HTML and video if either renderer fails.
    let staging = tempfile::tempdir_in("build")?;
    let html = staging.path().join("walk-check.html");
    let video = staging.path().join("walk-preview.mp4");
    viewer::build(api, v, &html)?;
    video::build(api, v, &video, None)?;
    let (html, video) = (read(html)?, read(video)?);
    let hashes = build.ensure_current(root)?;
    publish_preview(root, &build.sources, &hashes, &html, &video)?;
    println!("{}", root.join(VIDEO).display());
    Ok(())
}

fn publish_preview(
    root: &Path,
    sources: &str,
    hashes: &Assets,
    html: &[u8],
    video: &[u8],
) -> Result<()> {
    let built = root.join("source").join(assets::ASSETS);
    update_together(|files| {
        for (name, source) in copies() {
            if name.starts_with("preview/") {
                // Check the bytes we actually publish, even if another
                // build replaced the source since ensure_current.
                let data = read(built.join(&source))?;
                verify_copy(&name, &data, &hashes[&source])?;
                files.write(root.join(name), data)?;
            }
        }
        files.write(root.join(VIEWER), html)?;
        files.write(root.join(VIDEO), video)?;
        files.write(
            root.join(PREVIEW_RECORD),
            preview_record(sources, &stamp(hashes)?, html, video),
        )
    })
}

pub fn record_validation(root: &Path, bytes: &[u8]) -> Result<()> {
    update_together(|files| {
        files.write(root.join(REFERENCE), bytes)?;
        files.write(root.join(REPORT), bytes)
    })
}

fn validate(root: &Path, v: &str, reference: &[u8]) -> Result<Value> {
    let report: Value = serde_json::from_slice(reference)?;
    ensure!(
        report["result"] == "PASS"
            && report["version"] == v
            && report["transformedRgbaMismatches"] == 0
            && report["originalSourceBytesVerified"] == true
            && report["versionInformation"]["productVersion"] == v,
        "validation report or version mismatch"
    );
    let hash = sha(read(root.join("source/dist").join(EXE))?);
    ensure!(report["exeSha256"] == hash, "unvalidated dist executable");
    Ok(report)
}

fn release_name(v: &str) -> String {
    format!("mknkDesktopCats_v{v}_Windows_x64_RustTools")
}

fn check_download(name: &str, data: &[u8], v: &str) -> Result<()> {
    let text = std::str::from_utf8(data).with_context(|| format!("invalid UTF-8 in {name}"))?;
    let base = "https://github.com/azusanakano/mknkDesktopCats/releases/download/";
    let url = format!("{base}v{v}/{}.zip", release_name(v));
    let link = if name == README {
        text.split("](")
            .skip(1)
            .filter_map(|rest| rest.split_once(')').map(|(target, _)| target))
            .find(|target| target.starts_with(base))
    } else {
        text.lines()
            .map(str::trim)
            .find(|line| line.starts_with(base))
    };
    ensure!(
        link == Some(url.as_str()),
        "missing or stale download in {name}: expected {url}"
    );
    Ok(())
}

// Check the exact buffers handed to ZipWriter. A second read of the release
// files could validate different bytes from the ones that enter the ZIP.
fn check_entry(
    name: &str,
    data: &[u8],
    v: &str,
    reference: &[u8],
    companion_sha: &str,
) -> Result<()> {
    match name {
        README | GUIDE => check_download(name, data, v)?,
        PROMPT => {
            let text =
                std::str::from_utf8(data).with_context(|| format!("invalid UTF-8 in {name}"))?;
            ensure!(
                !text.trim_start_matches('\u{feff}').trim().is_empty() && !text.contains('\0'),
                "missing or invalid text in {name}"
            );
        }
        REPORT => ensure!(
            asset_hash(name, data)? == asset_hash(name, reference)?,
            "{REPORT} differs from check"
        ),
        "VERSION.txt" | "source/VERSION" => {
            ensure!(
                std::str::from_utf8(data)?.trim() == v,
                "version mismatch in {name}"
            );
        }
        "preview/asset-report.json" => ensure!(
            serde_json::from_slice::<Value>(data)?["version"] == v,
            "rebuild {name} for v{v}"
        ),
        VIEWER => ensure!(
            std::str::from_utf8(data)?.contains(&format!("v{v}<")),
            "rebuild {name} for v{v}"
        ),
        COMPANION_LIST => ensure!(
            std::str::from_utf8(data)?.trim_end()
                == format!("{companion_sha}  mknkKotaroChako.exe"),
            "unexpected checksum in {name}"
        ),
        _ => {}
    }
    Ok(())
}

fn check_archive(file: &Path, prefix: &str, entries: &BTreeMap<&str, String>) -> Result<()> {
    let mut zip = ZipArchive::new(fs::File::open(file)?)?;
    ensure!(zip.len() == entries.len(), "unexpected archive size");
    for (name, hash) in entries {
        let mut data = vec![];
        zip.by_name(&format!("{prefix}/{name}"))?
            .read_to_end(&mut data)?;
        ensure!(sha(data) == *hash, "ZIP checksum mismatch for {name}");
    }
    Ok(())
}

// Each replacement is atomic. Keep the old contents of just the files
// changed by this run so a later failure can undo earlier replacements.
#[derive(Default)]
struct Updates {
    originals: Vec<(PathBuf, Option<Vec<u8>>)>,
}

impl Updates {
    fn write(&mut self, path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> Result<()> {
        let path = path.as_ref();
        let old = match fs::symlink_metadata(path) {
            Ok(m) => {
                ensure!(m.is_file(), "expected regular file {}", path.display());
                Some(read(path)?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e).with_context(|| format!("inspect {}", path.display())),
        };
        if old.as_deref() != Some(bytes.as_ref()) {
            write(path, bytes)?;
            self.originals.push((path.to_owned(), old));
        }
        Ok(())
    }
}

fn update_together(update: impl FnOnce(&mut Updates) -> Result<()>) -> Result<()> {
    let mut files = Updates::default();
    let Err(mut error) = update(&mut files) else {
        return Ok(());
    };
    for (path, old) in files.originals.into_iter().rev() {
        let result = match old {
            Some(data) => write(&path, data),
            None => fs::remove_file(&path).map_err(anyhow::Error::from),
        };
        if let Err(failure) = result {
            error = error.context(format!("could not restore {}: {failure:#}", path.display()));
        }
    }
    Err(error)
}

// Resolve directory aliases even when the intended file does not exist yet.
fn destination(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    if path.try_exists()? {
        return Ok(path.canonicalize()?);
    }
    let parent = path.parent().context("missing output directory")?;
    if parent.try_exists()? {
        return Ok(parent
            .canonicalize()?
            .join(path.file_name().context("missing filename")?));
    }
    Ok(path)
}

// Install the related file first and restore it if the final move fails.
// The primary output may be a large movie or ZIP. Keep it on disk.
pub(super) fn publish_pair(
    tmp: tempfile::TempPath,
    output: &Path,
    related: &Path,
    bytes: impl AsRef<[u8]>,
) -> Result<()> {
    let a = destination(output)?;
    let b = destination(related)?;
    let same = a == b
        || cfg!(windows)
            && a.to_string_lossy().to_uppercase() == b.to_string_lossy().to_uppercase();
    ensure!(
        !same,
        "outputs must be different files: {}",
        output.display()
    );
    update_together(|files| {
        files.write(related, bytes)?;
        persist(tmp, output)
    })
}

pub fn build(root: &Path, v: &str) -> Result<PathBuf> {
    assemble(root, v, COMPANION_SHA256)
}

fn assemble(root: &Path, v: &str, companion_sha: &str) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    let prefix = release_name(v);
    let output = root.join(format!("{prefix}.zip"));
    let reference = read(root.join(REFERENCE)).context("run check before package")?;
    let report = validate(&root, v, &reference)?;
    let preview = json_file(root.join(PREVIEW_RECORD)).context("run preview before package")?;
    let hashes = generated(&root)?;
    let assets = stamp(&hashes)?;
    ensure!(
        report["generatedAssetsSha256"] == assets,
        "generated assets changed since check"
    );
    ensure!(
        preview["assets"] == assets,
        "generated assets changed since preview"
    );
    let mut tmp = NamedTempFile::new_in(&root)?;
    let mut zip = ZipWriter::new(tmp.as_file_mut());
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(6));
    let mut entries = BTreeMap::new();
    let mut copies = copies();
    for name in FILES.lines() {
        let data = release_file(&root, name)?;
        check_entry(name, &data, v, &reference, companion_sha)?;
        if let Some(built) = copies.remove(name) {
            verify_copy(name, &data, &hashes[&built])?;
        }
        ensure!(
            entries.insert(name, sha(&data)).is_none(),
            "duplicate {name}"
        );
        zip.start_file(format!("{prefix}/{name}"), options)?;
        zip.write_all(&data)?;
    }
    ensure!(copies.is_empty(), "missing copies {copies:?}");
    ensure!(
        entries.get(EXE).map(String::as_str) == report["exeSha256"].as_str(),
        "release executable differs from validated build"
    );
    ensure!(
        entries.get(COMPANION).map(String::as_str) == Some(companion_sha),
        "unexpected {COMPANION}"
    );
    for required in [
        REPORT,
        README,
        GUIDE,
        "VERSION.txt",
        "source/VERSION",
        COMPANION_LIST,
        PROMPT,
    ] {
        ensure!(entries.contains_key(required), "missing {required}");
    }
    let sources = fingerprint(&entries);
    ensure!(
        report["sourceSha256"] == sources,
        "sources changed since check"
    );
    ensure!(
        preview["inputs"] == sources,
        "sources changed since preview"
    );
    for (name, key) in [(VIEWER, "html"), (VIDEO, "video")] {
        ensure!(
            entries.get(name).is_some_and(|hash| preview[key] == *hash),
            "stale {name}, run preview"
        );
    }
    let manifest: String = entries
        .iter()
        .map(|(name, digest)| format!("{digest}  {name}\n"))
        .collect();
    zip.start_file(format!("{prefix}/{MANIFEST}"), options)?;
    zip.write_all(manifest.as_bytes())?;
    zip.finish()?;
    entries.insert(MANIFEST, sha(&manifest));
    check_archive(tmp.path(), &prefix, &entries)?;
    publish_pair(
        tmp.into_temp_path(),
        &output,
        &root.join(MANIFEST),
        &manifest,
    )?;
    println!(
        "{} files verified, SHA-256 {}  {}",
        entries.len(),
        sha(read(&output)?),
        output.display()
    );
    Ok(output)
}

#[cfg(test)]
#[path = "../tests/package.rs"]
mod tests;
