//! What changed between two versions of a model.

mod common;

use common::{altered, cubes, failed_face, mesh, model, nodes};
use glam::{DAffine3, DVec3, dvec3};
use serde_json::{Value, json};
use skimview_core::diff::{Side, report};
use skimview_core::features::{self, Feature};
use skimview_core::inspect::Matter;
use skimview_core::mass::{Mass, Solid};
use skimview_core::measure::Basis;
use skimview_core::model::{FACE_APPROXIMATE, FACE_KINDS, FACE_ROUGH_AREA, Face, Model};
use skimview_core::render::Scene;
use skimview_core::stl;
use std::ops::Range;

/// Volume and area are given, because the kernel is not there.
fn diff_some(old: (&Model, f64), new: (&Model, f64), range: Range<usize>) -> Result<Value, String> {
    let [old, new] = [old, new].map(|(model, volume)| (model, Ok(volume), Basis::Exact));
    diff_masses(old, new, range)
}

type Weighed<'a> = (&'a Model, Result<f64, String>, Basis);

fn diff_masses(old: Weighed, new: Weighed, range: Range<usize>) -> Result<Value, String> {
    let [old, new] = [old, new].map(|(model, volume, basis)| {
        let mass = Mass { area: Ok(100.), solid: volume.map(|volume| Solid { volume, center: DVec3::ZERO }), basis };
        (model, vec![mass; model.geometry.len()], features::of(model))
    });
    diff_features(old, new, range)
}

type Found<'a> = (&'a Model, Vec<Mass>, Vec<Vec<Feature>>);

fn diff_features(old: Found, new: Found, range: Range<usize>) -> Result<Value, String> {
    let [(a, x), (b, y)] = [old, new].map(|(model, masses, features)| (model, (masses, features, Scene::of(model))));
    fn side<'a>(model: &'a Model, (masses, features, scene): &'a (Vec<Mass>, Vec<Vec<Feature>>, Scene)) -> Side<'a> {
        Side { model, scene, matter: Matter { masses, features, density: None } }
    }
    report(&side(a, &x), &side(b, &y), range)
}

fn diff(old: &Model, new: &Model) -> Value {
    diff_some((old, 5.), (new, 5.), 0..99).unwrap()
}

/// The changed faces that no feature explains, without empty fields.
fn told_faces(entry: &Value) -> Vec<Value> {
    let mut list = entry["other_changed_faces"].as_array().unwrap_or_else(|| panic!("no list: {entry}")).clone();
    list.iter_mut().filter_map(Value::as_object_mut).for_each(|e| e.retain(|_, v| !v.is_null()));
    list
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
    // It is half of a hole, which is no hole any more.
    let entry = &facts["list"][0];
    assert_eq!((&entry["features_only_in_old"][0]["faces"], &entry["other_changed_faces"][0]["new"], &entry["same_faces"]), (&"b1.f8-f9".into(), &"b1.f8".into(), &41.into()), "{facts:#}");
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
    assert_eq!(entry["features_only_in_old"], json!([{"feature": "through hole", "count": 1, "diameter": 12.7, "depth": 76.2, "at": [[0., 0., 38.1]], "more_at": null, "faces": "b1.f7"}]));
    let others: Vec<_> = told_faces(entry).iter().map(|e| (e["change"].clone(), e["face"].clone(), e["count"].clone(), e["at"].as_array().unwrap().len())).collect();
    assert_eq!((others, &entry["same_faces"], &entry["features_only_in_new"]), (["removed", "added"].map(|change| (json!(change), json!("plane"), json!(6), 6)).to_vec(), &json!(0), &Value::Null));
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
    // Its cylinder is the one from before, so nothing else than the outline can be another one.
    assert_eq!((&entry["change"], &entry["same_faces"], &entry["other_changed_faces"], &entry["faces_only_outline_changed"]), (&json!("changed"), &json!(41), &json!("none"), &json!(1)));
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

/// Areas, radii and the ends of all edges are the same, and here the volumes too.
#[test]
fn a_dent_is_no_bump_and_left_is_not_right() {
    for (old, new, only) in [("dimple", "dome", 1), ("twist_left", "twist_right", 4)] {
        let facts = diff(&model(old), &model(new));
        let entry = &facts["list"][0];
        assert_eq!((&facts["same"], &facts["bodies"], &entry["change"], &entry["old"], &entry["new"]), (&json!(false), &json!({"changed": 1, "same": 0}), &json!("changed"), &json!("b1"), &json!("b1")), "{facts}");
        assert_eq!(entry["same_faces"], model(old).geometry[0].as_ref().unwrap().faces().len() - only, "{facts}");
        // Moved and with another name, it is still the same body.
        let mut far = model(new);
        far.structure.nodes = nodes(&[DAffine3::from_translation(dvec3(50., 0., 0.))]);
        far.structure.nodes[0].name = "another".into();
        assert_eq!(diff(&model(old), &far)["bodies"], json!({"changed": 1, "same": 0}));
    }
}

/// The edges, the area and the middle of the ball's face stay, and only the material is on its other side.
#[test]
fn the_material_on_the_other_side_is_a_change() {
    let turned = altered("dimple", |_, faces, _, _| faces.iter_mut().filter(|f| f.radius == 6.).for_each(|f| f.origin[2] -= 12.));
    assert_eq!(diff(&model("dimple"), &turned)["bodies"], json!({"changed": 1, "same": 0}));
}

/// The kernel says which areas are only good to a few percent.
#[test]
fn a_rough_area_may_differ_a_little() {
    let part = |flags: u32, area: f64| altered("features", |_, faces, _, _| (faces[7].flags, faces[7].area) = (faces[7].flags | flags, faces[7].area * area));
    let same = |flags, area| diff(&part(flags, 1.), &part(flags, area))["same"] == true;
    assert_eq!([same(FACE_ROUGH_AREA, 1.02), same(FACE_ROUGH_AREA, 1.04), same(0, 1.02)], [true, false, false]);
}

/// The first body of each saved model, with its name and its place along x.
fn bodies(each: &[(&str, &str, f64)]) -> Model {
    let mut all = model(each[0].0);
    (all.geometry, all.structure.bodies) = each.iter().map(|(file, ..)| model(file)).map(|mut m| (m.geometry.swap_remove(0), m.structure.bodies.swap_remove(0))).unzip();
    all.structure.nodes = nodes(&each.iter().map(|(.., x)| DAffine3::from_translation(dvec3(*x, 0., 0.))).collect::<Vec<_>>());
    all.structure.nodes.iter_mut().zip(each).zip(0..).for_each(|((node, (_, name, _)), i)| (node.body, node.name) = (i, (*name).into()));
    all
}

#[test]
fn a_changed_body_finds_the_one_it_was() {
    type Bodies<'a> = &'a [(&'a str, &'a str, f64)];
    type Case<'a> = (&'a str, Bodies<'a>, Bodies<'a>, &'a [(&'a str, &'a str)]);
    let cases: [Case; 4] = [
        ("in another order", &[("dimple", "a", 0.), ("twist_left", "a", 0.), ("block", "a", 0.)], &[("block", "a", 0.), ("twist_right", "a", 0.), ("dome", "a", 0.)], &[("b1", "b3"), ("b2", "b2")]),
        ("at one place, so the name tells", &[("dimple", "a", 0.), ("dimple", "b", 0.)], &[("dome", "b", 0.), ("dome", "a", 0.)], &[("b1", "b2"), ("b2", "b1")]),
        ("with other names, so the place tells", &[("dimple", "a", 0.), ("dimple", "b", 50.)], &[("dome", "c", 50.), ("dome", "d", 0.)], &[("b1", "b2"), ("b2", "b1")]),
        ("moved", &[("dimple", "a", 0.), ("twist_left", "a", 0.), ("block", "a", 0.)], &[("block", "a", 0.), ("twist_right", "a", 50.), ("dome", "a", 50.)], &[("b1", "b3"), ("b2", "b2")]),
    ];
    for (what, old, new, pairs) in cases {
        let facts = diff(&bodies(old), &bodies(new));
        let found: Vec<_> = facts["list"].as_array().unwrap().iter().map(|e| (e["old"].as_str().unwrap(), e["new"].as_str().unwrap())).collect();
        assert_eq!((&facts["bodies"], &found[..]), (&json!({"changed": 2, "same": old.len() - 2}), pairs), "{what}: {facts}");
    }
}

#[test]
fn another_volume_is_a_change_if_it_is_known_well_enough() {
    let block = model("block");
    let same = |old: Result<f64, String>, new: f64, basis| diff_masses((&block, old, Basis::Exact), (&block, Ok(new), basis), 0..9).unwrap()["same"] == true;
    assert!(!same(Ok(6000.), 6060., Basis::Exact) && !same(Ok(6000.), 6001., Basis::Exact));
    assert!(same(Ok(6000.), 6000.05, Basis::Exact));
    // This one is only good to 1 %.
    assert!(same(Ok(6000.), 6030., Basis::Sampled) && !same(Ok(6000.), 6100., Basis::Sampled));
    assert!(same(Err("its surface is not closed".into()), 6000., Basis::Exact));
}

/// A tube along z with this many flat sides, which stand for a round one. Its corners are on the round one.
fn tube(sides: usize, radius: f64, length: f64) -> Vec<[[f64; 3]; 3]> {
    let around = |radius: f64, i: usize, z: f64| {
        let (y, x) = (i as f64 / sides as f64 * std::f64::consts::TAU + 0.1).sin_cos();
        [radius * x, radius * y, z]
    };
    let mut out = Vec::new();
    let mut four = |[a, b, c, d]: [[f64; 3]; 4]| out.extend([[a, b, c], [a, c, d]]);
    for i in 0..sides {
        let [r, s] = [radius, radius / 2.];
        four([around(r, i, 0.), around(r, i + 1, 0.), around(r, i + 1, length), around(r, i, length)]);
        four([around(s, i + 1, 0.), around(s, i, 0.), around(s, i, length), around(s, i + 1, length)]);
        four([around(s, i, length), around(r, i, length), around(r, i + 1, length), around(s, i + 1, length)]);
        four([around(r, i, 0.), around(s, i, 0.), around(s, i + 1, 0.), around(r, i + 1, 0.)]);
    }
    out
}

/// As a text file, with this many digits after the first one.
fn stl_file(triangles: &[[[f64; 3]; 3]], digits: usize) -> Model {
    let point = |p: &[f64; 3]| p.map(|v| format!(" {v:.digits$e}")).concat();
    let facets: String = triangles.iter().map(|t| format!("facet normal 0 0 0\nouter loop\n{}endloop\nendfacet\n", t.each_ref().map(|p| format!("vertex{}\n", point(p))).concat())).collect();
    let mesh = stl::read(format!("solid\n{facets}endsolid\n").as_bytes()).unwrap();
    let mut model = Model::new(mesh.structure("tube"));
    model.geometry[0] = Some(mesh.body().unwrap());
    model
}

#[test]
fn a_mesh_that_was_exported_in_another_way_is_the_same() {
    let old = tube(40, 10., 30.);
    let mut turned = old.clone();
    turned.reverse();
    turned.iter_mut().for_each(|t| t.rotate_left(1));
    for (what, new) in [("other order", stl_file(&turned, 9)), ("six digits", stl_file(&old, 5)), ("finer", stl_file(&tube(150, 10., 30.), 9)), ("coarser", stl_file(&tube(14, 10., 30.), 9))] {
        for facts in [diff(&stl_file(&old, 9), &new), diff(&new, &stl_file(&old, 9))] {
            assert_eq!((&facts["same"], &facts["whole"]), (&json!(true), &json!({})), "{what}: {facts}");
            // Whoever reads "same" has to know what it is worth.
            let apart = facts["note"].as_str().map(|n| n.strip_prefix("other triangles, the same surface to within ").unwrap().strip_suffix(" file units").unwrap().parse::<f64>().unwrap());
            match what {
                "other order" => assert_eq!(apart, None),
                "six digits" => assert!(apart.unwrap() < 1e-4, "{facts}"),
                // The rise of an arc of 1/14 of the way around is 0.2507, and that is rounded up.
                _ => assert!((0.01..=0.26).contains(&apart.unwrap()), "{what}: {facts}"),
            }
        }
    }
    let mut inches = [stl_file(&old, 9), stl_file(&old, 5)];
    inches.iter_mut().for_each(|m| m.structure.set_units(Some("in")).unwrap());
    assert!(diff(&inches[0], &inches[1])["note"].as_str().unwrap().ends_with(" mm"));
}

/// A flat disc whose rim slopes by 12° and is only 0.2 wide. Its triangles say little about how round it is, but its edges do.
#[test]
fn a_round_edge_between_flat_faces_counts_as_a_curve() {
    let disc = |sides: usize, radius: f64| {
        let around = |radius: f64, i: usize, z: f64| {
            let (y, x) = (i as f64 / sides as f64 * std::f64::consts::TAU + 0.1).sin_cos();
            [radius * x, radius * y, z]
        };
        let height = 0.2 * 12_f64.to_radians().tan();
        let side = |i| {
            let ([a, b], [c, d]) = ([i, i + 1].map(|i| around(radius, i, 0.)), [i + 1, i].map(|i| around(radius - 0.2, i, height)));
            [[a, b, c], [a, c, d], [d, c, [0., 0., height]], [b, a, [0.; 3]]]
        };
        stl_file(&(0..sides).flat_map(side).collect::<Vec<_>>(), 9)
    };
    // The rise of an arc of 1/20 of the way around is 0.123.
    for (old, new, same) in [(disc(20, 10.), disc(100, 10.), true), (disc(100, 10.), disc(20, 10.), true), (disc(20, 10.), disc(100, 10.5), false)] {
        let facts = diff(&old, &new);
        assert_eq!(facts["same"], same, "{facts}");
    }
}

/// The same settings make the same number of triangles, so nothing else than an edit can have moved them.
#[test]
fn a_small_edit_of_a_mesh_is_not_hidden_by_its_curves() {
    for sides in [14, 40, 150] {
        let old = stl_file(&tube(sides, 10., 30.), 9);
        for radius in [10.002, 10.01, 10.05] {
            let facts = diff(&old, &stl_file(&tube(sides, radius, 30.), 9));
            assert_eq!((&facts["same"], &facts["note"]), (&json!(false), &Value::Null), "{sides} sides, {radius}: {facts}");
        }
    }
    // With other settings, the volume tells more than the places of the triangles.
    let volume = |tube: &[[[f64; 3]; 3]]| tube.iter().map(|t| t.map(DVec3::from)).map(|[a, b, c]| a.dot(b.cross(c)) / 6.).sum::<f64>();
    let [old, same, thicker] = [(40, 10.), (100, 10.), (100, 10.05)].map(|(sides, radius)| tube(sides, radius, 30.));
    let weighed = |a: &[_], b: &[_]| diff_masses((&stl_file(a, 9), Ok(volume(a)), Basis::Sampled), (&stl_file(b, 9), Ok(volume(b)), Basis::Sampled), 0..9).unwrap()["same"].clone();
    assert_eq!((weighed(&old, &same), weighed(&old, &thicker)), (json!(true), json!(false)));
}

#[test]
fn a_mesh_that_was_changed_is_not_the_same() {
    let old = stl_file(&tube(40, 10., 30.), 9);
    let mut hole = tube(40, 10., 30.);
    hole.pop();
    let mut turned = tube(40, 10., 30.);
    turned[4].swap(0, 1);
    for (what, new) in [("longer", tube(40, 10., 30.01)), ("longer and finer", tube(100, 10., 30.01)), ("thicker", tube(100, 10.2, 30.)), ("with a hole", hole), ("a turned triangle", turned)] {
        for facts in [diff(&old, &stl_file(&new, 9)), diff(&stl_file(&new, 9), &old)] {
            assert_eq!((&facts["same"], &facts["list"][0]["change"], &facts["list"][0]["old"]), (&json!(false), &json!("changed"), &json!("b1")), "{what}: {facts}");
        }
    }
    // A hollow cube, and one whose inner piece faces outward. Then everything the wrong way round.
    let all: Vec<usize> = (0..12).collect();
    let [hollow, wrong] = [&all[..], &[]].map(|inner| cubes(&[(0., 10., &[]), (0., 8., inner)]));
    assert_eq!(diff(&hollow, &wrong)["bodies"], json!({"changed": 1, "same": 0}));
    assert_eq!(diff(&hollow, &cubes(&[(0., 10., &all), (0., 8., &[])]))["same"], true);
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
        // Both are where they were.
        let place = |f: &Value| if f["feature"] == "pocket" { json!([25., 12., if side == 1 { 14. } else { 13. }]) } else { json!([-35., -15., 20.]) };
        assert!(got.iter().all(|g| g["at"] == json!([place(g)])) && entry["features_moved"].is_null(), "{entry}");
        let same = |a: &Value, b: &Value| a.as_object().unwrap().iter().all(|(k, v)| v.as_f64().map_or(v == &b[k], |x| b[k].as_f64() == Some(x)));
        assert!(got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| same(w, g))), "{name}: {got:?} instead of {want:?}");
    }

    // The ball's dent is no feature.
    let others = told_faces(entry);
    assert!(others.iter().any(|e| (&e["change"], &e["face"], &e["radius"]) == (&json!("removed"), &json!("inner sphere"), &json!(6.))), "{others:?}");

    let facts = diff(&model("nested_assembly_colors"), &model("nested_assembly_colors_v2"));
    assert_eq!((&facts["bodies"], &facts["list"][0]["name"]), (&json!({"added": 1, "same": 6}), &expected["nested_assembly_colors_v2.step"]["added"][0]));
}

/// A hole of 10 mm depth that opens there, drilled from above. The last face of the block stands for its own.
fn hole(diameter: f64, at: [f64; 3]) -> Feature {
    Feature { name: "through hole", why: "", sizes: vec![("diameter", diameter), ("depth", 10.)], basis: Basis::Exact, faces: vec![5], at: at.into(), axis: Some(-DVec3::Z) }
}

fn holes(diameter: f64, at: impl IntoIterator<Item = [f64; 3]>) -> Vec<Feature> {
    at.into_iter().map(|at| hole(diameter, at)).collect()
}

fn fillet(radius: f64, at: [f64; 3]) -> Feature {
    Feature { name: "fillet", sizes: vec![("radius", radius)], axis: None, ..hole(1., at) }
}

/// The entry of a body with these features before and after, of which this many of six faces are still the same.
fn changed(old: &[Feature], new: &[Feature], places: [DAffine3; 2], faces: usize) -> Value {
    let [mut before, mut after] = [model("block"), altered("block", |_, all, _, _| all.iter_mut().skip(faces).for_each(|f| f.area *= 1.001))];
    (before.structure.nodes, after.structure.nodes) = (nodes(&places[..1]), nodes(&places[1..]));
    let mass = Mass { area: Ok(100.), solid: Ok(Solid { volume: 5., center: DVec3::ZERO }), basis: Basis::Exact };
    let mut facts = diff_features((&before, vec![mass.clone()], vec![old.to_vec()]), (&after, vec![mass], vec![new.to_vec()]), 0..9).unwrap();
    assert_eq!((&facts["list"][0]["change"], &facts["list"][0]["same_faces"]), (&json!("changed"), &json!(faces)), "{facts}");
    facts["list"][0].take()
}

/// What moved, what only the old one has, and what only the new one has.
fn told(old: &[Feature], new: &[Feature]) -> [Value; 3] {
    let tell = |old: &[Feature], new: &[Feature]| {
        let mut entry = changed(old, new, [DAffine3::IDENTITY; 2], 5);
        ["features_moved", "features_only_in_old", "features_only_in_new"].map(|name| {
            let mut list = entry[name].take();
            // Empty fields are left out of an answer. All of these holes have the same face.
            list.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut).for_each(|e| e.retain(|name, v| !v.is_null() && !["old", "new", "faces"].contains(&name.as_str())));
            list
        })
    };
    let [mut last, mut first] = [old.to_vec(), new.to_vec()];
    last.reverse();
    first.reverse();
    let facts = tell(old, new);
    assert_eq!(facts, tell(&last, &first), "another order in the file");
    facts
}

/// How many of each entry, and how far they moved.
fn far(moved: &Value) -> Vec<(u64, f64)> {
    moved.as_array().unwrap().iter().map(|m| (m["count"].as_u64().unwrap(), m["distance"].as_f64().unwrap())).collect()
}

const SIX: [[f64; 3]; 6] = [[0., 47.5, 40.], [41., 24., 40.], [41., -24., 40.], [0., -47.5, 40.], [-41., -24., 40.], [-41., 24., 40.]];
const ASIDE: [[f64; 3]; 6] = [[3., 47.5, 40.], SIX[1], SIX[2], SIX[3], SIX[4], SIX[5]];
const NONE: Value = Value::Null;

#[test]
fn a_hole_that_moved_says_from_where_to_where() {
    // Its face is among them, and the other lists do not repeat it.
    let entry = changed(&holes(6.6, SIX), &holes(6.6, ASIDE), [DAffine3::IDENTITY; 2], 5);
    let [old, new] = ["old", "new"].map(|side| entry["features_moved"][0][side].clone());
    assert_eq!((old, new, &entry["other_changed_faces"], &entry["faces_only_outline_changed"]), (json!("b1.f6"), json!("b1.f6"), &json!("none"), &NONE));
    let bore = |diameter| holes(diameter, [[0., 0., 40.]]);
    let only = |diameter: f64| json!([{ "feature": "through hole", "count": 1, "diameter": diameter, "depth": 10., "at": [[0., 0., 40.]] }]);
    // The bore got larger, and one hole of six moved.
    let moved = json!([{ "feature": "through hole", "count": 1, "diameter": 6.6, "depth": 10., "from": [[0., 47.5, 40.]], "to": [[3., 47.5, 40.]], "distance": 3. }]);
    assert_eq!(told(&[bore(47.), holes(6.6, SIX)].concat(), &[bore(52.), holes(6.6, ASIDE)].concat()), [moved, only(47.), only(52.)]);
    assert_eq!(told(&holes(6.6, SIX), &holes(6.6, SIX)), [NONE; 3]);
    // One is gone, and another one moved.
    let [moved, old, new] = told(&holes(6.6, SIX), &holes(6.6, ASIDE[..5].iter().copied()));
    assert_eq!((far(&moved), &old[0]["at"], new), (vec![(1, 3.)], &json!([[-41., 24., 40.]]), NONE));
}

/// If five of six got larger where they were, that must not hide where the sixth went.
#[test]
fn a_hole_that_also_got_another_size_is_found() {
    let [moved, old, new] = told(&holes(6.6, SIX), &holes(7., ASIDE));
    assert_eq!((&moved[0]["from"], &moved[0]["to"], &moved[0]["diameter"], &moved[0]["depth"]), (&json!([[0., 47.5, 40.]]), &json!([[3., 47.5, 40.]]), &json!([6.6, 7.]), &json!(10.)));
    assert_eq!((far(&moved), &old[0]["count"], &new[0]["count"], &old[0]["more_at"], old[0]["at"].as_array().unwrap().len()), (vec![(1, 3.)], &json!(5), &json!(5), &NONE, 5));
    // Two got larger where they were, one moved, and a larger one is new.
    let [moved, old, new] = told(&holes(6.6, SIX[..3].iter().copied()), &[holes(7., [SIX[1], SIX[2], SIX[4]]), holes(6.6, [ASIDE[0]])].concat());
    assert_eq!((far(&moved), &moved[0]["diameter"], &old[0]["count"], &new[0]["count"]), (vec![(1, 3.)], &json!(6.6), &json!(2), &json!(3)));
    // Five new ones that have nothing to do with the old ones did not move.
    let far_off = SIX.map(|[x, y, z]| [x + 500., y, z]);
    let [moved, old, new] = told(&holes(6.6, SIX), &[holes(7., [SIX[0]]), holes(7., far_off)].concat());
    assert_eq!((moved, &old[0]["count"], &new[0]["count"]), (NONE, &json!(6), &json!(7)));
}

#[test]
fn equal_holes_find_the_ones_they_were() {
    let row = |shift: f64| holes(5., (0..9).map(|i| [f64::from(i) * 10. + shift, 0., 0.]));
    // By more than half of their distance, so that the nearest one is another one.
    let [moved, ..] = told(&row(0.), &row(6.));
    assert_eq!((far(&moved), &moved[0]["from"], &moved[0]["to"], &moved[0]["more_at"]), (vec![(9, 6.)], &json!([[0., 0., 0.], [10., 0., 0.], [20., 0., 0.]]), &json!([[6., 0., 0.], [16., 0., 0.], [26., 0., 0.]]), &json!(6)));
    // By exactly their distance: nothing tells that from one hole that went from one end to the other, and that is true to say.
    let [moved, old, new] = told(&row(0.), &row(10.));
    assert_eq!((far(&moved), &moved[0]["from"], &moved[0]["to"], old, new), (vec![(1, 90.)], &json!([[0., 0., 0.]]), &json!([[90., 0., 0.]]), NONE, NONE));
    // A circle of holes, turned by 10°: each one goes 2 · 30 · sin 5°.
    let circle = |turn: f64| holes(5., (0..6).map(|i| { let (y, x) = (f64::from(i) * 60. + turn).to_radians().sin_cos(); [30. * x, 30. * y, 0.] }));
    let [moved, ..] = told(&circle(0.), &circle(10.));
    assert_eq!((far(&moved), &moved[0]["from"][2], &moved[0]["to"][2]), (vec![(6, 5.2293)], &json!([-15., 25.981, 0.]), &json!([-19.284, 22.981, 0.])));
}

/// Only what lies across the axis is a move. The rest comes from the face that the hole opens in.
#[test]
fn a_thinner_plate_does_not_move_its_holes() {
    let lower = |at: [[f64; 3]; 6]| holes(6.6, at.map(|[x, y, z]| [x, y, z - 2.]));
    assert_eq!(told(&holes(6.6, SIX), &lower(SIX)), [NONE; 3]);
    let [moved, old, new] = told(&holes(6.6, SIX), &lower(ASIDE));
    assert_eq!((far(&moved), &moved[0]["to"], old, new), (vec![(1, 3.)], &json!([[3., 47.5, 38.]]), NONE, NONE));
    // Of two holes behind each other, the one that is gone is named.
    let [moved, old, _] = told(&holes(6.6, [[0., 0., 10.], [0., 0., 60.]]), &holes(6.6, [[0., 0., 60.]]));
    assert_eq!((moved, &old[0]["at"]), (NONE, &json!([[0., 0., 10.]])));
}

#[test]
fn a_hole_that_points_another_way_says_so() {
    let from = |axis: DVec3, z: f64| [Feature { name: "blind hole", axis: Some(axis.normalize()), ..hole(5., [0., 0., z]) }];
    for (axis, z) in [(DVec3::Z, 0.), (dvec3(0.1, 0., -1.), 20.)] {
        let [moved, old, new] = told(&from(-DVec3::Z, 20.), &from(axis, z));
        assert_eq!((&moved[0]["turned"], far(&moved), &moved[0]["to"], old, new), (&json!(true), vec![(1, 0.)], &json!([[0., 0., z]]), NONE, NONE));
    }
}

/// The places are those in the file, as `find` says them, and the distance is within the body.
#[test]
fn a_body_that_moved_does_not_move_its_holes() {
    let away = DAffine3::from_translation(dvec3(100., 0., 0.));
    let larger = away * DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_2) * DAffine3::from_scale(dvec3(-2., 2., 2.));
    let (six, aside) = (holes(6.6, SIX), holes(6.6, ASIDE));
    let entry = changed(&six, &six, [DAffine3::IDENTITY, away], 5);
    assert_eq!((&entry["moved_by"], &entry["features_moved"]), (&json!([100., 0., 0.]), &NONE));
    let moved = &changed(&six, &aside, [DAffine3::IDENTITY, away], 5)["features_moved"];
    assert_eq!((far(moved), &moved[0]["from"], &moved[0]["to"]), (vec![(1, 3.)], &json!([[0., 47.5, 40.]]), &json!([[103., 47.5, 40.]])));
    // Mirrored, twice as large, and turned by a quarter: 0, 47.5, 40 is at 100 - 95, 0, 80.
    let moved = &changed(&six, &aside, [larger; 2], 5)["features_moved"];
    assert_eq!((far(moved), &moved[0]["diameter"], &moved[0]["from"], &moved[0]["to"]), (vec![(1, 6.)], &json!(13.2), &json!([[5., 0., 80.]]), &json!([[5., -6., 80.]])));
    // The part has another origin, and the assembly puts it where it was.
    let shifted = |at: [[f64; 3]; 6]| holes(6.6, at.map(|[x, y, z]| [x - 100., y, z]));
    assert_eq!(changed(&six, &shifted(SIX), [DAffine3::IDENTITY, away], 0)["features_moved"], NONE);
    assert_eq!(far(&changed(&six, &shifted(ASIDE), [DAffine3::IDENTITY, away], 0)["features_moved"]), [(1, 3.)]);
}

/// When a block gets longer, the middles of its rounded edges move, but nobody moved them.
#[test]
fn fillets_do_not_move() {
    let four = |z: f64| [[0., 0.], [50., 0.], [50., 30.], [0., 30.]].map(|[x, y]| fillet(3., [x, y, z]));
    assert_eq!(told(&four(10.), &four(15.)), [NONE; 3]);
    let gone = |at: Value| { let mut out = json!([{ "feature": "fillet", "count": 1, "radius": 3. }]); if !at.is_null() { out[0]["at"] = at; } out };
    assert_eq!(told(&four(10.), &four(10.)[1..]), [NONE, gone(json!([[0., 0., 10.]])), NONE]);
    // Then nobody knows which one.
    assert_eq!(told(&four(10.), &four(15.)[1..]), [NONE, gone(NONE), NONE]);
}

/// 5/16 inch are 7.9375 mm. What another export changes in the last digits must not make that another size.
#[test]
fn rounding_does_not_make_another_hole() {
    let noisy = |by: f64| holes(7.9375 + by, SIX.map(|[x, y, z]| [x + by, y - by, z]));
    assert_eq!(told(&noisy(-1e-9), &noisy(1e-9)), [NONE; 3]);
    // The pocket has round corners, so its place comes from triangles.
    let pocket = |x: f64| [Feature { name: "pocket", basis: Basis::Sampled, ..hole(5., [x, 0., 0.]) }];
    assert_eq!(told(&pocket(0.), &pocket(4.))[0][0]["basis"], "sampled");
    // None of its faces changed, so the longer one only has other triangles.
    let [kept, longer] = [39.972, 39.927].map(|length| [Feature { faces: vec![1, 2], sizes: vec![("length", length)], ..pocket(length)[0].clone() }]);
    assert_eq!(told(&kept, &longer), [NONE; 3]);
}

/// What a list of faces with the same text in both files did not say.
#[test]
fn a_changed_face_that_is_no_feature_says_what_became_of_it() {
    fn edited(name: &str, round: usize, edit: impl Fn(&mut Face)) -> Value {
        let new = altered(name, |_, faces, _, _| {
            let face = faces.iter_mut().filter(|f| !["plane", "freeform"].contains(&FACE_KINDS[f.kind as usize])).nth(round).unwrap();
            face.area *= 1.001;
            edit(face);
        });
        let entry = diff(&model(name), &new)["list"][0].take();
        assert!(["features_moved", "features_only_in_old", "features_only_in_new"].iter().all(|f| entry[f].is_null()), "{entry}");
        entry
    }
    let round = |edit: &dyn Fn(&mut Face)| told_faces(&edited("cylinder", 0, edit));
    let radius = model("cylinder").geometry[0].as_ref().unwrap().faces().iter().map(|f| f.radius).fold(0., f64::max);
    let moved = round(&|f| f.origin[0] += 2.);
    assert_eq!((moved.len(), &moved[0]["change"], &moved[0]["face"], &moved[0]["radius"], &moved[0]["distance"]), (1, &json!("moved"), &json!("outer cylinder"), &json!(radius), &json!(2.)), "{moved:?}");
    let [from, to] = ["from", "to"].map(|end| moved[0][end][0][0].as_f64().unwrap());
    assert!(to - from == 2. && moved[0]["old"] == moved[0]["new"], "{moved:?}");
    let wider = round(&|f| f.radius += 0.5);
    assert_eq!((wider.len(), &wider[0]["change"], &wider[0]["radius"], &wider[0]["at"][0][0]), (1, &json!("changed"), &json!([radius, radius + 0.5]), &json!(from)), "{wider:?}");
    // Along its own axis it is the same surface, whichever way the axis points.
    let same = edited("cylinder", 0, |f| {
        f.origin[2] += 3.;
        f.axis = f.axis.map(|v| -v);
    });
    assert_eq!((&same["other_changed_faces"], &same["faces_only_outline_changed"]), (&json!("none"), &json!(1)));
    let ring = told_faces(&edited("torus", 0, |f| f.origin[0] += 0.5));
    assert_eq!((&ring[0]["change"], &ring[0]["face"], &ring[0]["distance"]), (&json!("moved"), &json!("outer torus"), &json!(0.5)));
}

#[test]
fn a_dent_that_became_a_bump_and_a_spline_face_are_named() {
    let entry = diff(&model("dimple"), &model("dome"))["list"][0].take();
    let kinds: Vec<_> = told_faces(&entry).iter().map(|e| (e["change"].clone(), e["face"].clone(), e["radius"].clone())).collect();
    assert_eq!(kinds, [(json!("removed"), json!("inner sphere"), json!(6.)), (json!("added"), json!("outer sphere"), json!(6.))]);
    let twisted = told_faces(&diff(&model("twist_left"), &model("twist_right"))["list"][0]);
    assert!(twisted.iter().all(|e| e["face"] == "freeform" && e["basis"] == "sampled"), "{twisted:?}");
}

/// "none" says that nothing else changed, so it needs both bodies whole.
#[test]
fn nothing_else_changed_is_said_only_if_it_is_known() {
    let outline = |flags: u32| altered("features", move |_, faces, _, _| { faces[7].area *= 1.001; faces[20].flags |= flags; });
    let other = |old: &Model, new: &Model| diff(old, new)["list"][0]["other_changed_faces"].clone();
    assert_eq!([other(&model("features"), &outline(0)), other(&altered("features", |_, f, _, _| f[20].flags |= FACE_APPROXIMATE), &outline(FACE_APPROXIMATE))], [json!("none"), NONE]);
}

#[test]
fn many_holes_that_moved_are_a_short_answer() {
    // On a grid, and then each one up to 1 mm beside its place, always the same way.
    let grid = |shift: f64, off: f64| holes(3., (0..5000_u32).map(|i| { let aside = |step: u32| f64::from(i * step % 101) / 100. * off; [f64::from(i % 100) * 5. + shift + aside(37), f64::from(i / 100) * 5. + aside(59), 0.] }));
    let [moved, old, new] = told(&grid(0., 0.), &grid(1.5, 0.));
    assert_eq!((far(&moved), &moved[0]["more_at"], old, new), (vec![(5000, 1.5)], &json!(4997), NONE, NONE));
    let [moved, old, new] = told(&grid(0., 0.), &grid(1.5, 1.));
    let list = moved.as_array().unwrap();
    assert_eq!((list.len(), old, new), (11, NONE, NONE));
    let count = |list: &[Value]| list.iter().map(|m| m["count"].as_u64().unwrap()).sum::<u64>();
    assert!(list[10]["and_more"].as_u64().unwrap() > 80 && count(list) == 5000 && list[..10].iter().all(|m| (1.5..2.7).contains(&m["distance"].as_f64().unwrap())), "{moved}");
}
