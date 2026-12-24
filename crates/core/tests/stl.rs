//! STL files from the disk to the answers. The sizes are those set in the generated STEP models.

mod common;

use common::model;
use glam::DVec3;
use skimview_core::load::{self, Event};
use skimview_core::measure::{self, Filter, Item};
use skimview_core::model::{FINE, Id, Model};
use skimview_core::render::Scene;
use skimview_core::{shot, stl};
use std::path::PathBuf;

/// A file of its own for each test. Gone when the test is over.
struct File(PathBuf);

impl File {
    fn new(name: &str, bytes: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!("skimview {name} {}.STL", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        Self(path)
    }

    fn open(&self) -> Model {
        load::open(&self.0, false, &mut |_| true).unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn block() -> Vec<u8> {
    stl::write(&model("block"), None).unwrap()
}

/// Of what the triangles enclose, if they all face outward.
fn volume(mesh: &stl::Mesh) -> f64 {
    let corner = |c: &[f32; 3]| DVec3::from(c.map(f64::from));
    mesh.corners.as_chunks::<3>().0.iter().map(|[a, b, c]| corner(a).dot(corner(b).cross(corner(c))) / 6.).sum()
}

#[test]
fn an_exported_model_is_the_same_when_read_again() {
    for (name, expected) in [("block", 6000.), ("cylinder", 500. * std::f64::consts::PI), ("nested_assembly_colors", 0.)] {
        let before = model(name);
        let mesh = stl::read(&stl::write(&before, None).unwrap()).unwrap();
        let scene = Scene::of(&before);
        let triangles: usize = before.structure.instances().iter().map(|i| before.geometry[i.body].as_ref().unwrap().triangles()).sum();
        assert_eq!((mesh.corners.len() / 3, mesh.unreadable, mesh.text), (triangles, 0, false), "{name}");
        let (body, defects) = stl::check(&mesh.body().unwrap()).unwrap();
        assert_eq!((defects.open_edges, defects.turned_edges), (0, 0), "{name}: mirrored parts have to be turned inside out");
        let ((low, high), (_, around, _)) = (body.bounds().unwrap(), shot::shown_envelope(&scene).unwrap());
        assert!((high - around).abs().max_element() < 1e-2 && low.is_finite(), "{name}: {high} instead of {around}");
        let volume = volume(&mesh);
        assert!(volume > 0. && (expected == 0. || (volume / expected - 1.).abs() < 0.01), "{name}: {volume} instead of {expected}");
    }
    let assembly = model("nested_assembly_colors");
    let one = stl::read(&stl::write(&assembly, Some(0)).unwrap()).unwrap();
    assert_eq!(one.corners.len() / 3, assembly.geometry[assembly.structure.instances()[0].body].as_ref().unwrap().triangles());
    assert!(!stl::write(&assembly, None).unwrap().starts_with(b"solid"), "some programs would take it for text");
}

#[test]
fn an_stl_comes_at_once_and_the_kernel_is_not_needed() {
    let file = File::new("first", &block()[..]);
    for preview in [true, false] {
        let mut seen = Vec::new();
        let mut structures = 0;
        let model = load::open(&file.0, preview, &mut |event| {
            match event {
                Event::Waiting => {}
                Event::Structure(s) => {
                    assert!(s.mesh && seen.is_empty());
                    structures += 1;
                }
                Event::Body(g) => seen.push(g.header.stage),
            }
            true
        });
        let model = model.unwrap();
        assert_eq!((seen, structures), (vec![FINE], 1));
        assert!(model.check_complete().is_ok() && model.exact.is_none() && model.warnings().is_empty());
        assert!(model.structure.nodes[0].name.starts_with("skimview first"));
    }
}

#[test]
fn loading_can_be_stopped() {
    let file = File::new("stop", &block());
    for after in 0..3 {
        let mut left = after;
        let result = load::open(&file.0, true, &mut |_| {
            left -= 1;
            left >= 0
        });
        assert_eq!(result.err().as_deref(), Some("stopped"), "after {after}");
    }
}

#[test]
fn a_hole_is_reported() {
    let mut bytes = block();
    bytes.truncate(bytes.len() - 50);
    let count = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) - 1;
    bytes[80..84].copy_from_slice(&count.to_le_bytes());
    let mut model = File::new("hole", &bytes).open();
    assert_eq!((model.warnings(), &shot::info(&model, &Scene::of(&model), 0..9)["mesh"]["closed"]), (vec![], &serde_json::Value::Null), "nobody has looked");
    model.find_edges().unwrap();
    assert_eq!(model.warnings(), ["3 open edges"]);
    let facts = shot::info(&model, &Scene::of(&model), 0..9);
    assert_eq!((facts["mesh"]["open_edges"].as_u64(), facts["mesh"]["closed"].as_bool(), facts["warnings"][0].as_str()), (Some(3), Some(false), Some("3 open edges")));
}

#[test]
fn missing_triangles_are_always_reported() {
    let mut bytes = block();
    bytes[84 + 12..84 + 16].copy_from_slice(&f32::NAN.to_le_bytes());
    let mut model = File::new("nan", &bytes).open();
    assert_eq!(model.warnings(), ["1 triangle could not be read and is missing"]);
    model.find_edges().unwrap();
    assert_eq!(model.warnings().len(), 2, "and leaves a hole");
}

fn values(model: &Model, items: &[&str]) -> Vec<(String, f64, String, String)> {
    let items: Vec<Item> = items.iter().map(|i| i.parse().unwrap()).collect();
    let facts = measure::report("none.stl".as_ref(), model, &Scene::of(model), &items, &|| true).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    facts["values"].as_array().unwrap().iter().map(|v| (text(&v["name"]), v["value"].as_f64().unwrap(), text(&v["unit"]), text(&v["basis"]))).collect()
}

#[test]
fn numbers_have_no_unit_until_somebody_says_it() {
    let mut model = File::new("units", &block()).open();
    let size = |model: &Model| values(model, &["b1"]).into_iter().map(|v| (v.1.round(), v.2)).collect::<Vec<_>>();
    let expected = |numbers: [f64; 4], unit: &str| [unit, unit, unit, &format!("{unit}²")].iter().zip(numbers).map(|(u, n)| (n, u.to_string())).collect::<Vec<_>>();
    assert_eq!(size(&model), expected([10., 20., 30., 2200.], "file units"));
    let facts = |model: &Model| shot::info(model, &Scene::of(model), 0..9);
    assert_eq!((facts(&model)["units"].as_str(), facts(&model)["file"]["unit"].as_str()), (Some("file units"), Some("not stated in the file")));
    assert_eq!((facts(&model)["envelope"]["exact"].as_bool(), facts(&model)["envelope"]["size"][2].as_f64()), (Some(false), Some(30.)));

    model.structure.set_units(Some("in")).unwrap();
    assert_eq!(size(&model), expected([254., 508., 762., (2200f64 * 25.4 * 25.4).round()], "mm"));
    assert_eq!(facts(&model)["file"]["unit"].as_str(), Some("in, as you said. The file does not state it"));
    model.structure.set_units(Some("mm")).unwrap();
    assert_eq!(size(&model), expected([10., 20., 30., 2200.], "mm"));
    model.structure.set_units(None).unwrap();
    assert_eq!(size(&model), expected([10., 20., 30., 2200.], "file units"));

    assert!(model.structure.set_units(Some("ft")).unwrap_err().contains("mm, cm, m, in"));
    let mut step = common::model("block");
    assert!(step.structure.set_units(None).is_ok() && step.structure.set_units(Some("mm")).unwrap_err().contains("STEP"));
    assert_eq!(step.structure.units(), "mm");
}

#[test]
fn what_needs_faces_is_not_supported() {
    let model = File::new("faces", &block()).open();
    let scene = Scene::of(&model);
    assert_eq!(measure::list(&model, &scene, Filter::default(), 0..9).unwrap_err(), stl::NO_FACES);
    assert_eq!(shot::check(&model, &scene, Id::Face(0, 0)).unwrap_err(), stl::NO_FACES);
    let two = measure::report("none.stl".as_ref(), &model, &scene, &["b1".parse().unwrap(), "0,0,0".parse().unwrap()], &|| true);
    assert!(two.unwrap_err().contains("made of triangles"), "there is no exact distance to it");
}

/// The block has 12 edges. Its diagonals are none.
#[test]
fn distances_between_corners_and_edges() {
    let mut model = File::new("edges", &block()).open();
    model.find_edges().unwrap();
    let edges = model.geometry[0].as_ref().unwrap().edges().to_vec();
    assert_eq!(edges.len(), 12);
    let along = |axis: usize| edges.iter().enumerate().filter(move |(_, e)| e.axis[axis].abs() == 1.).map(|(i, e)| (format!("b1.e{}", i + 1), DVec3::from(e.start)));
    let (first, start) = along(2).next().unwrap();
    let mut found: Vec<f64> = Vec::new();
    for (other, there) in along(2).skip(1) {
        let values = values(&model, &[&first, &other]);
        let get = |name: &str| values.iter().find(|v| v.0 == name).unwrap_or_else(|| panic!("no {name} in {values:?}")).clone();
        let apart = (there - start).truncate().length();
        assert!((get("distance").1 - apart).abs() < 1e-4 && (get("axis distance").1 - apart).abs() < 1e-4 && get("angle").1 == 0., "{values:?}");
        assert_eq!(get("distance").3, "fitted", "an STL is never exact");
        found.push(apart.round());
    }
    found.sort_by(f64::total_cmp);
    assert_eq!(found, [10., 20., 22.]);
    let corners = values(&model, &["b1.e1.start", "b1.e1.end"]);
    assert!([10., 20., 30.].contains(&corners[0].1), "{corners:?}");
}
