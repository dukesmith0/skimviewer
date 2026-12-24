//! `skimview`: pictures and facts from STEP and STL files, for people, scripts and AI assistants.

mod mcp;

use clap::{Args, Parser, Subcommand};
use serde_json::{Value, json};
use skimview_core::annotate;
use skimview_core::camera::{Camera, VIEWS};
use skimview_core::measure::{self, Filter, Item};
use skimview_core::model::{FACE_KINDS, Id, Model, UNITS};
use skimview_core::render::{self, Image, Renderer, Scene, Style};
use skimview_core::section::{self, Section};
use skimview_core::shot::{self, Labels, Shot};
use skimview_core::{load, save, stl, writable};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Look at STEP and STL files from the command line. Everything runs on this computer: no network, ever.
///
/// Data goes to standard output and messages to standard error.
/// Exit codes: 0 done, 1 it could not be done, 2 wrong usage.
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
    /// Draw a picture of a model
    Render(Render),
    /// Draw four views in one picture: iso, front, top and right
    Sheet(Picture),
    /// List bodies, size and metadata
    Info {
        #[command(flatten)]
        source: Source,
    },
    /// List the faces of a STEP file, with their type, area, radius and place
    Faces {
        file: PathBuf,
        /// Only the faces of this body
        #[arg(long, value_name = "ID", value_parser = body)]
        body: Option<u32>,
        /// Only faces of this type
        #[arg(long = "type", value_name = "TYPE", value_parser = FACE_KINDS)]
        kind: Option<String>,
        /// Only cylinders and spheres with this radius, in mm
        #[arg(long, value_name = "MM")]
        radius: Option<f64>,
    },
    /// Save a model as a binary STL file, in mm
    Export {
        #[command(flatten)]
        source: Source,
        /// Where to write it. The name must end in .stl
        #[arg(short, long)]
        output: PathBuf,
        /// Only this body
        #[arg(long, value_name = "ID", value_parser = body)]
        body: Option<u32>,
        /// Coarse has fewer triangles on round faces: up to 0.5 % of the model's size beside them, and not 0.05 %
        #[arg(long, value_parser = ["coarse", "fine"], default_value = "fine")]
        quality: String,
    },
    /// Measure one item, or how two lie to each other
    ///
    /// An item is a body (b3), a face (b3.f17), an edge (b3.e5), a point of an edge (b3.e5.start, .end, .middle or
    /// .center), or any point in mm (10,20,30).
    Measure {
        #[command(flatten)]
        source: Source,
        #[arg(value_name = "ITEM", allow_hyphen_values = true)]
        first: Item,
        #[arg(value_name = "ITEM", allow_hyphen_values = true)]
        second: Option<Item>,
    },
    /// Let an AI assistant look at models. It talks over standard input and output, and never over a network
    Mcp {
        /// A folder it may read from, with everything in it. Can be repeated
        #[arg(long, value_name = "FOLDER", default_value = ".")]
        allow: Vec<PathBuf>,
    },
}

#[derive(Args)]
struct Source {
    file: PathBuf,
    /// For an STL file, which does not say what its numbers mean. They are converted to mm then
    #[arg(long, value_name = "UNIT", value_parser = UNITS.map(|u| u.0))]
    units: Option<String>,
}

#[derive(Args)]
struct Render {
    #[command(flatten)]
    picture: Picture,
    /// A straight view, or iso
    #[arg(long, value_parser = VIEWS.map(|v| v.0), default_value = "iso")]
    view: String,
    /// Look from azimuth and elevation in degrees. 0,0 is the front and 90,0 the right side
    #[arg(long, value_name = "AZ,EL", value_parser = angles, allow_hyphen_values = true, conflicts_with = "view")]
    camera: Option<(f64, f64)>,
    /// Fill the picture with these bodies or faces
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    fit: Vec<Id>,
}

#[derive(Args)]
struct Picture {
    #[command(flatten)]
    source: Source,
    /// Where to write the picture. The name must end in .png
    #[arg(short, long)]
    output: PathBuf,
    /// Width and height in pixels
    #[arg(long, value_name = "WxH", value_parser = size, default_value = "1024x1024")]
    size: (u32, u32),
    /// Transparent shows what is inside
    #[arg(long, value_parser = ["solid", "transparent"], default_value = "solid")]
    style: String,
    /// Leave these bodies out
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    hide: Vec<Id>,
    /// Draw only these bodies
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    isolate: Vec<Id>,
    /// Draw these bodies, faces or edges in orange
    #[arg(long, value_name = "ID,...", value_delimiter = ',')]
    highlight: Vec<Id>,
    /// Write the IDs of bodies or faces on the picture
    #[arg(long, value_parser = Labels::NAMES, default_value = "none")]
    labels: String,
    /// Draw the box around the model, with its sizes in mm
    #[arg(long)]
    envelope: bool,
    /// Cut the model with a plane and take away the side that the normal points to. The offset is the plane's distance from the origin in mm: 0,0,1,25 removes everything above z = 25
    #[arg(long, value_name = "NX,NY,NZ,OFFSET", value_parser = plane, allow_hyphen_values = true)]
    section: Option<Section>,
    /// Find and draw the sharp edges of an STL file
    #[arg(long)]
    stl_edges: bool,
}

fn body(text: &str) -> Result<u32, String> {
    match text.parse()? {
        Id::Body(b) => Ok(b),
        _ => Err("use the ID of a body, such as b3".into()),
    }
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

fn plane(text: &str) -> Result<Section, String> {
    let numbers: Vec<f64> = text.split(',').map(|t| t.trim().parse()).collect::<Result<_, _>>().unwrap_or_default();
    let [x, y, z, offset] = numbers[..] else { return Err("use four numbers, such as 0,0,1,25".into()) };
    Section::new([x, y, z], offset).ok_or_else(|| "the first three numbers are a direction, and cannot all be 0".into())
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
        Command::Render(args) => {
            let camera = args.camera.map_or_else(|| Camera::named(&args.view).expect("checked by clap"), |(a, e)| Camera::angles(a, e));
            picture(&args.picture, Shot { camera, fit: args.fit.clone(), ..Default::default() }, cli.json, |r, m, s, shot| shot::take(r, m, s, shot, cli.json))
        }
        Command::Sheet(args) => picture(args, Shot::default(), cli.json, shot::sheet),
        Command::Mcp { allow } => mcp::serve(allow),
        Command::Info { source } => info(source, cli.json),
        Command::Faces { file, body, kind, radius } => faces(file, Filter { body: *body, kind: kind.as_deref(), radius: *radius }, cli.json),
        Command::Export { source, output, body, quality } => export(source, output, *body, quality == "coarse", cli.json),
        Command::Measure { source, first, second } => measure(source, &[Some(*first), *second].into_iter().flatten().collect::<Vec<_>>(), cli.json),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn open(source: &Source, stl_edges: bool) -> Result<(Model, Scene), String> {
    let mut model = load::open(&source.file, false, &mut |_| true)?;
    if stl_edges {
        model.find_edges()?;
    }
    prepare(model, source)
}

/// Says what is wrong with it.
fn prepare(mut model: Model, source: &Source) -> Result<(Model, Scene), String> {
    model.structure.set_units(source.units.as_deref())?;
    let scene = Scene::of(&model);
    match shot::failed_faces(&model, &scene).len() {
        0 => {}
        1 => eprintln!("warning: 1 face could not be displayed"),
        n => eprintln!("warning: {n} faces could not be displayed"),
    }
    for warning in model.warnings() {
        eprintln!("warning: {warning}");
    }
    Ok((model, scene))
}

fn print(text: &str) -> Result<(), String> {
    match writeln!(std::io::stdout(), "{text}") {
        // Someone reading our output may stop early, as `| head` does.
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(format!("cannot write the result: {e}")),
        _ => Ok(()),
    }
}

fn print_json(value: &Value) -> Result<(), String> {
    print(&serde_json::to_string_pretty(value).expect("JSON values can always be written"))
}

fn export(source: &Source, output: &Path, body: Option<u32>, coarse: bool, json: bool) -> Result<(), String> {
    writable(output, stl::EXTENSION, &source.file)?;
    let (model, scene) = if coarse { prepare(load::coarse(&source.file)?, source)? } else { open(source, false)? };
    body.map_or(Ok(()), |b| shot::check(&model, &scene, Id::Body(b)))?;
    let bytes = stl::write(&model, body)?;
    save(output, &bytes)?;
    let triangles = stl::count(&bytes);
    if json {
        return print_json(&json!({ "schema": shot::SCHEMA, "units": model.structure.units(), "file": output.to_string_lossy(), "triangles": triangles, "failed_faces": shot::names(&shot::failed_faces(&model, &scene)), "warnings": model.warnings() }));
    }
    print(&format!("{triangles} triangles"))
}

fn picture(args: &Picture, shot: Shot, json: bool, draw: impl FnOnce(&mut Renderer, &Model, &mut Scene, &Shot) -> Result<(Image, Value), String>) -> Result<(), String> {
    // Before the long part, not after it. The ending also keeps a slip of the hand from replacing a model by its picture.
    writable(&args.output, "png", &args.source.file)?;
    let shot = Shot {
        width: args.size.0,
        height: args.size.1,
        style: if args.style == "transparent" { Style::Transparent } else { Style::Solid },
        hide: args.hide.clone(),
        isolate: args.isolate.clone(),
        highlight: args.highlight.clone(),
        section: args.section,
        stl_edges: args.stl_edges,
        labels: Labels::named(&args.labels).expect("checked by clap"),
        envelope: args.envelope,
        ..shot
    };
    // Starting the graphics device takes about as long as reading a cached model.
    let (renderer, model) = std::thread::scope(|scope| {
        let renderer = scope.spawn(|| Renderer::new(std::env::var_os("SKIMVIEW_SOFTWARE").is_some()));
        let model = open(&args.source, args.stl_edges);
        (renderer.join().expect("no panic"), model)
    });
    let (mut renderer, (model, mut scene)) = (renderer.map_err(shot::graphics)?, model?);
    let (image, mut facts) = draw(&mut renderer, &model, &mut scene, &shot)?;
    let bytes = render::png(&image).map_err(|e| e.to_string())?;
    save(&args.output, &bytes)?;
    if json {
        facts["image"] = json!(args.output.to_string_lossy());
        print_json(&facts)?;
    } else {
        notes(&facts, args.isolate.is_empty()).iter().for_each(|note| eprintln!("{note}"));
    }
    Ok(())
}

/// What the picture does not show, for people who did not ask for the JSON.
fn notes(facts: &Value, all: bool) -> Vec<String> {
    let count = |list: &Value| list.as_array().map_or(0, Vec::len);
    let hidden = Some(count(&facts["hidden_in_file"])).filter(|n| *n > 0 && all);
    let hidden = hidden.map(|n| format!("note: {n} bodies are hidden in the file and were left out. Show them with --isolate"));
    let open = section::left_open(count(&facts["section"]["left_open"])).map(|text| format!("warning: {text}"));
    hidden.into_iter().chain(open).collect()
}

fn faces(file: &Path, filter: Filter, json: bool) -> Result<(), String> {
    let (model, scene) = open(&Source { file: file.into(), units: None }, false)?;
    let facts = measure::list(&model, &scene, filter, 0..usize::MAX)?;
    if json {
        return print_json(&facts);
    }
    let mut out = String::new();
    for face in facts["faces"].as_array().into_iter().flatten() {
        let word = |name: &str| face[name].as_str().unwrap_or("").to_string();
        out += &format!("{:<12}{:<10}", word("id"), word("type"));
        for (name, unit) in [("area", " mm²"), ("radius", " mm"), ("half_angle", "°"), ("ring_radius", " mm"), ("tube_radius", " mm")] {
            if let Some(value) = face[name].as_f64() {
                out += &format!("  {} {}{unit}", name.replace('_', " "), annotate::number(value, 6));
            }
        }
        for note in [word("problem"), word("basis")].iter().filter(|n| !matches!(n.as_str(), "" | "exact")) {
            out += &format!("  ({note})");
        }
        out.push('\n');
    }
    out += &format!("{} faces", facts["face_count"]);
    print(&out)
}

fn measure(source: &Source, items: &[Item], json: bool) -> Result<(), String> {
    let (model, scene) = open(source, measure::about_edges(items))?;
    let facts = measure::report(&source.file, &model, &scene, items, &|| true)?;
    if json {
        return print_json(&facts);
    }
    let lines = facts["values"].as_array().into_iter().flatten().map(|v| {
        let [name, unit, basis] = ["name", "unit", "basis"].map(|k| v[k].as_str().unwrap_or(""));
        let (space, basis) = (if unit == "°" { "" } else { " " }, if basis == "exact" { String::new() } else { format!("  ({basis})") });
        format!("{name:<16}{}{space}{unit}{basis}", annotate::number(v["value"].as_f64().unwrap_or(f64::NAN), 6))
    });
    print(&lines.collect::<Vec<_>>().join("\n"))
}

fn info(source: &Source, json: bool) -> Result<(), String> {
    let (model, scene) = open(source, true)?;
    let facts = shot::info(&model, &scene, 0..usize::MAX);
    if json {
        return print_json(&facts);
    }
    // Names come from the file. Control characters in them could rewrite the terminal, and line breaks forge lines.
    let safe = |text: &str| text.replace(char::is_control, " ");
    let mut out = String::new();
    let mut line = |label: &str, value: &str| {
        if !value.is_empty() {
            out += &format!("{label:<14}{}\n", safe(value));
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
    ] {
        line(label, value);
    }
    line("File units", facts["file"]["unit"].as_str().unwrap_or(""));
    let size: Vec<String> = facts["envelope"]["size"].as_array().into_iter().flatten().filter_map(Value::as_f64).map(|v| format!("{v:.3}")).collect();
    if !size.is_empty() {
        line("Size", &format!("{} {}", size.join(" x "), model.structure.units()));
    }
    line("Bodies", &format!("{} ({} different)", scene.instances.len(), model.structure.bodies.len()));
    for body in facts["bodies"].as_array().into_iter().flatten() {
        let path: Vec<&str> = body["path"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let (count, of) = if model.structure.mesh { (&body["triangles"], "triangles") } else { (&body["faces"], "faces") };
        out += &format!("  {:<7} {count:>5} {of}  {}\n", body["id"].as_str().unwrap_or(""), safe(&path.join(" / ")));
    }
    print(out.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_usage_is_noticed_before_anything_is_opened() {
        for bad in [
            "render a.step",
            "render a.step -o a.png --view side",
            "render a.step -o a.png --size 9999999x1",
            "render a.step -o a.png --camera 0,91",
            "render a.step -o a.png --hide 3",
            "render a.step -o a.png --section 0,0,1",
            "render a.step -o a.png --section 0,0,0,5",
            "render a.step -o a.png --section 0,0,1,nan",
            "render a.step -o a.png --section z,5",
            "measure a.step",
            "measure a.step b1.v3",
            "faces a.step --type hole",
            "faces a.step --body b1.f1",
            "nonsense",
        ] {
            let error = Cli::try_parse_from(["skimview"].into_iter().chain(bad.split(' '))).err().expect(bad);
            assert_eq!(error.exit_code(), 2, "{bad}");
        }
        assert!(Cli::try_parse_from("skimview render a.step -o a.png --camera -30,20 --hide b3 --section -1,0,0,-5".split(' ')).is_ok());
    }

    #[test]
    fn what_a_picture_leaves_out_is_said() {
        let facts = json!({ "hidden_in_file": ["b4", "b7"], "section": { "left_open": ["b2"] } });
        assert_eq!(notes(&facts, true).len(), 2);
        assert_eq!(notes(&facts, false), ["warning: 1 body has holes in its surface, so its cut is not filled"]);
        assert!(notes(&json!({ "hidden_in_file": [] }), true).is_empty());
    }
}
