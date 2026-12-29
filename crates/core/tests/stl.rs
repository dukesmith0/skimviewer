//! STL files from the disk to the answers. The sizes are those set in the generated STEP models.

mod common;

use common::{cubes, exported, model};
use glam::{DAffine3, DVec3, dvec3};
use skimview_core::inspect::Matter;
use skimview_core::load::{self, Event};
use skimview_core::mass::{self, Mass};
use skimview_core::measure::{self, Basis, Filter, Item};
use skimview_core::model::{FINE, Id, Model};
use skimview_core::render::Scene;
use skimview_core::{inspect, shot, stl};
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

fn masses(model: &Model) -> Vec<Mass> {
    mass::of(&|| panic!("triangles need no kernel"), "none.stl".as_ref(), model, &|| true).unwrap()
}

fn summary(model: &Model) -> serde_json::Value {
    inspect::summary(model, &Scene::of(model), &Matter { masses: &masses(model), features: &[], density: None })
}

fn block() -> Vec<u8> {
    exported(&model("block"))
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
        let mesh = stl::read(&exported(&before)).unwrap();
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
    let one = stl::read(&stl::write(&assembly, &[0]).unwrap()).unwrap();
    assert_eq!(one.corners.len() / 3, assembly.geometry[assembly.structure.instances()[0].body].as_ref().unwrap().triangles());
    assert!(!exported(&assembly).starts_with(b"solid"), "some programs would take it for text");
    // Only what is written has to be there.
    let mut missing = assembly.clone();
    missing.geometry[assembly.structure.instances()[1].body] = None;
    assert!(stl::write(&missing, &[0]).is_ok() && stl::write(&missing, &[0, 1]).unwrap_err().contains("not complete"));
    assert!(stl::write(&assembly, &[]).is_err(), "nobody could open a file without triangles");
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
        assert_eq!((seen, structures), (vec![FINE; if preview { 2 } else { 1 }], 1), "to look at, once more in a better order");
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
    assert_eq!((model.warnings(), &summary(&model)["mesh"]["closed"]), (vec![], &serde_json::Value::Null), "nobody has looked");
    model.find_edges().unwrap();
    assert_eq!(model.warnings(), ["3 open edges"]);
    let facts = summary(&model);
    assert_eq!((facts["mesh"]["open_edges"].as_u64(), facts["mesh"]["closed"].as_bool()), (Some(3), Some(false)));
}

/// The block is 10 x 20 x 30 mm around the origin.
#[test]
fn only_a_closed_mesh_has_a_volume() {
    let whole = |bytes: &[u8]| masses(&File::new("volume", bytes).open()).remove(0);
    let near = |mass: &Mass, volume: f64, center: DVec3| {
        let solid = mass.solid.clone().unwrap();
        assert!((solid.volume / volume - 1.).abs() < 1e-6 && solid.center.distance(center) < 1e-4, "{solid:?}");
        assert!((mass.area.clone().unwrap() / 2200. - 1.).abs() < 1e-6 && mass.basis == Basis::Sampled);
    };
    near(&whole(&block()), 6000., DVec3::ZERO);

    // Moved far away, and with two corners of each triangle swapped, so that all of them face inward.
    let changed = |change: &dyn Fn(usize, &mut [[f32; 3]])| {
        let mut bytes = block();
        for (i, record) in bytes[84..].as_chunks_mut::<50>().0.iter_mut().enumerate() {
            let mut corners: [[f32; 3]; 3] = bytemuck::pod_read_unaligned(&record[12..48]);
            change(i, &mut corners);
            record[12..48].copy_from_slice(bytemuck::bytes_of(&corners));
        }
        bytes
    };
    near(&whole(&changed(&|_, t| t.iter_mut().for_each(|c| c[0] += 10_000.))), 6000., dvec3(10_000., 0., 0.));
    near(&whole(&changed(&|_, t| t.swap(1, 2))), 6000., DVec3::ZERO);

    let refused = |bytes: &[u8], why: &str| {
        let mass = whole(bytes);
        assert!(mass.area.is_ok() && mass.solid.as_ref().unwrap_err().contains(why), "{mass:?}");
    };
    refused(&changed(&|i, t| if i == 0 { t.swap(1, 2) }), "do not agree on which side is out");
    refused(&changed(&|i, t| if i == 0 { t[2] = t[1] }), "has holes");
    refused(&changed(&|i, t| if i == 0 { t[0][0] = f32::NAN }), "could not be read");
    let twice = {
        let mut bytes = block();
        bytes.extend(block().split_off(84));
        bytes[80..84].copy_from_slice(&24u32.to_le_bytes());
        bytes
    };
    refused(&twice, "more than two triangles");
}

/// A piece that faces inward is a hollow if it lies inside of another. Anywhere else it is a mistake.
#[test]
fn pieces_that_face_inward() {
    let (none, all): (&[usize], &[usize]) = (&[], &std::array::from_fn::<_, 12, _>(|i| i));
    let solid = |each: &[(f32, f32, &[usize])]| masses(&cubes(each)).remove(0).solid;
    for turned in [none, all] {
        let both = solid(&[(0., 10., turned), (30., 10., turned)]).unwrap();
        assert!((both.volume - 2000.).abs() < 1e-6 && both.center.distance(dvec3(15., 0., 0.)) < 1e-6, "{both:?}");
    }
    for [outside, inside] in [[none, all], [all, none]] {
        let hollow = solid(&[(1., 10., outside), (2., 6., inside)]).unwrap();
        assert!((hollow.volume - (1000. - 216.)).abs() < 1e-6 && (hollow.center.x - (1000. - 2. * 216.) / 784.).abs() < 1e-6, "{hollow:?}");
    }
    for second in [(30., 10.), (4., 6.)] {
        let why = solid(&[(0., 10., none), (second.0, second.1, all)]).unwrap_err();
        assert!(why.contains("inside out"), "{second:?}: {why}");
    }
    let mut slotted = cubes(&[(0., 10., none), (-2., 2., all), (2., 2., all)]);
    slotted.find_edges().unwrap();
    assert_eq!(summary(&slotted)["mesh"]["hollows"], 2, "somebody who reads the volume has to know about them");
    // Two sides of nothing face neither way, whatever the rounding says.
    let mut flat = cubes(&[(0.1, 0.3, none)]);
    let sheet = [[0.1, 0.2, 0.3], [0.7, 0.2, 0.9], [0.4, 0.8, 0.1]];
    let corners = [flat.geometry[0].as_ref().unwrap().positions(), &sheet, &[sheet[0], sheet[2], sheet[1]]].concat();
    flat.geometry[0] = Some(stl::Mesh { corners, text: false, unreadable: 0 }.body().unwrap());
    assert!((masses(&flat)[0].solid.clone().unwrap().volume / 0.027 - 1.).abs() < 1e-5);
}

/// A unit makes the body larger, and an assembly can turn it.
#[test]
fn a_placed_body_has_its_volume_there() {
    let mut model = File::new("placed", &block()).open();
    model.structure.set_units(Some("in")).unwrap();
    let facts = summary(&model);
    let got = |name: &str| facts["whole"][name].as_f64().unwrap();
    assert!((got("volume") / (6000. * 25.4f64.powi(3)) - 1.).abs() < 1e-6 && (got("area") / (2200. * 25.4 * 25.4) - 1.).abs() < 1e-6, "{facts}");

    let turned = DAffine3 { translation: dvec3(100., 0., 0.), ..DAffine3::from_rotation_z(1.) };
    let step = common::placed("block", &[turned]);
    let mass = Mass { area: Ok(2200.), solid: Ok(mass::Solid { volume: 6000., center: dvec3(1., 0., 0.) }), basis: Basis::Exact };
    let solid = mass.placed(&Scene::of(&step).instances[0]).solid.unwrap();
    assert!((solid.volume - 6000.).abs() < 1e-6 && solid.center.distance(dvec3(100. + 1f64.cos(), 1f64.sin(), 0.)) < 1e-9, "{solid:?}");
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

fn report(model: &Model, items: &[&str]) -> serde_json::Value {
    let items: Vec<Item> = items.iter().map(|i| i.parse().unwrap()).collect();
    measure::report("none.stl".as_ref(), model, &Scene::of(model), &items, &|| true).unwrap()
}

#[test]
fn numbers_have_no_unit_until_somebody_says_it() {
    let mut model = File::new("units", &block()).open();
    let is = |model: &Model, numbers: [f64; 4], unit: &str| {
        let facts = report(model, &["b1"]);
        let got = [&facts["size"][0], &facts["size"][1], &facts["size"][2], &facts["area"]].map(|v| v.as_f64().unwrap());
        assert!(got.iter().zip(numbers).all(|(a, b)| (a / b - 1.).abs() < 1e-6) && facts["basis"] == "sampled", "{facts}");
        assert_eq!(model.structure.units(), unit);
    };
    is(&model, [10., 20., 30., 2200.], "file units");
    let facts = |model: &Model| summary(model);
    assert_eq!(facts(&model)["file"]["unit"], "not stated in the file");
    assert_eq!((facts(&model)["envelope"]["basis"].as_str(), facts(&model)["envelope"]["size"][2].as_f64()), (Some("sampled"), Some(30.)));

    model.structure.set_units(Some("in")).unwrap();
    is(&model, [254., 508., 762., 2200. * 25.4 * 25.4], "mm");
    assert_eq!(facts(&model)["file"]["unit"].as_str(), Some("in, as you said. The file does not state it"));
    model.structure.set_units(Some("mm")).unwrap();
    is(&model, [10., 20., 30., 2200.], "mm");
    model.structure.set_units(None).unwrap();
    is(&model, [10., 20., 30., 2200.], "file units");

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
        let facts = report(&model, &[&first, &other]);
        let get = |name: &str| facts[name].as_f64().unwrap_or_else(|| panic!("no {name} in {facts}"));
        let apart = (there - start).truncate().length();
        assert!((get("distance") - apart).abs() < 1e-4 && (get("axis_distance") - apart).abs() < 1e-4 && get("angle_degrees") == 0., "{facts}");
        assert_eq!(facts["basis"], "sampled", "an STL is never exact");
        found.push(apart.round());
    }
    found.sort_by(f64::total_cmp);
    assert_eq!(found, [10., 20., 22.]);
    let corners = report(&model, &["b1.e1.start", "b1.e1.end"]);
    assert!([10., 20., 30.].contains(&corners["distance"].as_f64().unwrap()), "{corners}");
}
