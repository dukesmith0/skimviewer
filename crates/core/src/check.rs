//! Whether a value keeps a limit. It passes only if everything that matters was read, and if the value is good enough to
//! tell.

use crate::inspect::{self, Matter};
use crate::measure::{self, Basis, Item, Kind, Value};
use crate::model::{Geometry, Id, Model};
use crate::render::Scene;
use crate::shot;
use glam::DVec3;
use serde_json::{Value as Json, json};
use std::path::Path;

pub struct Limit<'a> {
    /// The name of the value, as in the answers of `inspect` and `measure`.
    pub value: &'a str,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

pub const PASS: &str = "pass";
pub const FAIL: &str = "fail";
pub const NOT_VERIFIED: &str = "not verified";
const NO_UNIT: &str = "the file does not say what its numbers mean. Pass units, if somebody told you";

/// Only these need the kernel to work out what the bodies weigh.
pub fn about_matter(value: &str) -> bool {
    matches!(value, "area" | "volume" | "mass_kg")
}

struct Found {
    name: String,
    amount: Result<f64, String>,
    basis: Basis,
    /// How far off it may be.
    error: f64,
}

/// `items` are none for the whole file, one, or two to look at how they lie to each other. An error means that the question
/// makes no sense. What cannot be measured is "not verified".
pub fn check(file: &Path, model: &Model, scene: &Scene, matter: &Matter, items: &[Item], limit: &Limit, wanted: &dyn Fn() -> bool) -> Result<Json, String> {
    let (min, max) = (limit.min.unwrap_or(f64::NEG_INFINITY), limit.max.unwrap_or(f64::INFINITY));
    if limit.min.is_none() && limit.max.is_none() {
        return Err("Give min, max or both".into());
    }
    if min.is_nan() || max.is_nan() || min > max {
        return Err("The smallest value allowed is larger than the largest".into());
    }
    if let [a, b] = items && a == b {
        return Err("These two are the same".into());
    }
    items.iter().filter_map(|i| i.id()).try_for_each(|id| shot::check(model, scene, id))?;

    let missing: Vec<Id> = shot::failed_faces(model, scene).into_iter().filter(|failed| matters(items, *failed)).collect();
    let found = match values(file, model, scene, matter, items, wanted) {
        Ok(found) => found,
        Err(why) if wanted() => return Ok(not_verified(limit, why)),
        Err(why) => return Err(why),
    };
    let Some(value) = found.iter().find(|v| v.name == limit.value) else {
        if let ("thickness", [Item::Whole(face @ Id::Face(..))]) = (limit.value, items) {
            return Err(format!("The thickness behind {face} cannot be checked: it is only sampled, and a thinner place can be missed. Use measure to see it"));
        }
        let mut names: Vec<&str> = found.iter().map(|v| v.name.as_str()).collect();
        // Only weighed if one of them is asked for, but the whole file and a body have them all the same.
        if matter.masses.is_empty() && matches!(items, [] | [Item::Whole(Id::Body(_))]) {
            names.extend(["area", "volume", "mass_kg"]);
        }
        let of = items.iter().map(Item::to_string).collect::<Vec<_>>().join(" and ");
        return Err(format!("{} has no {}. It has {}", if of.is_empty() { "The file" } else { &of }, limit.value, names.join(", ")));
    };
    let amount = match &value.amount {
        Ok(amount) => *amount,
        Err(why) => return Ok(not_verified(limit, why.clone())),
    };
    // A part that is not there says nothing about the others, but the file as a whole is more than what one sees.
    // If the file gives no place for some part, nobody knows which one, or how it is turned.
    let mut bodies = items.iter().map(|i| i.id().map(Id::body));
    let first = bodies.next();
    let placed = bodies.any(|b| Some(b) != first) || matches!(limit.value, "x" | "y" | "z" | "x_size" | "y_size" | "z_size");
    let mut lost = if items.is_empty() || placed && model.structure.unplaced_parts > 0 { model.structure.warnings() } else { vec![] };
    lost.extend(model.lost_triangles());
    let without_unit = model.structure.units() != "mm" && !matches!(limit.value, "bodies" | "angle_degrees");
    let (result, why) = if !missing.is_empty() {
        (NOT_VERIFIED, Some(format!("these faces could not be shown, so the value may be wrong: {}", crate::reply::ranges(&missing))))
    } else if !lost.is_empty() {
        (NOT_VERIFIED, Some(format!("something is missing, so the value may be wrong: {}", lost.join(". "))))
    } else if without_unit {
        (NOT_VERIFIED, Some(NO_UNIT.into()))
    } else {
        // An exact value may be equal to its limit: a hole of 8 mm keeps a limit of 8 mm. In kg, a millionth is a part of its own.
        let least = if limit.value == "mass_kg" { 0. } else { 1e-6 };
        let same = if model.structure.mesh { value.error } else if value.basis == Basis::Exact { least + 1e-9 * amount.abs() } else { 0. };
        judge(amount, same, value.error, min, max)
    };
    let mut out = said(limit, result, why);
    (out["measured"], out["basis"]) = (json!(amount), value.basis.name().into());
    if !items.is_empty() {
        out["items"] = json!(items.iter().map(Item::to_string).collect::<Vec<_>>());
    }
    let mesh_based = |id: Id| scene.geometry(id.body()).is_some_and(Geometry::mesh_based);
    if value.basis == Basis::Sampled && if items.is_empty() { inspect::basis(model) == Basis::Sampled } else { items.iter().filter_map(|i| i.id()).any(mesh_based) } {
        out["note"] = "mesh-based: the triangles can differ from the shape that was designed".into();
    }
    Ok(out)
}

/// `error`: the value may be this far off, and all that it could be has to keep the limit. `same`: this close to a limit, it
/// is equal to it. Of a value that is not exact, nobody knows that.
fn judge(amount: f64, same: f64, error: f64, min: f64, max: f64) -> (&'static str, Option<String>) {
    let inside = [amount - min, max - amount];
    if inside.iter().all(|gap| *gap >= error || gap.abs() < same) {
        (PASS, None)
    } else if inside.iter().any(|gap| *gap < -error.max(same)) {
        (FAIL, None)
    } else {
        (NOT_VERIFIED, Some(format!("the value is only good to {} either way, and that reaches across the limit", crate::annotate::number(error, 4))))
    }
}

fn said(limit: &Limit, result: &str, why: Option<String>) -> Json {
    json!({ "result": result, "value": limit.value, "min": limit.min, "max": limit.max, "why": why })
}

fn not_verified(limit: &Limit, why: String) -> Json {
    said(limit, NOT_VERIFIED, Some(why))
}

/// Of a face only itself, of a body all of its faces, and of the file every one.
fn matters(items: &[Item], failed: Id) -> bool {
    items.is_empty()
        || items.iter().any(|item| match item.id() {
            Some(Id::Body(b)) => b == failed.body(),
            Some(id) => id == failed,
            None => false,
        })
}

fn values(file: &Path, model: &Model, scene: &Scene, matter: &Matter, items: &[Item], wanted: &dyn Fn() -> bool) -> Result<Vec<Found>, String> {
    let mesh = model.structure.mesh;
    let mut out = Vec::new();
    // Of a turned body, the triangles are measured. How far they may be beside the surface depends on the whole model.
    // shortcut: a face that could only be converted with coarser triangles can be up to 10 times further off
    let corners = inspect::corners(model, scene);
    let size = corners.map_or(f64::INFINITY, |[low, high]| DVec3::from(low).distance(high.into()));
    let whole = match items {
        [] => Some(None),
        [Item::Whole(Id::Body(b))] => Some(Some(*b as usize)),
        _ => None,
    };
    if items.is_empty() {
        out.push(Found { name: "bodies".into(), amount: Ok(scene.instances.len() as f64), basis: Basis::Exact, error: 0. });
        let basis = inspect::basis(model);
        let sizes = corners.into_iter().flat_map(|[low, high]| measure::sizes((low.into(), high.into(), basis == Basis::Exact)));
        // What is exact is a sum over all bodies, so a millionth of it is as good as it gets.
        out.extend(sizes.map(|v| Found { name: measure::field(&v), amount: Ok(v.amount), basis, error: error(&v, size, mesh).max(1e-6 + 1e-6 * v.amount) }));
    } else {
        let (_, values) = measure::values(file, model, scene, items, wanted)?;
        out.extend(values.iter().filter(|v| whole.is_none() || v.kind != Kind::Area).map(|v| Found { name: measure::field(v), amount: Ok(v.amount), basis: v.basis, error: error(v, size, mesh) }));
    }
    if let Some(body) = whole.filter(|_| !matter.masses.is_empty()) {
        let (mass, kg, _) = inspect::weigh(model, scene, matter, body);
        let error = |amount: &Result<f64, String>| amount.as_ref().map_or(0., |v| v * if mass.basis == Basis::Exact || mesh { 1e-5 } else { 0.01 });
        let volume = mass.solid.clone().map(|s| s.volume);
        let kg = match &volume {
            Err(why) => Err(why.clone()),
            // Without a unit there is no mass, whatever the density.
            Ok(_) if model.structure.units() != "mm" => Err(NO_UNIT.to_string()),
            Ok(_) => kg.ok_or_else(|| "the file states no density. Pass one, if somebody told you".to_string()),
        };
        for (name, amount) in [("area", mass.area.clone()), ("volume", volume), ("mass_kg", kg)] {
            out.push(Found { name: name.into(), error: error(&amount), amount, basis: mass.basis });
        }
    }
    Ok(out)
}

/// How far off a value can be. `size` is that of the whole model.
fn error(value: &Value, size: f64, mesh: bool) -> f64 {
    let amount = value.amount.abs();
    match (value.kind, value.basis) {
        // The triangles are all there is, and they are measured exactly.
        _ if mesh => 1e-6 + 1e-6 * amount,
        (Kind::Length, Basis::Exact) => 1e-6,
        (Kind::Length, Basis::Fitted) => 2e-4,
        (Kind::Length, Basis::Sampled) => 1e-3 * size,
        (Kind::Area, Basis::Exact) => 1e-5 * amount,
        (Kind::Area, _) => 0.03 * amount,
        (Kind::Angle, Basis::Exact) => 1e-6,
        (Kind::Angle, _) => 0.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_value_that_is_good_enough_passes() {
        let (none, all) = (f64::NEG_INFINITY, f64::INFINITY);
        let result = |amount, exact, error, min, max| judge(amount, if exact { 1e-6 } else { 0. }, error, min, max).0;
        // A hole of exactly 8 mm.
        assert_eq!(result(8. + 1e-12, true, 1e-6, none, 8.), PASS);
        assert_eq!(result(8.001, true, 1e-6, none, 8.), FAIL);
        assert_eq!(result(8., true, 1e-6, 8., 8.), PASS);
        assert_eq!(result(7.9, true, 1e-6, 8., all), FAIL);
        // One that is only good to 0.1 mm.
        assert_eq!(result(8., false, 0.1, none, 8.), NOT_VERIFIED);
        assert_eq!(result(7.95, false, 0.1, none, 8.), NOT_VERIFIED);
        assert_eq!(result(7.8, false, 0.1, none, 8.), PASS);
        assert_eq!(result(8.2, false, 0.1, none, 8.), FAIL);
        assert_eq!(result(8.05, false, 0.1, none, 8.), NOT_VERIFIED);
        assert!(judge(8., 0., 0.1, none, 8.).1.unwrap().contains("0.1"));
        // An exact area that is good to 0.01: equal to the limit, a hair above it, and clearly above it.
        assert_eq!(result(1000., true, 0.01, none, 1000.), PASS);
        assert_eq!(result(1000.005, true, 0.01, none, 1000.), NOT_VERIFIED);
        assert_eq!(result(1000.02, true, 0.01, none, 1000.), FAIL);
        // One limit is kept and the other is not.
        assert_eq!(result(5., true, 1e-6, 1., 4.), FAIL);
        assert_eq!(result(f64::NAN, true, 1e-6, 0., 9.), NOT_VERIFIED);
    }
}
