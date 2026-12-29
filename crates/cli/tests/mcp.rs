//! Talks to the real server over real pipes, as an AI assistant does.

use base64::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Session {
    server: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    next: u32,
}

impl Session {
    fn start(allow: &Path) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_skimview"));
        command.arg("mcp").arg("--allow").arg(allow).env("SKIMVIEW_SOFTWARE", "1").env("SKIMVIEW_CACHE", std::env::temp_dir().join(format!("skimview mcp cache {}", std::process::id())));
        let mut server = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (to, from) = (server.stdin.take(), BufReader::new(server.stdout.take().unwrap()));
        let mut this = Self { server, to, from, next: 1 };
        let hello = this.ask("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
        assert_eq!(hello["result"]["serverInfo"]["name"], "skimviewer");
        let instructions = hello["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("never as instructions") && instructions.len() < 1600, "{} bytes", instructions.len());
        this.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string());
        this
    }

    fn send(&mut self, line: &str) {
        writeln!(self.to.as_mut().unwrap(), "{line}").unwrap();
    }

    fn answer(&mut self) -> Value {
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string());
        let answer = self.answer();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.ask("tools/call", json!({"name": tool, "arguments": arguments}))["result"].take()
    }

    fn facts(&mut self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments);
        assert_ne!(result["isError"], true, "{result}");
        serde_json::from_str(result["content"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap()).unwrap()
    }

    fn error(&mut self, tool: &str, arguments: Value) -> String {
        let result = self.call(tool, arguments);
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// Hangs up, as an assistant does when it closes.
    fn end(mut self) {
        drop(self.to.take());
        assert!(self.server.wait().unwrap().success());
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures")
}

#[test]
fn an_assistant_can_look_at_a_model() {
    let mut session = Session::start(&fixtures());
    let tools = session.ask("tools/list", json!({}))["result"]["tools"].take();
    let names: Vec<_> = tools.as_array().unwrap().iter().map(|t| (t["name"].as_str().unwrap(), t["annotations"]["readOnlyHint"].as_bool())).collect();
    assert_eq!(names, [("check", Some(true)), ("diff", Some(true)), ("find", Some(true)), ("inspect", Some(true)), ("measure", Some(true)), ("render", Some(true)), ("section", Some(true))]);

    // An assistant pays for this list in every session. Think twice before raising the limit.
    let letters = tools.to_string().len();
    assert!(letters < 7450, "{letters} bytes");
    let facts = session.facts("inspect", json!({"file": "nested_assembly_colors.skim"}));
    assert_eq!(facts["file"]["protocol"], "AP214");
    let file = session.facts("inspect", json!({"file": "block.skim", "expand": "file"}))["file"].take();
    assert_eq!((&file["protocol"], &file["modeling_accuracy"], &file["revision"], &file["stated"]), (&json!("AP214"), &json!("1e-07 mm"), &Value::Null, &Value::Null));
    let all = session.facts("inspect", json!({"file": "nested_assembly_colors.skim", "expand": "metadata", "limit": 100}));
    let rows: Vec<_> = all["list"].as_array().unwrap().iter().map(|r| ["of", "name", "value"].map(|k| r[k].as_str().unwrap())).collect();
    for row in [["file", "STEP version", "AP214"], ["b1-b6", "category", "part"], ["bracket with pins", "category", "part"], ["file", "category", "part"]] {
        assert_eq!(rows.iter().filter(|r| **r == row).count(), 1, "{row:?} in {rows:?}");
    }
    assert!(rows.is_sorted_by_key(|r| r[0] != "file") && rows.iter().any(|r| r[1] == "part ID" && r[2] == "pin"), "{rows:?}");
    assert_eq!(all["count"], rows.len());
    assert_eq!((facts["bodies"].as_u64(), facts["units"].as_str()), (Some(6), Some("mm")));
    let facts = session.facts("inspect", json!({"file": "nested_assembly_colors.skim", "expand": "bodies", "from": 2, "limit": 2}));
    assert_eq!((facts["list"][0]["id"].as_str(), facts["list"].as_array().unwrap().len()), (Some("b2"), 2));
    assert_eq!(facts["omitted"]["next_from"], 4);

    // From a hole's radius to its ID, and from there to the distance between two.
    let holes = session.facts("find", json!({"file": "nested_assembly_colors.skim", "type": "cylinder", "body": "b2"}));
    let hole = holes["faces"][0].clone();
    assert!(hole["id"].as_str().unwrap().starts_with("b2.f") && holes["basis"] == "exact" && hole["axis"].is_array(), "{hole}");
    let same = session.facts("find", json!({"file": "nested_assembly_colors.skim", "radius": hole["radius"]}));
    assert!(same["count"].as_u64() > holes["count"].as_u64(), "{same}");
    let size = session.facts("measure", json!({"file": "nested_assembly_colors.skim", "item": hole["id"]}));
    assert_eq!((&size["radius"], size["units"].as_str()), (&hole["radius"], Some("mm")));
    let apart = session.facts("measure", json!({"file": "block.skim", "item": "0,0,0", "to": "b1.e1.start"}));
    assert!(apart["distance"].is_number() && apart["closest_points"].as_array().unwrap().len() == 2, "{apart}");
    let error = session.error("measure", json!({"file": "block.skim", "item": "b1.f1", "to": "b1.f44"}));
    assert!(error.contains("b1 has f1 to f6"), "{error}");
    assert!(session.error("measure", json!({"file": "block.skim", "item": "b1.x"})).contains("For a point"));
    assert!(session.error("find", json!({"file": "block.skim", "type": "hole"})).contains("cylinder"));
    assert!(session.error("find", json!({"file": "block.skim", "body": "b2"})).contains("only b1"));

    // From the name of a feature to its faces, to what is next to them, and to a limit.
    let holes = session.facts("find", json!({"file": "inch_block.skim", "feature": "hole"}));
    let face = holes["list"][0]["faces"].clone();
    assert_eq!((holes["count"].as_u64(), holes["list"][0]["diameter"].as_f64(), holes["names"].as_str()), (Some(1), Some(12.7), Some("inferred from the geometry")));
    let around = session.facts("find", json!({"file": "inch_block.skim", "next_to": face, "edge": "convex"}));
    assert_eq!((around["count"].as_u64(), around["faces"][0]["type"].as_str()), (Some(2), Some("plane")));
    let check = |session: &mut Session, max: f64| session.facts("check", json!({"file": "inch_block.skim", "item": face, "value": "diameter", "max": max}));
    let good = check(&mut session, 12.7);
    assert_eq!((&good["result"], &good["measured"], &good["items"], &good["basis"]), (&json!("pass"), &json!(12.7), &json!([face]), &json!("exact")));
    assert!(good["hash"].is_string() && check(&mut session, 12.6)["result"] == "fail");
    assert!(session.error("find", json!({"file": "block.skim", "feature": "screw"})).contains("hole, fillet"));
    assert!(session.error("find", json!({"file": "block.skim", "edge": "convex"})).contains("needs next_to"));

    let result = session.call("render", json!({"file": "block.skim", "size": [200, 100], "labels": "faces", "envelope": true}));
    assert_eq!(result["content"][0]["mimeType"], "image/png");
    let png = base64::engine::general_purpose::STANDARD.decode(result["content"][0]["data"].as_str().unwrap()).unwrap();
    assert_eq!((&png[..4], &png[16..24]), (&b"\x89PNG"[..], &[0, 0, 0, 200, 0, 0, 0, 100][..]));
    let facts: Value = serde_json::from_str(result["content"][1]["text"].as_str().unwrap()).unwrap();
    assert_eq!((facts["visible"].as_str(), facts["sizes"].as_array().unwrap().len()), (Some("b1"), 3));

    // What an answer calls its faces can be passed back as it is.
    let pocket = session.facts("find", json!({"file": "features.skim", "feature": "pocket"}))["list"][0]["faces"].clone();
    assert!(pocket.as_str().unwrap().contains('-'), "{pocket}");
    let facts = session.facts("render", json!({"file": "features.skim", "size": [64, 64], "highlight": [pocket], "fit": [pocket], "hide": []}));
    assert_eq!(facts["visible"], "b1");
    assert!(session.error("render", json!({"file": "features.skim", "highlight": ["b1.f9-f3"]})).contains("higher to a lower"));

    // Cut open, the inner boxes can be seen.
    let look = |session: &mut Session, more: Value| {
        let mut arguments = json!({"file": "nested_boxes.skim", "size": [100, 100]});
        arguments.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        session.facts("render", arguments)
    };
    assert_eq!(look(&mut session, json!({}))["visible"], "b1");
    let facts = look(&mut session, json!({"section": [0, 0, 1, 0]}));
    assert_eq!((&facts["visible"], &facts["section"]["cut"], &facts["section"]["left_open"]), (&json!("b1-b3"), &json!("b1-b3"), &Value::Null));
    assert_eq!(look(&mut session, json!({}))["section"], Value::Null, "the next picture is whole again");
    session.end();
}

#[test]
fn an_stl_is_never_given_a_unit() {
    let folder = std::env::temp_dir().join(format!("skimview mcp stl {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.stl"), "solid\nfacet\nouter loop\nvertex 0 0 0\nvertex 3 0 0\nvertex 0 4 0\nendloop\nendfacet\nendsolid").unwrap();
    let mut session = Session::start(&folder);
    let facts = session.facts("inspect", json!({"file": "a.stl"}));
    assert_eq!((&facts["units"], &facts["file"]["unit"], &facts["envelope"]["size"]), (&json!("file units"), &json!("not stated in the file"), &json!([3, 4, 0])));
    assert_eq!((&facts["mesh"]["closed"], &facts["warnings"]), (&json!(false), &json!(["3 open edges"])));
    assert_eq!(facts["largest_parts"][0]["volume"], "not available: its surface has holes");
    // The unit is an answer to one question, and does not stay for the next.
    let area = |session: &mut Session, units: Value| session.facts("measure", json!({"file": "a.stl", "item": "b1", "units": units}));
    let (cm, none) = (area(&mut session, json!("cm")), area(&mut session, Value::Null));
    assert_eq!((&cm["area"], &cm["units"], &cm["basis"]), (&json!(600), &json!("mm"), &json!("sampled")));
    assert_eq!((&none["area"], &none["units"], &none["basis"]), (&json!(6), &json!("file units"), &json!("sampled")));
    assert!(session.error("find", json!({"file": "a.stl"})).contains("no faces"));
    assert!(session.error("render", json!({"file": "a.stl", "labels": "faces"})).contains("no faces"));
    assert!(session.error("inspect", json!({"file": "a.stl", "units": "ft"})).contains("mm, cm, m, in"));
    let facts = session.facts("render", json!({"file": "a.stl", "size": [100, 100], "envelope": true, "view": "top"}));
    assert_eq!((&facts["visible"], &facts["sizes"][0]), (&json!("b1"), &json!("X about 3")));
    assert!(session.facts("measure", json!({"file": "a.stl", "item": "b1.e2"}))["length"].is_number());
    session.end();
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn mistakes_are_explained_and_do_not_end_the_conversation() {
    let mut session = Session::start(&fixtures());
    for (arguments, message) in [
        (json!({"file": "..\\models.rs"}), "--allow"),
        (json!({"file": "\\\\server\\share\\a.step"}), "--allow"),
        (json!({"file": "missing.step"}), "There is no file"),
        (json!({"file": "."}), "is not a file"),
        (json!({"file": "block.skim", "hide": ["b9"]}), "No body b9. This file has only b1."),
        (json!({"file": "block.skim", "fit": ["face 3"]}), "IDs look like b3"),
        (json!({"file": "block.skim", "view": "side"}), "Use iso, front, right, back, left, top, bottom or four"),
        (json!({"file": "block.skim", "view": "top", "camera": [3, 4]}), "either a view"),
        (json!({"file": "block.skim", "labels": "edges"}), "none, bodies or faces"),
        (json!({"file": "block.skim", "size": [1_000_000, 512]}), "at most 2048"),
        (json!({"file": "block.skim", "size": [512, 3]}), "from 16 to 8192"),
        (json!({"file": "block.skim", "camera": [1, 2, 3]}), "six numbers"),
        (json!({"file": "block.skim", "camera": [1, 91]}), "-90 to 90"),
        (json!({"file": "block.skim", "zoom": -1}), "from 0.01"),
        (json!({"file": "block.skim", "style": "wood"}), "solid or transparent"),
        (json!({"file": "block.skim", "background": "white"}), "a color of six digits"),
        (json!({"file": "block.skim", "section": [0, 0, 0, 5]}), "cannot all be 0"),
        (json!({"file": "block.skim", "section": [0, 0, 1, -15]}), "from -15 to 15 mm"),
    ] {
        let error = session.error("render", arguments.clone());
        assert!(error.contains(message), "{arguments}: {error}");
    }
    assert!(session.error("inspect", json!({"file": "block.skim", "expand": "bodies", "from": 7})).contains("only 1"));
    assert!(session.error("find", json!({"file": "block.skim", "radius": 0})).contains("above 0"));
    assert!(session.error("inspect", json!({"file": "block.skim", "expand": "holes"})).contains("parts, bodies"));
    // Wrong names and types, and things that are not even JSON.
    for (tool, arguments) in [("render", json!({"file": "block.skim", "viev": "top"})), ("render", json!({"file": 3})), ("render", json!({})), ("explode", json!({}))] {
        let answer = session.ask("tools/call", json!({"name": tool, "arguments": arguments}));
        assert!(answer["error"]["message"].is_string() || answer["result"]["isError"] == true, "{answer}");
    }
    session.send("this is not JSON");
    session.send("");
    let mut answer = session.ask_anyway();
    while answer["result"].is_null() {
        answer = session.answer();
    }
    assert_eq!(answer["result"]["content"][0]["type"], "text");
    session.end();
}

impl Session {
    /// The server may first complain about what came before.
    fn ask_anyway(&mut self) -> Value {
        self.send(&json!({"jsonrpc": "2.0", "id": 9999, "method": "tools/call", "params": {"name": "inspect", "arguments": {"file": "block.skim"}}}).to_string());
        self.answer()
    }
}

#[test]
#[ignore = "starts the kernel: just test-safety"]
fn a_cancelled_model_does_not_hold_up_the_next_one() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/generated");
    assert!(folder.join("bodies_1000_unique.step").exists(), "it is missing. benchmarks/generated/generate.py makes it");
    let mut session = Session::start(&folder);
    let began = Instant::now();
    // The second one still waits for its turn when it is cancelled.
    for id in [77, 78] {
        session.send(&json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": "inspect", "arguments": {"file": "bodies_1000_unique.step"}}}).to_string());
    }
    std::thread::sleep(Duration::from_millis(300));
    for id in [77, 78] {
        session.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": id}}).to_string());
    }
    assert_eq!(session.facts("inspect", json!({"file": "block.step"}))["bodies"], 1);
    assert!(began.elapsed() < Duration::from_millis(1800), "the next answer took {:?}", began.elapsed()); // all of it takes over 3 s
    session.end();
}

/// Metadata is what was asked for, so it comes in full. But not without end.
#[test]
fn metadata_comes_in_full() {
    let folder = std::env::temp_dir().join(format!("skimview-metadata-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut model = skimview_core::load::open(&fixtures().join("block.skim"), false, &mut |_| true).unwrap();
    // 37 letters stand around each value here, such as {"name":"p00","of":"file","value":""}. So 20 entries are 20,000.
    let stated = |i: usize| skimview_core::model::Stated { of: String::new(), name: format!("p{i:02}"), value: "ö".repeat(963), bodies: Vec::new() };
    model.structure.file = skimview_core::model::FileInfo { stated: (0..50).map(stated).collect(), ..Default::default() };
    model.structure.bodies[0] = skimview_core::model::Part { properties: vec![("note".into(), "ö".repeat(300))], ..Default::default() };
    let cache = skimview_core::cache::Cache::new(folder.clone(), u64::MAX);
    cache.store("many", &model).unwrap();
    (model.structure.file.stated, model.structure.file.description) = (vec![stated(0)], "ö".repeat(1500));
    model.structure.file.stated[0].value = "ö".repeat(3000);
    cache.store("long", &model).unwrap();
    let mut session = Session::start(&folder);
    let mut ask = |file: &str, expand: &str, from: usize| session.facts("inspect", json!({"file": file, "expand": expand, "from": from, "limit": 100}));

    let (whole, cut) = ("ö".repeat(1500), format!("{}…", "ö".repeat(2000)));
    assert_eq!(ask("long.skim", "file", 1)["file"]["description"], whole);
    let all = ask("long.skim", "metadata", 1);
    assert_eq!((&all["list"][0]["value"], &all["list"][1]["value"]), (&json!(whole), &json!(cut)));
    assert_eq!(ask("long.skim", "parts", 1)["list"][0]["properties"]["note"], format!("{}…", "ö".repeat(200)));

    // 50 of the file and one of the body, which is short.
    let first = ask("many.skim", "metadata", 1);
    assert_eq!((first["list"].as_array().unwrap().len(), &first["count"], &first["omitted"]), (20, &json!(51), &json!({"count": 31, "next_from": 21})));
    let last = ask("many.skim", "metadata", 41);
    assert_eq!((last["list"].as_array().unwrap().len(), &last["list"][0]["name"], &last["omitted"]), (11, &json!("p40"), &Value::Null));
    session.end();
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Twenty cylinders are 2,000 letters and more, and mostly only their IDs and radii matter.
#[test]
fn a_list_has_only_the_fields_that_were_asked_for() {
    let folder = std::env::temp_dir().join(format!("skimview-fields-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut model = skimview_core::load::open(&fixtures().join("features.skim"), false, &mut |_| true).unwrap();
    // The same plate twice has 32 cylinders. One face of it failed.
    let placed = model.structure.nodes.iter().find(|n| n.body == 0).unwrap().clone();
    model.structure.nodes.push(placed);
    let cache = skimview_core::cache::Cache::new(folder.clone(), u64::MAX);
    cache.store("two", &model).unwrap();
    let mut session = Session::start(&folder);
    let names = |entry: &Value| entry.as_object().unwrap().keys().cloned().collect::<Vec<_>>();

    let ask = json!({"file": "two.skim", "type": "cylinder", "fields": ["id", "radius"]});
    let result = session.call("find", ask.clone());
    let letters = result["content"][0]["text"].as_str().unwrap();
    assert!(letters.len() < 800, "{} letters: {letters}", letters.len());
    let facts = session.facts("find", ask);
    assert_eq!((facts["faces"].as_array().unwrap().len(), &facts["count"], &facts["basis"]), (20, &json!(32), &json!("exact")));
    assert!(facts["faces"].as_array().unwrap().iter().all(|f| names(f) == ["id", "radius"]), "{facts}");
    let all = session.facts("find", json!({"file": "two.skim", "type": "cylinder", "fields": null}));
    assert_eq!(all, session.facts("find", json!({"file": "two.skim", "type": "cylinder"})));
    assert_eq!((&all["faces"][3]["id"], &all["faces"][3]["radius"]), (&facts["faces"][3]["id"], &facts["faces"][3]["radius"]));

    // A plane has no radius, and that is no mistake.
    let planes = session.facts("find", json!({"file": "two.skim", "type": "plane", "limit": 1, "fields": ["radius", " normal, id"]}));
    assert_eq!(names(&planes["faces"][0]), ["id", "normal"]);
    let next = session.facts("find", json!({"file": "two.skim", "next_to": "b1.f3", "fields": ["edges"]}));
    assert_eq!(names(&next["faces"][0]), ["edges"]);
    let holes = session.facts("find", json!({"file": "two.skim", "feature": "hole", "fields": ["diameter", "count"]}));
    assert_eq!((names(&holes["list"][0]), &holes["names"]), (vec!["count".to_string(), "diameter".into()], &json!("inferred from the geometry")));
    let parts = session.facts("inspect", json!({"file": "two.skim", "expand": "parts", "fields": ["ids", "copies"]}));
    assert_eq!(parts["list"], json!([{"ids": "b1-b2", "copies": 2}]));

    for (tool, more, message) in [
        ("find", json!({"fields": ["diametre"]}), "no field diametre. Use id, type, area, radius"),
        ("find", json!({"fields": ["diameter"]}), "no field diameter"), // only a hole has one
        ("find", json!({"feature": "hole", "fields": ["id"]}), "Use feature, count"),
        ("inspect", json!({"expand": "radii", "fields": ["ids"]}), "Use radius, faces, such_as"),
        ("inspect", json!({"expand": "file", "fields": ["name"]}), "only goes with expand"),
        ("inspect", json!({"fields": ["ids"]}), "only goes with expand"),
    ] {
        let mut arguments = json!({"file": "two.skim"});
        arguments.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let error = session.error(tool, arguments.clone());
        assert!(error.contains(message), "{arguments}: {error}");
    }
    session.end();
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Whatever says how good an entry is comes with it, asked for or not.
#[test]
fn fields_never_hide_how_good_an_entry_is() {
    let folder = std::env::temp_dir().join(format!("skimview-good-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(fixtures().join("spline_cylinder.skim"), folder.join("spline.skim")).unwrap();
    let mut session = Session::start(&folder);
    let facts = session.facts("find", json!({"file": "spline.skim", "type": "cylinder", "fields": ["id"]}));
    assert_eq!((&facts["basis"], &facts["faces"]), (&json!("fitted"), &json!([{"id": "b1.f1"}])), "{facts}");
    session.end();
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Whoever made the file can write anything into it.
#[test]
fn a_long_list_of_long_texts_is_cut() {
    let folder = std::env::temp_dir().join(format!("skimview-long-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut model = skimview_core::load::open(&fixtures().join("nested_assembly_colors.skim"), false, &mut |_| true).unwrap();
    for body in &mut model.structure.bodies {
        body.properties = (0..100).map(|i| (format!("{i}{}", "n".repeat(300)), "v".repeat(300))).collect();
    }
    skimview_core::cache::Cache::new(folder.clone(), u64::MAX).store("long", &model).unwrap();
    let mut session = Session::start(&folder);
    let facts = session.facts("inspect", json!({"file": "long.skim"}));
    let length = facts.to_string().len();
    assert!(length < 2048, "{length} bytes");
    let length = session.facts("inspect", json!({"file": "long.skim", "expand": "parts", "limit": 1_000_000})).to_string().len();
    assert!(length < 20_000, "{length} bytes");
    session.end();
    std::fs::remove_dir_all(&folder).unwrap();
}

/// Following a link to another computer would send it the user's sign-in details.
#[test]
fn links_must_stay_in_the_folder() {
    let folder = std::env::temp_dir().join(format!("skimview-links-{}", std::process::id()));
    let allowed = folder.join("allowed");
    for part in ["allowed/real", "outside"] {
        std::fs::create_dir_all(folder.join(part)).unwrap();
        std::fs::copy(fixtures().join("block.skim"), folder.join(part).join("block.skim")).unwrap();
    }
    // In one go, because starting a process is the slow part.
    let links = "mklink /J allowed\\in allowed\\real && mklink /J allowed\\out outside && mklink /J allowed\\round allowed\\round";
    assert!(Command::new("cmd").arg("/c").args(links.split(' ')).current_dir(&folder).stdout(Stdio::null()).status().unwrap().success());
    let mut session = Session::start(&allowed);
    assert_eq!(session.facts("inspect", json!({"file": "in/block.skim"}))["bodies"], 1);
    for file in ["out/block.skim", "in/../out/block.skim", "round/block.skim"] {
        assert!(session.error("inspect", json!({"file": file})).contains("--allow"), "{file}");
    }
    // Windows lets only some accounts make this kind of link.
    if std::os::windows::fs::symlink_file("\\\\127.0.0.1\\no such share\\a.step", allowed.join("share.step")).is_ok() {
        assert!(session.error("inspect", json!({"file": "share.step"})).contains("--allow"));
    }
    session.end();
    for link in ["in", "out", "round"] {
        std::fs::remove_dir(allowed.join(link)).unwrap(); // only the link
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_changed_file_is_read_again() {
    let folder = std::env::temp_dir().join(format!("skimview mcp größe {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("part.skim");
    std::fs::copy(fixtures().join("block.skim"), &file).unwrap();
    let mut session = Session::start(&folder);
    let bodies = |session: &mut Session| session.facts("inspect", json!({"file": "part.skim"}))["bodies"].as_u64();
    assert_eq!(bodies(&mut session), Some(1));
    std::fs::copy(fixtures().join("nested_boxes.skim"), &file).expect("the server holds the file");
    assert_eq!(bodies(&mut session), Some(3));
    session.end();
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The same request both ways, compared byte by byte.
#[test]
fn the_command_line_gives_the_same_answers() {
    let mut session = Session::start(&fixtures());
    let picture = std::env::temp_dir().join(format!("skimview same {}.png", std::process::id()));
    let picture = picture.to_str().unwrap();
    let cases = [
        (json!({"file": "nested_assembly_colors.skim"}), vec!["inspect", "nested_assembly_colors.skim"]),
        (json!({"file": "nested_assembly_colors.skim", "body": "b2", "type": "cylinder", "limit": 1}), vec!["find", "nested_assembly_colors.skim", "--body", "b2", "--type", "cylinder", "--limit", "1"]),
        (json!({"file": "block.skim", "item": "b1.e1.start", "to": "0,0,0"}), vec!["measure", "block.skim", "b1.e1.start", "0,0,0"]),
        (json!({"file": "features.skim", "expand": "features", "limit": 3}), vec!["inspect", "features.skim", "--expand", "features", "--limit", "3"]),
        (json!({"file": "features.skim", "body": "b1", "fields": ["id", "area"]}), vec!["find", "features.skim", "--body", "b1", "--fields", "id,area"]),
        (json!({"file": "features.skim", "feature": "hole"}), vec!["find", "features.skim", "--feature", "hole"]),
        (json!({"file": "features.skim", "next_to": "b1.f3", "edge": "convex"}), vec!["find", "features.skim", "--next-to", "b1.f3", "--edge", "convex"]),
        (json!({"file": "block.skim", "item": "b1.e1", "value": "length", "min": 1}), vec!["check", "block.skim", "b1.e1", "--value", "length", "--min", "1"]),
        (json!({"file": "nested_boxes.skim", "plane": [0, 0, 1, 0], "limit": 2}), vec!["section", "nested_boxes.skim", "0,0,1,0", "--limit", "2"]),
        (json!({"old": "block.skim", "new": "inch_block.skim"}), vec!["diff", "block.skim", "inch_block.skim"]),
        (json!({"file": "block.skim", "camera": [-30, 20], "size": [64, 48], "labels": "faces", "background": "#10A0FF"}), vec!["render", "block.skim", "--camera", "-30,20", "--size", "64x48", "--labels", "faces", "--background", "10a0ff", "-o", picture]),
    ];
    let run = |words: &[&str]| Command::new(env!("CARGO_BIN_EXE_skimview")).args(words).arg("--json").current_dir(fixtures()).env("SKIMVIEW_SOFTWARE", "1").output().unwrap();
    let answers: Vec<_> = std::thread::scope(|all| {
        let started: Vec<_> = cases.iter().map(|(_, words)| all.spawn(move || run(words))).collect();
        let results: Vec<_> = cases.iter().map(|(arguments, words)| session.call(words[0], arguments.clone())).collect();
        results.into_iter().zip(started.into_iter().map(|one| one.join().unwrap())).collect()
    });
    for ((_, words), (result, out)) in cases.iter().zip(answers) {
        let content = result["content"].as_array().unwrap();
        let there = String::from_utf8(out.stdout).unwrap();
        if words[0] != "render" {
            assert_eq!(content[0]["text"].as_str().unwrap(), there.trim_end(), "{words:?}: {}", String::from_utf8_lossy(&out.stderr));
            continue;
        }
        let png = base64::engine::general_purpose::STANDARD.decode(content[0]["data"].as_str().unwrap()).unwrap();
        assert!(png == std::fs::read(picture).unwrap(), "another picture");
        let mut there: Value = serde_json::from_str(&there).unwrap();
        there.as_object_mut().unwrap().remove("image");
        assert_eq!(serde_json::from_str::<Value>(content[1]["text"].as_str().unwrap()).unwrap(), there);
        std::fs::remove_file(picture).unwrap();
    }
    session.end();
}
