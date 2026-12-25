//! Build-time dependencies stay out of the freestanding Windows executable.
#![recursion_limit = "256"]
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{env, fs, io::Write, path::Path, process::Command};

fn sha(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn read(p: impl AsRef<Path>) -> Result<Vec<u8>> {
    fs::read(p.as_ref()).with_context(|| format!("read {}", p.as_ref().display()))
}
fn json_file(p: impl AsRef<Path>) -> Result<Value> {
    Ok(serde_json::from_slice(&read(p)?)?)
}
fn write(p: impl AsRef<Path>, data: impl AsRef<[u8]>) -> Result<()> {
    let p = p.as_ref();
    let dir = p.parent().context("missing parent")?;
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data.as_ref())?;
    let (_file, path) = tmp.into_parts();
    persist(path, p)
}

// A build can wait a little longer than the UI thread. Retry only the
// final replacement, keeping the already written (or encoded) file.
fn persist(tmp: tempfile::TempPath, output: &Path) -> Result<()> {
    persist_with(tmp, output, std::thread::sleep)
}

fn persist_with(
    mut tmp: tempfile::TempPath,
    output: &Path,
    mut wait: impl FnMut(std::time::Duration),
) -> Result<()> {
    let mut delays = [10, 50, 200].into_iter();
    while let Err(failed) = tmp.persist(output) {
        if cfg!(windows)
            && matches!(failed.error.raw_os_error(), Some(5 | 32))
            && let Some(ms) = delays.next()
        {
            tmp = failed.path;
            wait(std::time::Duration::from_millis(ms));
        } else {
            return Err(failed.error).with_context(|| format!("replace {}", output.display()));
        }
    }
    Ok(())
}
fn version() -> Result<String> {
    let v = fs::read_to_string("VERSION")?.trim().to_string();
    let parts: Vec<_> = v.split('.').collect();
    ensure!(
        parts.len() == 3
            && parts
                .iter()
                .all(|s| s.parse::<u16>().is_ok_and(|n| n.to_string() == *s)),
        "invalid VERSION {v}"
    );
    Ok(v)
}
fn run(c: &mut Command) -> Result<()> {
    let status = c.status().with_context(|| format!("run {c:?}"))?;
    ensure!(status.success(), "{c:?} exited with {status}");
    Ok(())
}

mod assets;
// Viewer uses the same action table and frame choices, without the desktop timer.
#[allow(dead_code)]
#[path = "../src/rust/behavior.rs"]
mod behavior;
mod codec;
#[path = "../src/rust/gesture.rs"]
mod gesture;
#[path = "../tests/images.rs"]
mod images;
mod package;
#[path = "../tests/pe.rs"]
mod pe;
#[path = "../tests/reference.rs"]
mod reference;
mod resources;
#[path = "../src/rust/sprites.rs"]
mod sprites;
#[path = "../tests/traces.rs"]
mod traces;
mod video;
mod viewer;
mod windows;

fn check(v: &str) -> Result<()> {
    let root = Path::new("..");
    let build = package::verify_build(root)?;
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let tests = |args: &[&str]| {
        run(Command::new(&cargo)
            .args(["test", "--locked", "--release"])
            .args(args))
    };
    tests(&["--lib"])?;
    if cfg!(windows) {
        tests(&["--lib", "--features", "native", "--", "native::"])?;
        tests(&[
            "--lib",
            "--features",
            "native",
            "--",
            "update::tests::native_",
        ])?;
    }
    tests(&["--bin", "cats-tools", "--", "package::", "pe::"])?;
    let api = codec::Codec::open()?;
    let blob = read("build/assets/sprites.rle")?;
    let info = pe::check(&api, &build.exe, v, &blob)?;
    let mut report = images::check(&api, v, &blob)?;
    report["generatedAssetsSha256"] = json!(build.assets);
    report["sourceSha256"] = json!(build.sources);
    report["result"] = json!("PASS");
    report["version"] = json!(v);
    report["exeBytes"] = json!(build.exe.len());
    report["exeSha256"] = json!(sha(&build.exe));
    report["versionInformation"] = info;
    report["windowsNativeApiTested"] = json!(cfg!(windows));
    report["preservedFromV190"] = json!({
        "result": "PASS",
        "runtime": "Rust",
        "desktopTraceV1140": traces::DESKTOP,
        "desktopStatesChecked": traces::STATES,
        "compatibilityTracesV1126": {
            "gait": traces::GAIT,
            "behavior": traces::BEHAVIOR,
            "gestures": traces::GESTURES
        },
        "restPngFilesByteIdentical": 12,
        "allRestRgbaAndImportParametersUnchanged": true,
        "ordinaryWalkClockUnchanged": true,
        "ordinaryYuriWalkMovementUnchanged": true,
        "legacySettingsKeysAndPathUnchanged": true,
        "jumpTrajectoryUnchanged": true
    });
    let mut bytes = serde_json::to_vec_pretty(&report)?;
    bytes.push(b'\n');
    build.ensure_current(root)?;
    package::record_validation(root, &bytes)?;
    println!("mknkDesktopCats v{v} PASS {}", report["exeSha256"]);
    Ok(())
}

// A shared Cargo target directory can reuse a tool compiled in a different
// checkout. Its embedded inputs belong to that checkout, even after chdir.
fn check_source_dir(compiled: &Path, selected: &Path) -> Result<()> {
    if compiled == selected {
        return Ok(());
    }
    let same = matches!(
        (compiled.canonicalize(), selected.canonicalize()),
        (Ok(a), Ok(b)) if a == b
    );
    ensure!(
        same,
        "cats-tools was built for {} but Cargo selected {}. Use a separate CARGO_TARGET_DIR for each checkout.",
        compiled.display(),
        selected.display()
    );
    Ok(())
}

fn main() -> Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(selected) = env::var_os("CARGO_MANIFEST_DIR") {
        check_source_dir(source, Path::new(&selected))?;
    }
    env::set_current_dir(source)?;
    let v = version()?;
    let args: Vec<_> = env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["build"] => {
            let before = package::inputs(Path::new(".."), false)?;
            let api = codec::Codec::open()?;
            assets::build(&api, Path::new(assets::ASSETS), &v)?;
            resources::build(&api, &v)?;
            windows::build(&v)?;
            package::record_build(&before)
        }
        ["check"] => check(&v),
        ["preview"] => package::preview(&codec::Codec::open()?, &v),
        ["viewer"] => viewer::build(
            &codec::Codec::open()?,
            &v,
            Path::new("../preview/walk-check.html"),
        ),
        ["video", options @ ..] => {
            let mut output = Path::new("../preview/walk-preview.mp4");
            let mut sample = None;
            for pair in options.chunks(2) {
                match pair {
                    ["--output", path] => output = Path::new(path),
                    ["--sample", path] => sample = Some(Path::new(path)),
                    _ => anyhow::bail!(
                        "usage: cats-tools video [--output file.mp4] [--sample file.png]"
                    ),
                }
            }
            video::build(&codec::Codec::open()?, &v, output, sample)?;
            println!("{}", output.display());
            Ok(())
        }
        ["package"] => package::build(Path::new(".."), &v).map(|_| ()),
        _ => anyhow::bail!("usage: cats-tools build | check | preview | viewer | video | package"),
    }
}
