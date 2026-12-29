//! What a plane makes of the bodies that it cuts: the length of the outline, the area inside it, and its size.
//!
//! The triangles say where the material is. If only flat walls are cut, they also give the exact outline. For round ones,
//! the kernel is asked for it.

use crate::annotate::number;
use crate::features::{connected, triangles, wide};
use crate::load::{self, Kernel};
use crate::mass::Mass;
use crate::measure::{Basis, scale};
use crate::model::{EDGE_KINDS, Edge, FACE_KINDS, Geometry, Id, Instance, Model};
use crate::render::Scene;
use crate::reply::{cut as shortened, rounded, short};
use crate::section::{Section, closed, inward};
use crate::shot;
use glam::DVec3;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

struct Cut {
    body: u32,
    /// The outline, with the material on its left if one looks against the plane's normal.
    pieces: Vec<[DVec3; 2]>,
    /// How many closed lines it is made of.
    outlines: usize,
    length: f64,
    area: f64,
    low: DVec3,
    high: DVec3,
    basis: Basis,
    /// Round walls are cut, and the kernel can do better than the triangles.
    round: bool,
    /// Of the whole body, from corner to corner.
    size: f64,
}

/// `None` if no material lies on both sides of the plane. A face that lies in the plane is not cut.
fn through(g: &Geometry, instance: &Instance, body: u32, section: &Section, mesh: bool) -> Option<Cut> {
    let at = |i: u32| instance.world.transform_point3(g.origin() + wide(g.positions()[i as usize]));
    let normal = section.normal();
    let (low, high) = g.positions().iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(wide(*p)), h.max(wide(*p))));
    // What is nearer to the plane than this lies in it. The points are only good to seven digits.
    let size = low.distance(high) * scale(&instance.world);
    let slack = 1e-6 * size;
    let beyond = |side: f64| g.indices().iter().any(|&i| section.above(at(i)) * side > slack);
    if !beyond(1.) || !beyond(-1.) {
        return None;
    }
    let mirrored = instance.world.matrix3.determinant() < 0.;
    let bits = |i: u32| g.positions()[i as usize].map(|v| (v + 0.).to_bits());

    let mut numbers = HashMap::new();
    let mut ends: Vec<DVec3> = Vec::new();
    let mut pieces: Vec<[usize; 2]> = Vec::new();
    let mut flush: Vec<[usize; 2]> = Vec::new(); // from one corner in the plane to another
    // Around the triangles that lie in the plane, the wrong way round: those that face what is cut away, and the others.
    let mut bare: [Vec<[usize; 2]>; 2] = Default::default();
    let (mut basis, mut round, mut curved) = (if mesh { Basis::Sampled } else { Basis::Exact }, false, [false; 2]);
    for face in g.faces() {
        let before = pieces.len() + flush.len();
        for triangle in triangles(g, face) {
            let points = triangle.map(at);
            let height = points.map(|p| section.above(p));
            let up = height.map(|h| h >= -slack);
            let level = height.map(|h| h.abs() <= slack);
            // Where the plane goes through a side, or a corner that lies in it. Every triangle there has the same number for that.
            let mut meet = |a: usize, b: usize| {
                let top = if up[a] { a } else { b };
                let (a, b) = if level[top] { (top, top) } else { (a, b) };
                let (from, to) = (bits(triangle[a]), bits(triangle[b]));
                *numbers.entry([from.min(to), from.max(to)]).or_insert_with(|| {
                    ends.push(if a == b { points[a] } else { points[a].lerp(points[b], (height[a] / (height[a] - height[b])).clamp(0., 1.)) });
                    ends.len() - 1
                })
            };
            if level == [true; 3] {
                let [a, b, c] = [0, 1, 2].map(|i| meet(i, i));
                let side = usize::from((normal.dot((points[1] - points[0]).cross(points[2] - points[0])) > 0.) == mirrored);
                bare[side].extend(if mirrored { [[a, b], [b, c], [c, a]] } else { [[b, a], [c, b], [a, c]] });
                curved[side] |= g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().any(|&e| EDGE_KINDS[g.edges()[e as usize].kind as usize] != "line");
                continue;
            }
            let alone = match up {
                [a, b, c] if a == b && b == c => continue,
                [a, b, _] if a == b => 2,
                [a, _, c] if a == c => 1,
                _ => 0,
            };
            let others = [(alone + 1) % 3, (alone + 2) % 3];
            let [first, second] = others.map(|other| meet(alone, other));
            let piece = if up[alone] == mirrored { [second, first] } else { [first, second] };
            if level[alone] || others.iter().all(|&i| level[i]) { flush.push(piece) } else { pieces.push(piece) }
        }
        if pieces.len() + flush.len() > before {
            basis = basis.max(Basis::of(face.flags));
            round |= FACE_KINDS[face.kind as usize] != "plane";
        }
    }
    let area = |pieces: &[[usize; 2]]| pieces.iter().map(|p| p.map(|i| ends[i] - ends[0])).map(|[a, b]| normal.dot(a.cross(b)) / 2.).sum::<f64>();
    let side = usize::from(mesh && inward(g)); // all of its triangles may be the wrong way round
    round |= curved[side];
    // What is below the plane, without what ends there. Two pieces that run to and fro between the same points are no border.
    flush.append(&mut bare[side]);
    let way = |[a, b]: [usize; 2]| b.cmp(&a) as i32;
    let mut net: HashMap<[usize; 2], i32> = HashMap::new();
    flush.iter().for_each(|&[a, b]| *net.entry([a.min(b), a.max(b)]).or_default() += way([a, b]));
    flush.retain(|&[a, b]| {
        let left = net.get_mut(&[a.min(b), a.max(b)]).expect("just counted");
        let stays = *left * way([a, b]) > 0;
        *left -= if stays { way([a, b]) } else { 0 };
        stays
    });
    pieces.append(&mut flush);
    let area = if mesh { area(&pieces).abs() } else { area(&pieces) };
    let connected = connected(ends.len(), pieces.iter().map(|[a, b]| (*a, *b)));
    let mut groups: Vec<usize> = pieces.iter().map(|[a, _]| connected[*a]).collect();
    groups.sort_unstable();
    groups.dedup();
    let pieces: Vec<[DVec3; 2]> = pieces.into_iter().map(|p| p.map(|i| ends[i])).collect();
    pieces.first()?;
    let (low, high) = pieces.as_flattened().iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
    let length = pieces.iter().map(|[a, b]| a.distance(*b)).sum();
    let ask = round && basis != Basis::Sampled;
    Some(Cut { body, pieces, outlines: groups.len(), length, area, low, high, basis: if round { Basis::Sampled } else { basis }, round: ask, size })
}

impl Cut {
    /// The same from the exact lines, if they fit to what the triangles say.
    fn refined(&self, lines: &Geometry, instance: &Instance, section: &Section) -> Option<Self> {
        let (world, factor, normal) = (&instance.world, scale(&instance.world), section.normal());
        let around = self.pieces[0][0];
        let (mut length, mut area, mut basis) = (0., 0., Basis::Exact);
        let mut corners: Vec<DVec3> = Vec::new();
        for edge in lines.edges() {
            let Edge { first_point, point_count, .. } = *edge;
            let points: Vec<DVec3> = lines.edge_points()[first_point as usize..][..point_count as usize].iter().map(|p| world.transform_point3(lines.origin() + wide(*p)) - around).collect();
            let half = points.len() / 2;
            let (Some(&before), Some(&after)) = (points.get(half.wrapping_sub(1)), points.get(half)) else { return None };
            // Whether the material is on its left. The triangles know that, unless two walls are too close to each other.
            let middle = (before + after) / 2. + around;
            let away = |[a, b]: &[DVec3; 2]| a.lerp(*b, ((middle - a).dot(b - a) / (b - a).length_squared().max(f64::MIN_POSITIVE)).clamp(0., 1.)).distance(middle);
            let nearest = |side: f64| self.pieces.iter().filter(|[a, b]| (b - a).dot(after - before) * side > 0.).map(away).fold(f64::INFINITY, f64::min);
            let (with, against) = (nearest(1.), nearest(-1.));
            if with.min(against) >= 0.5 * with.max(against) {
                return None;
            }
            let left = if with < against { 1. } else { -1. };

            let [start, end, center] = [edge.start, edge.end, edge.center].map(|p| world.transform_point3(p.into()) - around);
            let own = Basis::of(edge.flags);
            basis = basis.max(own);
            length += edge.length * factor;
            area += left * match edge.kind {
                1 if own == Basis::Exact => {
                    corners.extend([start, end]);
                    normal.dot(start.cross(end)) / 2.
                }
                2 => {
                    let radius = edge.radius * factor;
                    let turn = normal.dot((before - center).cross(after - center)).signum();
                    let sweep = edge.length / edge.radius;
                    let sector = radius * radius * sweep / 2.;
                    // Where it goes furthest along each axis, if that is on this arc.
                    let first = (start - center).normalize_or_zero();
                    let second = normal.cross(first) * turn;
                    let far = DVec3::AXES.into_iter().flat_map(|a| [a, -a]).filter_map(|a| (a - normal * a.dot(normal)).try_normalize());
                    let on_it = |d: &DVec3| d.dot(second).atan2(d.dot(first)).rem_euclid(std::f64::consts::TAU) <= sweep + 1e-9;
                    corners.extend(far.filter(on_it).map(|d| center + d * radius).chain([start, end]));
                    normal.dot(center.cross(end - start)) / 2. + turn * sector
                }
                _ => {
                    basis = Basis::Sampled;
                    corners.extend(&points);
                    points.windows(2).map(|p| normal.dot(p[0].cross(p[1])) / 2.).sum::<f64>()
                }
            };
        }
        let (low, high) = corners.iter().fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), p| (l.min(p + around), h.max(p + around)));
        // Triangles are at most half of this beside the surface.
        let fits = (area - self.area).abs() <= length * 1e-3 * self.size && (length / self.length - 1.).abs() < 0.05;
        fits.then(|| Self { pieces: vec![], length, area, low, high, basis, ..*self })
    }
}

/// Every body that the plane cuts, or only this one, the largest cut first. `exact` is only asked if it is needed. `masses`
/// know whether a closed mesh has an inside. Nothing else needs them.
#[allow(clippy::too_many_arguments)]
pub fn report(exact: &dyn Fn() -> Result<(Kernel, PathBuf), String>, model: &Model, scene: &Scene, masses: &[Mass], section: &Section, body: Option<u32>, range: Range<usize>, wanted: &dyn Fn() -> bool) -> Result<Value, String> {
    if let Some(b) = body {
        shot::check(model, scene, Id::Body(b))?;
    }
    let bodies = (0..).zip(&scene.instances).filter(|(b, _)| body.is_none_or(|only| only == *b));
    let mut cuts: Vec<Cut> = bodies.filter_map(|(b, i)| through(scene.geometry(b)?, i, b, section, model.structure.mesh)).collect();
    if cuts.is_empty() {
        // Of what was to be cut, whether it is shown or not.
        let asked = body.map_or(0..scene.instances.len() as u32, |b| b..b + 1);
        let what = body.map_or_else(|| "the model".into(), |b| Id::Body(b).to_string());
        let [low, high] = shot::reach(scene, section, asked, &what)?.map(|v| number(v, 3));
        return Err(format!("The plane cuts nothing. In this direction {what} goes from {low} to {high} {}", model.structure.units()));
    }

    let mut planes: Vec<(usize, Section)> = Vec::new();
    let mut whose: Vec<Vec<usize>> = Vec::new();
    let mut known = HashMap::new(); // most of a thousand screws are cut in the same way
    for (i, cut) in cuts.iter().enumerate().filter(|(_, c)| c.round) {
        let instance = &scene.instances[cut.body as usize];
        let plane = section.seen_from(&instance.world);
        let number = *known.entry((instance.body, plane.to_string())).or_insert_with(|| {
            planes.push((instance.body, plane));
            whose.push(Vec::new());
            planes.len() - 1
        });
        whose[number].push(i);
    }
    if !planes.is_empty() {
        let mut take = |found: Option<(usize, Geometry)>| {
            for (i, lines) in found.iter().flat_map(|(number, lines)| whose[*number].iter().map(move |i| (*i, lines))) {
                let better = cuts[i].refined(lines, &scene.instances[cuts[i].body as usize], section);
                cuts[i] = better.unwrap_or_else(|| Cut { pieces: std::mem::take(&mut cuts[i].pieces), ..cuts[i] });
            }
            wanted()
        };
        // Without the exact lines, what the triangles say is still an answer. It is marked as sampled.
        let _ = exact().and_then(|(kernel, exact)| load::outlines(&kernel, &exact, &planes, &mut take));
        if !wanted() {
            return Err("cancelled".into());
        }
    }

    cuts.sort_by(|a, b| b.area.total_cmp(&a.area));
    let without_inside = |cut: &Cut| {
        if !scene.geometry(cut.body).is_some_and(closed) {
            return Some("its surface has holes".to_string());
        }
        if model.structure.mesh { masses[scene.instances[cut.body as usize].body].solid.clone().err() } else { None }
    };
    let open: Vec<Option<String>> = cuts.iter().map(without_inside).collect();
    let worst = cuts.iter().map(|c| c.basis).max().unwrap_or(Basis::Exact);
    let sum = |value: fn(&Cut) -> f64| short(cuts.iter().map(value).sum());
    let tell = |(cut, open): (&Cut, &Option<String>)| {
        let area = open.as_ref().map_or_else(|| json!(short(cut.area)), |why| json!(format!("not available: {why}")));
        let mut out = json!({ "id": Id::Body(cut.body).to_string(), "name": shortened(&model.structure.nodes[scene.instances[cut.body as usize].node].name, 60), "area": area, "length": short(cut.length), "size": (cut.high - cut.low).to_array().map(|v| rounded(v, 6)), "low": cut.low.to_array().map(|v| rounded(v, 6)), "outlines": cut.outlines });
        if cut.basis != worst {
            out["basis"] = cut.basis.name().into();
        }
        out
    };
    let first = cuts.iter().zip(&open).find_map(|(cut, open)| Some(format!("not available: {}: {}", Id::Body(cut.body), open.as_ref()?)));
    let area = first.map_or_else(|| json!(sum(|c| c.area)), |why| json!(why));
    let list: Vec<Value> = cuts.iter().zip(&open).take(range.end).skip(range.start).map(tell).collect();
    Ok(json!({ "normal": section.normal().to_array(), "offset": section.offset, "count": cuts.len(), "area": area, "length": sum(|c| c.length), "basis": worst.name(), "list": list }))
}
