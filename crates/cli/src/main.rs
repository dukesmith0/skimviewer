//! `skimview`: pictures and facts from STEP files, for people, scripts and AI assistants.

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};
use skimview_core::camera::{Camera, VIEWS};
use skimview_core::model::{Id, Model};
use skimview_core::render::{self, Renderer, Scene, Style};
use skimview_core::{load, shot};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Look at STEP files from the command line. Everything runs on this computer: no network, ever.
///
/// Data goes to standard output and messages to standard error.
/// Exit codes: 0 done, 1 it could not be done, 2 wrong usage.
#[derive(Parser)]
#[command(name = skimview_core::CLI, version, max_term_width = 100)]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// Print the result as JSON. Lengths are in mm
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Draw a picture of a model
    Render(Render),
    /// List bodies, size and metadata
    Info { file: PathBuf },
}

#[derive(Args)]
struct Render {
    file: PathBuf,
    /// Where to write the PNG
    #[arg(short, long)]
    output: PathBuf,
    /// A straight view, or iso
    #[arg(long, value_parser = VIEWS.map(|v| v.0), default_value = "iso")]
    view: String,
    /// Look from azimuth and elevation in degrees. 0,0 is the front and 90,0 the right side
    #[arg(long, value_name = "AZ,EL", value_parser = angles, allow_hyphen_values = true, conflicts_with = "view")]
    camera: Option<(f64, f64)>,
    /// Fill the picture with these bodies or faces
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    fit: Vec<Id>,
    /// Width and height in pixels
    #[arg(long, value_name = "WxH", value_parser = size, default_value = "1024x1024")]
    size: (u32, u32),
    #[arg(long, value_enum, default_value_t = Look::Solid)]
    style: Look,
    /// Leave these bodies out
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    hide: Vec<Id>,
    /// Draw only these bodies
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    isolate: Vec<Id>,
    /// Draw these bodies, faces or edges in orange
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    highlight: Vec<Id>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Look {
    Solid,
    Transparent,
}

fn angles(text: &str) -> Result<(f64, f64), String> {
    let parse = |t: &str| t.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let (azimuth, elevation) = text.split_once(',').ok_or("use two numbers, such as 45,30")?;
    match (parse(azimuth), parse(elevation)) {
        (Some(a), Some(e)) if e.abs() <= 90. => Ok((a, e)),
        (Some(_), Some(_)) => Err("the elevation goes from -90 to 90".into()),
        _ => Err("use two numbers, such as 45,30".into()),
    }
}

fn size(text: &str) -> Result<(u32, u32), String> {
    let bad = || format!("use WIDTHxHEIGHT from {} to {}, such as 1024x768", shot::SMALLEST, shot::LARGEST);
    let parse = |t: &str| t.parse().ok().filter(|v| (shot::SMALLEST..=shot::LARGEST).contains(v)).ok_or_else(bad);
    let (width, height) = text.split_once('x').ok_or_else(bad)?;
    Ok((parse(width)?, parse(height)?))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let done = match &cli.command {
        Command::Render(args) => render(args, cli.json),
        Command::Info { file } => info(file, cli.json),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn open(file: &Path) -> Result<Model, String> {
    let model = load::open(file, false, &mut |_| ())?;
    match model.failed_faces() {
        0 => {}
        1 => eprintln!("warning: 1 face could not be displayed"),
        n => eprintln!("warning: {n} faces could not be displayed"),
    }
    match model.structure.missing_parts {
        0 => {}
        n => eprintln!("warning: {n} parts are in other files, or have no shape, and are missing"),
    }
    Ok(model)
}

/// Someone reading our output may stop early, as `| head` does. That is not an error.
fn print(text: &str) {
    let _ = writeln!(std::io::stdout(), "{text}");
}

fn print_json(value: &Value) {
    print(&serde_json::to_string_pretty(value).expect("JSON values can always be written"));
}

fn render(args: &Render, json: bool) -> Result<(), String> {
    let cannot_write = |e: std::io::Error| format!("cannot write {}: {e}", args.output.display());
    // Before the long part, not after it.
    let folder = args.output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !folder.is_dir() {
        return Err(format!("cannot write {}: there is no folder {}", args.output.display(), folder.display()));
    }
    let shot = shot::Shot {
        camera: args.camera.map_or_else(|| Camera::named(&args.view).expect("checked by clap"), |(a, e)| Camera::angles(a, e)),
        fit: args.fit.clone(),
        width: args.size.0,
        height: args.size.1,
        style: match args.style {
            Look::Solid => Style::Solid,
            Look::Transparent => Style::Transparent,
        },
        hide: args.hide.clone(),
        isolate: args.isolate.clone(),
        highlight: args.highlight.clone(),
    };
    // Starting the graphics device takes about as long as reading a cached model.
    let (renderer, model) = std::thread::scope(|scope| {
        let renderer = scope.spawn(|| Renderer::new(std::env::var_os("SKIMVIEW_SOFTWARE").is_some()));
        let model = open(&args.file);
        (renderer.join().expect("no panic"), model)
    });
    let (mut renderer, model) = (renderer.map_err(shot::graphics)?, model?);
    let mut scene = Scene::of(&model);
    let (image, mut facts) = shot::take(&mut renderer, &model, &mut scene, &shot, json)?;
    let bytes = render::png(&image).map_err(|e| e.to_string())?;
    std::fs::write(&args.output, bytes).map_err(cannot_write)?;
    if json {
        facts["image"] = json!(args.output);
        print_json(&facts);
    } else if let Some(hidden) = facts["hidden_in_file"].as_array().filter(|h| !h.is_empty() && args.isolate.is_empty()) {
        eprintln!("note: {} bodies are hidden in the file and were left out. Show them with --isolate", hidden.len());
    }
    Ok(())
}

fn info(file: &Path, json: bool) -> Result<(), String> {
    let model = open(file)?;
    let scene = Scene::of(&model);
    let facts = shot::info(&model, &scene);
    if json {
        print_json(&facts);
        return Ok(());
    }
    let mut out = String::new();
    let mut line = |label: &str, value: &str| {
        if !value.is_empty() {
            out += &format!("{label:<14}{value}\n");
        }
    };
    let f = &model.structure.file;
    for (label, value) in [
        ("Name", &f.name),
        ("Description", &f.description),
        ("Author", &f.author),
        ("Organization", &f.organization),
        ("Made with", &f.system),
        ("Date", &f.date),
        ("Schema", &f.schema),
        ("File units", &f.unit),
    ] {
        line(label, value);
    }
    if let Some([low, high]) = model.summary.envelope {
        line("Size", &format!("{:.3} x {:.3} x {:.3} mm", high[0] - low[0], high[1] - low[1], high[2] - low[2]));
    }
    line("Bodies", &format!("{} ({} different)", scene.instances.len(), model.structure.bodies.len()));
    for body in facts["bodies"].as_array().into_iter().flatten() {
        let path: Vec<&str> = body["path"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        out += &format!("  {:<7} {:>5} faces  {}\n", body["id"].as_str().unwrap_or(""), body["faces"], path.join(" / "));
    }
    // Names come from the file. Control characters in them could rewrite the terminal.
    let safe: String = out.chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }).collect();
    print(safe.trim_end());
    Ok(())
}
