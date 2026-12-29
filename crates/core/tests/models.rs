//! The generated models' known answers, read from saved cache files.

mod common;

use common::model;
use glam::{DAffine3, dvec3};
use serde_json::{Value, json};
use skimview_core::cache::{Cache, LIMIT};
use skimview_core::inspect::Matter;
use skimview_core::load::{self, Event};
use skimview_core::mass::{Mass, Solid};
use skimview_core::measure::{self, Basis, Filter};
use skimview_core::render::Scene;
use skimview_core::model::{Id, Model, Part, Stated};
use skimview_core::{features, inspect, shot};

fn expected() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../benchmarks/generated/expected.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// Long numbers. The saved models have no exact geometry to work out the real ones, which tests/kernel.rs does.
fn some_masses(model: &Model) -> Vec<Mass> {
    let solid = Solid { volume: 123_456_789.123_456, center: dvec3(-1234.567891, -2345.678912, -3456.789123) };
    vec![Mass { area: Ok(1_234_567.891_234), solid: Ok(solid), basis: Basis::Sampled }; model.structure.bodies.len()]
}

fn summary(model: &Model) -> Value {
    inspect::summary(model, &Scene::of(model), &Matter { masses: &some_masses(model), features: &features::of(model), density: Some(7850.123) })
}

fn group(model: &Model, name: &str) -> Vec<Value> {
    serde_json::from_value(inspect::group(model, &Scene::of(model), &Matter { masses: &some_masses(model), features: &[], density: None }, name, 0..usize::MAX).unwrap()["list"].take()).unwrap()
}

#[test]
fn the_summary_matches_the_known_answers() {
    for (file, want) in expected().as_object().unwrap() {
        let name = file.strip_suffix(".step").unwrap();
        if ["plate_5000_holes", "screws_10000", "bodies_1000_unique"].contains(&name) {
            continue; // too large to save
        }
        let model = model(name);
        let got = summary(&model);
        assert_eq!(got["bodies"], want["bodies"], "{name}");
        assert_eq!(got["different_parts"], want["unique_bodies"], "{name}");
        assert_eq!(shot::failed_faces(&model, &Scene::of(&model)), [], "{name}");
        assert_eq!(got["envelope"]["basis"], "exact", "{name}");
        for axis in 0..3 {
            let (got, want) = (got["envelope"]["size"][axis].as_f64().unwrap(), want["envelope_mm"][axis].as_f64().unwrap());
            assert!((got - want).abs() < 1e-6, "{name}: {got} mm instead of {want}");
        }
    }
}

#[test]
fn tree_names_and_colors_are_kept() {
    let want = &expected()["nested_assembly_colors.step"]["tree"]["top assembly"];
    let mut bodies = group(&model("nested_assembly_colors"), "bodies").into_iter();
    for group in ["straight", "rotated 90"] {
        for leaf in want[group].as_array().unwrap() {
            let body = bodies.next().unwrap();
            assert_eq!((&body["name"], body["in"].as_str()), (leaf, Some(group)));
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
fn turned_bodies_have_their_true_size() {
    let turned = |place| {
        let model = common::placed("cylinder", &[place]); // radius 5, height 20
        let body = group(&model, "bodies").remove(0);
        let size: Vec<f64> = body["size"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        (size, body["size_basis"].is_null())
    };
    let close = |size: &[f64], expected: [f64; 3], slack: f64| size.iter().zip(expected).all(|(a, b)| (a - b).abs() <= slack);
    let (size, exact) = turned(DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_4));
    assert!(close(&size, [10., 10., 20.], 0.1) && !exact, "{size:?}");
    let (size, exact) = turned(DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2));
    assert!(close(&size, [10., 20., 10.], 1e-6) && exact, "{size:?}");
}

/// Whoever made the file can write anything into it, and as much as they like.
#[test]
fn a_summary_is_short_whatever_the_file_holds() {
    let mut huge = common::placed("nested_assembly_colors", &vec![DAffine3::IDENTITY; 10_000]);
    let long = |i: usize| format!("{i}{}", "ä".repeat(1000));
    huge.structure.bodies = (0..huge.structure.bodies.len()).map(|i| Part { name: long(i), material: long(i), description: long(i), properties: vec![(long(0), long(1)); 500], ..Default::default() }).collect();
    huge.structure.nodes.iter_mut().enumerate().for_each(|(i, n)| (n.name, n.body) = (long(i), i as i32 % 2));
    for text in [&mut huge.structure.file.name, &mut huge.structure.file.schema, &mut huge.structure.file.system, &mut huge.structure.file.date, &mut huge.structure.file.unit] {
        *text = long(7);
    }
    let length = summary(&huge).to_string().len();
    assert!(length < 1800, "{length} bytes"); // a hash, units and warnings still have to fit below 2048
    let part = &group(&huge, "parts")[0];
    assert!(part["copies"] == 5000 && part.to_string().len() < 20_000, "{part}");
    for (name, _) in expected().as_object().unwrap().iter().filter(|(n, _)| !["plate_5000_holes", "screws_10000", "bodies_1000_unique"].contains(&n.strip_suffix(".step").unwrap())) {
        let length = summary(&model(name.strip_suffix(".step").unwrap())).to_string().len();
        assert!(length < 1800, "{name}: {length} bytes");
    }
}

/// A mass needs a density that somebody stated. Without one there is a reason, and never a guess.
#[test]
fn a_mass_says_which_density_was_used() {
    let mut parts = common::model("nested_assembly_colors");
    let whole = |model: &Model, masses: &[Mass], density| inspect::summary(model, &Scene::of(model), &Matter { masses, features: &features::of(model), density })["whole"].take();
    let liter = Mass { area: Ok(60_000.), solid: Ok(Solid { volume: 1e6, center: dvec3(1., 2., 3.) }), basis: Basis::Exact };
    let masses = vec![liter.clone(); parts.structure.bodies.len()];
    let none = whole(&parts, &masses, None);
    assert_eq!((none["volume"].as_f64(), none["density"].as_str(), none["basis"].as_str()), (Some(6e6), None, Some("exact")), "{none}");
    assert!(none["mass_kg"].as_str().unwrap().contains("the file states no density"));
    let steel = whole(&parts, &masses, Some(7850.));
    assert_eq!((steel["mass_kg"].as_f64(), steel["density"].as_str()), (Some(47.1), Some("7850 kg/m³, as you said")));

    parts.structure.bodies[0].properties = vec![("Density".into(), "1000 kg m^-3".into())];
    assert!(whole(&parts, &masses, None)["mass_kg"].is_string(), "one part is not enough");
    parts.structure.bodies.iter_mut().for_each(|b| b.properties = vec![("Density".into(), "1000 kg m^-3".into())]);
    let stated = whole(&parts, &masses, None);
    assert_eq!((stated["mass_kg"].as_f64(), stated["density"].as_str()), (Some(6.), Some("stated in the file, for each part")));

    // One body that is not closed: no total, and it is named. The area is still known.
    let mut open = masses;
    open[parts.structure.instances()[1].body].solid = Err("its surface is not closed".into());
    let some = whole(&parts, &open, Some(7850.));
    let why = some["volume"].as_str().unwrap();
    assert!(why.starts_with("not available: b") && why.contains("b2") && why.ends_with("its surface is not closed"), "{why}");
    assert!(some["area"].is_number() && some["mass_kg"].is_null() && some["center_of_mass"].is_null(), "{some}");
}

/// Of one copy, as large as it is there, and rounded as in the list of bodies.
#[test]
fn the_largest_parts_have_their_volumes() {
    let largest = |model: &Model, masses: &[Mass]| inspect::summary(model, &Scene::of(model), &Matter { masses, features: &features::of(model), density: None })["largest_parts"].take();
    let mass = |volume, basis| Mass { area: Ok(1.), solid: Ok(Solid { volume, center: dvec3(0., 0., 0.) }), basis };
    let parts = model("nested_assembly_colors");
    let is = |masses: &[Mass], volumes: [Value; 2], bases: [Value; 2]| {
        let got = largest(&parts, masses);
        // The bracket is the larger part, and the first body.
        assert_eq!((&got[0]["ids"], got.as_array().unwrap().len()), (&json!("b1, b4"), 2), "{got}");
        for i in 0..2 {
            assert_eq!((&got[i]["volume"], &got[i]["volume_basis"]), (&volumes[i], &bases[i]), "{got}");
        }
    };
    let (exact, sampled) = (Basis::Exact, Basis::Sampled);
    for basis in [exact, sampled] {
        is(&[mass(12_345_678.9, basis), mass(6000., basis)], [json!(12_345_679), json!(6000)], [json!(null), json!(null)]);
    }
    // The answer names the worse one for the whole file.
    is(&[mass(1., exact), mass(2., sampled)], [json!(1), json!(2)], [json!("exact"), json!(null)]);
    let open = Mass { solid: Err("its surface is not closed".into()), ..mass(1., exact) };
    is(&[open, mass(2., exact)], [json!("not available: its surface is not closed"), json!(2)], [json!(null), json!(null)]);
    // Without the whole area, no basis is named, and what has none counts as exact.
    let unsure = Mass { area: Err("nobody knows".into()), ..mass(1., sampled) };
    is(&[unsure, mass(2., exact)], [json!(1), json!(2)], [json!("sampled"), json!(null)]);

    // The block is 10 x 20 x 30 mm.
    for (place, volume, size) in [
        (DAffine3::from_scale(dvec3(2., 2., 2.)), 48_000, [20, 40, 60]),
        (DAffine3::from_scale(dvec3(-1., 1., 1.)), 6000, [10, 20, 30]),
    ] {
        let got = largest(&common::placed("block", &[place]), &[mass(6000., exact)]);
        assert_eq!((&got[0]["volume"], &got[0]["size"]), (&json!(volume), &json!(size)), "{got}");
    }
}

/// A note may name the material, but whoever asks has to read it.
#[test]
fn notes_are_counted_and_listed_once() {
    let mut parts = common::model("nested_assembly_colors");
    let before = summary(&parts);
    assert_eq!((&before["materials"], &before["notes"]), (&json!("not available"), &json!(null)));
    let note = |value: &str, bodies: &[u32]| Stated { name: "note".into(), value: value.into(), bodies: bodies.into(), ..Default::default() };
    parts.structure.file.stated.extend([note("4X R", &[]), note(" 4X R", &[]), note(" ", &[]), note("304 SST", &[0]), note("304 SST", &[1])]);
    let after = summary(&parts);
    let rows = group(&parts, "metadata");
    assert_eq!((&rows[0]["name"], &rows[0]["of"]), (&json!("note"), &json!("file")), "not behind dozens of saved views");
    let listed: Vec<_> = rows.into_iter().filter(|row| row["name"] == "note").map(|row| row["value"].clone()).collect();
    assert_eq!((&after["notes"], listed), (&json!(2), vec![json!("4X R"), json!("304 SST")]));
    assert!(after["materials"].as_str().unwrap().contains("expand metadata"), "{after}");
    parts.structure.bodies[0].material = "steel".into();
    assert_eq!(summary(&parts)["materials"], json!(["steel"]));
}

#[test]
fn what_was_left_out_is_said() {
    let parts = common::model("nested_assembly_colors");
    let masses = some_masses(&parts);
    let group = |name, range| inspect::group(&parts, &Scene::of(&parts), &Matter { masses: &masses, features: &[], density: None }, name, range);
    let some = group("bodies", 1..3).unwrap();
    assert_eq!((some["count"].as_u64(), some["list"].as_array().unwrap().len(), some["list"][0]["id"].as_str()), (Some(6), 2, Some("b2")));
    assert!(group("holes", 0..9).unwrap_err().contains("parts, bodies, features, radii, file"));
}

/// Whoever asks for only some fields gets an error for a name that is not in these lists.
#[test]
fn every_field_of_an_entry_is_known() {
    let mut seen = 0;
    let mut known = |entries: &Value, fields: &[&str]| {
        for name in entries.as_array().unwrap().iter().flat_map(|e| e.as_object().unwrap().keys()) {
            assert!(fields.contains(&name.as_str()), "{name} is not in {fields:?}");
            seen += 1;
        }
    };
    for name in ["features", "inch_block", "nested_assembly_colors", "cone", "torus", "sphere", "spline_cylinder"] {
        let mut model = model(name);
        let part = &mut model.structure.bodies[0];
        (part.description, part.material, part.layers) = ("a".into(), "b".into(), vec!["c".into()]);
        part.properties = (0..21).map(|i| (i.to_string(), "d".into())).collect();
        let (scene, masses) = (Scene::of(&model), some_masses(&model));
        let matter = Matter { masses: &masses, features: &features::of(&model), density: Some(7850.) };
        for group in inspect::GROUPS.into_iter().filter(|g| *g != "file") {
            known(&inspect::group(&model, &scene, &matter, group, 0..usize::MAX).unwrap()["list"], inspect::fields(group));
        }
        known(&measure::list(&model, &scene, Filter::default(), 0..usize::MAX).unwrap()["faces"], measure::FACE_FIELDS);
        known(&measure::neighbors(&model, &scene, Id::Face(0, 0), None, Filter::default(), 0..usize::MAX).unwrap()["faces"], measure::FACE_FIELDS);
    }
    assert!(seen > 500, "{seen}");
}

/// All bodies of a cached model are in one block of memory. Counted once for each body, a large assembly had gigabytes.
#[test]
fn the_bodies_of_a_model_are_as_large_as_its_file() {
    for name in ["block", "nested_boxes", "nested_assembly_colors"] {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name).with_extension("skim").metadata().unwrap().len() as usize;
        let bodies: usize = model(name).geometry.iter().flatten().map(|g| g.size()).sum();
        assert!((file / 2..=file).contains(&bodies), "{name}: {bodies} of {file} bytes");
    }
}
