//! Runs the real program, on saved cache files.

use serde_json::Value;
use skimview_core::cache::{Cache, LIMIT};
use skimview_core::model::Model;
use skimview_core::{load, stl};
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
fn json_has_units_a_schema_and_the_hash_of_the_file() {
    let file = fixture("nested_assembly_colors");
    let ask = |more: &[&str]| -> Value {
        let out = run(&[&["inspect", file.to_str().unwrap(), "--json"], more].concat());
        assert!(out.status.success(), "{}", text(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let json = ask(&[]);
    assert_eq!((json["schema"].as_u64(), json["units"].as_str(), json["bodies"].as_u64()), (Some(3), Some("mm"), Some(6)));
    assert_eq!(json["hash"], load::hash(&file).unwrap());
    let json = ask(&["--expand", "bodies", "--limit", "2", "--from", "3"]);
    assert_eq!((json["list"][1]["id"].as_str(), json["list"].as_array().unwrap().len()), (Some("b4"), 2));
    assert_eq!(json["omitted"], serde_json::json!({"count": 4, "next_from": 5}));
}

#[test]
fn a_summary_for_people() {
    let out = run(&["inspect", fixture("block").to_str().unwrap()]);
    assert!(text(&out.stdout).contains("10 x 20 x 30 mm"), "{}", text(&out.stdout));
    assert_eq!(text(&out.stderr), "");
}

#[test]
fn faces_and_sizes() {
    let (cylinder, block) = (fixture("cylinder"), fixture("block"));
    let (cylinder, block) = (cylinder.to_str().unwrap(), block.to_str().unwrap());
    let out = text(&run(&["find", cylinder, "--type", "cylinder"]).stdout);
    assert!(out.contains("count             1\n") && out.contains("  radius 5 mm"), "{out}");
    let id = out.split_whitespace().find(|word| word.starts_with("b1.f")).unwrap();
    let out = text(&run(&["measure", cylinder, id]).stdout);
    assert!(out.starts_with(&format!("area              628.318531 mm²\naxis              0, 0, -1\naxis point        0, 0, 0 mm\nbasis             exact\ndiameter          10 mm\nitems             {id}\nradius            5 mm\nthickness\n  basis             sampled\n  max               9.9")), "{out}");
    let json: Value = serde_json::from_slice(&run(&["measure", cylinder, id, "--json"]).stdout).unwrap();
    assert_eq!((json["diameter"].as_f64(), json["units"].as_str(), json["basis"].as_str()), (Some(10.), Some("mm"), Some("exact")));
    // A minus sign in front must not be taken for an option.
    let out = run(&["measure", block, "-3,0,0", "0,-4,0", "--json"]);
    let json: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", text(&out.stderr)));
    assert_eq!(json["distance"].as_f64(), Some(5.));
}

#[test]
fn failures_say_what_is_wrong_and_exit_with_1() {
    let block = fixture("block");
    let block = block.to_str().unwrap();
    let cases = [
        (vec!["inspect", "no such file.skim"], "cannot open no such file.skim"),
        (vec!["render", block, "-o", "no/such/folder/a.png"], "there is no folder"),
        (vec!["render", block, "-o", ".", "--size", "16x16"], "ends in .png"),
        (vec!["render", block, "-o", block], "ends in .png"), // it would replace the model
        (vec!["measure", block, "b1.f1", "b1.f7"], "No b1.f7. Body b1 has f1 to f6."),
        (vec!["find", block, "--body", "b2"], "No body b2. This file has only b1."),
        (vec!["inspect", block, "--expand", "bodies", "--from", "2"], "There are only 1"),
        (vec!["render", block, "-o", "never-written.png", "--size", "9000x16"], "from 16 to 8192"),
        (vec!["render", block, "-o", "never-written.png", "--hide", "b2"], "No body b2. This file has only b1."),
    ];
    std::thread::scope(|all| {
        for (args, message) in cases {
            all.spawn(move || {
                let out = run(&args);
                assert_eq!(out.status.code(), Some(1), "{args:?}");
                assert!(text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
                assert!(out.stdout.is_empty());
            });
        }
    });
    assert!(!PathBuf::from("never-written.png").exists());
}

/// That it opens a window and returns at once is in tools/network_check.py, with the real app.
#[test]
fn only_a_file_that_is_there_is_opened_and_only_with_the_app() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("open {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let alone = folder.join("skimview.exe");
    std::fs::hard_link(env!("CARGO_BIN_EXE_skimview"), &alone).unwrap();
    for (file, message) in [(folder.join("none.step"), "cannot open "), (fixture("block"), "skimviewer.exe is not beside this program")] {
        let out = Command::new(&alone).arg("open").args([fixture("block"), file]).output().unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0));
        assert!(text(&out.stderr).contains(message), "{}", text(&out.stderr));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_check_has_an_exit_code_for_each_result() {
    let block = fixture("block");
    let block = block.to_str().unwrap();
    for (args, code, part) in [
        (vec!["b1", "--value", "x_size", "--max", "10"], 0, "result            pass"),
        (vec!["b1", "--value", "x_size", "--min", "10.5", "--max", "11"], 3, "min               10.5 mm"),
        // Next to a saved model there is no STEP file whose volume could be worked out.
        (vec!["--value", "volume", "--min", "1"], 4, "result            not verified"),
    ] {
        let out = run(&[&["check", block], &args[..]].concat());
        assert!(out.status.code() == Some(code) && text(&out.stdout).contains(part), "{args:?}: {} {}", text(&out.stdout), text(&out.stderr));
    }
    for (args, message) in [(vec!["b1", "--value", "diameter", "--max", "1"], "b1 has no diameter. It has x_size"), (vec!["b1", "--value", "x_size"], "Give min, max or both")] {
        let out = run(&[&["check", block], &args[..]].concat());
        assert!(out.status.code() == Some(1) && text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
    }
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
    let out = run(&["inspect", file]);
    assert_eq!(text(&out.stderr), "warning: 4 open edges\n");
    for part in ["STL, text", "3 x 4 x 5 file units", "not stated in the file", "triangles         4"] {
        assert!(text(&out.stdout).contains(part), "no {part} in {}", text(&out.stdout));
    }
    assert!(text(&run(&["inspect", file, "--units", "in"]).stdout).contains("76.2 x 101.6 x 127 mm"));
    // It has no volume, and so no center of mass that would say where it is.
    assert!(text(&run(&["measure", file, "b1"]).stdout).contains("middle            1.5, 2, 2.5 file units"));
    let out = run(&["measure", file, "0,0,0", "3,4,0"]);
    assert!(text(&out.stdout).contains("distance          5 file units"), "{}", text(&out.stdout));
    let block = fixture("block");
    for (args, message) in [(vec!["find", file], "has triangles but no faces"), (vec!["inspect", block.to_str().unwrap(), "--units", "mm"], "STEP file says")] {
        let out = run(&args);
        assert!(out.status.code() == Some(1) && text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
    }
    assert_eq!(run(&["inspect", file, "--units", "ft"]).status.code(), Some(2));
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
    let read: Value = serde_json::from_slice(&run(&["inspect", target, "--units", "mm", "--json"]).stdout).unwrap();
    assert!(facts["triangles"].as_u64().unwrap() > 0 && facts["triangles"] == read["mesh"]["triangles"], "{facts}");
    assert_eq!(read["mesh"]["closed"], true);
    let body: Value = serde_json::from_slice(&run(&["measure", target, "b1", "--json"]).stdout).unwrap();
    assert!(body["center_of_mass"].is_array() && body["middle"].is_null(), "one place is enough: {body}");
    for (args, message) in [(vec!["export", target, "-o", target], "that is the file to export"), (vec!["export", target, "-o", "a.step"], "ends in .stl"), (vec!["export", target, "-o", "never.stl", "--quality", "coarse"], "Only a STEP file"), (vec!["export", target, "-o", "never.stl", "--body", "b2"], "No body b2")] {
        let out = run(&args);
        assert!(out.status.code() == Some(1) && text(&out.stderr).contains(message), "{args:?}: {}", text(&out.stderr));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// A group of the assembly is hidden, and with it the three bodies below. The other group has the same parts.
#[test]
fn what_the_file_hides_is_not_exported() {
    let folder = std::env::temp_dir().join(format!("skimview hidden {}", std::process::id()));
    let cache = Cache::new(folder.clone(), LIMIT);
    let mut model = load::open(&fixture("nested_assembly_colors"), false, &mut |_| true).unwrap();
    let hide = |model: &mut Model, name: &str| model.structure.nodes.iter_mut().find(|n| n.name == name).unwrap().hidden = true;
    let export = |name: &str, more: &[&str]| {
        let (file, target) = (folder.join(name).with_extension("skim"), folder.join(name).with_extension("stl"));
        let out = run(&[&["export", file.to_str().unwrap(), "-o", target.to_str().unwrap()], more].concat());
        let triangles = std::fs::read(&target).ok().map(|bytes| stl::read(&bytes).unwrap().corners.len() / 3);
        let _ = std::fs::remove_file(target);
        (out, triangles)
    };
    cache.store("all", &model).unwrap();
    let (out, all) = export("all", &["--json"]);
    assert!(!text(&out.stdout).contains("hidden_in_file"), "{}", text(&out.stdout));
    let plate = export("all", &["--body", "b1"]).1;

    hide(&mut model, "straight");
    cache.store("one", &model).unwrap();
    let (out, half) = export("one", &["--json"]);
    let facts: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((facts["hidden_in_file"].as_str(), facts["triangles"].as_u64()), (Some("b1-b3"), half.map(|n| n as u64)));
    assert_eq!(half.map(|n| n * 2), all);
    assert_eq!(text(&export("one", &[]).0.stderr), "note: hidden in the file, and left out: b1-b3. Export one with --body\n");
    let (out, hidden) = export("one", &["--body", "b1"]);
    assert_eq!((hidden, text(&out.stderr).as_str()), (plate, ""), "whoever names it wants it");

    hide(&mut model, "rotated 90");
    cache.store("none", &model).unwrap();
    let (out, nothing) = export("none", &[]);
    assert_eq!((out.status.code(), nothing), (Some(1), None));
    assert!(text(&out.stderr).contains("The file itself hides them all. Use --body"), "{}", text(&out.stderr));
    assert_eq!(export("none", &["--body", "b1"]).1, plate);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Each command says only what is true for it.
#[test]
fn a_picture_leaves_out_what_the_file_hides_and_an_inspection_does_not() {
    let folder = std::env::temp_dir().join(format!("skimview hidden, seen {}", std::process::id()));
    let mut model = load::open(&fixture("nested_assembly_colors"), false, &mut |_| true).unwrap();
    model.structure.nodes.iter_mut().find(|n| n.name == "straight").unwrap().hidden = true;
    Cache::new(folder.clone(), LIMIT).store("one", &model).unwrap();
    let file = folder.join("one.skim");
    let out = run(&["inspect", file.to_str().unwrap()]);
    assert!(text(&out.stderr).is_empty() && text(&out.stdout).contains("3 of them, but they are counted here"), "{}", text(&out.stderr));
    let picture = folder.join("one.png");
    let render = |more: &[&str]| text(&run(&[&["render", file.to_str().unwrap(), "-o", picture.to_str().unwrap(), "--size", "16x16"], more].concat()).stderr);
    assert_eq!(render(&[]), "note: hidden in the file, and left out: b1-b3. Show them with --isolate\n");
    assert_eq!(render(&["--isolate", "b1"]), "");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn wrong_usage_exits_with_2() {
    assert_eq!(run(&["nonsense"]).status.code(), Some(2)); // more of them in main.rs, without starting a process for each
}

/// Whoever started us may not listen, as with `2>&-`. The exit code is all that a script then has.
#[test]
fn nobody_has_to_read_the_messages() {
    let path = pyramid("closed");
    for (args, code) in [(vec!["inspect", "no such file.skim"], 1), (vec!["check", path.to_str().unwrap(), "--value", "bodies", "--min", "2"], 3)] {
        let (read, write) = std::io::pipe().unwrap();
        drop(read);
        let out = Command::new(env!("CARGO_BIN_EXE_skimview")).args(&args).env("SKIMVIEW_SOFTWARE", "1").stderr(write).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}");
    }
    std::fs::remove_file(path).unwrap();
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
    assert_eq!((json["visible"].as_str(), json["camera"][0].as_f64()), (Some("b1"), Some(330.)));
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
    assert_eq!(json["section"], serde_json::json!({"normal": [0, 0, 1], "offset": -22, "cut": "b1"}));
    *args.last_mut().unwrap() = "0,0,1,-30";
    let out = run(&args);
    assert!(out.status.code() == Some(1) && text(&out.stderr).contains("from -30 to 30 mm"), "{}", text(&out.stderr));
    assert!(!path.exists());
}
