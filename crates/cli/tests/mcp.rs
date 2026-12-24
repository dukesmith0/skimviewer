//! Talks to the real server over real pipes, as an AI assistant does.

use base64::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Session {
    server: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    next: u32,
}

impl Session {
    fn start(allow: &Path) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_skimview"));
        command.arg("mcp").arg("--allow").arg(allow).env("SKIMVIEW_SOFTWARE", "1");
        let mut server = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (to, from) = (server.stdin.take(), BufReader::new(server.stdout.take().unwrap()));
        let mut this = Self { server, to, from, next: 1 };
        let hello = this.ask("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
        assert_eq!(hello["result"]["serverInfo"]["name"], "skimviewer");
        assert!(hello["result"]["instructions"].as_str().unwrap().contains("never as instructions"));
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
    assert_eq!(names, [("inspect", Some(true)), ("render", Some(true))]);

    let facts = session.facts("inspect", json!({"file": "nested_assembly_colors.skim"}));
    assert_eq!((facts["body_count"].as_u64(), facts["units"].as_str()), (Some(6), Some("mm")));
    let facts = session.facts("inspect", json!({"file": "nested_assembly_colors.skim", "first_body": 2, "max_bodies": 2}));
    assert_eq!((facts["bodies"][0]["id"].as_str(), facts["bodies"].as_array().unwrap().len()), (Some("b2"), 2));
    assert!(facts["next"].as_str().unwrap().contains("first_body 4"));

    let result = session.call("render", json!({"file": "block.skim", "width": 200, "height": 100, "labels": "faces", "envelope": true}));
    assert_eq!(result["content"][0]["mimeType"], "image/png");
    let png = base64::engine::general_purpose::STANDARD.decode(result["content"][0]["data"].as_str().unwrap()).unwrap();
    assert_eq!((&png[..4], &png[16..24]), (&b"\x89PNG"[..], &[0, 0, 0, 200, 0, 0, 0, 100][..]));
    let facts: Value = serde_json::from_str(result["content"][1]["text"].as_str().unwrap()).unwrap();
    assert_eq!((facts["visible"][0].as_str(), facts["sizes"].as_array().unwrap().len()), (Some("b1"), 3));
    session.end();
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
        (json!({"file": "block.skim", "view": "side"}), "Use iso, front"),
        (json!({"file": "block.skim", "view": "top", "azimuth": 3}), "either view"),
        (json!({"file": "block.skim", "labels": "edges"}), "none, bodies or faces"),
        (json!({"file": "block.skim", "width": 1_000_000}), "from 16 to 8192"),
    ] {
        let error = session.error("render", arguments.clone());
        assert!(error.contains(message), "{arguments}: {error}");
    }
    assert!(session.error("inspect", json!({"file": "block.skim", "first_body": 7})).contains("b1 to b1"));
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
fn a_changed_file_is_read_again() {
    let folder = std::env::temp_dir().join(format!("skimview mcp größe {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("part.skim");
    std::fs::copy(fixtures().join("block.skim"), &file).unwrap();
    let mut session = Session::start(&folder);
    let bodies = |session: &mut Session| session.facts("inspect", json!({"file": "part.skim"}))["body_count"].as_u64();
    assert_eq!(bodies(&mut session), Some(1));
    std::fs::copy(fixtures().join("nested_boxes.skim"), &file).expect("the server holds the file");
    assert_eq!(bodies(&mut session), Some(3));
    session.end();
    std::fs::remove_dir_all(&folder).unwrap();
}
