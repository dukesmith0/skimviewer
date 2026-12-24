//! Runs the real program, on saved cache files.

use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures").join(name).with_extension("skim")
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_skimview")).args(args).env("SKIMVIEW_SOFTWARE", "1").output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn info_as_json_has_units_and_a_schema() {
    let out = run(&["info", fixture("nested_assembly_colors").to_str().unwrap(), "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((json["schema"].as_u64(), json["units"].as_str(), json["body_count"].as_u64()), (Some(1), Some("mm"), Some(6)));
    assert_eq!(json["bodies"][3]["id"], "b4");
}

#[test]
fn info_for_people() {
    let out = run(&["info", fixture("block").to_str().unwrap()]);
    assert!(text(&out.stdout).contains("10.000 x 20.000 x 30.000 mm"), "{}", text(&out.stdout));
    assert_eq!(text(&out.stderr), "");
}

#[test]
fn failures_say_what_is_wrong_and_exit_with_1() {
    let block = fixture("block");
    let block = block.to_str().unwrap();
    for (args, message) in [
        (vec!["info", "no such file.skim"], "cannot open no such file.skim"),
        (vec!["render", block, "-o", "no/such/folder/a.png"], "there is no folder"),
        (vec!["render", block, "-o", ".", "--size", "16x16"], "ends in .png"),
        (vec!["render", block, "-o", block], "ends in .png"), // it would replace the model
        (vec!["render", block, "-o", "never-written.png", "--hide", "b2"], "No body b2. This file has only b1."),
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
        assert!(out.stdout.is_empty());
    }
    assert!(!PathBuf::from("never-written.png").exists());
}

#[test]
fn wrong_usage_exits_with_2() {
    for args in [
        &["render", "a.step"][..],
        &["render", "a.step", "-o", "a.png", "--view", "side"],
        &["render", "a.step", "-o", "a.png", "--size", "9999999x1"],
        &["render", "a.step", "-o", "a.png", "--camera", "0,91"],
        &["render", "a.step", "-o", "a.png", "--hide", "3"],
        &["nonsense"],
    ] {
        assert_eq!(run(args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn render_writes_a_png_and_describes_it() {
    let path = std::env::temp_dir().join(format!("skimview größe {}.png", std::process::id()));
    let out = run(&["render", fixture("cylinder").to_str().unwrap(), "-o", path.to_str().unwrap(), "--size", "64x48", "--camera", "-30,20", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!((&bytes[16..20], &bytes[20..24]), (&64u32.to_be_bytes()[..], &48u32.to_be_bytes()[..]));
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((json["visible"][0].as_str(), json["camera"]["azimuth_degrees"].as_f64()), (Some("b1"), Some(330.)));
}
