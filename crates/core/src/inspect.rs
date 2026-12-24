//! What is in a file: a summary that stays short whatever the file holds, and each of its groups in full.

use crate::mass::{self, Mass, Solid};
use crate::measure::{Basis, scale};
use crate::model::{FACE_KINDS, Id, Model};
use crate::render::Scene;
use crate::reply::{cut, ranges, rounded, shorten};
use crate::shot::color;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::Range;

/// What `group` can list.
pub const GROUPS: [&str; 4] = ["parts", "bodies", "radii", "file"];
/// Bytes of a summary as JSON. DESIGN.md allows 2048 for the whole answer, which says a little more.
const LARGEST: usize = 1700;
const NAME: usize = 60;
/// Digits after the point. For orientation, a thousandth of a millimeter is enough.
const ROUGH: usize = 3;

/// What bodies are made of.
pub struct Matter<'a> {
    /// One for each unique body.
    pub masses: &'a [Mass],
    /// In kg/m³, from whoever asks. Without one, only what the file states counts.
    pub density: Option<f64>,
}

pub fn summary(model: &Model, scene: &Scene, matter: &Matter) -> Value {
    let mut facts = Value::Null;
    for (entries, letters) in [(5, NAME), (4, 20), (2, 10), (1, 4)] {
        facts = brief(model, scene, matter, entries, letters);
        if facts.to_string().len() <= LARGEST {
            break;
        }
    }
    facts
}

fn brief(model: &Model, scene: &Scene, matter: &Matter, entries: usize, letters: usize) -> Value {
    let structure = &model.structure;
    let (parts, radii) = (parts(model, scene), radii(scene));
    let hidden = scene.instances.iter().filter(|i| i.hidden).count();
    let few = |list: &[Value]| list.iter().take(entries).cloned().collect::<Vec<_>>();
    let shown: Vec<Value> = parts.iter().take(entries).map(|p| p.brief(model, scene, letters)).collect();
    let mut materials: Vec<String> = structure.bodies.iter().map(|b| cut(&b.material, letters)).filter(|m| !m.is_empty()).collect();
    materials.sort();
    materials.dedup();
    let left_out = |n: usize| (n > entries).then(|| n - entries);
    let mut facts = json!({
        "file": about_file(model, letters),
        "bodies": scene.instances.len(),
        "hidden_in_file": (hidden > 0).then(|| format!("{hidden} of them, but they are counted here")),
        "different_parts": parts.len(),
        "largest_parts": shown,
        "materials": if materials.is_empty() { "not available".into() } else { json!(materials[..materials.len().min(entries)]) },
        "omitted": { "parts": left_out(parts.len()), "radii": left_out(radii.len()), "materials": left_out(materials.len()) },
    });
    if structure.mesh {
        let defects = &model.summary.defects;
        facts["mesh"] = defects.as_ref().map_or(json!({}), |d| json!(d));
        facts["mesh"]["closed"] = json!(defects.as_ref().map(|d| d.closed()));
        facts["mesh"]["triangles"] = json!(model.geometry.iter().flatten().map(|g| g.triangles()).sum::<usize>());
        facts["mesh"]["unreadable"] = json!((model.summary.unreadable > 0).then_some(model.summary.unreadable));
    } else {
        (facts["faces"], facts["radii"]) = (faces(scene), json!(few(&radii)));
    }
    shorten(&mut facts, ROUGH);
    (facts["envelope"], facts["whole"]) = (around(model, scene), whole(model, scene, matter)); // exact, and they stay that
    facts
}

/// One group in full, from the first to the last of these, and as "count" how many there are.
pub fn group(model: &Model, scene: &Scene, matter: &Matter, name: &str, range: Range<usize>) -> Result<Value, String> {
    fn some<T>(all: &[T], range: Range<usize>, about: impl Fn(&T) -> Value) -> Value {
        json!({ "count": all.len(), "list": all.iter().take(range.end).skip(range.start).map(about).collect::<Vec<_>>() })
    }
    let mut facts = match name {
        "parts" => some(&parts(model, scene), range, |p| p.full(model, scene)),
        "bodies" => some(&(0..scene.instances.len()).collect::<Vec<_>>(), range, |&b| body(model, scene, matter, b)),
        "radii" if !model.structure.mesh => some(&radii(scene), range, Value::clone),
        "radii" => return Err(crate::stl::NO_FACES.into()),
        "file" => json!({ "file": model.structure.file }),
        _ => return Err(format!("There is no group {name}. Use {}", GROUPS.join(", "))),
    };
    shorten(&mut facts, ROUGH);
    Ok(facts)
}

fn about_file(model: &Model, letters: usize) -> Value {
    let file = &model.structure.file;
    let text = |t: &str| cut(t, letters);
    json!({ "name": text(&file.name), "format": text(&file.schema), "made_with": text(&file.system), "date": text(&file.date), "unit": unit(model) })
}

/// Of the numbers in the file.
pub fn unit(model: &Model) -> String {
    let unit = &model.structure.file.unit;
    match (model.structure.mesh, unit.is_empty()) {
        (false, _) => cut(unit, NAME),
        (true, true) => "not stated in the file".into(),
        (true, false) => format!("{unit}, as you said. The file does not state it"),
    }
}

/// The box around everything, also around what the file hides.
fn around(model: &Model, scene: &Scene) -> Value {
    let measured = || scene.envelope(0).filter(|_| model.structure.mesh).map(|(low, high, _)| [low.to_array(), high.to_array()]);
    let corners = model.summary.envelope.or_else(measured);
    corners.map_or(Value::Null, |[low, high]| json!({ "size": std::array::from_fn::<_, 3, _>(|i| rounded(high[i] - low[i], 6)), "low": low.map(|v| rounded(v, 6)), "basis": if model.structure.mesh { Basis::Sampled } else { Basis::Exact }.name() }))
}

/// The same shape, however often it is placed.
struct Part {
    body: usize,
    placed: Vec<Id>,
    size: [f64; 3],
}

/// Largest first.
fn parts(model: &Model, scene: &Scene) -> Vec<Part> {
    let mut placed = vec![Vec::new(); model.structure.bodies.len()];
    for (i, instance) in (0..).zip(&scene.instances) {
        placed[instance.body].push(Id::Body(i));
    }
    let size = |body: usize, placed: &[Id]| {
        let scale = placed.first().map_or(1., |id| scale(&scene.instances[id.body() as usize].world));
        model.geometry[body].as_ref().map_or([0.; 3], |g| std::array::from_fn(|i| (g.header.high[i] - g.header.low[i]) * scale))
    };
    let mut parts: Vec<Part> = placed.into_iter().enumerate().map(|(body, placed)| Part { body, size: size(body, &placed), placed }).collect();
    parts.sort_by(|a, b| b.size.iter().sum::<f64>().total_cmp(&a.size.iter().sum()));
    parts
}

impl Part {
    fn brief(&self, model: &Model, scene: &Scene, letters: usize) -> Value {
        let part = &model.structure.bodies[self.body];
        // The part's own name is often empty or a number, and the placed one says what it is for. Or the other way round.
        let placed = self.placed.first().map_or("", |id| model.structure.nodes[scene.instances[id.body() as usize].node].name.as_str());
        let name = if part.name.is_empty() { placed } else { &part.name };
        json!({ "ids": ranges(&self.placed), "name": cut(name, letters), "size": self.size })
    }

    fn full(&self, model: &Model, scene: &Scene) -> Value {
        const MOST: usize = 20; // properties
        let part = &model.structure.bodies[self.body];
        let geometry = model.geometry[self.body].as_ref();
        let mut out = self.brief(model, scene, NAME);
        out["copies"] = self.placed.len().into();
        if !model.structure.mesh {
            out["faces"] = geometry.map_or(0, |g| g.faces().len()).into();
            out["failed_faces"] = json!(geometry.map(|g| g.failed_faces()).filter(|n| *n > 0));
        }
        (out["part_id"], out["description"], out["material"]) = (json!(part.part_id), json!(part.description), json!(part.material));
        if !part.layers.is_empty() {
            out["layers"] = json!(part.layers);
        }
        out["properties"] = part.properties.iter().take(MOST).map(|(name, value)| (cut(name, NAME), json!(value))).collect::<serde_json::Map<_, _>>().into();
        out["more_properties"] = json!(part.properties.len().checked_sub(MOST).filter(|n| *n > 0));
        out
    }
}

/// Of everything together, also what the file hides.
fn whole(model: &Model, scene: &Scene, matter: &Matter) -> Value {
    let all: Vec<Mass> = scene.instances.iter().map(|i| matter.masses[i.body].placed(i)).collect();
    // The first reason, and all that it is true for.
    let missing = |why: &dyn Fn(&Mass) -> Option<String>| {
        let first = all.iter().find_map(why)?;
        let same: Vec<Id> = (0..).map(Id::Body).zip(&all).filter(|(_, m)| why(m).as_ref() == Some(&first)).map(|(id, _)| id).collect();
        let others = all.iter().filter(|m| why(m).is_some()).count() - same.len();
        Some(format!("{}: {first}{}", ranges(&same), if others > 0 { format!(", and {others} more for other reasons") } else { String::new() }))
    };
    let area = missing(&|m| m.area.clone().err()).map_or_else(|| Ok(all.iter().flat_map(|m| &m.area).sum()), Err);
    let solids = || all.iter().flat_map(|m| m.solid.as_ref().ok().copied());
    let volume: f64 = solids().map(|s| s.volume).sum();
    let center = solids().map(|s| s.center * s.volume).sum::<glam::DVec3>() / volume;
    let solid = missing(&|m| m.solid.clone().err()).map_or(Ok(Solid { volume, center }), Err);
    let basis = all.iter().map(|m| m.basis).max().unwrap_or(Basis::Exact);
    let densities: Option<Vec<f64>> = scene.instances.iter().map(|i| matter.density.or_else(|| mass::density(&model.structure.bodies[i.body]))).collect();
    let kg = densities.map(|d| solids().zip(d).map(|(s, d)| s.volume * d * 1e-9).sum());
    let mut out = told(model, &Mass { area, solid, basis }, kg, matter.density.map(|d| format!("{d} kg/m³, as you said")).unwrap_or("stated in the file, for each part".into()));
    if out["mass_kg"].is_null() && out["volume"].is_number() {
        out["mass_kg"] = if model.structure.units() == "mm" { "not available: the file states no density" } else { "not available: the file states no unit" }.into();
    }
    out
}

/// One placed body: volume, area, center of mass, and its mass if the density is known.
pub fn solid(model: &Model, scene: &Scene, matter: &Matter, b: usize) -> Value {
    let instance = &scene.instances[b];
    let mass = matter.masses[instance.body].placed(instance);
    let stated = mass::density(&model.structure.bodies[instance.body]);
    let (density, whose) = matter.density.map_or((stated, "stated in the file"), |d| (Some(d), "as you said"));
    let kg = density.and_then(|d| Some(mass.solid.as_ref().ok()?.volume * d * 1e-9));
    told(model, &mass, kg, format!("{} kg/m³, {whose}", density.unwrap_or_default()))
}

fn told(model: &Model, mass: &Mass, kg: Option<f64>, density: String) -> Value {
    let or_why = |known: Result<f64, String>| known.map_or_else(|why| json!(format!("not available: {why}")), |v| json!(v));
    let mut out = json!({ "area": or_why(mass.area.clone()), "volume": or_why(mass.solid.clone().map(|s| s.volume)) });
    if mass.area.is_ok() {
        out["basis"] = mass.basis.name().into();
    }
    if let Ok(solid) = &mass.solid {
        out["center_of_mass"] = json!(solid.center.to_array());
        if let Some(kg) = kg.filter(|_| model.structure.units() == "mm") {
            (out["mass_kg"], out["density"]) = (json!(kg), density.into());
        }
    }
    out
}

fn body(model: &Model, scene: &Scene, matter: &Matter, b: usize) -> Value {
    let (structure, instance) = (&model.structure, &scene.instances[b]);
    let node = &structure.nodes[instance.node];
    // The top one is the whole assembly, which is the same for all.
    let parent = usize::try_from(node.parent).ok().map(|p| &structure.nodes[p]).filter(|p| p.parent >= 0);
    let envelope = scene.envelope(b as u32);
    let (size, middle) = envelope.map(|(low, high, _)| ((high - low).to_array(), ((low + high) / 2.).to_array())).unzip();
    let mut out = json!({
        "id": Id::Body(b as u32).to_string(),
        "name": cut(&node.name, NAME),
        "in": parent.map(|p| cut(&p.name, NAME)),
        "size": size,
        "middle": middle,
        "size_basis": envelope.filter(|(.., exact)| !exact).map(|_| Basis::Sampled.name()),
        "color": (instance.color != 0).then(|| color(instance.color)),
        "hidden_in_file": instance.hidden.then_some(true),
    });
    for (name, value) in solid(model, scene, matter, b).as_object_mut().expect("it is one") {
        out[name] = value.take();
    }
    out
}

/// How many of each type, and where to find the first ones.
fn faces(scene: &Scene) -> Value {
    let mut kinds: BTreeMap<u32, (usize, Vec<Id>)> = BTreeMap::new();
    for (id, face) in all_faces(scene) {
        let (count, ids) = kinds.entry(face.kind).or_default();
        *count += 1;
        if ids.len() < 2 {
            ids.push(id);
        }
    }
    let mut out = json!({ "count": kinds.values().map(|k| k.0).sum::<usize>() });
    for (kind, (count, ids)) in kinds {
        out[FACE_KINDS[kind as usize]] = json!({ "count": count, "such_as": crate::shot::names(&ids) });
    }
    out
}

/// Of cylinder faces, the most frequent first.
fn radii(scene: &Scene) -> Vec<Value> {
    let mut found: BTreeMap<i64, (usize, Vec<Id>)> = BTreeMap::new();
    for (id, face) in all_faces(scene).filter(|(_, f)| FACE_KINDS[f.kind as usize] == "cylinder") {
        let radius = face.radius * scale(&scene.instances[id.body() as usize].world);
        let (count, ids) = found.entry((radius * 1000.).round() as i64).or_default();
        *count += 1;
        if ids.len() < 2 {
            ids.push(id);
        }
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_by_key(|(_, (count, _))| Reverse(*count));
    found.into_iter().map(|(radius, (count, ids))| json!({ "radius": radius as f64 / 1000., "faces": count, "such_as": crate::shot::names(&ids) })).collect()
}

fn all_faces(scene: &Scene) -> impl Iterator<Item = (Id, crate::model::Face)> {
    (0..scene.instances.len() as u32).flat_map(|b| scene.geometry(b).into_iter().flat_map(move |g| (0..).map(move |i| Id::Face(b, i)).zip(g.faces().iter().copied())))
}
