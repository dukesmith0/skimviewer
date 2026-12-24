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
fn faces_and_sizes() {
    let (cylinder, block) = (fixture("cylinder"), fixture("block"));
    let (cylinder, block) = (cylinder.to_str().unwrap(), block.to_str().unwrap());
    let out = text(&run(&["faces", cylinder, "--type", "cylinder"]).stdout);
    assert!(out.starts_with("b1.f") && out.contains("  radius 5 mm") && out.trim_end().ends_with("1 faces"), "{out}");
    let id = out.split_whitespace().next().unwrap();
    assert_eq!(text(&run(&["measure", cylinder, id]).stdout), "area            628.318531 mm²\nradius          5 mm\ndiameter        10 mm\n");
    let json: Value = serde_json::from_slice(&run(&["measure", cylinder, id, "--json"]).stdout).unwrap();
    assert_eq!((json["values"][2]["value"].as_f64(), json["values"][2]["unit"].as_str(), json["values"][2]["basis"].as_str()), (Some(10.), Some("mm"), Some("exact")));
    // A minus sign in front must not be taken for an option.
    let out = run(&["measure", block, "-3,0,0", "0,-4,0", "--json"]);
    let json: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", text(&out.stderr)));
    assert_eq!(json["values"][0]["value"].as_f64(), Some(5.));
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
        (vec!["measure", block, "b1.f1", "b1.f7"], "No b1.f7. Body b1 has f1 to f6."),
        (vec!["faces", block, "--body", "b2"], "No body b2. This file has only b1."),
        (vec!["render", block, "-o", "never-written.png", "--hide", "b2"], "No body b2. This file has only b1."),
    ] {
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
        assert!(out.stdout.is_empty());
    }
    assert!(!PathBuf::from("never-written.png").exists());
}

/// A pyramid as text, with a base of 3 x 4 and 5 high. Its base is missing.
fn pyramid(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("skimview {name} {}.stl", std::process::id()));
    let side = |[a, b]: [&str; 2]| format!("facet normal 0 0 0\nouter loop\nvertex {a}\nvertex {b}\nvertex 1 1 5\nendloop\nendfacet\n");
    let sides = [["0 0 0", "3 0 0"], ["3 0 0", "3 4 0"], ["3 4 0", "0 4 0"], ["0 4 0", "0 0 0"]].map(side).concat();
    std::fs::write(&path, format!("solid pyramid\n{sides}endsolid\n")).unwrap();
    path
}

#[test]
fn an_stl_has_no_unit_and_no_faces() {
    let path = pyramid("cli");
    let file = path.to_str().unwrap();
    let out = run(&["info", file]);
    assert_eq!(text(&out.stderr), "warning: 4 open edges\n");
    for part in ["STL, text", "3.000 x 4.000 x 5.000 file units", "not stated in the file", "4 triangles"] {
        assert!(text(&out.stdout).contains(part), "no {part} in {}", text(&out.stdout));
    }
    assert!(text(&run(&["info", file, "--units", "in"]).stdout).contains("76.200 x 101.600 x 127.000 mm"));
    let out = run(&["measure", file, "0,0,0", "3,4,0"]);
    assert!(text(&out.stdout).starts_with("distance        5 file units"), "{}", text(&out.stdout));
    let block = fixture("block");
    for (args, message) in [(vec!["faces", file], "has triangles but no faces"), (vec!["info", block.to_str().unwrap(), "--units", "mm"], "STEP file says")] {
        let out = run(&args);
        assert!(out.status.code() == Some(1) && text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
    }
    assert_eq!(run(&["info", file, "--units", "ft"]).status.code(), Some(2));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_model_can_be_exported() {
    let folder = std::env::temp_dir().join(format!("skimview export {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let target = folder.join("one.stl");
    let (assembly, target) = (fixture("nested_assembly_colors"), target.to_str().unwrap());
    let out = run(&["export", assembly.to_str().unwrap(), "-o", target, "--body", "b2", "--json"]);
    let facts: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", text(&out.stderr)));
    let read: Value = serde_json::from_slice(&run(&["info", target, "--units", "mm", "--json"]).stdout).unwrap();
    assert!(facts["triangles"].as_u64().unwrap() > 0 && facts["triangles"] == read["bodies"][0]["triangles"], "{facts}");
    assert_eq!(read["mesh"]["closed"], true);
    for (args, message) in [(vec!["export", target, "-o", target], "that is the file to export"), (vec!["export", target, "-o", "a.step"], "ends in .stl"), (vec!["export", target, "-o", "never.stl", "--quality", "coarse"], "Only a STEP file"), (vec!["export", target, "-o", "never.stl", "--body", "b2"], "No body b2")] {
        let out = run(&args);
        assert!(out.status.code() == Some(1) && text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn wrong_usage_exits_with_2() {
    assert_eq!(run(&["nonsense"]).status.code(), Some(2)); // more of them in main.rs, without starting a process for each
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

#[test]
fn a_section_is_drawn_and_described() {
    let path = std::env::temp_dir().join(format!("skimview section {}.png", std::process::id()));
    let boxes = fixture("nested_boxes");
    let mut args = vec!["render", boxes.to_str().unwrap(), "-o", path.to_str().unwrap(), "--size", "64x64", "--json", "--section"];
    args.push("0,0,2,-22"); // the length of the direction does not matter, and the offset is in mm
    let out = run(&args);
    assert!(out.status.success(), "{}", text(&out.stderr));
    std::fs::remove_file(&path).unwrap();
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["section"], serde_json::json!({"normal": [0., 0., 1.], "offset": -22., "cut": ["b1"], "left_open": []}));
    *args.last_mut().unwrap() = "0,0,1,-30";
    let out = run(&args);
    assert!(out.status.code() == Some(1) && text(&out.stderr).contains("from -30 to 30 mm"), "{}", text(&out.stderr));
    assert!(!path.exists());
}
