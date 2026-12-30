//! How faces meet, and holes, fillets, chamfers and pockets by name. The sizes are those set in benchmarks/generated/generate.py.

mod common;

use common::model;
use glam::{DAffine3, dvec3};
use serde_json::{Value, json};
use skimview_core::features::{self, Bend};
use skimview_core::inspect::{self, Matter};
use skimview_core::measure::{self, Filter};
use skimview_core::model::{FACE_KINDS, Id, Model};
use skimview_core::render::Scene;

fn bends(name: &str) -> Vec<(Bend, f64)> {
    let model = model(name);
    model.geometry.iter().flatten().flat_map(features::joints).flatten().map(|j| (j.bend, j.turn)).collect()
}

fn found(model: &Model, name: Option<&str>) -> Vec<Value> {
    let matter = Matter { masses: &[], features: &features::of(model), density: None };
    let mut facts = inspect::features(model, &Scene::of(model), &matter, None, name, 0..usize::MAX).unwrap();
    assert!(facts["names"].as_str().unwrap().starts_with("inferred"));
    serde_json::from_value(facts["list"].take()).unwrap()
}

#[test]
fn edges_know_how_their_faces_meet() {
    let block = bends("block");
    assert!(block.len() == 12 && block.iter().all(|(bend, turn)| *bend == Bend::Convex && (turn - 90.).abs() < 1e-3), "{block:?}");
    // Two hollow boxes and a full one: 12 edges on each of the three outsides, and 12 on each of the two insides.
    let count = |list: &[(Bend, f64)], kind| list.iter().filter(|(b, _)| *b == kind).count();
    let boxes = bends("nested_boxes");
    assert_eq!((count(&boxes, Bend::Convex), count(&boxes, Bend::Concave), boxes.len()), (36, 24, 60));
    // The rims of a hole are as sharp as those of a pin.
    assert!(bends("inch_block").iter().chain(&bends("cylinder")).chain(&bends("spline_cylinder")).all(|(bend, _)| *bend == Bend::Convex));
    assert!(bends("sphere").is_empty() && bends("torus").is_empty());
    // The seams of a tip in two halves are smooth, although the tip itself has no direction.
    let halves = model("halves");
    let g = halves.geometry[0].as_ref().unwrap();
    let cones: Vec<_> = features::joints(g).into_iter().flatten().filter(|j| j.faces.iter().all(|f| FACE_KINDS[g.faces()[*f as usize].kind as usize] == "cone")).collect();
    assert!(!cones.is_empty() && cones.iter().all(|j| j.bend == Bend::Tangent), "{cones:?}");
    let plate = bends("features");
    assert!([Bend::Convex, Bend::Concave, Bend::Tangent].into_iter().all(|kind| count(&plate, kind) > 0) && count(&plate, Bend::Unknown) == 0, "{plate:?}");
}

#[test]
fn each_feature_has_its_name_and_sizes() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../benchmarks/generated/expected.json");
    let expected: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let near = |a: &Value, b: &Value| match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-3,
        _ => a == b,
    };
    let check = |name: &str| {
        let list = found(&model(name), None);
        let named: Vec<&Value> = list.iter().filter(|f| f["feature"] != "unknown").collect();
        let wanted = expected[format!("{name}.step")]["features"].as_array().unwrap();
        for want in wanted {
        let fits = |f: &&&Value| want.as_object().unwrap().iter().all(|(name, value)| match value.as_array() {
            Some(place) => place.iter().zip(f[name][0].as_array().unwrap()).all(|(a, b)| near(a, b)),
            None => near(value, &f[name]),
        });
            assert_eq!(named.iter().filter(fits).count(), 1, "{want} in {named:#?}");
        }
        assert_eq!(named.len(), wanted.len(), "{named:#?}");
        list
    };
    assert!(check("halves").iter().all(|f| f["feature"] != "unknown"));
    // What stands in the middle of a round groove cannot be drilled away. Pins beside the middle can stay in a hole, and the round
    // outside of a part, where rounded edges lead from the floor of a stepped hole, is no boss in it.
    let list = check("grooves");
    let around = |list: &[Value]| list.iter().filter(|f| f["why"] == "round inside, around a boss").map(|f| f["count"].as_u64().unwrap()).sum::<u64>();
    assert_eq!(around(&list), 2, "{list:#?}");
    // A mark or a groove in the floor leaves a hole what it is, and a boss can have a step or a long chamfer.
    let floors = check("floors");
    assert_eq!(around(&floors), 3, "{floors:#?}");
    // Islands do not change the depth, and a step in the outline does.
    let depth = |length: u32| &list.iter().find(|f| f["length"] == length).unwrap()["depth"];
    assert_eq!((depth(30), depth(20)), (&json!(6), &json!([8, 12])));
    let list = check("features");
    // A hole goes down into the plate, and has the reason beside its name.
    let hole = list.iter().find(|f| f["diameter"] == 8).unwrap();
    assert_eq!((&hole["axis"], hole["why"].as_str()), (&json!([0, 0, -1]), Some("a full cylinder inside the material, open at both ends")));
    // All places of up to eight equal ones, else a few, and how many are left out.
    let places = |radius: u32| list.iter().find(|f| f["radius"] == radius).map(|f| (f["at"].as_array().unwrap().len(), f["count"].as_u64(), f["more_at"].as_u64())).unwrap();
    assert_eq!((places(1), places(5)), ((8, Some(8), None), (1, Some(1), None)));
    assert_eq!([1, 8, 9, 5000].map(inspect::places), [1, 8, 3, 3]);
    // The boss and the dimple are no hole, and are not kept quiet.
    let unknown: Vec<&str> = list.iter().filter(|f| f["feature"] == "unknown").map(|f| f["why"].as_str().unwrap()).collect();
    assert!(unknown.len() == 2 && unknown.iter().any(|w| w.contains("a boss")) && unknown.iter().any(|w| w.contains("a sphere")), "{unknown:?}");
}

#[test]
fn simple_parts_have_the_features_one_sees() {
    let names = |name: &str| found(&model(name), None).iter().map(|f| format!("{} {}", f["count"], f["feature"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(names("inch_block"), ["1 through hole"]);
    assert_eq!(names("tiny"), ["1 through hole"]);
    let hole = &found(&model("inch_block"), Some("hole"))[0];
    assert_eq!((hole["diameter"].as_f64(), hole["depth"].as_f64()), (Some(12.7), Some(76.2)));
    assert!(found(&model("inch_block"), Some("fillet")).is_empty());
    // The inside of a closed box is no pocket.
    for plain in ["block", "nested_boxes", "trimmed_distance"] {
        assert!(names(plain).is_empty(), "{plain}: {:?}", names(plain));
    }
    for outside in ["cylinder", "cone", "sphere", "torus", "spline_cylinder"] {
        assert_eq!(names(outside), ["1 unknown"], "{outside}");
    }
}

/// An assembly can mirror a part, turn it and make it larger.
#[test]
fn a_placed_copy_has_the_same_features() {
    let mirrored = DAffine3 { translation: dvec3(500., 0., 0.), ..DAffine3::from_rotation_x(1.) * DAffine3::from_scale(dvec3(-2., 2., 2.)) };
    let one = found(&model("features"), None);
    let two = found(&common::placed("features", &[DAffine3::IDENTITY, mirrored]), None);
    let without_size = one.iter().filter(|f| f["feature"] == "unknown").count();
    assert_eq!((two.len(), without_size), (2 * one.len() - without_size, 2), "the larger ones are entries of their own, if they have a size");
    let hole = |list: &[Value], diameter: f64| list.iter().find(|f| f["counterbore_diameter"] == diameter).unwrap().clone();
    let (small, large) = (hole(&two, 12.), hole(&two, 24.));
    assert_eq!((small["depth"].as_f64(), large["depth"].as_f64(), large["feature"].as_str()), (Some(20.), Some(40.), Some("through hole")));
    assert!(large["faces"].as_str().unwrap().starts_with("b2.f"));
}

#[test]
fn a_missing_face_leaves_no_guess() {
    let hole = |face: usize| found(&common::without_face("inch_block", face), None).iter().map(|f| f["feature"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let block = model("inch_block");
    let ends: Vec<usize> = block.geometry[0].as_ref().unwrap().faces().iter().enumerate().filter(|(_, f)| f.kind == 1 && f.axis[2].abs() > 0.9).map(|(i, _)| i).collect();
    assert_eq!(ends.len(), 2);
    for face in ends {
        assert_eq!(hole(face), ["unknown"], "it could go through or not");
    }
}

#[test]
fn neighbors_of_a_face() {
    let model = model("features");
    let scene = Scene::of(&model);
    // The floor of the sharp pocket, 20 x 12 mm, has four walls.
    let g = model.geometry[0].as_ref().unwrap();
    let floor = (0..g.faces().len() as u32).find(|f| {
        let around = measure::neighbors(&model, &scene, Id::Face(0, *f), Some(Bend::Concave), Filter::default(), 0..99).unwrap();
        around["count"] == 4 && (g.faces()[*f as usize].area - 240.).abs() < 1e-6
    });
    let floor = Id::Face(0, floor.unwrap_or_else(|| panic!("no floor in {floor:?}")));
    let ask = |bend, filter, range| measure::neighbors(&model, &scene, floor, bend, filter, range).unwrap();
    let all = ask(None, Filter::default(), 0..99);
    assert_eq!((all["count"].as_u64(), all["next_to"].as_str()), (Some(4), Some(floor.to_string().as_str())));
    assert!(all["faces"].as_array().unwrap().iter().all(|f| f["type"] == "plane" && f["edges"]["concave"].as_str().unwrap().starts_with("b1.e")), "{all}");
    assert_eq!(ask(Some(Bend::Convex), Filter::default(), 0..99)["count"], 0);
    assert_eq!(ask(None, Filter { kind: Some("cylinder"), ..Default::default() }, 0..99)["count"], 0);
    let some = ask(None, Filter::default(), 1..3);
    assert_eq!((some["count"].as_u64(), some["faces"].as_array().unwrap().len()), (Some(4), 2));

    let error = |id: &str| measure::neighbors(&model, &scene, id.parse().unwrap(), None, Filter::default(), 0..9).unwrap_err();
    assert!(error("b1.f99").contains("has f1 to f42") && error("b1").contains("not a face") && error("b9").contains("No body b9"));
}
