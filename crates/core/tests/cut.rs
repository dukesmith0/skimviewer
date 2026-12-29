//! The section tool on what the triangles know alone. tests/kernel.rs has the round ones, where the kernel helps.

mod common;

use bytemuck::{Zeroable, bytes_of};
use common::{cubes, mesh, mesh_of, model, placed, without_face};
use glam::{DAffine3, DQuat, DVec3, dvec3};
use serde_json::{Value, json};
use skimview_core::cut::report;
use skimview_core::mass;
use skimview_core::model::{FACE_FAILED, FINE, Face, Geometry, Header, Model, aligned};
use skimview_core::render::{Renderer, Scene};
use skimview_core::section::Section;
use skimview_core::shot::{self, Shot};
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
fn only_what_has_material_on_both_sides_is_cut() {
    let block = model("block"); // 10 x 20 x 30, and z starts at one of its faces
    let [low, high] = [block.summary.envelope.unwrap()[0][2], block.summary.envelope.unwrap()[1][2]];
    for (offset, side) in [low, high].into_iter().flat_map(|z| [(z, 1.), (-z, -1.)]) {
        let error = cut_some(&block, [0., 0., side, offset], None, 0..9).unwrap_err();
        assert!(error.contains("cuts nothing"), "{error}");
    }
    let error = cut_some(&block, [0., 0., 1., low], None, 0..9).unwrap_err();
    assert!(error.ends_with(&format!("from {low} to {high} mm")), "{error}");
    assert!(cut_some(&block, [0., 0., 1., high + 1.], None, 0..9).is_err());
    assert!(cut_some(&block, [0., 0., 1., high], Some(7), 0..9).unwrap_err().contains("No body b8"));
}

/// The plate is 20 high, and a pin of radius 5 goes on to 28. Whichever side is kept, only the pin is cut at z = 20.
#[test]
fn a_plate_with_a_pin_is_cut_at_its_top() {
    let turn = DAffine3::from_rotation_translation(DQuat::from_rotation_y(0.5) * DQuat::from_rotation_x(0.8), dvec3(7., -3., 40.));
    let mirror = DAffine3 { translation: dvec3(100., 0., 0.), ..DAffine3::from_scale(dvec3(-2., 2., 2.)) };
    let circle = 25. * std::f64::consts::PI;
    for (what, world, scale) in [("as it is", DAffine3::IDENTITY, 1.), ("turned", turn, 1.), ("mirrored", mirror, 2.)] {
        let plate = placed("features", &[world]);
        let inside_out = mesh_of(&plate, |corners| corners.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(0, 1)));
        for (kind, model) in [("exact", &plate), ("STL", &mesh_of(&plate, |_| ())), ("STL inside out", &inside_out)] {
            // Rounding can leave a face this far from the plane.
            for (side, beside) in [(1., 0.), (-1., 0.), (1., 1e-6), (-1., 1e-6)] {
                let normal = world.transform_vector3(DVec3::Z * side).normalize();
                let at = |z: f64| [normal.x, normal.y, normal.z, normal.dot(world.transform_point3(DVec3::Z * z))];
                let pin = cut(model, at(20. + beside));
                let [area, length] = ["area", "length"].map(|v| pin[v].as_f64().unwrap_or_else(|| panic!("{what} {kind}: {pin}")));
                assert!((0.97..1.).contains(&(area / scale / scale / circle)) && (0.98..1.).contains(&(length / scale / (10. * std::f64::consts::PI))), "{what} {kind} {side}: {pin}");
                assert_eq!((&pin["basis"], &pin["list"][0]["outlines"]), (&json!("sampled"), &json!(1)), "{what} {kind} {side}");
                for z in [0., 28.] {
                    assert!(cut_some(model, at(z), None, 0..9).unwrap_err().contains("cuts nothing"), "{what} {kind} {side} at {z}");
                }
            }
        }
    }
}

/// Where a face ends in the plane, the material beside it is cut, and nothing at all where two parts only touch.
#[test]
fn steps_and_stacks() {
    // The floor of the hollow in b1: the wall goes on, from 60 to 50 mm.
    let boxes = model("nested_boxes");
    for plane in [[0., 0., 1., -25.], [0., 0., -1., 25.]] {
        let floor = cut(&boxes, plane);
        assert_eq!((&floor["area"], &floor["length"], &floor["basis"], &floor["list"][0]["outlines"]), (&json!(1100.), &json!(440.), &json!("exact"), &json!(2)));
    }
    let stack = placed("block", &[DAffine3::IDENTITY, DAffine3::from_translation(DVec3::Z * 30.)]);
    for (side, model) in [1., -1.].into_iter().flat_map(|side| [(side, model("nested_assembly_colors")), (side, stack.clone()), (side, mesh_of(&stack, |_| ()))]) {
        let top = if model.structure.mesh || model.geometry.len() == 1 { 15. } else { 2.5 }; // pins on brackets
        assert!(cut_some(&model, [0., 0., side, top * side], None, 0..9).unwrap_err().contains("cuts nothing"));
    }
    // What a plane only touches from below: a round side along a line, a ball in a point, and a ring along a circle.
    for (name, plane) in [("cylinder", [1., 0., 0., 5.]), ("sphere", [0., 0., 1., 12.]), ("torus", [0., 0., 1., 5.])] {
        assert!(cut_some(&model(name), plane, None, 0..9).unwrap_err().contains("cuts nothing"), "{name}");
    }
    // Of an open body, the outline is what still crosses the plane.
    let open = cut(&without_face("nested_boxes", 0), [0., 0., 1., -25.]);
    assert!(open["area"].as_str().unwrap().contains("holes") && open["length"].as_f64().unwrap() <= 440., "{open}");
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

/// The circles at the ends, as they are in generate.py: their centers and radii.
const CYLINDER: [(DVec3, f64); 2] = [(DVec3::ZERO, 5.), (dvec3(0., 0., 20.), 5.)];
const CONE: [(DVec3, f64); 2] = [(DVec3::ZERO, 10.), (dvec3(0., 0., 15.), 4.)];

/// Between two circles on an axis, whose centers and radii are given: a ball is one point with a radius in every direction.
#[test]
fn the_range_in_a_slanted_direction_is_that_of_the_shape() {
    let range = |model: &Model, [x, y, z]: [f64; 3]| {
        let error = cut_some(model, [x, y, z, 1000.], None, 0..9).unwrap_err();
        let (_, range) = error.split_once(" goes from ").unwrap();
        let mut numbers = range.trim_end_matches(" file units").trim_end_matches(" mm").split(" to ").map(|n| n.parse::<f64>().unwrap());
        [numbers.next().unwrap(), numbers.next().unwrap()]
    };
    let near = |name: &str, model: &Model, direction: [f64; 3], [low, high]: [f64; 2]| {
        let got = range(model, direction);
        let inside = [got[0] - low, high - got[1]];
        assert!(inside.iter().all(|by| (-1e-3..0.03).contains(by)), "{name} {direction:?}: {got:?} instead of {:?}", [low, high]);
    };
    let round = |ends: [(DVec3, f64); 2], axis: DVec3, direction: [f64; 3]| {
        let n = DVec3::from(direction).normalize();
        let slant = (1. - n.dot(axis).powi(2)).max(0.).sqrt();
        let [(a, r), (b, s)] = ends.map(|(center, radius)| (center.dot(n), radius * slant));
        [(a - r).min(b - s), (a + r).max(b + s)]
    };
    let turn = DAffine3::from_rotation_translation(DQuat::from_rotation_y(0.5) * DQuat::from_rotation_x(0.8), dvec3(7., -3., 40.));
    let mirror = DAffine3 { translation: dvec3(100., 0., 0.), ..DAffine3::from_scale(dvec3(-2., 2., 2.)) };
    for direction in [[1., 1., 0.], [1., 1., 1.], [-1., 2., 3.], [0.02, 0., 1.]] {
        near("sphere", &model("sphere"), direction, [-12., 12.]);
        for (name, ends) in [("cylinder", CYLINDER), ("cone", CONE)] {
            near(name, &model(name), direction, round(ends, DVec3::Z, direction));
            near(name, &mesh(name, 0), direction, round(ends, DVec3::Z, direction));
            for (what, world, scale) in [("turned", turn, 1.), ("mirrored", mirror, 2.)] {
                let moved = ends.map(|(center, radius)| (world.transform_point3(center), radius * scale));
                near(what, &placed(name, &[world]), direction, round(moved, world.transform_vector3(DVec3::Z).normalize(), direction));
            }
        }
    }
    // Along its own axes, the box of a body is exact, and its triangles are not. Also if it is turned by a quarter or mirrored.
    let quarter = DAffine3::from_rotation_x(std::f64::consts::FRAC_PI_2);
    for world in [DAffine3::IDENTITY, quarter] {
        for direction in [[1., 0., 0.], [0., -1., 0.], [0., 0., 1.]] {
            assert_eq!(range(&placed("sphere", &[world]), direction), [-12., 12.]);
        }
    }
    assert_eq!(range(&placed("sphere", &[mirror]), [1., 0., 0.]), [76., 124.]);
    // Several bodies: from the first to the last.
    let two = placed("sphere", &[DAffine3::IDENTITY, DAffine3::from_translation(dvec3(100., 100., 0.))]);
    near("two", &two, [1., 1., 0.], [-12., 12. + 100. * 2f64.sqrt()]);
}

/// No face of b2 could be turned into triangles, so nobody knows where it is.
#[test]
fn a_body_without_points_has_no_range() {
    let mut boxes = model("nested_boxes");
    let empty = |body: usize| {
        let header = Header { body: body as u32, stage: FINE, faces: 1, ..Zeroable::zeroed() };
        let block = [bytes_of(&header), bytes_of(&Face { flags: FACE_FAILED, ..Zeroable::zeroed() })].concat();
        Geometry::parse(aligned(block.len(), |to| { to.copy_from_slice(&block); Ok(()) }).unwrap(), 0..block.len()).unwrap()
    };
    boxes.geometry[1] = Some(empty(1));
    for plane in [[0., 0., 1., 500.], [1., 1., 1., 500.]] {
        let error = cut_some(&boxes, plane, Some(1), 0..9).unwrap_err();
        assert_eq!(error, "No face of b2 could be displayed, so it has no size");
        assert!(!cut_some(&boxes, plane, None, 0..9).unwrap_err().contains("inf"), "the others have one");
    }
    (0..3).for_each(|body| boxes.geometry[body] = Some(empty(body)));
    assert_eq!(cut_some(&boxes, [0., 0., 1., 500.], None, 0..9).unwrap_err(), "No face of the model could be displayed, so it has no size");
    let shot = Shot { section: Section::new([0., 0., 1.], 0.), ..Default::default() };
    let error = shot::take(&mut Renderer::new(true).unwrap(), &boxes, &mut Scene::of(&boxes), &shot).err().unwrap();
    assert_eq!(error, "No face of what is shown could be displayed, so it has no size");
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
    let block = cut(&mesh("block", 0), [0., 0., 1., 10.]);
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
