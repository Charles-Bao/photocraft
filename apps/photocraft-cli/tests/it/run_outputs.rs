//! #27731: one `run` writes several files, every `--out` in the format of its extension and a small `--preview`,
//! and writes all of them or none.

use std::path::{Path, PathBuf};
use std::process::Command;

use photocraft_codecs::{ChannelLayout, Format, Image, decode, encode};

fn bin() -> Command {
    crate::command()
}

/// Runs `cmd`, which must succeed, and returns what it wrote to standard error.
fn ok(cmd: &mut Command) -> String {
    let o = cmd.output().unwrap();
    let stderr = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(o.status.success(), "exit {:?}\nstdout: {}\nstderr: {stderr}", o.status, String::from_utf8_lossy(&o.stdout));
    stderr
}

/// A folder holding `in.png`: 48 × 32 with a different colour in every pixel, so that a JPEG of it depends on its
/// quality. A file that is opened carries no dates, so two runs on it write the same bytes.
fn folder() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let pixels: Vec<u8> = (0..48 * 32u32).flat_map(|i| [(i * 7) as u8, (i * 13) as u8, (i / 3) as u8, 255]).collect();
    let image = Image::from_u8(48, 32, ChannelLayout::Rgba, pixels).unwrap();
    std::fs::write(dir.path().join("in.png"), encode(&image, Format::Png, &Default::default()).unwrap()).unwrap();
    dir
}

/// Done-when 1: each file of a run with several outputs is the file a run with that output alone writes, a layered
/// one and flat ones alike, and a format option reaches the outputs whose format has it. A warning names the file
/// it is about.
#[test]
fn several_outs_are_the_files_that_a_run_for_each_writes() {
    let dir = folder();
    let dir = dir.path();
    for sub in ["all", "each", "plain"] {
        std::fs::create_dir(dir.join(sub)).unwrap();
    }
    let run = |outs: &[PathBuf], extra: &[&str]| {
        let mut cmd = bin();
        cmd.current_dir(dir).args(["run", "in.png", "--cmd", "layer.new.layer", "--cmd", "filter.render.clouds", "--params", r#"{"seed":3}"#]);
        for out in outs {
            cmd.arg("--out").arg(out);
        }
        ok(cmd.args(extra))
    };
    let read = |sub: &str, name: &str| std::fs::read(dir.join(sub).join(name)).unwrap();
    let names = ["a.pcraft", "a.png", "a.jpg"];
    let warned = run(&names.map(|name| Path::new("all").join(name)), &["--quality", "40", "--preview", "all/look.png"]);
    for name in names {
        run(&[Path::new("each").join(name)], &["--quality", "40"]);
        assert!(read("all", name) == read("each", name), "{name} is not the file a run of its own writes");
        // Both flat files lose the layers and say so, each for itself; the document keeps them.
        let flattened = format!("warning: --out {}: 2 layer(s) flattened", Path::new("all").join(name).display());
        assert_eq!(warned.contains(&flattened), name != "a.pcraft", "{name}: {warned}");
    }
    // The quality reached the JPEG among the outputs: without it the JPEG is another file.
    run(&[Path::new("plain").join("a.jpg")], &[]);
    assert!(read("all", "a.jpg") != read("plain", "a.jpg"), "--quality made no difference to this picture");
    assert!(dir.join("all/look.png").is_file(), "the preview is written beside the outputs");
}

/// Done-when 2 and 3: an output that is refused, before the run starts or when the outputs are encoded, leaves
/// every file as it was, and the error names it.
#[test]
fn one_refused_output_leaves_every_file_unwritten_and_is_named() {
    let dir = folder();
    let dir = dir.path();
    let input = std::fs::read(dir.join("in.png")).unwrap();
    for (flags, code, named) in [
        // An input file, as a later output and under another spelling.
        (&["--out", "new.png", "--out", "./in.png"][..], 1, "in.png is the input file"),
        // A format that cannot be written: found when the outputs are encoded, after the commands ran and the
        // preview was drawn.
        (&["--out", "new.png", "--out", "bad.xcf", "--preview", "look.png"], 1, "--out bad.xcf: "),
        // One file as two outputs, before it exists.
        (&["--out", "new.png", "--out", "./new.png"], 1, "new.png is named as an output more than once"),
        (&["--out", "new.png", "--preview", "new.png"], 1, "new.png is named as an output more than once"),
        // The preview is never an input file, and is always a PNG.
        (&["--out", "new.png", "--preview", "in.png", "--in-place"], 1, "--preview in.png is an input file"),
        (&["--out", "new.png", "--preview", "look.jpg"], 2, "--preview"),
        // One format cannot name several files.
        (&["--out", "new.png", "--out", "new.jpg", "--format", "png"], 2, "--format"),
    ] {
        let o = bin().current_dir(dir).args(["run", "in.png", "--cmd", "image.adjustments.invert"]).args(flags).output().unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert_eq!(o.status.code(), Some(code), "{flags:?}: {err}");
        assert!(err.contains(named), "{flags:?}: {err}");
        let files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(files, ["in.png"], "{flags:?} wrote a file");
        assert!(std::fs::read(dir.join("in.png")).unwrap() == input, "{flags:?} changed the input file");
    }
}

/// The preview is a PNG of the result: reduced so that its longest side is 1,200 px, or as large as a result that
/// is smaller. It needs no `--out`.
#[test]
fn the_preview_is_the_result_with_its_longest_side_limited() {
    let dir = tempfile::tempdir().unwrap();
    for ((width, height), expected) in [((3000, 1000), (1200, 400)), ((90, 60), (90, 60))] {
        let new = format!(r#"{{"width":{width},"height":{height},"background":"white"}}"#);
        ok(bin().current_dir(dir.path()).args(["run", "--new", &new, "--cmd", "image.adjustments.invert", "--preview", "look.png"]));
        let look = decode(&std::fs::read(dir.path().join("look.png")).unwrap()).unwrap();
        assert_eq!(look.dimensions(), expected, "the preview of {width} × {height}");
        // The white document was inverted before the preview was drawn.
        assert_eq!(look.to_rgba8()[..4], [0, 0, 0, 255], "the preview of {width} × {height}");
    }
}
