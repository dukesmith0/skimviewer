//! Known dimensions, from the tables alone. The kernel's distances are in kernel.rs.

mod common;

use common::{model, placed};
use glam::{DAffine3, DQuat, DVec3, dvec3};
use skimview_core::measure::{self, Basis, Filter, Item, Spot, Value, along, describe, faces, on_model, one, two};
use skimview_core::model::{FACE_KINDS, Id, Model, RECOGNIZED};
use skimview_core::render::Scene;
use std::path::Path;

fn value(values: &[Value], name: &str) -> f64 {
    values.iter().find(|v| v.name == name).unwrap_or_else(|| panic!("no {name} in {values:?}")).amount
}

fn is(values: &[Value], expected: &[(&str, f64)]) {
    assert_eq!(values.iter().map(|v| v.name).collect::<Vec<_>>(), expected.iter().map(|e| e.0).collect::<Vec<_>>());
    for (v, e) in values.iter().zip(expected) {
        assert!((v.amount - e.1).abs() < 1e-6, "{}: {} instead of {}", v.name, v.amount, e.1);
    }
}

fn face(model: &Model, scene: &Scene, kind: &str, normal: Option<DVec3>) -> Item {
    let all = faces(scene, Filter { kind: Some(kind), ..Default::default() });
    let points = |id: Id| normal.is_none_or(|n| {
        let d = describe(model, scene, id).unwrap();
        (0..3).all(|i| (d["normal"][i].as_f64().unwrap() - n[i]).abs() < 1e-9)
    });
    Item::Whole(all.iter().map(|f| f.0).find(|id| points(*id)).unwrap())
}

fn item(text: &str) -> Item {
    text.parse().unwrap()
}

/// What is written on the model: each size with its name, and how long its line is.
fn drawn(model: &Model, id: Id, viewer: [DVec3; 2]) -> Vec<(&'static str, f64, f64)> {
    let sizes = on_model(model, &Scene::of(model), id, viewer).unwrap();
    sizes.iter().map(|s| (s.value.name, (s.value.amount * 1e6).round() / 1e6, (s.ends[0].distance(s.ends[1]) * 1e6).round() / 1e6)).collect()
}

/// The edges of this kind in the first body.
fn edges(model: &Model, kind: u32) -> Vec<Id> {
    let all = model.geometry[0].as_ref().unwrap().edges().iter();
    (0..).zip(all).filter(|(_, e)| e.kind == kind).map(|(i, _)| Id::Edge(0, i)).collect()
}

#[test]
fn items_are_written_as_they_are_read() {
    for text in ["b1", "b2.f3", "b1.e4", "b1.e4.start", "b1.e4.end", "b1.e4.middle", "b1.f3.center", "1,-2.5,0.001"] {
        assert_eq!(item(text).to_string(), text);
    }
    assert_eq!(item("b1.e4.center"), Item::Spot(Id::Edge(0, 3), Spot::Center));
    assert_eq!(item(" 1, 2 ,3 "), Item::Point(dvec3(1., 2., 3.), Basis::Exact));
    for bad in ["", "b0", "b1.", "b1.center.center", ".center", "b1.e4center", "1,2", "1,2,3,4", "1,2,nan", "1,2,inf", "b1.v2"] {
        assert!(bad.parse::<Item>().is_err(), "accepted {bad:?}");
    }
}

/// From the front and a little from above.
const VIEWER: [DVec3; 2] = [dvec3(0.6, -0.64, 0.48), dvec3(-0.3283, 0.3502, 0.8773)];

#[test]
fn sizes_are_where_they_belong() {
    // 10 x 20 x 30 mm around the origin.
    let block = model("block");
    let scene = Scene::of(&block);
    let whole = |item: Item| item.id().unwrap();
    for (normal, sides) in [(DVec3::X, [30., 20.]), (DVec3::NEG_Y, [30., 10.]), (DVec3::Z, [20., 10.])] {
        let id = whole(face(&block, &scene, "plane", Some(normal)));
        assert_eq!(drawn(&block, id, VIEWER), [("length", sides[0], sides[0]), ("width", sides[1], sides[1])]);
        for size in on_model(&block, &scene, id, VIEWER).unwrap() {
            let middle = (size.ends[0] + size.ends[1]) / 2.;
            assert!(size.value.basis == Basis::Exact && size.aside.dot(normal).abs() < 1e-9 && size.aside.dot(size.ends[1] - size.ends[0]).abs() < 1e-9);
            let face_middle = normal * dvec3(5., 10., 15.);
            assert!((middle - face_middle).normalize().distance(size.aside) < 1e-9, "{size:?} does not point out of the face");
        }
    }
    let lengths: Vec<_> = edges(&block, 1).into_iter().flat_map(|e| drawn(&block, e, VIEWER)).collect();
    assert_eq!([10., 20., 30.].map(|want| lengths.iter().filter(|l| **l == ("length", want, want)).count()), [4, 4, 4]);

    // Radius 5, 20 mm long, from z = 0. The end that the viewer sees.
    let cylinder = model("cylinder");
    let scene = Scene::of(&cylinder);
    let round = whole(face(&cylinder, &scene, "cylinder", None));
    for id in [round, whole(face(&cylinder, &scene, "plane", None)), edges(&cylinder, 2)[0]] {
        assert_eq!(drawn(&cylinder, id, VIEWER), [("diameter", 10., 10.)], "{id}");
    }
    for (toward, z) in [(DVec3::Z, 20.), (DVec3::NEG_Z, 0.)] {
        let size = on_model(&cylinder, &scene, round, [toward, DVec3::Y]).unwrap()[0];
        assert!(size.ends.iter().all(|p| (p.z - z).abs() < 1e-9), "{size:?}");
    }
    let sphere = model("sphere");
    let ball = drawn(&sphere, Id::Face(0, 0), VIEWER);
    assert!(ball.len() == 1 && ball[0].0 == "diameter" && ball[0].1 == ball[0].2, "{ball:?}");
    let large = placed("block", &[DAffine3::from_scale(DVec3::splat(2.))]);
    assert_eq!(drawn(&large, whole(face(&large, &Scene::of(&large), "plane", Some(DVec3::Z))), VIEWER)[0], ("length", 40., 40.));
}

/// Holes, half holes, fillets and steps: every size that is drawn is one of the table's, or that of a rectangle with that area.
#[test]
fn sizes_on_a_real_part_fit_the_tables() {
    for name in ["features", "tiny", "halves", "nested_assembly_colors", "torus", "cone"] {
        let model = model(name);
        let scene = Scene::of(&model);
        for (body, geometry) in (0..).zip(model.geometry.iter().flatten()) {
            let ids = (0..geometry.edges().len() as u32).map(|i| Id::Edge(body, i)).chain((0..geometry.faces().len() as u32).map(|i| Id::Face(body, i)));
            for id in ids {
                let table = one(&model, &scene, Item::Whole(id)).unwrap();
                let sizes = on_model(&model, &scene, id, VIEWER).unwrap();
                for size in &sizes {
                    let on_line = size.ends[0].distance(size.ends[1]);
                    assert!(size.ends[0] == size.ends[1] || (on_line / size.value.amount - 1.).abs() < 1e-6, "{name} {id}: {size:?}");
                    let known = table.iter().any(|v| v.name == size.value.name && (v.amount / size.value.amount - 1.).abs() < 1e-9);
                    let Id::Face(_, f) = id else { assert!(known, "{name} {id}: {size:?} is not in {table:?}"); continue };
                    assert!(known || FACE_KINDS[geometry.faces()[f as usize].kind as usize] == "plane", "{name} {id}: {size:?} is not in {table:?}");
                }
                // A hole only makes the area smaller.
                if let ([a, b], Id::Face(..)) = (&sizes[..], id) {
                    assert!(value(&table, "area") <= a.value.amount * b.value.amount * (1. + 1e-6), "{name} {id}");
                }
            }
        }
    }
}

#[test]
fn single_items_match_their_known_sizes() {
    let pi = std::f64::consts::PI;
    let whole = |name: &str, kind: &str| {
        let model = model(name);
        let scene = Scene::of(&model);
        one(&model, &scene, face(&model, &scene, kind, None)).unwrap()
    };
    is(&whole("cylinder", "cylinder"), &[("area", 200. * pi), ("radius", 5.), ("diameter", 10.)]);
    is(&whole("cylinder", "plane"), &[("area", 25. * pi)]);
    is(&whole("sphere", "sphere"), &[("area", 576. * pi), ("radius", 12.), ("diameter", 24.)]);
    is(&whole("torus", "torus"), &[("area", 400. * pi * pi), ("ring radius", 20.), ("tube radius", 5.)]);
    assert!((value(&whole("cone", "cone"), "half angle") - 21.80140948635181).abs() < 1e-6);
    assert!((value(&whole("inch_block", "cylinder"), "diameter") - 12.7).abs() < 1e-6);
    assert!((value(&whole("tiny", "cylinder"), "diameter") - 0.04).abs() < 1e-6);
    assert!((value(&whole("far_from_origin", "cylinder"), "radius") - 5.).abs() < 1e-6);

    let block = model("block");
    let scene = Scene::of(&block);
    is(&one(&block, &scene, item("b1")).unwrap(), &[("X size", 10.), ("Y size", 20.), ("Z size", 30.)]);
    assert!((faces(&scene, Filter::default()).iter().map(|f| f.1.area).sum::<f64>() - 2200.).abs() < 1e-6);
    let cylinder = model("cylinder");
    let circle = one(&cylinder, &Scene::of(&cylinder), Item::Whole(edges(&cylinder, 2)[0])).unwrap();
    is(&circle, &[("length", 10. * pi), ("radius", 5.), ("diameter", 10.)]);
}

/// STEP can place a part larger, or mirrored. What the tables say is then not what one sees.
#[test]
fn enlarged_and_mirrored_copies_have_their_own_sizes() {
    let pi = std::f64::consts::PI;
    let model = placed("cylinder", &[DAffine3::IDENTITY, DAffine3::from_scale(dvec3(-2., 2., 2.))]);
    let scene = Scene::of(&model);
    let sides = |radius: f64| faces(&scene, Filter { kind: Some("cylinder"), radius: Some(radius), ..Default::default() });
    assert_eq!((sides(5.).len(), sides(10.).len()), (1, 1));
    let side = sides(10.)[0].0;
    is(&one(&model, &scene, Item::Whole(side)).unwrap(), &[("area", 800. * pi), ("radius", 10.), ("diameter", 20.)]);
    let Id::Edge(_, circle) = edges(&model, 2)[0] else { unreachable!() };
    is(&one(&model, &scene, Item::Whole(Id::Edge(1, circle))).unwrap(), &[("length", 20. * pi), ("radius", 10.), ("diameter", 20.)]);
}

#[test]
fn a_size_is_not_exact_before_the_exact_box_is_there() {
    let mut model = model("block");
    assert!(Scene::of(&model).envelope(0).unwrap().2);
    let body = model.geometry[0].as_mut().unwrap();
    (body.header.stage, body.header.low, body.header.high) = (1, [0.; 3], [0.; 3]);
    assert!(!Scene::of(&model).envelope(0).unwrap().2);
}

/// Far away, their endless lines cross. That says nothing about the holes.
#[test]
fn nearly_parallel_axes_have_no_distance() {
    let model = placed("cylinder", &[DAffine3::IDENTITY, DAffine3::from_rotation_translation(DQuat::from_rotation_y(2e-6), dvec3(50., 0., 0.))]);
    let scene = Scene::of(&model);
    let sides = faces(&scene, Filter { kind: Some("cylinder"), ..Default::default() });
    let found = two(&model, &scene, Item::Whole(sides[0].0), Item::Whole(sides[1].0)).unwrap();
    assert_eq!(found.values.iter().map(|v| v.name).collect::<Vec<_>>(), ["angle"]);
}

#[test]
fn a_spline_that_is_a_cylinder_says_so() {
    let model = model("spline_cylinder");
    let scene = Scene::of(&model);
    let side = one(&model, &scene, face(&model, &scene, "cylinder", None)).unwrap();
    assert!((value(&side, "radius") - 5.).abs() < 1e-6, "{side:?}");
    // OCCT's area of a spline is never sure.
    assert_eq!(side.iter().map(|v| v.basis).collect::<Vec<_>>(), [Basis::Sampled, Basis::Fitted, Basis::Fitted]);
    let ends = faces(&scene, Filter { kind: Some("plane"), ..Default::default() });
    assert_eq!(ends.len(), 2);
    for (id, _) in ends {
        let area = one(&model, &scene, Item::Whole(id)).unwrap()[0];
        // Shown as "about": the tolerance that OCCT gets here is 0.1 %.
        assert_eq!(area.basis, Basis::Sampled);
        assert!((area.amount / (25. * std::f64::consts::PI) - 1.).abs() < 1e-3, "{area:?}");
    }
}

#[test]
fn angles_and_distances_between_planes() {
    let model = placed("block", &[DAffine3::IDENTITY, DAffine3::from_rotation_z(45f64.to_radians())]);
    let scene = Scene::of(&model);
    let of = |body: u32, n: DVec3| {
        let all = faces(&scene, Filter { body: Some(body), ..Default::default() });
        let id = all.iter().map(|f| f.0).find(|id| (0..3).all(|i| (describe(&model, &scene, *id).unwrap()["normal"][i].as_f64().unwrap() - n[i]).abs() < 1e-9));
        Item::Whole(id.unwrap())
    };
    is(&two(&model, &scene, of(0, DVec3::X), of(0, DVec3::NEG_X)).unwrap().values, &[("angle", 0.), ("plane distance", 10.)]);
    is(&two(&model, &scene, of(0, DVec3::Z), of(0, DVec3::NEG_Z)).unwrap().values, &[("angle", 0.), ("plane distance", 30.)]);
    is(&two(&model, &scene, of(0, DVec3::X), of(0, DVec3::Y)).unwrap().values, &[("angle", 90.)]);
    let slanted = dvec3(1., 1., 0.).normalize();
    is(&two(&model, &scene, of(0, DVec3::X), of(1, slanted)).unwrap().values, &[("angle", 45.)]);

    // The planes are 4 mm apart. The faces are not above each other, so the kernel must say how far those are apart.
    let plates = common::model("trimmed_distance");
    let scene = Scene::of(&plates);
    let of = |body: u32, up: f64| {
        let all = faces(&scene, Filter { body: Some(body), kind: Some("plane"), radius: None });
        Item::Whole(all.iter().map(|f| f.0).find(|id| (describe(&plates, &scene, *id).unwrap()["normal"][2].as_f64().unwrap() - up).abs() < 1e-9).unwrap())
    };
    let found = two(&plates, &scene, of(0, 1.), of(1, -1.)).unwrap();
    is(&found.values, &[("angle", 0.), ("plane distance", 4.)]);
    assert!(found.closest.is_none());
}

#[test]
fn axes_of_moved_and_turned_copies() {
    let turned = DAffine3::from_rotation_translation(DQuat::from_rotation_x(90f64.to_radians()), dvec3(40., 0., 0.));
    let model = placed("cylinder", &[DAffine3::IDENTITY, DAffine3::from_translation(dvec3(30., 40., 7.)), turned, DAffine3::from_translation(dvec3(0., 0., 50.))]);
    let scene = Scene::of(&model);
    let sides = faces(&scene, Filter { kind: Some("cylinder"), ..Default::default() });
    assert_eq!(sides.len(), 4);
    let to = |i: usize| two(&model, &scene, Item::Whole(sides[0].0), Item::Whole(sides[i].0)).unwrap().values;
    is(&to(1), &[("angle", 0.), ("axis distance", 50.)]);
    is(&to(2), &[("angle", 90.), ("axis distance", 40.)]);
    is(&to(3), &[("angle", 0.), ("axis distance", 0.)]);

    // Two holes: from center to center.
    let circles = edges(&model, 2);
    let far = Id::Edge(1, match circles[0] { Id::Edge(_, i) => i, _ => unreachable!() });
    let found = two(&model, &scene, Item::Whole(circles[0]), Item::Whole(far)).unwrap();
    is(&found.values, &[("center distance", dvec3(30., 40., 7.).length()), ("angle", 0.), ("axis distance", 50.)]);
    let found = two(&model, &scene, Item::Spot(circles[0], Spot::Center), Item::Spot(far, Spot::Center)).unwrap();
    let [a, b] = found.closest.unwrap();
    assert!((a.distance(b) - dvec3(30., 40., 7.).length()).abs() < 1e-9 && found.values.is_empty());
}

#[test]
fn points_and_straight_edges_need_no_kernel() {
    let model = model("block");
    let scene = Scene::of(&model);
    let lines = edges(&model, 1);
    assert_eq!(lines.len(), 12);
    for &a in &lines {
        for spot in [Spot::Start, Spot::Middle, Spot::End] {
            let along = two(&model, &scene, Item::Spot(a, spot), Item::Whole(a)).unwrap();
            let [p, q] = along.closest.unwrap();
            assert!(p.distance(q) < 1e-9);
        }
        for &b in lines.iter().filter(|b| **b != a) {
            let [p, q] = two(&model, &scene, Item::Whole(a), Item::Whole(b)).unwrap().closest.unwrap();
            // The same, found the slow way.
            let ends = |id| [Spot::Start, Spot::End].map(|s| one(&model, &scene, Item::Spot(id, s)).unwrap()).map(|v| dvec3(v[0].amount, v[1].amount, v[2].amount));
            let ([a0, a1], [b0, b1]) = (ends(a), ends(b));
            let steps = || (0..=20).map(|i| f64::from(i) / 20.);
            let slow = steps().flat_map(|s| steps().map(move |t| a0.lerp(a1, s).distance(b0.lerp(b1, t)))).fold(f64::MAX, f64::min);
            assert!((p.distance(q) - slow).abs() < 1e-9, "{a} to {b}: {} instead of {slow}", p.distance(q));
        }
    }
    // Lines that cross in the middle, seen from above, 30 mm apart.
    let crossed = placed("block", &[DAffine3::IDENTITY, DAffine3::from_rotation_z(90f64.to_radians())]);
    let scene = Scene::of(&crossed);
    let slow: f64 = 0.;
    let nearest = |a: u32, b: u32| two(&crossed, &scene, Item::Whole(Id::Edge(0, a)), Item::Whole(Id::Edge(1, b))).unwrap().closest.unwrap();
    assert!((0..12).flat_map(|a| (0..12).map(move |b| (a, b))).any(|(a, b)| (nearest(a, b)[0].distance(nearest(a, b)[1]) - slow).abs() < 1e-9));
}

#[test]
fn what_rounding_leaves_over_is_no_distance() {
    let model = model("block");
    let near = |x: f64| two(&model, &Scene::of(&model), Item::Point(DVec3::X, Basis::Exact), Item::Point(dvec3(1. + x, 0., 0.), Basis::Exact)).unwrap();
    let distance = |x: f64| { let found = near(x); skimview_core::measure::apart(found.closest.unwrap(), found.basis).amount };
    assert_eq!(distance(1e-12), 0.);
    assert!((distance(1e-6) - 1e-6).abs() < 1e-12);
}

#[test]
fn the_middle_of_a_circle_is_on_the_other_side() {
    let model = model("cylinder");
    let scene = Scene::of(&model);
    let circle = edges(&model, 2)[0];
    let at = |spot| {
        let v = one(&model, &scene, Item::Spot(circle, spot)).unwrap();
        dvec3(v[0].amount, v[1].amount, v[2].amount)
    };
    assert!(at(Spot::Start).distance(at(Spot::End)) < 1e-9);
    assert!((at(Spot::Start).distance(at(Spot::Middle)) - 10.).abs() < 1e-9);
    assert!((at(Spot::Start).distance(at(Spot::Center)) - 5.).abs() < 1e-9);
}

#[test]
fn what_cannot_be_measured_is_said_in_words() {
    let block = model("block");
    let scene = Scene::of(&block);
    let ask = |a: &str, b: &str| two(&block, &scene, item(a), item(b)).map(|_| ()).unwrap_err();
    assert_eq!(ask("b1.f1", "b1.f1"), "These two are the same");
    assert!(ask("b1.f1", "b1.f99").contains("Body b1 has f1 to f6"));
    assert!(ask("b1", "b2").contains("This file has only b1."));
    assert!(ask("b1.f1.center", "b1").contains("b1.f1 has no such point"));
    assert!(ask("b1.start", "b1").contains("b1 has no such point"));
    assert!(ask("b1.e1.center", "b1").contains("no exact center"));
    assert!(describe(&block, &scene, Id::Edge(0, 0)).unwrap_err().contains("not a face"));
    // Still loading.
    let coarse = Model::new(block.structure.clone());
    assert!(one(&coarse, &Scene::of(&coarse), item("b1.f1")).unwrap_err().contains("still loading"));
}

#[test]
fn planes_along_faces() {
    // 10 x 20 x 30 mm around the origin: as it is, turned a quarter and moved, and mirrored.
    let places = [DAffine3::IDENTITY, DAffine3::from_rotation_translation(DQuat::from_rotation_x(std::f64::consts::FRAC_PI_2), dvec3(100., 0., 0.)), DAffine3::from_scale(dvec3(1., 1., -1.))];
    let block = placed("block", &places);
    let scene = Scene::of(&block);
    for body in 0..3 {
        let (low, high, _) = scene.envelope(body).unwrap();
        let middle = (low + high) / 2.;
        for (id, _) in faces(&scene, Filter { body: Some(body), ..Default::default() }) {
            let plane = along(&block, &scene, id, DVec3::Z).unwrap();
            // The body is on the side that stays, and the plane touches its box.
            let half = plane.normal().abs().dot(high - low) / 2.;
            assert!((plane.above(middle) + half).abs() < 1e-9, "{id}: {plane:?}");
        }
    }
    let cylinder = model("cylinder");
    let scene = Scene::of(&cylinder);
    let of = |kind| faces(&scene, Filter { kind: Some(kind), ..Default::default() })[0].0;
    let plane = along(&cylinder, &scene, of("cylinder"), dvec3(3., 0., 7.)).unwrap();
    assert!(plane.normal().distance(DVec3::X) < 1e-12 && plane.above(DVec3::ZERO).abs() < 1e-9, "{plane:?}");
    let plane = along(&cylinder, &scene, of("cylinder"), DVec3::Z).unwrap();
    assert!(plane.normal().z.abs() < 1e-12, "seen along its axis, any plane through it will do: {plane:?}");
    let sphere = model("sphere");
    assert!(along(&sphere, &Scene::of(&sphere), Id::Face(0, 0), DVec3::Z).unwrap_err().contains("neither flat"));
}

#[test]
fn faces_by_kind_and_radius() {
    let model = model("nested_assembly_colors");
    let scene = Scene::of(&model);
    let all = faces(&scene, Filter::default());
    assert_eq!(all.len(), scene.instances.iter().map(|i| model.geometry[i.body].as_ref().unwrap().faces().len()).sum::<usize>());
    let round = faces(&scene, Filter { kind: Some("cylinder"), ..Default::default() });
    let radius = round[0].1.radius;
    let same = faces(&scene, Filter { radius: Some(radius + 0.0009), ..Default::default() });
    assert!(!same.is_empty() && same.iter().all(|f| (f.1.radius - radius).abs() < 1e-9 && f.1.kind == 2));
    assert!(faces(&scene, Filter { radius: Some(radius + 0.01), ..Default::default() }).iter().all(|f| f.1.radius != radius));
    assert!(faces(&scene, Filter { body: Some(99), ..Default::default() }).is_empty());
}

#[test]
fn the_material_behind_a_face_has_a_thickness() {
    let thickness = |model: &Model, body: u32, face: u32| {
        let facts = measure::report(Path::new("none.step"), model, &Scene::of(model), &[Item::Whole(Id::Face(body, face))], &|| true).unwrap();
        assert_eq!(facts["thickness"]["basis"], "sampled");
        ["min", "max"].map(|name| facts["thickness"][name].as_f64().unwrap())
    };
    // 10 x 20 x 30, and a face of 600 has 10 behind it.
    let block = model("block");
    for (i, face) in block.geometry[0].as_ref().unwrap().faces().iter().enumerate() {
        let [least, most] = thickness(&block, 0, i as u32);
        assert!((least * face.area - 6000.).abs() < 0.01 && most == least, "f{}: {least} to {most}", i + 1);
    }
    // The wall of a box is as thick from the inside as from the outside.
    let boxes = model("nested_boxes");
    assert!((0..12).all(|f| thickness(&boxes, 0, f) == [5., 5.]));
    assert_eq!(thickness(&common::placed("nested_boxes", &[DAffine3::from_scale(DVec3::new(-2., 2., 2.))]), 0, 0), [10., 10.]);
    // Straight through the middle, also where the other side is the same face.
    for (name, kind, across) in [("cylinder", "cylinder", 10.), ("sphere", "sphere", 24.)] {
        let round = model(name);
        let face = round.geometry[0].as_ref().unwrap().faces().iter().position(|f| FACE_KINDS[f.kind as usize] == kind).unwrap();
        let [least, most] = thickness(&round, 0, face as u32);
        assert!(least > 0.98 * across && most <= across, "{name}: {least} to {most}");
    }
}

fn told(model: &Model, items: &[Item]) -> serde_json::Value {
    measure::report(Path::new("none.step"), model, &Scene::of(model), items, &|| true).unwrap()
}

fn at(facts: &serde_json::Value, name: &str) -> DVec3 {
    let list = facts[name].as_array().unwrap_or_else(|| panic!("no {name} in {facts}"));
    DVec3::from_slice(&list.iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>())
}

#[test]
fn a_face_that_moved_is_somewhere_else() {
    // As it is, moved, turned a quarter around x and moved, and mirrored in x and moved.
    let turned = DAffine3::from_rotation_translation(DQuat::from_rotation_x(90f64.to_radians()), dvec3(3., 0., 0.));
    let mirrored = DAffine3 { translation: dvec3(3., 0., 0.), ..DAffine3::from_scale(dvec3(-1., 1., 1.)) };
    let places = [DAffine3::IDENTITY, DAffine3::from_translation(dvec3(3., 4., 0.)), turned, mirrored];

    // 10 mm wide in x, so the side that looks along x lies at 5, and 3 mm further on in the others.
    let block = placed("block", &places);
    let scene = Scene::of(&block);
    for (body, x) in (0..).zip([5., 8., 8., 8.]) {
        let all = faces(&scene, Filter { body: Some(body), ..Default::default() });
        let side = all.iter().map(|(id, _)| told(&block, &[Item::Whole(*id)])).find(|f| at(f, "normal").distance(DVec3::X) < 1e-9).unwrap();
        assert!((at(&side, "point").x - x).abs() < 1e-9 && side["basis"] == "exact" && side["point_basis"].is_null(), "{side}");
    }

    // A radius of 5 around z.
    let cylinder = placed("cylinder", &places);
    for ((id, _), (x, y)) in faces(&Scene::of(&cylinder), Filter { kind: Some("cylinder"), ..Default::default() }).into_iter().zip([(0., Some(0.)), (3., Some(4.)), (3., None), (3., Some(0.))]) {
        let facts = told(&cylinder, &[Item::Whole(id)]);
        let (point, axis) = (at(&facts, "axis_point"), at(&facts, "axis"));
        assert!((point.x - x).abs() < 1e-9 && y.is_none_or(|y| (point.y - y).abs() < 1e-9), "{facts}");
        assert!(axis.abs().distance(if y.is_none() { DVec3::Y } else { DVec3::Z }) < 1e-9, "{facts}");
    }
    let ball = placed("sphere", &places);
    assert_eq!(at(&told(&ball, &[item("b2.f1")]), "center") - at(&told(&ball, &[item("b1.f1")]), "center"), dvec3(3., 4., 0.));

    // As `find` says it.
    for (id, _) in faces(&scene, Filter::default()) {
        let (one, listed) = (told(&block, &[Item::Whole(id)]), describe(&block, &scene, id).unwrap());
        assert_eq!((&one["point"], &one["normal"]), (&listed["point"], &listed["normal"]));
    }
}

#[test]
fn the_place_of_a_spline_is_not_called_exact() {
    let fitted = common::altered("block", |_, faces, _, _| faces[0].flags |= RECOGNIZED);
    let facts = told(&fitted, &[item("b1.f1")]);
    assert_eq!((&facts["basis"], &facts["point_basis"], &facts["normal_basis"]), (&"exact".into(), &"fitted".into(), &"fitted".into()), "{facts}");

    // Of a freeform face, only its triangles tell where it is. The sides of a block are 5, 10 or 15 mm from its middle.
    let freeform = common::altered("block", |_, faces, _, _| faces[0].kind = 0);
    let facts = told(&freeform, &[item("b1.f1")]);
    let middle = at(&facts, "middle");
    assert!([5., 10., 15.].iter().any(|d| (middle.length() - d).abs() < 1e-4) && middle.abs().max_element() == middle.length(), "{facts}");
    assert_eq!((&facts["basis"], &facts["middle_basis"]), (&"exact".into(), &"sampled".into()), "{facts}");
    assert!(facts["point"].is_null());
}

#[test]
fn an_edge_that_moved_is_somewhere_else() {
    let places = [DAffine3::IDENTITY, DAffine3::from_translation(dvec3(3., 4., 7.))];
    let block = placed("block", &places);
    for line in edges(&block, 1) {
        let Id::Edge(_, i) = line else { unreachable!() };
        let [here, moved] = [0, 1].map(|b| told(&block, &[Item::Whole(Id::Edge(b, i))]));
        for (name, spot) in [("start", Spot::Start), ("end", Spot::End)] {
            assert_eq!(at(&here, name).abs(), dvec3(5., 10., 15.), "a corner of the block");
            assert_eq!(at(&moved, name) - at(&here, name), dvec3(3., 4., 7.));
            assert_eq!(at(&here, name), at(&told(&block, &[Item::Spot(line, spot)]), "point"));
        }
    }
    let cylinder = placed("cylinder", &places);
    for circle in edges(&cylinder, 2) {
        let Id::Edge(_, i) = circle else { unreachable!() };
        let facts = told(&cylinder, &[Item::Whole(Id::Edge(1, i))]);
        assert!((at(&facts, "center") - dvec3(3., 4., 0.)).truncate().length() < 1e-9 && at(&facts, "axis").abs() == DVec3::Z, "{facts}");
        assert!(facts["start"].is_null() && facts["end"].is_null(), "a whole circle starts anywhere: {facts}");
    }
    // An arc can turn around its center.
    let round = model("features");
    let arcs: Vec<_> = edges(&round, 2).into_iter().map(|e| told(&round, &[Item::Whole(e)])).filter(|f| f["length"].as_f64().unwrap() < 6. * f["radius"].as_f64().unwrap()).collect();
    assert!(!arcs.is_empty() && arcs.iter().all(|f| (at(f, "start").distance(at(f, "center")) - f["radius"].as_f64().unwrap()).abs() < 2e-3 && f["end"].is_array()), "{arcs:?}");
}

#[test]
fn a_distance_of_0_says_what_it_leaves_open() {
    const OPEN: Option<&str> = Some("touching or overlapping, not known which");
    const TOUCH: Option<&str> = Some("none, they only touch");
    const POINT: Option<&str> = Some("on the surface or inside, not known which");
    // 10 x 20 x 30 mm around the origin, and a second one at another place.
    let pair = |second: DAffine3| Scene::of(&placed("block", &[DAffine3::IDENTITY, second]));
    let up = |z: f64| DAffine3::from_translation(dvec3(0., 0., z));
    let both = |scene: &Scene, a: &str, b: &str| {
        let (one, other) = (measure::overlap(scene, item(a), item(b)), measure::overlap(scene, item(b), item(a)));
        assert_eq!(one, other);
        one
    };
    for (second, expected) in [
        (up(29.), OPEN),
        (up(30.), TOUCH),
        (up(-30.), TOUCH),
        (up(30. - 1e-12), TOUCH), // what rounding leaves over
        (up(30. - 1e-6), OPEN),
        // Its 20 mm lie along z now, and it is 25 mm further up.
        (DAffine3::from_rotation_translation(DQuat::from_rotation_x(90f64.to_radians()), dvec3(0., 0., 25.)), TOUCH),
        (DAffine3::from_rotation_translation(DQuat::from_rotation_x(90f64.to_radians()), dvec3(0., 0., 24.)), OPEN),
        (DAffine3 { translation: dvec3(10., 0., 0.), ..DAffine3::from_scale(dvec3(-1., 1., 1.)) }, TOUCH),
        // It does lie on top, but the box of a turned body comes from triangles.
        (DAffine3::from_rotation_translation(DQuat::from_rotation_z(0.5), dvec3(0., 0., 30.)), OPEN),
    ] {
        let scene = pair(second);
        for (a, b) in [("b1", "b2"), ("b1.f1", "b2.f1"), ("b1", "b2.f3"), ("b1.e1", "b2"), ("b1.e1", "b2.e2")] {
            assert_eq!(both(&scene, a, b), expected, "{a} {b} {second:?}");
        }
    }
    let scene = pair(up(29.));
    for (a, b) in [("b1.f1", "b1.f2"), ("b1", "b1.f1"), ("b1.e1", "b1.f2"), ("b1.f1", "1,2,3"), ("b1.e1", "b2.e1.start"), ("1,2,3", "1,2,3.0"), ("b1", "b1.e1.start"), ("b1", "b1.e1.middle")] {
        assert_eq!(both(&scene, a, b), None, "{a} {b}");
    }
    for (a, b) in [("b1", "1,2,3"), ("b1", "b2.e1.start"), ("b1", "b1.e1.center")] {
        assert_eq!(both(&scene, a, b), POINT, "{a} {b}");
    }

    // A box that misses a face says nothing.
    let mut broken = common::failed_face("block", 0);
    broken.structure.nodes = common::nodes(&[DAffine3::IDENTITY, up(30.)]);
    assert_eq!(both(&Scene::of(&broken), "b1", "b2"), OPEN);

    // In the answer it stands only beside a distance of 0. The edges at x = -5, y = -10 stand on each other.
    let ask = |z: f64| {
        let model = placed("block", &[DAffine3::IDENTITY, up(z)]);
        let upright = edges(&model, 1).into_iter().find(|e| { let f = told(&model, &[Item::Whole(*e)]); (at(&f, "start") - at(&f, "end")).truncate().length() < 1e-9 }).unwrap();
        let Id::Edge(_, i) = upright else { unreachable!() };
        told(&model, &[Item::Whole(upright), Item::Whole(Id::Edge(1, i))])
    };
    for (z, distance, expected) in [(29., 0., OPEN), (30., 0., TOUCH), (31., 1., None)] {
        let facts = ask(z);
        assert_eq!((facts["distance"].as_f64(), facts["overlap"].as_str()), (Some(distance), expected), "{facts}");
    }
}
