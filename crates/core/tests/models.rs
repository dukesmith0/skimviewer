//! The generated models' known answers, read from saved cache files.

mod common;

use common::model;
use glam::DAffine3;
use serde_json::Value;
use skimview_core::cache::{Cache, LIMIT};
use skimview_core::load::{self, Event};
use skimview_core::render::Scene;
use skimview_core::shot;

fn expected() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../benchmarks/generated/expected.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn info(name: &str) -> Value {
    let model = model(name);
    shot::info(&model, &Scene::of(&model), 0..usize::MAX)
}

#[test]
fn info_matches_the_known_answers() {
    for (file, want) in expected().as_object().unwrap() {
        let name = file.strip_suffix(".step").unwrap();
        if ["plate_5000_holes", "screws_10000", "bodies_1000_unique"].contains(&name) {
            continue; // too large to save
        }
        let got = info(name);
        assert_eq!(got["body_count"], want["bodies"], "{name}");
        assert_eq!(got["unique_shapes"], want["unique_bodies"], "{name}");
        assert_eq!(got["failed_faces"].as_array().unwrap().len(), 0, "{name}");
        for axis in 0..3 {
            let (got, want) = (got["envelope"]["size"][axis].as_f64().unwrap(), want["envelope_mm"][axis].as_f64().unwrap());
            assert!((got - want).abs() < 1e-6, "{name}: {got} mm instead of {want}");
        }
    }
}

#[test]
fn tree_names_and_colors_are_kept() {
    let want = &expected()["nested_assembly_colors.step"]["tree"]["top assembly"];
    let got = info("nested_assembly_colors");
    let mut bodies = got["bodies"].as_array().unwrap().iter();
    for group in ["straight", "rotated 90"] {
        for leaf in want[group].as_array().unwrap() {
            let body = bodies.next().unwrap();
            assert_eq!(body["path"], serde_json::json!(["top assembly", group, leaf]));
            let color = if leaf.as_str().unwrap().starts_with("bracket") { "#e61a1a" } else { "#1a33e6" };
            assert_eq!(body["color"], color, "{leaf}");
        }
    }
    assert!(bodies.next().is_none());
}

/// The only fast test that starts the kernel.
#[test]
fn the_kernel_gives_the_same_model_as_the_saved_file() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../benchmarks/generated/nested_assembly_colors.step");
    let folder = std::env::temp_dir().join(format!("skimview-smoke-{}", std::process::id()));
    let cache = Cache::new(folder.clone(), LIMIT);
    let kernel = common::kernel();
    let mut arrived = 0;
    let fresh = load::open_with(&kernel, &cache, file.as_ref(), false, &mut |e| {
        arrived += usize::from(matches!(e, Event::Body(_)));
        true
    }).unwrap();
    let again = load::open_with(&kernel, &cache, file.as_ref(), false, &mut |_| panic!("the kernel was started for a cached file")).unwrap();
    std::fs::remove_dir_all(&folder).ok();
    let saved = model("nested_assembly_colors");
    assert_eq!(arrived, 2);
    for other in [&fresh, &again] {
        assert_eq!((&other.structure, &other.summary), (&saved.structure, &saved.summary));
        for (a, b) in other.geometry.iter().flatten().zip(saved.geometry.iter().flatten()) {
            assert_eq!((a.faces(), a.edges(), a.positions()), (b.faces(), b.edges(), b.positions()));
        }
    }
}

#[test]
fn exact_sizes_are_in_the_tables() {
    let pi = std::f64::consts::PI;
    let area = |name: &str, kind: u32| -> f64 {
        let model = model(name);
        model.geometry.iter().flatten().flat_map(|g| g.faces()).filter(|f| f.kind == kind).map(|f| f.area).sum()
    };
    for (name, kind, want) in [
        ("block", 1, 2. * (200. + 300. + 600.)),
        ("cylinder", 2, 2. * pi * 5. * 20.),
        ("cylinder", 1, 2. * pi * 25.),
        ("sphere", 4, 4. * pi * 144.),
        ("torus", 5, 4. * pi * pi * 20. * 5.),
    ] {
        let got = area(name, kind);
        assert!((got - want).abs() < 1e-6 * want, "{name}: {got} instead of {want}");
    }
    let cylinder = model("cylinder");
    let g = cylinder.geometry[0].as_ref().unwrap();
    let side = g.faces().iter().find(|f| f.kind == 2).unwrap();
    assert!((side.radius - 5.).abs() < 1e-9);
    let circles: Vec<f64> = g.edges().iter().filter(|e| e.kind == 2).map(|e| e.length).collect();
    assert_eq!(circles.len(), 2);
    assert!(circles.iter().all(|l| (l - 10. * pi).abs() < 1e-6), "{circles:?}");
}

#[test]
fn turned_bodies_have_their_true_size() {
    let turned = |place| {
        let model = common::placed("cylinder", &[place]); // radius 5, height 20
        let facts = shot::info(&model, &Scene::of(&model), 0..usize::MAX);
        let envelope = &facts["bodies"][0]["envelope"];
        let size: Vec<f64> = envelope["size"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        (size, envelope["exact"].as_bool().unwrap())
    };
    let close = |size: &[f64], expected: [f64; 3], slack: f64| size.iter().zip(expected).all(|(a, b)| (a - b).abs() <= slack);
    let (size, exact) = turned(DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_4));
    assert!(close(&size, [10., 10., 20.], 0.1) && !exact, "{size:?}");
    let (size, exact) = turned(DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2));
    assert!(close(&size, [10., 20., 10.], 1e-6) && exact, "{size:?}");
}
