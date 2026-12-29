//! The section tool on what the triangles know alone. tests/kernel.rs has the round ones, where the kernel helps.

mod common;

use common::{cubes, mesh, model, placed, without_face};
use glam::{DAffine3, dvec3};
use serde_json::{Value, json};
use skimview_core::cut::report;
use skimview_core::mass;
use skimview_core::model::Model;
use skimview_core::render::Scene;
use skimview_core::section::Section;
use std::ops::Range;

fn cut_some(model: &Model, plane: [f64; 4], body: Option<u32>, range: Range<usize>) -> Result<Value, String> {
    let [x, y, z, offset] = plane;
    let masses = if model.structure.mesh { mass::of(&|| panic!("triangles need no kernel"), "none.stl".as_ref(), model, &|| true)? } else { vec![] };
    report(&|| Err("no kernel here".into()), model, &Scene::of(model), &masses, &Section::new([x, y, z], offset).unwrap(), body, range, &|| true)
}

fn cut(model: &Model, plane: [f64; 4]) -> Value {
    cut_some(model, plane, None, 0..99).unwrap()
}

#[test]
fn flat_walls_are_exact() {
    let boxes = model("nested_boxes");
    let facts = cut(&boxes, [0., 0., 1., 0.]);
    let list = |name: &str| facts["list"].as_array().unwrap().iter().map(|c| c[name].clone()).collect::<Vec<_>>();
    assert_eq!((list("id"), list("area"), list("length"), list("outlines")), (vec!["b1".into(), "b2".into(), "b3".into()] as Vec<Value>, vec![json!(1100.), json!(700.), json!(400.)], vec![json!(440.), json!(280.), json!(80.)], vec![json!(2), json!(2), json!(1)]));
    assert_eq!((&facts["count"], &facts["area"], &facts["length"], &facts["basis"]), (&json!(3), &json!(2200.), &json!(800.), &json!("exact")));
    assert_eq!((&facts["list"][0]["size"], &facts["list"][0]["low"]), (&json!([60., 60., 0.]), &json!([-30., -30., 0.])));
    // Through the wall of the outer box only.
    assert_eq!((&cut(&boxes, [0., 0., 1., 28.])["list"], &cut(&boxes, [0., 0., 1., 28.])["area"]), (&json!([{"id": "b1", "name": facts["list"][0]["name"], "area": 3600., "length": 240., "size": [60., 60., 0.], "low": [-30., -30., 28.], "outlines": 1}]), &json!(3600.)));
    let some = cut_some(&boxes, [0., 0., 1., 0.], None, 1..2).unwrap();
    assert_eq!((&some["count"], &some["area"], some["list"].as_array().unwrap().len(), &some["list"][0]["id"]), (&json!(3), &json!(2200.), 1, &json!("b2")));
    assert_eq!(cut_some(&boxes, [0., 0., 1., 0.], Some(1), 0..9).unwrap()["area"], 700.);
}

#[test]
fn a_face_in_the_plane_belongs_to_what_is_cut_away() {
    let block = model("block"); // 10 x 20 x 30, and z starts at one of its faces
    let [low, high] = [block.summary.envelope.unwrap()[0][2], block.summary.envelope.unwrap()[1][2]];
    // What is kept lies below the plane. At the upper face that is the block, and at the lower one it is nothing.
    assert_eq!(cut(&block, [0., 0., 1., high])["area"], 200.);
    let error = cut_some(&block, [0., 0., 1., low], None, 0..9).unwrap_err();
    assert!(error.contains("cuts nothing") && error.ends_with(&format!("from {low} to {high} mm")), "{error}");
    assert!(cut_some(&block, [0., 0., 1., high + 1.], None, 0..9).is_err());
    assert!(cut_some(&block, [0., 0., 1., high], Some(7), 0..9).unwrap_err().contains("No body b8"));
}

/// The bodies are cubes around the origin: b1 is 60 wide, and b3 is 20.
#[test]
fn the_range_is_that_of_what_was_asked_for() {
    let mut boxes = model("nested_boxes");
    let ask = |boxes: &Model, body| cut_some(boxes, [0., 0., 1., 40.], body, 0..9).unwrap_err();
    let error = ask(&boxes, Some(2));
    assert!(error.ends_with("b3 goes from -10 to 10 mm"), "{error}");
    // What is not shown is cut all the same. A picture before may leave only b3 shown, and so may the file.
    for instance in &Scene::of(&boxes).instances[..2] {
        boxes.structure.nodes[instance.node].hidden = true;
    }
    let error = ask(&boxes, None);
    assert!(error.ends_with("the model goes from -30 to 30 mm"), "{error}");
}

#[test]
fn a_mirrored_and_larger_copy() {
    let mirrored = DAffine3 { translation: dvec3(100., 0., 0.), ..DAffine3::from_scale(dvec3(-2., 2., 2.)) };
    let boxes = placed("nested_boxes", &[mirrored]);
    let facts = cut(&boxes, [0., 1., 0., 0.]);
    assert_eq!((&facts["area"], &facts["length"], &facts["list"][0]["low"]), (&json!(4400.), &json!(880.), &json!([40., 0., -60.])));
}

#[test]
fn what_cannot_be_known_is_said() {
    // Without the kernel, a round outline is only as good as the triangles.
    let cylinder = cut(&model("cylinder"), [0., 0., 1., 10.]);
    let area = cylinder["area"].as_f64().unwrap() / (25. * std::f64::consts::PI);
    assert!(cylinder["basis"] == "sampled" && (0.97..1.).contains(&area), "{cylinder}");
    // An open body has an outline, but nothing is inside.
    let open = cut(&without_face("block", 2), [1., 1., 1., 0.]);
    assert!(open["area"].as_str().unwrap().contains("holes") && open["list"][0]["area"].as_str().unwrap().contains("holes") && open["length"].is_number(), "{open}");
    // An STL has triangles only.
    let block = cut(&mesh("block", 0), [0., 0., 1., 15.]);
    assert_eq!((&block["area"], &block["basis"]), (&json!(200.), &json!("sampled")));
}

/// Which side of a triangle is out decides whether an outline is around material or around a hole.
#[test]
fn a_mesh_with_turned_triangles() {
    let (none, all): (&[usize], &[usize]) = (&[], &std::array::from_fn::<_, 12, _>(|i| i));
    let area = |each: &[(f32, f32, &[usize])]| cut(&cubes(each), [0., 0., 1., 1.])["area"].clone();
    assert_eq!((area(&[(0., 10., none)]), area(&[(0., 10., all)])), (json!(100.), json!(100.)), "all the wrong way round is still a cube");
    assert_eq!((area(&[(0., 10., none), (30., 10., none)]), area(&[(0., 10., all), (30., 10., all)])), (json!(200.), json!(200.)));
    for turned in [&[2][..], &[2, 3]] {
        assert!(area(&[(0., 10., turned)]).as_str().is_some_and(|why| why.contains("do not agree on which side is out")), "{turned:?}: {}", area(&[(0., 10., turned)]));
    }
    // A hollow, and a second part that is inside out.
    assert_eq!((area(&[(0., 10., none), (0., 6., all)]), area(&[(0., 10., all), (0., 6., none)])), (json!(64.), json!(64.)));
    let beside = area(&[(0., 10., none), (30., 10., all)]);
    assert!(beside.as_str().is_some_and(|why| why.contains("inside out")), "{beside}");
}
