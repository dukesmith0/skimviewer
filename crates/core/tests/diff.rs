//! What changed between two versions of a model.

mod common;

use common::{altered, cubes, failed_face, mesh, model, nodes};
use glam::{DAffine3, DVec3, dvec3};
use serde_json::{Value, json};
use skimview_core::diff::{Side, report};
use skimview_core::features;
use skimview_core::inspect::Matter;
use skimview_core::mass::{Mass, Solid};
use skimview_core::measure::Basis;
use skimview_core::model::{FACE_ROUGH_AREA, Model};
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
    let [(a, x), (b, y)] = [old, new].map(|(model, volume, basis)| {
        let mass = Mass { area: Ok(100.), solid: volume.map(|volume| Solid { volume, center: DVec3::ZERO }), basis };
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
        let same = |a: &Value, b: &Value| a.as_object().unwrap().iter().all(|(k, v)| v.as_f64().map_or(v == &b[k], |x| b[k].as_f64() == Some(x)));
        assert!(got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| same(w, g))), "{name}: {got:?} instead of {want:?}");
    }

    let facts = diff(&model("nested_assembly_colors"), &model("nested_assembly_colors_v2"));
    assert_eq!((&facts["bodies"], &facts["list"][0]["name"]), (&json!({"added": 1, "same": 6}), &expected["nested_assembly_colors_v2.step"]["added"][0]));
}
