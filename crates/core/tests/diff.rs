//! What changed between two versions of a model.

mod common;

use common::{altered, failed_face, mesh, model, nodes};
use glam::{DAffine3, DVec3, dvec3};
use serde_json::{Value, json};
use skimview_core::diff::{Side, report};
use skimview_core::features;
use skimview_core::inspect::Matter;
use skimview_core::mass::{Mass, Solid};
use skimview_core::measure::Basis;
use skimview_core::model::Model;
use skimview_core::render::Scene;
use std::ops::Range;

/// Volume and area are given, because the kernel is not there.
fn diff_some(old: (&Model, f64), new: (&Model, f64), range: Range<usize>) -> Result<Value, String> {
    let [(a, x), (b, y)] = [old, new].map(|(model, volume)| {
        let mass = Mass { area: Ok(100.), solid: Ok(Solid { volume, center: DVec3::ZERO }), basis: Basis::Exact };
        (model, (vec![mass; model.geometry.len()], features::of(model), Scene::of(model)))
    });
    fn side<'a>(model: &'a Model, (masses, features, scene): &'a (Vec<Mass>, Vec<Vec<features::Feature>>, Scene)) -> Side<'a> {
        Side { model, scene, matter: Matter { masses, features, density: None } }
    }
    report(&side(a, &x), &side(b, &y), range)
}

fn diff(old: &Model, new: &Model) -> Value {
    diff_some((old, 5.), (new, 5.), 0..99).unwrap()
}

#[test]
fn the_same_file_has_no_difference() {
    for name in ["features", "nested_assembly_colors", "torus"] {
        let facts = diff(&model(name), &model(name));
        assert_eq!((&facts["same"], &facts["count"], &facts["whole"]), (&json!(true), &json!(0), &json!({})), "{name}: {facts}");
    }
}

#[test]
fn a_face_without_triangles_is_equal_to_itself() {
    let lost = || failed_face("features", 7);
    assert_eq!(diff(&lost(), &lost())["same"], true);
    let facts = diff(&model("features"), &lost());
    assert_eq!((&facts["list"][0]["faces_only_in_old"], &facts["list"][0]["same_faces"]), (&"b1.f8".into(), &41.into()), "{facts:#}");
}

#[test]
fn an_edited_part_says_what_it_was_and_is() {
    // A plate with holes, and a block without: nothing but the name and the place is the same.
    let (plate, mut block) = (model("inch_block"), model("block"));
    block.structure.nodes = plate.structure.nodes.clone();
    let facts = diff_some((&plate, 98_000.), (&block, 6000.), 0..9).unwrap();
    let entry = &facts["list"][0];
    assert_eq!((&facts["same"], &facts["bodies"], &entry["change"]), (&json!(false), &json!({"changed": 1, "same": 0}), &json!("changed")));
    assert_eq!((&entry["old"], &entry["new"], &entry["volume"], &entry["faces"], &entry["area"]), (&json!("b1"), &json!("b1"), &json!([98_000., 6000.]), &json!([7, 6]), &Value::Null));
    assert_eq!(entry["features_only_in_old"], json!([{"feature": "through hole", "count": 1, "diameter": 12.7, "depth": 76.2}]));
    assert_eq!((&entry["faces_only_in_old"], &entry["same_faces"], &entry["features_only_in_new"]), (&json!("b1.f1-f7"), &json!(0), &Value::Null));
    assert_eq!(facts["whole"]["volume"], json!([98_000., 6000.]));
}

#[test]
fn bodies_find_each_other() {
    let old = model("nested_assembly_colors"); // b1 and b4 are brackets, the others pins
    // One pin moves, one is renamed, one is gone, and there is one more.
    let mut new = model("nested_assembly_colors");
    let pins: Vec<usize> = new.structure.nodes.iter().enumerate().filter(|(_, n)| n.name.starts_with("pin")).map(|(i, _)| i).collect();
    new.structure.nodes[pins[0]].transform.as_mut().unwrap()[3] += 1.5;
    new.structure.nodes[pins[1]].name = "other pin".into();
    let facts = diff(&old, &new);
    let changes: Vec<_> = facts["list"].as_array().unwrap().iter().map(|e| (e["change"].as_str().unwrap(), e["new"].as_str().unwrap())).collect();
    assert_eq!((&facts["bodies"], changes.len()), (&json!({"moved": 1, "renamed": 1, "same": 4}), 2), "{facts}");
    assert!(facts["list"][0]["moved_by"].as_array().unwrap().iter().any(|v| v.as_f64().unwrap().abs() == 1.5), "{facts}");
    assert_eq!((&facts["list"][1]["old_name"].is_string(), &facts["list"][1]["name"]), (&true, &json!("other pin")));

    let block = |places: &[DAffine3]| {
        let mut model = model("block");
        model.structure.nodes = nodes(places);
        model
    };
    let row = |n: usize| (0..n).map(|i| DAffine3::from_translation(dvec3(i as f64 * 50., 0., 0.))).collect::<Vec<_>>();
    let facts = diff(&block(&row(3)), &block(&row(5)));
    assert_eq!((&facts["bodies"], &facts["list"][0]["new"], &facts["list"][0]["size"], &facts["whole"]["volume"]), (&json!({"added": 2, "same": 3}), &json!("b4"), &json!([10., 20., 30.]), &json!([15., 25.])));
    let facts = diff_some((&block(&row(5)), 5.), (&block(&row(3)), 5.), 1..2).unwrap();
    assert_eq!((&facts["bodies"], facts["list"].as_array().unwrap().len(), &facts["list"][0]["old"], &facts["count"]), (&json!({"removed": 2, "same": 3}), 1, &json!("b5"), &json!(2)));
    // Turned around, with everything else the same.
    let facts = diff(&block(&row(1)), &block(&[DAffine3::from_rotation_z(1.)]));
    assert_eq!((&facts["list"][0]["change"], &facts["list"][0]["turned"]), (&json!("moved"), &json!(true)));
}

#[test]
fn one_changed_face_is_found() {
    let facts = diff(&model("features"), &altered("features", |_, faces, _, _| faces[7].area *= 1.001));
    let entry = &facts["list"][0];
    assert_eq!((&entry["change"], &entry["same_faces"], &entry["faces_only_in_old"], &entry["faces_only_in_new"]), (&json!("changed"), &json!(41), &json!("b1.f8"), &json!("b1.f8")));
}

/// When the whole model grows, every round face gets other triangles.
#[test]
fn other_triangles_are_no_change() {
    for name in ["cylinder", "torus", "features", "spline_cylinder"] {
        let coarse = altered(name, |_, _, positions, _| positions.iter_mut().flatten().for_each(|v| *v *= 0.999));
        let facts = diff(&model(name), &coarse);
        assert_eq!(facts["same"], true, "{name}: {facts}");
    }
}

#[test]
fn a_face_without_edges_that_was_moved_is_found() {
    let facts = diff(&model("torus"), &altered("torus", |_, faces, _, _| faces[0].origin[0] += 0.5));
    assert_eq!(facts["list"][0]["change"], "changed", "{facts}");
}

#[test]
fn two_meshes() {
    let facts = diff(&mesh("cylinder", 0), &mesh("cylinder", 0));
    assert_eq!(facts["same"], true, "{facts}");
    let facts = diff(&mesh("cylinder", 0), &mesh("cylinder", 2));
    let triangles = facts["list"][0]["triangles"].as_array().unwrap();
    assert!(facts["list"][0]["change"] == "changed" && triangles[0].as_u64().unwrap() == triangles[1].as_u64().unwrap() + 2, "{facts}");
    assert!(diff_some((&mesh("block", 0), 1.), (&model("block"), 1.), 0..1).unwrap_err().contains("same kind"));
}

/// The two edited models, with what benchmarks/generated/generate.py says about them.
#[test]
fn edited_models_against_their_known_changes() {
    let facts = diff(&model("features"), &model("features_v2"));
    let entry = &facts["list"][0];
    assert_eq!((&facts["count"], &entry["change"], &entry["faces"], &facts["whole"]["faces"]), (&json!(1), &json!("changed"), &json!([42, 41]), &json!([42, 41])));
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../benchmarks/generated/expected.json");
    let expected: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for (side, name) in [(1, "features_only_in_old"), (2, "features_only_in_new")] {
        let changed = expected["features_v2.step"]["changed_features"].as_array().unwrap().iter();
        let want: Vec<Value> = changed.map(|c| { let mut out = c[side].clone(); (out["feature"], out["count"]) = (c[0].clone(), json!(1)); out }).collect();
        let got = entry[name].as_array().unwrap();
        // 8 is 8.0 here.
        let same = |a: &Value, b: &Value| a.as_object().unwrap().iter().all(|(k, v)| v.as_f64().map_or(v == &b[k], |x| b[k].as_f64() == Some(x)));
        assert!(got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| same(w, g))), "{name}: {got:?} instead of {want:?}");
    }

    let facts = diff(&model("nested_assembly_colors"), &model("nested_assembly_colors_v2"));
    assert_eq!((&facts["bodies"], &facts["list"][0]["name"]), (&json!({"added": 1, "same": 6}), &expected["nested_assembly_colors_v2.step"]["added"][0]));
}
