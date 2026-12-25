//! What changed between two files. Bodies are matched by name, shape and place, and faces by what they look like, because
//! their numbers can all move when a part is edited.

use crate::features::{Feature, connected, triangles, wide};
use crate::inspect::{self, Matter};
use crate::measure::{Basis, scale};
use crate::model::{EDGE_KINDS, FACE_FAILED, FACE_KINDS, Geometry, Id, Model};
use crate::render::Scene;
use crate::reply::{cut, ranges, rounded, short};
use glam::DVec3;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;
use std::ops::Range;

/// One of the two files.
pub struct Side<'a> {
    pub model: &'a Model,
    pub scene: &'a Scene,
    pub matter: Matter<'a>,
}

/// What two faces have in common if nobody changed them.
struct Look {
    face: u32,
    kind: u32,
    failed: bool,
    /// Around the ends of its edges and the centers of the round ones, in the body's own coordinates. Not around its
    /// triangles: those of a round face change with the size of the whole model.
    low: DVec3,
    high: DVec3,
    /// Area, radius and second radius.
    sizes: [f64; 3],
    /// Of the triangles, whatever their order. Only for an STL file, where there is nothing else to compare.
    mesh: u64,
}

struct Shape {
    /// The smallest area first.
    looks: Vec<Look>,
    /// Faces differ by less than this if they are the same.
    slack: f64,
}

impl Shape {
    fn of(g: &Geometry, mesh: bool) -> Self {
        let hasher = std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default();
        let look = |(face, f): (u32, &crate::model::Face)| {
            let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            let mut reach = |p: DVec3| (low, high) = (low.min(p), high.max(p));
            let edges = &g.face_edges()[f.first_edge as usize..][..f.edge_count as usize];
            if mesh {
                triangles(g, f).as_flattened().iter().for_each(|&i| reach(g.origin() + wide(g.positions()[i as usize])));
            } else if !edges.is_empty() {
                for edge in edges.iter().map(|&e| &g.edges()[e as usize]) {
                    let center = (EDGE_KINDS[edge.kind as usize] == "circle").then_some(edge.center);
                    [edge.start, edge.end].into_iter().chain(center).for_each(|p| reach(p.into()));
                }
            } else if FACE_KINDS[f.kind as usize] != "freeform" {
                reach(f.origin.into()); // a whole sphere or torus
            } else {
                [g.header.low, g.header.high].into_iter().for_each(|p| reach(p.into()));
            }
            let hash = |t: &[u32; 3]| {
                let mut corners = t.map(|i| (g.origin() + wide(g.positions()[i as usize])).to_array().map(f64::to_bits));
                corners.sort_unstable();
                hasher.hash_one(corners)
            };
            let mesh = if mesh { triangles(g, f).iter().fold(0, |all: u64, t| all.wrapping_add(hash(t))) } else { 0 };
            Look { face, kind: f.kind, failed: f.flags & FACE_FAILED != 0, low, high, sizes: [f.area, f.radius, f.radius2], mesh }
        };
        let mut looks: Vec<Look> = (0..).zip(g.faces()).map(look).collect();
        looks.sort_by(|a, b| a.sizes[0].total_cmp(&b.sizes[0]));
        let size = DVec3::from(g.header.high).distance(DVec3::from(g.header.low));
        Self { looks, slack: 1e-4 + 1e-6 * size }
    }

    /// The faces that only one of the two has.
    fn others(&self, new: &Self) -> [Vec<u32>; 2] {
        let slack = self.slack.max(new.slack);
        let mut taken = vec![false; new.looks.len()];
        let mut only = Vec::new();
        for look in &self.looks {
            // The areas are in order, so only a few come into question.
            let near = 1e-5 * look.sizes[0] + slack * slack;
            let first = new.looks.partition_point(|l| l.sizes[0] < look.sizes[0] - near);
            // A body without triangles has no box: it is infinite, and that is only equal to itself.
            let near_box = |a: DVec3, b: DVec3| a == b || a.abs_diff_eq(b, slack);
            let same = |l: &Look| {
                let radii = (l.sizes[1] - look.sizes[1]).abs().max((l.sizes[2] - look.sizes[2]).abs());
                (l.kind, l.failed, l.mesh) == (look.kind, look.failed, look.mesh) && radii < slack && near_box(l.low, look.low) && near_box(l.high, look.high)
            };
            let candidates = new.looks[first..].iter().take_while(|l| l.sizes[0] <= look.sizes[0] + near);
            match (first..).zip(candidates).find(|(i, l)| !taken[*i] && same(l)) {
                Some((i, _)) => taken[i] = true,
                None => only.push(look.face),
            }
        }
        [only, new.looks.iter().zip(taken).filter(|(_, taken)| !taken).map(|(l, _)| l.face).collect()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Change {
    Changed,
    Added,
    Removed,
    Moved,
    Renamed,
}

impl Change {
    fn name(self) -> &'static str {
        ["changed", "added", "removed", "moved", "renamed"][self as usize]
    }
}

pub fn report(old: &Side, new: &Side, range: Range<usize>) -> Result<Value, String> {
    if old.model.structure.mesh != new.model.structure.mesh {
        return Err("One of these is an STL file and the other is a STEP file. Only two of the same kind can be compared".into());
    }
    if old.model.structure.units() != new.model.structure.units() {
        return Err("The unit of only one of these is known. Pass units".into());
    }
    let mesh = old.model.structure.mesh;
    let shapes = [old, new].map(|side| side.model.geometry.iter().map(|g| g.as_ref().map(|g| Shape::of(g, mesh))).collect::<Vec<_>>());

    // Bodies with the same faces have the same number, in both files.
    let mut others: HashMap<[usize; 2], [Vec<u32>; 2]> = HashMap::new();
    let mut kinds: HashMap<usize, Vec<usize>> = HashMap::new();
    for (b, shape) in shapes[1].iter().enumerate() {
        kinds.entry(shape.as_ref().map_or(0, |s| s.looks.len())).or_default().push(b);
    }
    let first = shapes[0].len();
    let mut equal: Vec<(usize, usize)> = Vec::new();
    for (a, shape) in shapes[0].iter().enumerate() {
        let Some(shape) = shape else { continue };
        for &b in kinds.get(&shape.looks.len()).into_iter().flatten() {
            let Some(other) = &shapes[1][b] else { continue };
            let apart = |i: usize| (shape.looks[i].sizes[0] - other.looks[i].sizes[0]).abs() > 1e-5 * shape.looks[i].sizes[0] + shape.slack;
            // The smallest and the largest face tell most bodies apart.
            if !shape.looks.is_empty() && !apart(0) && !apart(shape.looks.len() - 1) && shape.others(other).iter().all(Vec::is_empty) {
                equal.push((a, first + b));
            }
        }
    }
    let class = connected(first + shapes[1].len(), equal);

    // The bodies that fit best find each other first.
    let place = |side: &Side, b: usize| side.scene.instances[b].world.to_cols_array().map(|v| (v * 1e5).round() as i64);
    // The body of an STL file has the name of the file.
    let name = |side: &Side, b: usize| if mesh { String::new() } else { side.model.structure.nodes[side.scene.instances[b].node].name.clone() };
    let shape = |s: usize, side: &Side, b: usize| class[s * first + side.scene.instances[b].body];
    let mut left = [old, new].map(|side| (0..side.scene.instances.len()).collect::<Vec<_>>());
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (by_name, by_shape, by_place) in [(true, true, true), (false, true, true), (true, true, false), (true, false, true), (true, false, false), (false, true, false), (false, false, true)] {
        let key = |s: usize, side: &Side, b: usize| (by_name.then(|| name(side, b)), by_shape.then(|| shape(s, side, b)), by_place.then(|| place(side, b)));
        let mut waiting: HashMap<_, Vec<usize>> = HashMap::new();
        for &b in left[1].iter().rev() {
            waiting.entry(key(1, new, b)).or_default().push(b);
        }
        left[0].retain(|&a| {
            let Some(b) = waiting.get_mut(&key(0, old, a)).and_then(Vec::pop) else { return true };
            pairs.push((a, b));
            false
        });
        let taken: std::collections::HashSet<usize> = pairs.iter().map(|p| p.1).collect();
        left[1].retain(|b| !taken.contains(b));
    }

    let mut list: Vec<(Change, Option<usize>, Option<usize>)> = Vec::new();
    let mut same = 0;
    for &(a, b) in &pairs {
        let change = if shape(0, old, a) != shape(1, new, b) {
            Change::Changed
        } else if place(old, a) != place(new, b) {
            Change::Moved
        } else if name(old, a) != name(new, b) {
            Change::Renamed
        } else {
            same += 1;
            continue;
        };
        list.push((change, Some(a), Some(b)));
    }
    list.extend(left[0].iter().map(|a| (Change::Removed, Some(*a), None)));
    list.extend(left[1].iter().map(|b| (Change::Added, None, Some(*b))));
    list.sort_unstable();
    let mut bodies = BTreeMap::from([("same", same)]);
    list.iter().for_each(|(change, ..)| *bodies.entry(change.name()).or_default() += 1);

    let mut tell = |&(change, a, b): &(Change, Option<usize>, Option<usize>)| {
        let id = |b: usize| Id::Body(b as u32).to_string();
        let mut out = json!({ "change": change.name(), "old": a.map(id), "new": b.map(id), "name": cut(&b.map_or_else(|| name(old, a.expect("one of the two")), |b| name(new, b)), 60) });
        let (Some(a), Some(b)) = (a, b) else {
            let (side, i) = a.map_or_else(|| (new, b.expect("one of the two")), |a| (old, a));
            for (name, value) in facts(side, Some(i)) {
                out[name] = value;
            }
            return out;
        };
        if name(old, a) != name(new, b) {
            out["old_name"] = cut(&name(old, a), 60).into();
        }
        let [from, to] = [(old, a), (new, b)].map(|(side, i)| &side.scene.instances[i]);
        if place(old, a) != place(new, b) {
            // Of the part's own origin. The middle of an edited part can move although it was not.
            out["moved_by"] = json!((to.world.translation - from.world.translation).to_array().map(|v| rounded(v, 6)));
            if !from.world.matrix3.abs_diff_eq(to.world.matrix3, 1e-6) {
                out["turned"] = true.into();
            }
        }
        if change == Change::Changed {
            differences(facts(old, Some(a)), facts(new, Some(b)), &mut out);
            if let (false, Some(x), Some(y)) = (mesh, &shapes[0][from.body], &shapes[1][to.body]) {
                let [only_old, only_new] = others.entry([from.body, to.body]).or_insert_with(|| x.others(y));
                out["same_faces"] = (x.looks.len() - only_old.len()).into();
                for (name, b, faces) in [("faces_only_in_old", a, &mut *only_old), ("faces_only_in_new", b, only_new)] {
                    faces.sort_unstable();
                    out[name] = ranges(&faces.iter().map(|f| Id::Face(b as u32, *f)).collect::<Vec<_>>()).into();
                }
                let [before, after] = [(old, from), (new, to)].map(|(side, i)| named(&side.matter.features[i.body], scale(&i.world)));
                out["features_only_in_old"] = missing(&before, &after);
                out["features_only_in_new"] = missing(&after, &before);
            }
        }
        out
    };
    let mut out = json!({
        "same": list.is_empty(),
        "bodies": bodies,
        "count": list.len(),
        "list": list.iter().take(range.end).skip(range.start).map(&mut tell).collect::<Vec<_>>(),
    });
    let mut whole = json!({});
    differences(facts(old, None), facts(new, None), &mut whole);
    out["whole"] = whole;
    Ok(out)
}

/// What can be compared as one number, of a body or of everything.
fn facts(side: &Side, body: Option<usize>) -> Map<String, Value> {
    let (mass, kg, _) = inspect::weigh(side.model, side.scene, &side.matter, body);
    let size = match body {
        Some(b) => side.scene.envelope(b as u32).map(|(low, high, _)| [low.to_array(), high.to_array()]),
        None => inspect::corners(side.model, side.scene),
    };
    let faces = |b: usize| side.scene.geometry(b as u32).map_or(0, |g| g.faces().len());
    let all = 0..side.scene.instances.len();
    let mut out = Map::new();
    out.insert("size".into(), json!(size.map(|[low, high]| [0, 1, 2].map(|i| rounded(high[i] - low[i], 4)))));
    out.insert("volume".into(), json!(mass.solid.ok().map(|s| short(s.volume))));
    out.insert("area".into(), json!(mass.area.ok().map(short)));
    out.insert("mass_kg".into(), json!(kg.map(short)));
    if side.model.structure.mesh {
        out.insert("triangles".into(), json!(side.model.geometry.iter().flatten().map(|g| g.indices().len() / 3).sum::<usize>()));
    } else {
        out.insert("faces".into(), json!(body.map_or_else(|| all.map(faces).sum(), faces)));
    }
    if mass.basis != Basis::Exact {
        out.insert("basis".into(), mass.basis.name().into());
    }
    out
}

/// Both values of what is not the same, the old one first.
fn differences(old: Map<String, Value>, new: Map<String, Value>, out: &mut Value) {
    if let Some(basis) = new.get("basis").or(old.get("basis")) {
        out["basis"] = basis.clone();
    }
    for (name, before) in old.into_iter().filter(|(name, _)| name != "basis") {
        let after = new.get(&name).cloned().unwrap_or_default();
        // An area or a volume is only good to this much.
        let near = |a: &Value, b: &Value| a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| (a - b).abs() <= 1e-5 * a.abs());
        if before != after && !near(&before, &after) {
            out[name] = json!([before, after]);
        }
    }
}

type Named = BTreeMap<(&'static str, Vec<(&'static str, i64)>), usize>;

/// Equal features and how many there are. What no rule fits is not compared.
fn named(features: &[Feature], scale: f64) -> Named {
    let mut out = Named::new();
    for f in features.iter().filter(|f| f.name != "unknown") {
        let sizes = f.sizes.iter().map(|(name, v)| (*name, (v * if name.ends_with("degrees") { 1. } else { scale } * 1000.).round() as i64)).collect();
        *out.entry((f.name, sizes)).or_default() += 1;
    }
    out
}

/// What the other one has fewer of.
fn missing(of: &Named, other: &Named) -> Value {
    const MOST: usize = 10;
    let fewer: Vec<Value> = of
        .iter()
        .filter_map(|(key, count)| Some((key, count.checked_sub(other.get(key).copied().unwrap_or(0)).filter(|n| *n > 0)?)))
        .map(|((name, sizes), count)| {
            let mut out = json!({ "feature": name, "count": count });
            sizes.iter().for_each(|(name, v)| out[*name] = json!(*v as f64 / 1000.));
            out
        })
        .collect();
    match fewer.len() {
        0 => Value::Null,
        n if n > MOST => json!(fewer.into_iter().take(MOST).chain([json!({ "and_more": n - MOST })]).collect::<Vec<_>>()),
        _ => fewer.into(),
    }
}
