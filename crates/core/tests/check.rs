//! A check must never say "pass" about something that nobody knows.

mod common;

use common::{altered, failed_face, mesh, model, placed};
use glam::{DAffine3, DVec3};
use serde_json::Value;
use skimview_core::check::{FAIL, Limit, NOT_VERIFIED, PASS, check};
use skimview_core::inspect::{Matter, summary};
use skimview_core::mass::{Mass, Solid};
use skimview_core::measure::Basis;
use skimview_core::model::{FACE_APPROXIMATE, FACE_KINDS, FACE_ROUGH_AREA, Model, RECOGNIZED};
use skimview_core::render::Scene;
use std::path::Path;

struct Ask<'a> {
    model: &'a Model,
    masses: &'a [Mass],
    density: Option<f64>,
}

impl Ask<'_> {
    fn check(&self, items: &str, value: &str, min: Option<f64>, max: Option<f64>) -> Result<Value, String> {
        let items: Vec<_> = items.split_whitespace().map(|i| i.parse().unwrap()).collect();
        let matter = Matter { masses: self.masses, features: &[], density: self.density };
        check(Path::new("none.step"), self.model, &Scene::of(self.model), &matter, &items, &Limit { value, min, max }, &|| true)
    }

    /// The result, and the reason if there is one.
    fn max(&self, items: &str, value: &str, max: f64) -> (String, String) {
        let facts = self.check(items, value, None, Some(max)).unwrap();
        (facts["result"].as_str().unwrap().into(), facts["why"].as_str().unwrap_or_default().into())
    }
}

fn ask(model: &Model) -> Ask<'_> {
    Ask { model, masses: &[], density: None }
}

fn result(result: &str) -> (String, String) {
    (result.into(), String::new())
}

#[test]
fn a_size_against_its_limits() {
    let block = model("block");
    let ask = ask(&block);
    for (items, value, size) in [("", "x_size", 10.), ("b1", "y_size", 20.), ("", "z_size", 30.), ("", "bodies", 1.), ("0,0,0 3,4,0", "distance", 5.), ("7,8,9", "z", 9.)] {
        assert_eq!(ask.max(items, value, size), result(PASS), "{value} is equal to the limit");
        assert_eq!(ask.max(items, value, size - 0.01), result(FAIL), "{value}");
        assert_eq!(ask.check(items, value, Some(size + 0.01), None).unwrap()["result"], FAIL, "{value}");
    }
    let facts = ask.check("b1.f1", "area", Some(1.), Some(1000.)).unwrap();
    assert_eq!((&facts["result"], &facts["items"][0], &facts["basis"], &facts["min"]), (&PASS.into(), &"b1.f1".into(), &"exact".into(), &1.0.into()));
    assert!(facts["measured"].as_f64().unwrap() >= 200.);

    let error = |items: &str, value: &str, min, max| ask.check(items, value, min, max).unwrap_err();
    assert!(error("b1", "diameter", None, Some(1.)).contains("b1 has no diameter. It has x_size, y_size, z_size"));
    let thickness = error("b1.f1", "thickness", Some(1.), None);
    assert!(thickness.contains("only sampled") && thickness.contains("measure"), "{thickness}");
    assert!(error("b1", "thickness", Some(1.), None).contains("b1 has no thickness"), "a body has none");
    assert!(error("", "hole", None, Some(1.)).starts_with("The file has no hole"));
    // Nobody has weighed it for a name that does not exist, and yet these are names that work.
    assert!(error("", "mass", None, Some(1.)).ends_with("It has bodies, x_size, y_size, z_size, area, volume, mass_kg"));
    assert!(error("b1", "weight", None, Some(1.)).ends_with("It has x_size, y_size, z_size, area, volume, mass_kg"));
    assert!(!error("b1.f1", "volume", None, Some(1.)).contains("mass_kg"), "a face weighs nothing");
    assert!(error("b1", "x_size", None, None).contains("Give min, max or both"));
    assert!(error("b1", "x_size", Some(2.), Some(1.)).contains("larger than"));
    assert!(error("b1", "x_size", Some(f64::NAN), None).contains("larger than"));
    assert!(error("b1.f9", "area", None, Some(1.)).contains("f1 to f6") && error("b2", "x_size", None, Some(1.)).contains("only b1"));
    assert!(error("b1.f1 b1.f1", "distance", None, Some(1.)).contains("the same"));
}

#[test]
fn a_missing_face_never_passes() {
    let block = failed_face("block", 2);
    let ask = ask(&block);
    for items in ["", "b1", "b1.f3"] {
        let value = if items == "b1.f3" { "area" } else { "x_size" };
        let (result, why) = ask.max(items, value, 1e6);
        assert!(result == NOT_VERIFIED && why.contains("b1.f3"), "{items}: {result}, {why}");
    }
    assert_eq!(ask.max("b1.f1", "area", 1e6), result(PASS), "the other faces are there");
}

#[test]
fn a_fitted_value_near_its_limit_is_not_verified() {
    let spline = model("spline_cylinder");
    let faces = spline.geometry[0].as_ref().unwrap().faces();
    let round = faces.iter().position(|f| FACE_KINDS[f.kind as usize] == "cylinder").unwrap();
    assert!(faces[round].flags & RECOGNIZED != 0 && faces[round].flags & FACE_ROUGH_AREA != 0);
    let (ask, face) = (ask(&spline), format!("b1.f{}", round + 1));
    let (near, why) = ask.max(&face, "diameter", 10.);
    assert!(near == NOT_VERIFIED && why.contains("reaches across the limit"), "{near}, {why}");
    assert_eq!((ask.max(&face, "diameter", 10.01), ask.max(&face, "diameter", 9.99)), (result(PASS), result(FAIL)));
    let area = faces[round].area;
    assert_eq!((ask.max(&face, "area", area).0.as_str(), ask.max(&face, "area", area * 1.1)), (NOT_VERIFIED, result(PASS)));
}

/// The triangles are as coarse as the size of the whole model allows, also those of a small part.
#[test]
fn a_small_turned_part_in_a_large_model() {
    let mut pin = placed("cylinder", &[DAffine3::from_rotation_y(0.35)]);
    let facts = ask(&pin).check("b1", "x_size", None, Some(1.)).unwrap();
    assert_eq!(facts["basis"], "sampled");
    let size = facts["measured"].as_f64().unwrap();
    assert_eq!(ask(&pin).max("b1", "x_size", size + 0.1), result(PASS));
    pin.summary.envelope = Some([[0.; 3], [600., 0., 0.]]);
    let (large, why) = ask(&pin).max("b1", "x_size", size + 0.1);
    assert!(large == NOT_VERIFIED && why.contains("only good to 0.6"), "{large}, {why}");
    assert_eq!(ask(&pin).max("b1", "x_size", size - 0.1).0, NOT_VERIFIED);
    assert_eq!((ask(&pin).max("b1", "x_size", size + 0.7), ask(&pin).max("b1", "x_size", size - 0.7)), (result(PASS), result(FAIL)));
}

#[test]
fn volume_and_mass_only_if_they_are_known() {
    let block = model("block");
    let mass = |solid: Result<f64, &str>, basis| [Mass { area: Ok(2200.), solid: solid.map(|volume| Solid { volume, center: DVec3::ZERO }).map_err(String::from), basis }];
    let [known, sampled, open] = [mass(Ok(6000.), Basis::Exact), mass(Ok(6000.), Basis::Sampled), mass(Err("its surface has holes"), Basis::Exact)];
    let tiny = mass(Ok(4.9), Basis::Exact); // 4.9 mg as water. A thousandth of a gram is a lot then
    let ask = |masses, density| Ask { model: &block, masses, density };
    for items in ["", "b1"] {
        assert_eq!((ask(&known, None).max(items, "volume", 6000.), ask(&known, None).max(items, "area", 2199.)), (result(PASS), result(FAIL)));
        assert!(ask(&known, None).max(items, "mass_kg", 1.).1.contains("no density"));
        assert_eq!(ask(&known, Some(1000.)).max(items, "mass_kg", 0.006), result(PASS));
        assert_eq!(["4e-6", "4.8e-6", "4.9e-6", "5e-6"].map(|kg| ask(&tiny, Some(1000.)).max(items, "mass_kg", kg.parse().unwrap()).0), [FAIL, FAIL, PASS, PASS]);
        assert_eq!(ask(&sampled, None).max(items, "volume", 6001.).0, NOT_VERIFIED);
        let (result, why) = ask(&open, Some(1000.)).max(items, "mass_kg", 1.);
        assert!(result == NOT_VERIFIED && why.contains("holes"), "{why}");
    }
}

/// An STL file says neither its unit nor what was designed.
#[test]
fn an_stl_only_with_a_unit_that_somebody_gave() {
    let mut block = mesh("block", 0);
    let (without, why) = ask(&block).max("", "x_size", 100.);
    assert!(without == NOT_VERIFIED && why.contains("does not say what its numbers mean"), "{why}");
    let masses = [Mass { area: Ok(2200.), solid: Ok(Solid { volume: 6000., center: DVec3::ZERO }), basis: Basis::Sampled }];
    for items in ["", "b1"] {
        let (result, why) = Ask { model: &block, masses: &masses, density: Some(7850.) }.max(items, "mass_kg", 1.);
        assert!(result == NOT_VERIFIED && why.contains("does not say what its numbers mean"), "{why}");
    }
    assert_eq!(ask(&block).max("", "bodies", 1.), result(PASS), "that needs no unit");
    block.structure.set_units(Some("mm")).unwrap();
    let facts = ask(&block).check("", "x_size", Some(10.), Some(10.)).unwrap();
    assert!(facts["result"] == PASS && facts["basis"] == "sampled" && facts["note"].as_str().unwrap().starts_with("mesh-based"), "{facts}");
    assert_eq!(ask(&block).max("", "x_size", 9.), result(FAIL));
    assert!(ask(&block).check("b1.f1", "area", None, Some(1.)).unwrap_err().contains("no faces"));
}

/// Some STEP files hold ready-made triangles instead of surfaces. A round bar of 10 mm can be 9.7 mm wide there.
#[test]
fn triangles_in_a_step_file_are_never_exact() {
    let bar = altered("cylinder", |_, faces, _, _| faces.iter_mut().for_each(|f| f.flags |= FACE_APPROXIMATE));
    let masses = [Mass { area: Ok(700.), solid: Ok(Solid { volume: 1500., center: DVec3::ZERO }), basis: Basis::Sampled }];
    let ask = Ask { masses: &masses, ..ask(&bar) };
    for (items, value, limit) in [("", "x_size", 10.), ("b1", "x_size", 10.), ("", "volume", 1500.), ("b1", "area", 700.)] {
        assert_eq!(ask.max(items, value, limit).0, NOT_VERIFIED, "{value} of {items:?} is only as good as the triangles");
        let facts = ask.check(items, value, None, Some(limit * 1.1)).unwrap();
        assert!(facts["result"] == PASS && facts["basis"] == "sampled" && facts["note"].as_str().is_some_and(|n| n.starts_with("mesh-based")), "{facts}");
    }
    let bodies = ask.check("", "bodies", None, Some(1.)).unwrap();
    assert!(bodies["result"] == PASS && bodies["basis"] == "exact" && bodies["note"].is_null(), "{bodies}");
    let facts = summary(&bar, &Scene::of(&bar), &Matter { masses: &masses, features: &[vec![]], density: None });
    assert_eq!(facts["envelope"]["basis"], "sampled");
}

#[test]
fn what_depends_on_an_unknown_place_never_passes() {
    let mut two = model("nested_boxes");
    let wanted = [("b1.e1 b2.e1", "distance"), ("b1", "x_size"), ("b1.f1", "area")];
    for (items, value) in wanted {
        assert_eq!(ask(&two).max(items, value, 1e6), result(PASS), "{value} of {items}");
    }
    two.structure.unplaced_parts = 1;
    for (items, value) in &wanted[..2] {
        let (result, why) = ask(&two).max(items, value, 1e6);
        assert!(result == NOT_VERIFIED && why.contains("no position in the file"), "{value} of {items}: {result}, {why}");
    }
    let (items, value) = wanted[2];
    assert_eq!(ask(&two).max(items, value, 1e6), result(PASS), "wherever it is");
}

#[test]
fn a_file_with_a_part_missing_never_passes_as_a_whole() {
    let mut block = model("block");
    for lose in [|m: &mut Model| m.structure.missing_parts = 1, |m: &mut Model| (m.structure.missing_parts, m.structure.lost_faces) = (0, 4)] {
        lose(&mut block);
        for value in ["bodies", "x_size"] {
            let (result, why) = ask(&block).max("", value, 1e6);
            assert!(result == NOT_VERIFIED && why.contains("missing") && why.contains("could not be read") == (block.structure.lost_faces > 0), "{value}: {result}, {why}");
        }
        // What is there is still right.
        assert_eq!(ask(&block).max("b1", "x_size", 10.), result(PASS));
    }
}
