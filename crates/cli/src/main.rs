//! `skimview`: pictures and facts from STEP and STL files, for people, scripts and AI assistants.

mod desk;
mod folders;
mod mcp;
mod people;
mod request;

use clap::{Parser, Subcommand};
use desk::Desk;
use serde_json::json;
use skimview_core::model::UNITS;
use skimview_core::update::{folder, under_way};
use skimview_core::{check, render, save, stl, writable};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

/// Look at STEP and STL files from the command line. Everything runs on this computer: no network, ever.
///
/// Data goes to standard output and messages to standard error.
/// Exit codes: 0 done, 1 it could not be done, 2 wrong usage. For check: 0 pass, 3 fail, 4 not verified.
#[derive(Parser)]
#[command(name = skimview_core::CLI, version, max_term_width = 100)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Print the result as JSON
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Say what is in a file: size, bodies, parts, faces by type, radii, materials
    Inspect(request::Inspect),
    /// Find faces of a STEP file by body, type, radius or neighbor, or its holes, fillets, chamfers and pockets
    Find(request::Find),
    /// Measure one item, or how two lie to each other
    Measure(request::Measure),
    /// Cut a model with a plane: outline, area and size of the cut through each body
    Section(request::Section),
    /// Say what changed between two files
    Diff(request::Diff),
    /// Check a value against a limit: pass, fail or not verified
    Check(request::Check),
    /// Draw a picture of a model
    Render {
        #[command(flatten)]
        ask: Box<request::Render>,
        /// Where to write the picture. The name must end in .png
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Save a model as a binary STL file, in mm. Bodies that the file hides are left out
    Export {
        file: PathBuf,
        /// For an STL file, which does not say what its numbers mean. They are converted to mm then
        #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
        units: Option<String>,
        /// Where to write it. The name must end in .stl
        #[arg(short, long)]
        output: PathBuf,
        /// Only this body, such as b3, also if the file hides it
        #[arg(long, value_name = "ID")]
        body: Option<String>,
        /// Coarse has fewer triangles on round faces: up to 0.5 % of the model's size beside them, and not 0.05 %
        #[arg(long, value_parser = ["coarse", "fine"], default_value = "fine")]
        quality: String,
    },
    /// Open files in the app's window, each in a tab. Returns at once. If the app is in library mode, it shows only the first
    Open {
        #[arg(required = true, value_name = "FILE")]
        files: Vec<PathBuf>,
    },
    /// Let an AI assistant look at models. It talks over standard input and output, and never over a network
    Mcp {
        /// Folders it may read from, with everything in them
        #[arg(long, value_name = "FOLDER", default_value = ".", num_args = 1..)]
        allow: Vec<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli.command, cli.json) {
        Ok(code) => code.into(),
        Err(message) => {
            tell(&format!("error: {message}"));
            ExitCode::FAILURE
        }
    }
}

/// The exit code, or why it could not be done.
fn run(command: &Command, json: bool) -> Result<u8, String> {
    if under_way(&folder()) {
        return Err("SkimViewer is being updated. Try again in a minute".into());
    }
    skimview_core::mark_as_in_use();
    let mut desk = Desk::default();
    let (mut quiet, mut how) = (false, None);
    let facts = match command {
        Command::Inspect(ask) => desk.inspect(ask, &|| true)?,
        Command::Find(ask) => desk.find(ask, &|| true)?,
        Command::Measure(ask) => desk.measure(ask, &|| true)?,
        Command::Section(ask) => desk.section(ask, &|| true)?,
        Command::Diff(ask) => desk.diff(ask, &|| true)?,
        Command::Check(ask) => desk.check(ask, &|| true)?,
        Command::Render { ask, output } => {
            // Before the long part, not after it. The ending also keeps a slip of the hand from replacing a model by its picture.
            writable(output, "png", &ask.file)?;
            let (image, mut facts) = desk.render(ask, &|| true)?;
            save(output, &render::png(&image).map_err(|e| e.to_string())?)?;
            facts["image"] = json!(output.to_string_lossy());
            (quiet, how) = (true, ask.isolate.is_empty().then_some("Show them with --isolate"));
            facts
        }
        Command::Export { file, units, output, body, quality } => {
            writable(output, stl::EXTENSION, file)?;
            let (bytes, mut facts) = desk.export(file, units.as_deref(), body.as_deref(), quality == "coarse")?;
            save(output, &bytes)?;
            facts["file"] = json!(output.to_string_lossy());
            how = body.is_none().then_some("Export one with --body");
            facts
        }
        Command::Open { files } => {
            skimview_core::open_window(files)?;
            json!({"opened": files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>()})
        }
        Command::Mcp { allow } => return mcp::serve(allow).map(|()| 0),
    };
    let code = match facts["result"].as_str() {
        None | Some(check::PASS) => 0,
        Some(check::FAIL) => 3,
        Some(_) => 4,
    };
    if json {
        return print(&facts.to_string()).map(|()| code);
    }
    people::complaints(&facts, how).iter().for_each(|line| tell(line));
    if !quiet {
        print(&people::text(&facts))?;
    }
    Ok(code)
}

/// A message for people. `eprintln!` would end the program with 101 if nobody listens, and the exit code still counts.
fn tell(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

fn print(text: &str) -> Result<(), String> {
    match writeln!(std::io::stdout(), "{text}") {
        // Someone reading our output may stop early, as `| head` does.
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(format!("cannot write the result: {e}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Claude Desktop puts all folders that somebody chose after one `--allow`.
    #[test]
    fn several_folders_can_follow_one_allow() {
        for line in ["skimview mcp --allow a b", "skimview mcp --allow a --allow b"] {
            let Command::Mcp { allow } = Cli::parse_from(line.split(' ')).command else { panic!("{line}") };
            assert_eq!(allow, [PathBuf::from("a"), PathBuf::from("b")], "{line}");
        }
    }

    #[test]
    fn wrong_usage_is_noticed_before_anything_is_opened() {
        for bad in [
            "render a.step",
            "render a.step -o a.png --view side",
            "render a.step -o a.png --size 9999999",
            "render a.step -o a.png --camera 0,91",
            "render a.step -o a.png --camera 0,1,2",
            "render a.step -o a.png --camera 0,0 --view top",
            "render a.step -o a.png --hide 3",
            "render a.step -o a.png --section 0,0,1",
            "render a.step -o a.png --section 0,0,0,5",
            "render a.step -o a.png --section 0,0,1,nan",
            "render a.step -o a.png --section z,5",
            "render a.step -o a.png --background +12345",
            "render a.step -o a.png --background FFF",
            "render a.step -o a.png --background red",
            "measure a.step",
            "measure a.step b1.v3",
            "measure a.step b1 b2 b3",
            "find a.step --type hole",
            "find a.step --body body",
            "inspect a.step --expand everything",
            "inspect a.step --limit 1",
            "inspect a.step --from 2",
            "inspect a.step --fields ids",
            "find a.step --radius 0",
            "find a.step --radius=-3",
            "find a.step --radius nan",
            "nonsense",
        ] {
            let error = Cli::try_parse_from(["skimview"].into_iter().chain(bad.split(' '))).err().expect(bad);
            assert_eq!(error.exit_code(), 2, "{bad}");
        }
        for good in ["render a.step -o a.png --camera -30,20 --hide b3,b4 --section -1,0,0,-5", "render a.step -o a.png --camera 1,2,3,4,5,6 --background #10a0FF", "measure a.stl -3,0,0 b1 --units mm", "inspect a.step --expand parts --limit 1 --from 2", "find a.step --radius 0.5"] {
            assert!(Cli::try_parse_from(["skimview"].into_iter().chain(good.split(' '))).is_ok(), "{good}");
        }
    }
}
