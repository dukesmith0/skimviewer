//! What is in a file: a summary that stays short whatever the file holds, and each of its groups in full.

use crate::features::Feature;
use crate::mass::{self, Mass, Solid};
use crate::measure::{Basis, scale};
use crate::model::{FACE_KINDS, Geometry, Id, Model, Structure};
use crate::render::Scene;
use crate::reply::{LONGEST_METADATA, cut, ranges, rounded, short, shorten, shorten_to};
use crate::shot::color;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

/// What `group` can list.
pub const GROUPS: [&str; 6] = ["parts", "bodies", "features", "radii", "file", "metadata"];
/// What `features` can look for.
pub const FEATURES: [&str; 5] = ["hole", "fillet", "chamfer", "pocket", "unknown"];
/// Bytes of a summary as JSON. DESIGN.md allows 2048 for the whole answer, which says a little more.
const LARGEST: usize = 1700;
const NAME: usize = 60;
/// The most places of equal features that an answer has.
const PLACES: usize = 8;
/// Digits after the point. For orientation, a thousandth of a millimeter is enough.
const ROUGH: usize = 3;

/// What was worked out about the bodies.
pub struct Matter<'a> {
    /// One for each unique body, as are the features.
    pub masses: &'a [Mass],
    pub features: &'a [Vec<Feature>],
    /// In kg/m³, from whoever asks. Without one, only what the file states counts.
    pub density: Option<f64>,
}

/// What the entries of a group can say. None of them says all of it.
pub fn fields(group: &str) -> &'static [&'static str] {
    match group {
        "parts" => &["ids", "name", "size", "color", "copies", "faces", "failed_faces", "part_id", "description", "material", "layers", "properties", "more_properties"],
        "bodies" => &["id", "name", "in", "size", "middle", "size_basis", "color", "hidden_in_file", "area", "volume", "basis", "center_of_mass", "mass_kg", "density"],
        "features" => &[
            "feature", "count", "diameter", "depth", "radius", "leg", "angle_degrees", "length", "width", "at", "more_at", "axis", "faces", "tip_angle_degrees", "counterbore_diameter", "counterbore_depth",
            "countersink_diameter", "countersink_angle_degrees", "groove_diameter", "groove_width", "why", "basis",
        ],
        "radii" => &["radius", "faces", "such_as"],
        "metadata" => &["of", "name", "value"],
        _ => &[], // not a list
    }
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
    let whole = whole(model, scene, matter);
    let shown: Vec<Value> = parts.iter().take(entries).map(|p| p.weighed(model, scene, matter, letters, whole["basis"].as_str())).collect();
    let mut materials: Vec<String> = structure.bodies.iter().map(|b| cut(&b.material, letters)).filter(|m| !m.is_empty()).collect();
    materials.sort();
    materials.dedup();
    // As `metadata` lists them.
    let notes = structure.file.stated.iter().filter(|s| s.name == "note" && !s.value.trim().is_empty());
    let notes = notes.map(|s| (&s.of, s.value.trim(), s.bodies.is_empty())).collect::<BTreeSet<_>>().len();
    let left_out = |n: usize| (n > entries).then(|| n - entries);
    let mut facts = json!({
        "file": about_file(model, letters),
        "bodies": scene.instances.len(),
        "hidden_in_file": (hidden > 0).then(|| format!("{hidden} of them, but they are counted here")),
        "different_parts": parts.len(),
        "largest_parts": shown,
        "materials": match (materials.is_empty(), notes) {
            (true, 0) => "not available".into(),
            (true, _) => "not available as a property, but a note may name one: expand metadata".into(),
            _ => json!(materials[..materials.len().min(entries)]),
        },
        "notes": (notes > 0).then_some(notes),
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
        facts["features_inferred"] = named(scene, matter);
    }
    shorten(&mut facts, ROUGH);
    (facts["envelope"], facts["whole"]) = (around(model, scene), whole); // exact, and they stay that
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
        "features" => return features(model, scene, matter, None, None, range),
        "radii" if !model.structure.mesh => some(&radii(scene), range, Value::clone),
        "radii" => return Err(crate::stl::NO_FACES.into()),
        "file" => {
            let mut facts = json!({ "file": header(model) });
            shorten_to(&mut facts, ROUGH, LONGEST_METADATA);
            return Ok(facts);
        }
        "metadata" => return Ok(metadata(model, scene, range)),
        _ => return Err(format!("There is no group {name}. Use {}", GROUPS.join(", "))),
    };
    shorten(&mut facts, ROUGH);
    Ok(facts)
}

fn header(model: &Model) -> Value {
    let file = &model.structure.file;
    // What Open CASCADE writes if nobody gives a name.
    let author = if file.author == "Author" { "" } else { &file.author };
    json!({
        "name": file.name, "protocol": file.protocol(), "schema": file.schema, "description": file.description, "author": author,
        "organization": file.organization, "system": file.system, "preprocessor": file.preprocessor, "date": file.date, "unit": file.unit,
        "security": file.security(), "approval": file.approval(), "revision": file.revision(),
        "design_date": file.design_date(), "modeling_accuracy": file.accuracy(),
    })
}

/// Everything the file says in words, in its own words: first about the whole file, then about its parts. What is the same
/// for several parts is there once.
fn metadata(model: &Model, scene: &Scene, range: Range<usize>) -> Value {
    // Of the list, as JSON. One entry is always less, so that one always comes.
    const MOST: usize = 20_000;
    let Structure { file, bodies, .. } = &model.structure;
    let mut rows: Vec<(&str, &str, String, BTreeSet<u32>)> = Vec::new();
    let mut place = HashMap::new();
    let mut say = |of, name, value: &str, about: &[u32]| {
        let value = cut(value.trim(), LONGEST_METADATA);
        if !value.is_empty() {
            let at = *place.entry((of, name, value.clone(), about.is_empty())).or_insert(rows.len());
            if at == rows.len() {
                rows.push((of, name, value, BTreeSet::new()));
            }
            rows[at].3.extend(about);
        }
    };
    let protocol = file.protocol();
    for (name, value) in [
        ("name", &file.name), ("STEP version", &protocol), ("schema", &file.schema), ("description", &file.description), ("author", &file.author),
        ("organization", &file.organization), ("system", &file.system), ("preprocessor", &file.preprocessor), ("date", &file.date), ("unit", &file.unit),
    ] {
        say("", name, value, &[]);
    }
    for s in &file.stated {
        say(&s.of, &s.name, &s.value, &s.bodies);
    }
    for (b, part) in (0..).zip(bodies) {
        for (name, value) in [("part ID", &part.part_id), ("description", &part.description), ("material", &part.material)] {
            say("", name, value, &[b]);
        }
        part.layers.iter().for_each(|layer| say("", "layer", layer, &[b]));
        part.properties.iter().for_each(|(name, value)| say("", name, value, &[b]));
    }
    // Notes come first, or dozens of saved views would push them out of a short list. The order is kept otherwise.
    rows.sort_by_key(|row| (!(row.0.is_empty() && row.3.is_empty()), row.1 != "note"));
    let list = rows.iter().take(range.end).skip(range.start).map(|(of, name, value, about)| {
        let placed = (0..).map(Id::Body).zip(&scene.instances).filter(|(_, i)| about.contains(&(i.body as u32)));
        let of = match about.is_empty() {
            true if of.is_empty() => "file".into(),
            true => cut(of, NAME),
            false => ranges(&placed.map(|(id, _)| id).collect::<Vec<_>>()),
        };
        json!({ "of": of, "name": cut(name, NAME), "value": value })
    });
    let mut letters = 0;
    let list = list.take_while(|entry| {
        letters += entry.to_string().chars().count();
        letters <= MOST
    });
    json!({ "count": rows.len(), "list": list.collect::<Vec<_>>() })
}

fn about_file(model: &Model, letters: usize) -> Value {
    let file = &model.structure.file;
    let text = |t: &str| cut(t, letters);
    json!({ "name": text(&file.name), "protocol": file.protocol(), "format": text(&file.schema), "made_with": text(&file.system), "date": text(&file.date), "unit": unit(model) })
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
pub fn corners(model: &Model, scene: &Scene) -> Option<[[f64; 3]; 2]> {
    let measured = || scene.envelope(0).filter(|_| model.structure.mesh).map(|(low, high, _)| [low.to_array(), high.to_array()]);
    model.summary.envelope.or_else(measured)
}

/// Of that box.
pub fn basis(model: &Model) -> Basis {
    if model.geometry.iter().flatten().any(Geometry::mesh_based) { Basis::Sampled } else { Basis::Exact }
}

fn around(model: &Model, scene: &Scene) -> Value {
    corners(model, scene).map_or(Value::Null, |[low, high]| json!({ "size": std::array::from_fn::<_, 3, _>(|i| rounded(high[i] - low[i], 6)), "low": low.map(|v| rounded(v, 6)), "basis": basis(model).name() }))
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
        let mut colors: Vec<u32> = self.placed.iter().map(|id| scene.instances[id.body() as usize].color).collect();
        colors.dedup();
        let one = if let [one] = colors[..] { Some(one).filter(|c| *c != 0).map(color) } else { Some("not the same for all".into()) };
        json!({ "ids": ranges(&self.placed), "name": cut(name, letters), "size": self.size, "color": one })
    }

    /// With the volume of one copy, as large as it is there. `named` is the basis that the answer already has for all volumes.
    fn weighed(&self, model: &Model, scene: &Scene, matter: &Matter, letters: usize, named: Option<&str>) -> Value {
        let mut out = self.brief(model, scene, letters);
        if let Some(id) = self.placed.first() {
            let mass = weigh(model, scene, matter, Some(id.body() as usize)).0;
            let basis = Some(mass.basis.name()).filter(|b| mass.solid.is_ok() && *b != named.unwrap_or(Basis::Exact.name()));
            (out["volume"], out["volume_basis"]) = (or_why(mass.solid.map(|s| s.volume)), json!(basis));
        }
        out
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

/// Volume, area and center, the mass in kg if the density is known, and where the density is from. Without a body, of
/// everything together, also of what the file hides.
pub fn weigh(model: &Model, scene: &Scene, matter: &Matter, body: Option<usize>) -> (Mass, Option<f64>, String) {
    // Without a unit, nothing can be in kg.
    let mm = model.structure.units() == "mm";
    if let Some(b) = body {
        let instance = &scene.instances[b];
        let mass = matter.masses[instance.body].placed(instance);
        let stated = mass::density(&model.structure.bodies[instance.body]);
        let (density, whose) = matter.density.map_or((stated, "stated in the file"), |d| (Some(d), "as you said"));
        let kg = density.filter(|_| mm).and_then(|d| Some(mass.solid.as_ref().ok()?.volume * d * 1e-9));
        return (mass, kg, format!("{} kg/m³, {whose}", density.unwrap_or_default()));
    }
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
    let kg = densities.filter(|_| mm && solid.is_ok()).map(|d| solids().zip(d).map(|(s, d)| s.volume * d * 1e-9).sum());
    (Mass { area, solid, basis }, kg, matter.density.map(|d| format!("{d} kg/m³, as you said")).unwrap_or("stated in the file, for each part".into()))
}

fn whole(model: &Model, scene: &Scene, matter: &Matter) -> Value {
    let mut out = told(weigh(model, scene, matter, None));
    if out["mass_kg"].is_null() && out["volume"].is_number() {
        out["mass_kg"] = if model.structure.units() == "mm" { "not available: the file states no density" } else { "not available: the file states no unit" }.into();
    }
    out
}

/// One placed body: volume, area, center of mass, and its mass if the density is known.
pub fn solid(model: &Model, scene: &Scene, matter: &Matter, b: usize) -> Value {
    told(weigh(model, scene, matter, Some(b)))
}

fn or_why(known: Result<f64, String>) -> Value {
    known.map_or_else(|why| json!(format!("not available: {why}")), |v| json!(short(v)))
}

fn told((mass, kg, density): (Mass, Option<f64>, String)) -> Value {
    let mut out = json!({ "area": or_why(mass.area.clone()), "volume": or_why(mass.solid.clone().map(|s| s.volume)) });
    if mass.area.is_ok() {
        out["basis"] = mass.basis.name().into();
    }
    if let Ok(solid) = &mass.solid {
        out["center_of_mass"] = json!(solid.center.to_array());
        if let Some(kg) = kg {
            (out["mass_kg"], out["density"]) = (json!(short(kg)), density.into());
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

/// How many there are of each.
fn named(scene: &Scene, matter: &Matter) -> Value {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    scene.instances.iter().flat_map(|i| &matter.features[i.body]).for_each(|f| *count.entry(f.name).or_default() += 1);
    json!(count)
}

/// Holes, fillets, chamfers and pockets, and the round faces that are none of them. Equal ones are one entry: the most
/// frequent first, and at the end what no rule fits.
pub fn features(model: &Model, scene: &Scene, matter: &Matter, body: Option<u32>, name: Option<&str>, range: Range<usize>) -> Result<Value, String> {
    struct Same<'a> {
        like: &'a Feature,
        sizes: Vec<(&'static str, f64)>,
        count: usize,
        faces: Vec<Id>,
        at: Vec<[f64; 3]>,
        axis: Option<glam::DVec3>,
    }
    if model.structure.mesh {
        return Err(crate::stl::NO_FACES.into());
    }
    if let Some(body) = body {
        crate::shot::check(model, scene, Id::Body(body))?;
    }
    let mut found: BTreeMap<_, Same> = BTreeMap::new();
    for (b, instance) in (0..).zip(&scene.instances).filter(|(b, _)| body.is_none_or(|only| only == *b)) {
        let factor = scale(&instance.world);
        for f in matter.features[instance.body].iter().filter(|f| name.is_none_or(|n| f.name.ends_with(n))) {
            let sizes: Vec<_> = f.sizes.iter().map(|&(n, v)| (n, if n.ends_with("degrees") { v } else { v * factor })).collect();
            let key: Vec<_> = sizes.iter().map(|(n, v)| (*n, (v * 1000.).round() as i64)).collect();
            let axis = f.axis.map(|a| instance.world.transform_vector3(a).normalize_or_zero());
            let same = found.entry((f.name, f.why, f.basis, key)).or_insert(Same { like: f, sizes, count: 0, faces: vec![], at: vec![], axis });
            same.count += 1;
            same.faces.extend(f.faces.iter().map(|i| Id::Face(b, *i)));
            same.axis = same.axis.zip(axis).filter(|(a, b)| a.distance(*b) < 1e-6).map(|(a, _)| a);
            if same.at.len() < PLACES {
                same.at.push(instance.world.transform_point3(f.at).to_array());
            }
        }
    }
    let mut found: Vec<Same> = found.into_values().collect();
    found.sort_by_key(|s| (s.like.name == "unknown", Reverse(s.count)));
    let tell = |s: &mut Same| {
        s.faces.sort_unstable();
        s.faces.dedup();
        let mut out = json!({ "feature": s.like.name, "count": s.count });
        sizes(&s.sizes, &mut out);
        let shown = places(s.count);
        (out["at"], out["more_at"], out["axis"]) = (json!(&s.at[..shown]), json!((s.count > shown).then(|| s.count - shown)), json!(s.axis.map(|a| a.to_array())));
        (out["faces"], out["why"]) = (ranges(&s.faces).into(), s.like.why.into());
        if s.like.basis != Basis::Exact && !s.sizes.is_empty() {
            out["basis"] = s.like.basis.name().into();
        }
        out
    };
    let count = found.len();
    let list: Vec<Value> = found.iter_mut().take(range.end).skip(range.start).map(tell).collect();
    let mut facts = json!({ "names": "inferred from the geometry", "basis": Basis::Exact.name(), "count": count, "list": list });
    shorten(&mut facts, ROUGH);
    Ok(facts)
}

/// How many places of so many equal features are listed: all, or if they are too many, a few to look at.
pub fn places(count: usize) -> usize {
    if count <= PLACES { count } else { 3 }
}

/// A name can come more than once. Then it gets a list.
pub fn sizes(sizes: &[(&str, f64)], out: &mut Value) {
    for (name, value) in sizes {
        match &mut out[*name] {
            empty @ Value::Null => *empty = json!(value),
            Value::Array(list) => list.push(json!(value)),
            one => *one = json!([one.take(), value]),
        }
    }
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
