//! What one or two items measure. Everything comes from the kernel's exact tables, except the smallest distance between
//! curved or trimmed shapes: that is worked out by the kernel, from the exact geometry beside the cache.

use crate::camera::extent;
use crate::features::{self, Bend, Joint, triangles, wide};
use crate::load::{self, Event, Kernel};
use crate::model::{EDGE_KINDS, Edge, FACE_APPROXIMATE, FACE_BAD_GEOMETRY, FACE_FAILED, FACE_KINDS, FACE_REVERSED, FACE_ROUGH_AREA, FINE, Face, Geometry, Id, Model, RECOGNIZED};
use crate::render::Scene;
use crate::reply::{ranges, rounded, short};
use crate::section::Section;
use crate::shot;
use crate::stl;
use glam::{DAffine3, DVec2, DVec3};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_3, TAU};
use std::fmt::{Display, Formatter};
use std::path::Path;
use std::str::FromStr;

/// Programs write directions with rounding errors. Less than this, in radians, is parallel.
const PARALLEL: f64 = 1e-6;
/// Below this, endless lines that are not quite parallel cross so far away that it says nothing about the parts.
const NEARLY_PARALLEL: f64 = 1e-3;

/// Less than a picometer is only what rounding leaves over when two bodies touch.
const NOTHING: f64 = 1e-9;

/// A point that an edge or face has of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Start,
    End,
    Middle,
    Center,
}

const SPOTS: [(Spot, &str); 4] = [(Spot::Start, "start"), (Spot::End, "end"), (Spot::Middle, "middle"), (Spot::Center, "center")];

/// Written `b1`, `b1.f3`, `b1.e4`, `b1.e4.center` or `10,20,30`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Whole(Id),
    Spot(Id, Spot),
    /// Typed in, or clicked on the triangles of a face.
    Point(DVec3, Basis),
}

impl Item {
    pub fn id(self) -> Option<Id> {
        match self {
            Item::Whole(id) | Item::Spot(id, _) => Some(id),
            Item::Point(..) => None,
        }
    }
}

impl Display for Item {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Item::Whole(id) => write!(f, "{id}"),
            Item::Spot(id, spot) => write!(f, "{id}.{}", SPOTS.iter().find(|s| s.0 == *spot).expect("all of them are there").1),
            Item::Point(p, _) => write!(f, "{},{},{}", p.x, p.y, p.z),
        }
    }
}

impl FromStr for Item {
    type Err = String;
    fn from_str(text: &str) -> Result<Self, String> {
        let numbers: Vec<f64> = text.split(',').map_while(|n| n.trim().parse().ok().filter(|v: &f64| v.is_finite())).collect();
        if let ([x, y, z], 2) = (&numbers[..], text.matches(',').count()) {
            return Ok(Item::Point(DVec3::new(*x, *y, *z), Basis::Exact));
        }
        for (spot, name) in SPOTS {
            if let Some(id) = text.strip_suffix(name).and_then(|t| t.strip_suffix('.')) {
                return Ok(Item::Spot(id.parse()?, spot));
            }
        }
        text.parse().map(Item::Whole).map_err(|e| format!("{e}. For a point, add .start, .end, .middle or .center to an edge, or write x,y,z"))
    }
}

/// How far a number can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Basis {
    Exact,
    /// The file gives a spline, which is this shape to 0.0001 mm. The app calls it recognized.
    Fitted,
    /// From triangles. The app says "about".
    Sampled,
}

impl Basis {
    pub fn name(self) -> &'static str {
        ["exact", "fitted", "sampled"][self as usize]
    }

    pub fn of(flags: u32) -> Self {
        if flags & FACE_APPROXIMATE != 0 {
            Self::Sampled
        } else if flags & RECOGNIZED != 0 {
            Self::Fitted
        } else {
            Self::Exact
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Length,
    Area,
    /// In degrees.
    Angle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub name: &'static str,
    pub amount: f64,
    pub kind: Kind,
    pub basis: Basis,
}

/// What lies behind an item, without its limits.
#[derive(Clone, Copy, Debug)]
enum Form {
    Point(DVec3),
    Axis(DVec3, DVec3),
    /// The direction points out of the material.
    Plane(DVec3, DVec3),
}

struct Placed<'a> {
    world: DAffine3,
    /// STEP can place a part larger than it is.
    scale: f64,
    geometry: &'a Geometry,
}

fn placed<'a>(model: &'a Model, scene: &'a Scene, id: Id) -> Result<Placed<'a>, String> {
    shot::check(model, scene, id)?;
    let instance = &scene.instances[id.body() as usize];
    let geometry = if let Id::Cut(b, _) | Id::CutFace(b, _) = id { scene.outline.get(&b).map(|(_, g)| g) } else { model.geometry[instance.body].as_ref() };
    let geometry = geometry.filter(|g| g.header.stage == FINE).ok_or("This part is still loading")?;
    Ok(Placed { world: instance.world, scale: scale(&instance.world), geometry })
}

/// Without rounding errors, so that exact sizes stay as they are.
pub(crate) fn scale(world: &DAffine3) -> f64 {
    let scale = world.matrix3.determinant().abs().cbrt();
    if (scale - 1.).abs() < 1e-9 { 1. } else { scale }
}

impl Placed<'_> {
    fn point(&self, p: [f64; 3]) -> DVec3 {
        self.world.transform_point3(p.into())
    }

    fn direction(&self, d: [f64; 3]) -> DVec3 {
        self.world.transform_vector3(d.into()).normalize_or_zero()
    }

    fn form(&self, id: Id) -> Option<Form> {
        match id {
            Id::Body(_) => None,
            Id::Face(_, i) | Id::CutFace(_, i) => {
                let Face { kind, origin, axis, flags, .. } = self.geometry.faces()[i as usize];
                let outward = if flags & FACE_REVERSED != 0 { -1. } else { 1. };
                match FACE_KINDS[kind as usize] {
                    "plane" => Some(Form::Plane(self.point(origin), self.direction(axis) * outward)),
                    "cylinder" | "cone" | "torus" => Some(Form::Axis(self.point(origin), self.direction(axis))),
                    "sphere" => Some(Form::Point(self.point(origin))),
                    _ => None,
                }
            }
            Id::Edge(_, i) | Id::Cut(_, i) => {
                let Edge { kind, center, axis, .. } = self.geometry.edges()[i as usize];
                (EDGE_KINDS[kind as usize] != "freeform").then(|| Form::Axis(self.point(center), self.direction(axis)))
            }
        }
    }

    fn center(&self, id: Id) -> Option<DVec3> {
        match id {
            Id::Body(_) => None,
            Id::Face(_, i) | Id::CutFace(_, i) => {
                let face = self.geometry.faces()[i as usize];
                matches!(FACE_KINDS[face.kind as usize], "sphere" | "torus").then(|| self.point(face.origin))
            }
            Id::Edge(_, i) | Id::Cut(_, i) => {
                let edge = self.geometry.edges()[i as usize];
                (EDGE_KINDS[edge.kind as usize] == "circle").then(|| self.point(edge.center))
            }
        }
    }

    fn spot(&self, id: Id, spot: Spot) -> Result<DVec3, String> {
        let (Id::Edge(_, i) | Id::Cut(_, i)) = id else {
            let center = self.center(id).filter(|_| spot == Spot::Center);
            return center.ok_or_else(|| format!("{id} has no such point. Edges have .start, .end and .middle, and circles, spheres and rings have .center"));
        };
        let edge = self.geometry.edges()[i as usize];
        let (start, end) = (DVec3::from(edge.start), DVec3::from(edge.end));
        let point = match (spot, EDGE_KINDS[edge.kind as usize]) {
            (Spot::Start, _) => Some(start),
            (Spot::End, _) => Some(end),
            (Spot::Middle, "line") => Some((start + end) / 2.),
            // Which way round a recognized circle goes is not known.
            (Spot::Middle, "circle") if edge.flags & RECOGNIZED == 0 => {
                let center = DVec3::from(edge.center);
                let half = glam::DQuat::from_axis_angle(DVec3::from(edge.axis).normalize_or(DVec3::Z), edge.length / edge.radius / 2.);
                Some(center + half * (start - center))
            }
            (Spot::Center, "circle") => Some(edge.center.into()),
            _ => None,
        };
        let point = point.ok_or_else(|| format!("{id} has no exact {}", if spot == Spot::Center { "center" } else { "middle" }))?;
        Ok(self.world.transform_point3(point))
    }

    fn basis(&self, id: Id) -> Basis {
        match id {
            Id::Body(_) => Basis::Exact,
            Id::Face(_, i) | Id::CutFace(_, i) => Basis::of(self.geometry.faces()[i as usize].flags),
            Id::Edge(_, i) | Id::Cut(_, i) => Basis::of(self.geometry.edges()[i as usize].flags),
        }
    }
}

fn readable(id: Id, face: &Face) -> Result<(), String> {
    if face.flags & FACE_BAD_GEOMETRY != 0 { Err(format!("{id} could not be read completely, so it cannot be measured")) } else { Ok(()) }
}

/// The point, if the item is one.
pub fn point(model: &Model, scene: &Scene, item: Item) -> Result<Option<(DVec3, Basis)>, String> {
    match item {
        Item::Whole(_) => Ok(None),
        Item::Spot(id, spot) => {
            let part = placed(model, scene, id)?;
            Ok(Some((part.spot(id, spot)?, if matches!(spot, Spot::Start | Spot::End) { Basis::Exact } else { part.basis(id) })))
        }
        Item::Point(p, basis) => Ok(Some((p, basis))),
    }
}

/// Of an upright box, and whether it is exact.
pub fn sizes((low, high, exact): (DVec3, DVec3, bool)) -> [Value; 3] {
    let (size, basis) = (high - low, if exact { Basis::Exact } else { Basis::Sampled });
    [("X size", size.x), ("Y size", size.y), ("Z size", size.z)].map(|(name, amount)| Value { name, amount, kind: Kind::Length, basis })
}

/// Everything about one item that is a number.
pub fn one(model: &Model, scene: &Scene, item: Item) -> Result<Vec<Value>, String> {
    let length = |basis: Basis| move |name, amount| Value { name, amount, kind: Kind::Length, basis };
    if let Some((p, basis)) = point(model, scene, item)? {
        return Ok([("X", p.x), ("Y", p.y), ("Z", p.z)].map(|(name, amount)| length(basis)(name, amount)).into());
    }
    let Item::Whole(id) = item else { unreachable!("the others are points") };
    let part = placed(model, scene, id)?;
    let basis = part.basis(id);
    let length = length(basis);
    let mut out = Vec::new();
    match id {
        Id::Body(b) => {
            out.extend(sizes(scene.envelope(b).ok_or_else(|| format!("No face of {id} could be displayed, so it has no size"))?));
            if model.structure.mesh {
                let area = part.geometry.faces()[0].area * part.scale.powi(2);
                out.push(Value { name: "area", amount: area, kind: Kind::Area, basis: Basis::Sampled });
            }
        }
        Id::Face(_, i) | Id::CutFace(_, i) => {
            let face = part.geometry.faces()[i as usize];
            readable(id, &face)?;
            let (radius, radius2) = (face.radius * part.scale, face.radius2 * part.scale);
            // Of the spline itself, whatever it was recognized as.
            let rough = basis == Basis::Sampled || face.flags & FACE_ROUGH_AREA != 0;
            out.push(Value { name: "area", amount: face.area * part.scale.powi(2), kind: Kind::Area, basis: if rough { Basis::Sampled } else { Basis::Exact } });
            match FACE_KINDS[face.kind as usize] {
                "cylinder" | "sphere" => out.extend([length("radius", radius), length("diameter", 2. * radius)]),
                "cone" => out.push(Value { name: "half angle", amount: face.radius2.abs().to_degrees(), kind: Kind::Angle, basis }),
                "torus" => out.extend([length("ring radius", radius), length("tube radius", radius2)]),
                _ => {}
            }
        }
        Id::Edge(_, i) | Id::Cut(_, i) => {
            let edge = part.geometry.edges()[i as usize];
            let radius = edge.radius * part.scale;
            out.push(Value { basis: if basis == Basis::Sampled { basis } else { Basis::Exact }, ..length("length", edge.length * part.scale) });
            if edge.kind == 2 {
                out.extend([length("radius", radius), length("diameter", 2. * radius)]);
            }
        }
    }
    Ok(out)
}

/// A size of one item and where it is, to be drawn there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub ends: [DVec3; 2],
    /// Out of the item, for a line beside it. 0 for one that is on it.
    pub aside: DVec3,
    pub value: Value,
}

/// The length of an edge, both sides of a rectangular face, and the diameter or radius of what is round. Nothing for the
/// others. The viewer's directions decide which side or end is the best to see, so keep them for as long as it is shown.
pub fn on_model(model: &Model, scene: &Scene, id: Id, [toward, up]: [DVec3; 2]) -> Result<Vec<Size>, String> {
    let part = placed(model, scene, id)?;
    let g = part.geometry;
    let points = |e: &Edge| g.edge_points()[e.first_point as usize..][..e.point_count as usize].iter().map(|p| part.point((g.origin() + DVec3::from(p.map(f64::from))).to_array())).collect::<Vec<_>>();
    let size = |name, ends: [DVec3; 2], amount, aside, basis| Size { ends, aside, value: Value { name, amount, kind: Kind::Length, basis } };
    let same = |a: f64, b: f64| (a - b).abs() <= a.abs() * 1e-6;
    // Many programs write a hole as two halves. All arcs around the same center belong together.
    let rim = |circle: &Edge| {
        let (center, limit) = (DVec3::from(circle.center), circle.radius * 1e-6);
        let arcs = g.edges().iter().filter(|e| EDGE_KINDS[e.kind as usize] == "circle" && same(circle.radius, e.radius) && center.distance(e.center.into()) <= limit);
        arcs.filter(|e| DVec3::from(e.axis).cross(circle.axis.into()).length() < PARALLEL).flat_map(points).collect::<Vec<_>>()
    };
    // Across if all of the points go round the axis, else from the middle of the item's own to the center.
    let round = |center: DVec3, axis: DVec3, radius: f64, all: Vec<DVec3>, own: Vec<DVec3>, basis| {
        let u = Some(axis.cross(toward)).filter(|u| u.length() > 0.1).unwrap_or(up.cross(axis)).try_normalize().unwrap_or(axis.any_orthonormal_vector());
        let v = axis.cross(u);
        let widest = |points: Vec<DVec3>| {
            let mut angles: Vec<f64> = points.iter().map(|&p| (p - center).dot(v).atan2((p - center).dot(u))).collect();
            angles.sort_by(f64::total_cmp);
            let last = angles.last()? - TAU;
            let gaps = std::iter::once(last).chain(angles.iter().copied()).zip(angles.iter().copied()).map(|(from, to)| (to - from, to));
            gaps.max_by(|a, b| a.0.total_cmp(&b.0))
        };
        if widest(all).is_some_and(|gap| gap.0 < FRAC_PI_3) {
            return size("diameter", [center - u * radius, center + u * radius], 2. * radius, DVec3::ZERO, basis);
        }
        let middle = widest(own).map_or(0., |(gap, end)| end + (TAU - gap) / 2.);
        size("radius", [center + (u * middle.cos() + v * middle.sin()) * radius, center], radius, DVec3::ZERO, basis)
    };
    let basis = part.basis(id);
    Ok(match id {
        Id::Body(_) => Vec::new(),
        Id::Edge(_, i) | Id::Cut(_, i) => {
            let edge = &g.edges()[i as usize];
            let length = |ends| size("length", ends, edge.length * part.scale, DVec3::ZERO, if basis == Basis::Sampled { basis } else { Basis::Exact });
            match EDGE_KINDS[edge.kind as usize] {
                "circle" => vec![round(part.point(edge.center), part.direction(edge.axis), edge.radius * part.scale, rim(edge), points(edge), basis)],
                "line" => vec![length([part.point(edge.start), part.point(edge.end)])],
                _ => points(edge).get(edge.point_count as usize / 2).map(|&p| length([p, p])).into_iter().collect(),
            }
        }
        Id::Face(_, i) | Id::CutFace(_, i) => {
            let face = &g.faces()[i as usize];
            readable(id, face)?;
            let around = |face: &Face| g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().map(|&e| &g.edges()[e as usize]).collect::<Vec<_>>();
            let edges = around(face);
            let own: Vec<DVec3> = edges.iter().flat_map(|e| points(e)).collect();
            let (origin, axis, radius) = (part.point(face.origin), part.direction(face.axis), face.radius * part.scale);
            match FACE_KINDS[face.kind as usize] {
                "plane" => {
                    let circles = edges.iter().filter(|e| EDGE_KINDS[e.kind as usize] == "circle");
                    if let Some(circle) = circles.max_by(|a, b| a.radius.total_cmp(&b.radius)) {
                        let (center, radius) = (part.point(circle.center), circle.radius * part.scale);
                        let disc = round(center, axis, radius, rim(circle), Vec::new(), basis.max(Basis::of(circle.flags)));
                        if disc.value.name == "diameter" && own.iter().all(|p| p.distance(center) <= radius * (1. + 1e-4)) {
                            return Ok(vec![disc]);
                        }
                    }
                    let lines: Vec<_> = edges.iter().filter(|e| EDGE_KINDS[e.kind as usize] == "line").map(|e| [part.point(e.start), part.point(e.end)]).collect();
                    let basis = edges.iter().map(|e| Basis::of(e.flags)).fold(basis, Basis::max);
                    let better = |p: DVec3| p.dot(toward) - p.dot(up) / 10.; // near the viewer, and rather below than above
                    let sides = rectangle(&lines, &own, axis, better).into_iter().flatten().zip(["length", "width"]);
                    sides.map(|((ends, aside), name)| size(name, ends, ends[0].distance(ends[1]), aside, basis)).collect()
                }
                "cylinder" => {
                    let along = own.iter().map(|p| (*p - origin).dot(axis));
                    let near = if axis.dot(toward) < 0. { along.reduce(f64::min) } else { along.reduce(f64::max) }.unwrap_or(0.);
                    let twin = |other: &&Face| {
                        let from = DVec3::from(other.origin) - DVec3::from(face.origin);
                        other.kind == face.kind && same(face.radius, other.radius) && from.cross(face.axis.into()).length() <= face.radius * 1e-6 && DVec3::from(other.axis).cross(face.axis.into()).length() < PARALLEL
                    };
                    let all = g.faces().iter().filter(twin).flat_map(around).flat_map(points).collect();
                    vec![round(origin + axis * near, axis, radius, all, own, basis)]
                }
                "sphere" if face.area > TAU * face.radius.powi(2) * 0.99 => {
                    let side = up.cross(toward).normalize_or(DVec3::X) * radius;
                    vec![size("diameter", [origin - side, origin + side], 2. * radius, DVec3::ZERO, basis)]
                }
                "sphere" => {
                    let out = (own.iter().map(|p| *p - origin).sum::<DVec3>()).normalize_or(toward);
                    vec![size("radius", [origin + out * radius, origin], radius, DVec3::ZERO, basis)]
                }
                _ => Vec::new(),
            }
        }
    })
}

/// Its longer and its shorter side, and the direction out of it there. Holes do not matter, rounded corners do.
fn rectangle(lines: &[[DVec3; 2]], points: &[DVec3], normal: DVec3, better: impl Fn(DVec3) -> f64) -> Option<[([DVec3; 2], DVec3); 2]> {
    let length = |l: &&[DVec3; 2]| l[0].distance(l[1]);
    let [from, to] = *lines.iter().max_by(|a, b| length(a).total_cmp(&length(b)))?;
    let u = (to - from).try_normalize()?;
    let v = normal.cross(u);
    let flat = |p: DVec3| DVec2::new((p - from).dot(u), (p - from).dot(v));
    let (low, high) = points.iter().map(|&p| flat(p)).fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(low, high), p| (low.min(p), high.max(p)));
    let (size, near) = (high - low, (high - low).max_element() * 1e-6);
    // Straight edges must be there from corner to corner.
    let whole = |side: usize, at: f64| {
        let on = lines.iter().map(|l| l.map(flat)).filter(|l| l.iter().all(|p| (p[side] - at).abs() <= near));
        (on.map(|[a, b]| a.distance(b)).sum::<f64>() - size[1 - side]).abs() <= near * 10.
    };
    if !(size.min_element() > near && [0, 1].iter().all(|&side| whole(side, low[side]) && whole(side, high[side]))) {
        return None;
    }
    let corner = |x: f64, y: f64| from + u * x + v * y;
    let pick = |sides: [([DVec3; 2], DVec3); 2]| if better(sides[0].0[0] + sides[0].0[1]) >= better(sides[1].0[0] + sides[1].0[1]) { sides[0] } else { sides[1] };
    let across = pick([([corner(low.x, low.y), corner(high.x, low.y)], -v), ([corner(low.x, high.y), corner(high.x, high.y)], v)]);
    let upward = pick([([corner(low.x, low.y), corner(low.x, high.y)], -u), ([corner(high.x, low.y), corner(high.x, high.y)], u)]);
    Some(if size.x >= size.y { [across, upward] } else { [upward, across] })
}

/// The plane that a flat face lies in, or one through the axis of a round face, which then looks toward the viewer.
pub fn along(model: &Model, scene: &Scene, id: Id, toward_viewer: DVec3) -> Result<Section, String> {
    let found = match placed(model, scene, id)?.form(id) {
        Some(Form::Plane(p, n)) => Section::at(n, p),
        Some(Form::Axis(p, d)) => {
            let across = toward_viewer - d * toward_viewer.dot(d);
            Section::at(if across.length() > 1e-6 { across } else { d.any_orthogonal_vector() }, p)
        }
        _ => None,
    };
    found.ok_or_else(|| format!("{id} is neither flat nor around an axis"))
}

pub struct Two {
    /// The smallest distance and where it is, if the tables are enough to tell.
    pub closest: Option<[DVec3; 2]>,
    /// Of that distance, also if the kernel works it out.
    pub basis: Basis,
    pub values: Vec<Value>,
}

/// How two items lie to each other. Angles and the distances of axes and planes go by the endless surfaces.
pub fn two(model: &Model, scene: &Scene, a: Item, b: Item) -> Result<Two, String> {
    if a == b {
        return Err("These two are the same".into());
    }
    let [(form_a, center_a, line_a, basis_a, point_a), (form_b, center_b, line_b, basis_b, point_b)] = {
        let look = |item: Item| {
            if let Some((p, basis)) = point(model, scene, item)? {
                return Ok((Some(Form::Point(p)), None, Some([p, p]), basis, basis));
            }
            let id = item.id().expect("not a point");
            let part = placed(model, scene, id)?;
            let basis = part.basis(id);
            let line = match id {
                Id::Edge(_, i) | Id::Cut(_, i) => Some(part.geometry.edges()[i as usize]).filter(|e| e.kind == 1 && basis != Basis::Fitted).map(|e| [part.point(e.start), part.point(e.end)]),
                _ => None,
            };
            Ok::<_, String>((part.form(id), part.center(id), line, basis, if basis == Basis::Sampled { basis } else { Basis::Exact }))
        };
        [look(a)?, look(b)?]
    };
    let basis = basis_a.max(basis_b);
    let mut values = Vec::new();
    let mut add = |name, amount, kind| values.push(Value { name, amount, kind, basis });
    if let (Some(a), Some(b)) = (center_a, center_b) {
        add("center distance", a.distance(b), Kind::Length);
    }
    match (form_a, form_b) {
        (Some(Form::Plane(p, n)), Some(Form::Plane(q, m))) => {
            let angle = between(n, m);
            add("angle", angle.to_degrees(), Kind::Angle);
            if angle == 0. {
                add("plane distance", (q - p).dot(n).abs(), Kind::Length);
            }
        }
        (Some(Form::Axis(p, d)), Some(Form::Axis(q, e))) => {
            let angle = between(d, e);
            add("angle", angle.to_degrees(), Kind::Angle);
            if angle == 0. {
                add("axis distance", (q - p).cross(d).length(), Kind::Length);
            } else if angle > NEARLY_PARALLEL {
                add("axis distance", (q - p).dot(d.cross(e).normalize()).abs(), Kind::Length);
            }
        }
        (Some(Form::Plane(p, n)), Some(Form::Axis(q, d))) | (Some(Form::Axis(q, d)), Some(Form::Plane(p, n))) => {
            let angle = FRAC_PI_2 - between(n, d);
            let angle = if angle < PARALLEL { 0. } else { angle };
            add("angle", angle.to_degrees(), Kind::Angle);
            if angle == 0. {
                add("axis to plane", (q - p).dot(n).abs(), Kind::Length);
            }
        }
        (Some(Form::Point(p)), Some(Form::Axis(q, d))) | (Some(Form::Axis(q, d)), Some(Form::Point(p))) => add("point to axis", (p - q).cross(d).length(), Kind::Length),
        (Some(Form::Point(p)), Some(Form::Plane(q, n))) | (Some(Form::Plane(q, n)), Some(Form::Point(p))) => add("point to plane", (p - q).dot(n).abs(), Kind::Length),
        _ => {}
    }
    Ok(Two { basis: point_a.max(point_b), closest: line_a.zip(line_b).map(|(a, b)| nearest(a, b)), values })
}

/// From 0 to 90 degrees, in radians. Which way an axis or a plane points does not matter.
fn between(a: DVec3, b: DVec3) -> f64 {
    let angle = a.cross(b).length().atan2(a.dot(b).abs());
    if angle < PARALLEL { 0. } else { angle }
}

/// The nearest points of two straight lines with ends. Both ends of a line can be the same point.
fn nearest([a, b]: [DVec3; 2], [c, d]: [DVec3; 2]) -> [DVec3; 2] {
    let onto = |p: DVec3, [a, b]: [DVec3; 2]| a.lerp(b, ((p - a).dot(b - a) / (b - a).length_squared().max(f64::MIN_POSITIVE)).clamp(0., 1.));
    let mut pairs = vec![[a, onto(a, [c, d])], [b, onto(b, [c, d])], [onto(c, [a, b]), c], [onto(d, [a, b]), d]];
    let (u, v) = (b - a, d - c);
    let n = u.cross(v);
    if n.length_squared() > 1e-20 * u.length_squared() * v.length_squared() {
        // Where the endless lines are nearest to each other, if that is on both.
        let [s, t] = [v, u].map(|w| (c - a).cross(w).dot(n) / n.length_squared());
        if (0. ..=1.).contains(&s) && (0. ..=1.).contains(&t) {
            pairs.push([a + u * s, c + v * t]);
        }
    }
    pairs.into_iter().min_by(|p, q| p[0].distance(p[1]).total_cmp(&q[0].distance(q[1]))).expect("four at least")
}

/// What the kernel needs to know to find the smallest distance between two items.
pub struct Question {
    text: [String; 3],
    /// The kernel answers in the first body's own coordinates.
    world: DAffine3,
}

/// Asks the kernel, which can take a moment. `wanted` says whether to go on. The answer is "sampled" if the kernel is not sure of it.
pub fn ask(kernel: &Kernel, exact: &Path, question: &Question, wanted: &mut dyn FnMut() -> bool) -> Result<([DVec3; 2], Basis), String> {
    #[derive(serde::Deserialize)]
    struct Found {
        exact: bool,
        points: [[f64; 3]; 2],
    }
    let answer = load::measure(kernel, exact, question.text.each_ref().map(String::as_str), wanted)?;
    let found: Option<Found> = serde_json::from_slice(&answer).ok();
    let found = found.filter(|f| f.points.as_flattened().iter().all(|v| v.is_finite())).ok_or("the STEP converter sent something unreadable")?;
    Ok((found.points.map(|p| question.world.transform_point3(p.into())), if found.exact { Basis::Exact } else { Basis::Sampled }))
}

pub fn question(model: &Model, scene: &Scene, a: Item, b: Item) -> Result<Question, String> {
    let name = |item: Item| -> Result<(String, DAffine3), String> {
        if let Some((p, _)) = point(model, scene, item)? {
            return Ok((format!("p{},{},{}", p.x, p.y, p.z), DAffine3::IDENTITY));
        }
        let id = item.id().expect("not a point");
        let part = placed(model, scene, id)?;
        let triangles = || format!("{id} is made of triangles in the file, so there is no exact distance to it");
        let followed = || format!("{id} is only known from point to point, so there is no exact distance to it");
        match id {
            Id::Body(b) => {
                for (i, face) in (0..).zip(part.geometry.faces()) {
                    readable(Id::Face(b, i), face)?;
                    if face.flags & FACE_APPROXIMATE != 0 {
                        return Err(triangles());
                    }
                }
            }
            Id::Face(_, i) => readable(id, &part.geometry.faces()[i as usize])?,
            Id::CutFace(_, i) => {
                let (g, face) = (part.geometry, part.geometry.faces()[i as usize]);
                readable(id, &face)?;
                let lines = &g.face_edges()[face.first_edge as usize..][..face.edge_count as usize];
                if lines.iter().any(|&e| g.edges()[e as usize].flags & FACE_APPROXIMATE != 0) {
                    return Err(followed());
                }
            }
            Id::Edge(..) | Id::Cut(..) => {}
        }
        if part.basis(id) == Basis::Sampled {
            return Err(if let Id::Cut(..) = id { followed() } else { triangles() });
        }
        let body = scene.instances[id.body() as usize].body;
        let name = match id {
            Id::Body(_) => format!("b{body}"),
            Id::Face(_, i) => format!("f{body}.{i}"),
            Id::Edge(_, i) => format!("e{body}.{i}"),
            Id::Cut(b, i) => format!("c{body}.{i}:{}", scene.outline[&b].0),
            Id::CutFace(b, i) => format!("s{body}.{i}:{}", scene.outline[&b].0),
        };
        Ok((name, part.world))
    };
    let ((first, world), (second, other)) = (name(a)?, name(b)?);
    let place = world.inverse() * other;
    let rows = place.matrix3.transpose();
    let rows = [(rows.x_axis, place.translation.x), (rows.y_axis, place.translation.y), (rows.z_axis, place.translation.z)];
    let place = rows.map(|(r, t)| format!("{},{},{},{t}", r.x, r.y, r.z)).join(",");
    Ok(Question { text: [first, second, place], world })
}

pub fn apart([a, b]: [DVec3; 2], basis: Basis) -> Value {
    let amount = Some(a.distance(b)).filter(|d| *d > NOTHING).unwrap_or(0.);
    Value { name: "distance", amount, kind: Kind::Length, basis }
}

/// What a distance of 0 leaves open. Nothing for two parts of the same body, which only meet, and for a point on a face or an edge.
pub fn overlap(scene: &Scene, a: Item, b: Item) -> Option<&'static str> {
    let on_edge = |point: Item, body: u32| matches!(point, Item::Spot(id, Spot::Start | Spot::End | Spot::Middle) if id.body() == body);
    match (a, b) {
        (Item::Whole(a), Item::Whole(b)) if a.body() != b.body() => {
            // Only a box that is exact and has every face can prove it.
            let whole = |body| scene.geometry(body).is_some_and(|g| g.faces().iter().all(|f| f.flags & (FACE_FAILED | FACE_BAD_GEOMETRY) == 0));
            let sides = |body| scene.envelope(body).filter(|(.., exact)| *exact && whole(body));
            let beside = sides(a.body()).zip(sides(b.body())).is_some_and(|(a, b)| (a.1 - b.0).min(b.1 - a.0).min_element() <= NOTHING);
            Some(if beside { "none, they only touch" } else { "touching or overlapping, not known which" })
        }
        (Item::Whole(Id::Body(body)), point) | (point, Item::Whole(Id::Body(body))) if !matches!(point, Item::Whole(_)) && !on_edge(point, body) => Some("on the surface or inside, not known which"),
        _ => None,
    }
}

/// Whether an STL file needs `Model::find_edges` first.
pub fn about_edges(items: &[Item]) -> bool {
    items.iter().any(|item| matches!(item.id(), Some(Id::Edge(..))))
}

/// Everything that can be measured of one or two items, and where two are closest to each other.
pub fn values(file: &Path, model: &Model, scene: &Scene, items: &[Item], wanted: &dyn Fn() -> bool) -> Result<(Option<[DVec3; 2]>, Vec<Value>), String> {
    Ok(match *items {
        [item] => (None, one(model, scene, item)?),
        [a, b] => {
            let Two { closest, basis, mut values } = two(model, scene, a, b)?;
            let (closest, sure) = match closest {
                Some(points) => (points, Basis::Exact),
                None => {
                    let question = question(model, scene, a, b)?;
                    ask(&Kernel::find()?, &load::exact(file, model.exact.as_deref(), &mut |_: Event| wanted())?, &question, &mut || wanted())?
                }
            };
            values.insert(0, apart(closest, basis.max(sure)));
            (Some(closest), values)
        }
        _ => return Err("Measure one or two items".into()),
    })
}

/// Through the material behind a face and square to it, at some places: the least and the most. The triangles say it, so it is
/// never exact, and a thinner place in between can be missed.
fn thickness(part: &Placed, face: u32) -> Option<Json> {
    const PLACES: usize = 50;
    let g = part.geometry;
    let corner = |i: u32| wide(g.positions()[i as usize]);
    let near = 1e-6 * DVec3::from(g.header.high).distance(DVec3::from(g.header.low));
    let own = triangles(g, &g.faces()[face as usize]);
    let through = |triangle: &[u32; 3]| {
        let from = triangle.map(corner).iter().sum::<DVec3>() / 3.;
        let inward = -triangle.map(|i| wide(g.normals()[i as usize])).iter().sum::<DVec3>().try_normalize()?;
        let hit = |other: &[u32; 3]| {
            let [a, b, c] = other.map(corner);
            let (u, v) = (b - a, c - a);
            let across = inward.cross(v);
            let volume = u.dot(across);
            let first = (from - a).dot(across) / volume;
            let second = inward.dot((from - a).cross(u)) / volume;
            // A little beyond the edge still counts, for lines between two triangles. Without a volume, none of this is true.
            (first > -1e-6 && second > -1e-6 && first + second < 1. + 1e-6).then(|| v.dot((from - a).cross(u)) / volume)
        };
        g.indices().as_chunks::<3>().0.iter().filter_map(hit).filter(|d| *d > near).min_by(f64::total_cmp)
    };
    let found: Vec<f64> = own.iter().step_by(own.len().div_ceil(PLACES).max(1)).filter_map(through).map(|d| short(d * part.scale)).collect();
    let (least, most) = (found.iter().copied().min_by(f64::total_cmp)?, found.iter().copied().max_by(f64::total_cmp)?);
    Some(json!({ "min": least, "max": most, "places": found.len(), "basis": Basis::Sampled.name() }))
}

/// Where a face or an edge lies, and how sure that is. To a thousandth, for orientation: two items have their exact distance.
fn place(part: &Placed, scene: &Scene, id: Id) -> (Vec<(&'static str, Json)>, Basis) {
    let rough = |v: DVec3| json!(v.to_array().map(|v| rounded(v, 3)));
    let basis = part.basis(id);
    if let Id::Edge(_, i) | Id::Cut(_, i) = id {
        let edge = part.geometry.edges()[i as usize];
        let ends = [("start", rough(part.point(edge.start))), ("end", rough(part.point(edge.end)))];
        if EDGE_KINDS[edge.kind as usize] != "circle" {
            return (ends.into(), Basis::Exact);
        }
        let round = [("center", rough(part.point(edge.center))), ("axis", json!(part.direction(edge.axis).to_array()))];
        // A whole circle starts anywhere.
        return (round.into_iter().chain(ends.clone().into_iter().filter(|_| ends[0].1 != ends[1].1)).collect(), basis);
    }
    let found = match part.form(id) {
        Some(Form::Plane(p, n)) => vec![("point", rough(p)), ("normal", json!(n.to_array()))],
        Some(Form::Axis(p, d)) => vec![("axis_point", rough(p)), ("axis", json!(d.to_array()))],
        Some(Form::Point(p)) => vec![("center", rough(p))],
        None => {
            let middle = extent(scene.points(&[id])).map(|(low, high)| ("middle", rough((low + high) / 2.)));
            return (middle.into_iter().collect(), Basis::Sampled);
        }
    };
    (found, basis)
}

/// The same for scripts and assistants.
pub fn report(file: &Path, model: &Model, scene: &Scene, items: &[Item], wanted: &dyn Fn() -> bool) -> Result<Json, String> {
    let (closest, values) = values(file, model, scene, items, wanted)?;
    let mut out = json!({ "items": items.iter().map(Item::to_string).collect::<Vec<_>>() });
    if let Some(basis) = values.iter().map(|v| v.basis).max() {
        out["basis"] = basis.name().into();
        tell(&mut out, &values, basis);
    }
    if let [Item::Whole(id @ (Id::Face(..) | Id::Edge(..)))] = *items {
        let part = placed(model, scene, id)?;
        let (place, sure) = place(&part, scene, id);
        for (name, value) in place {
            if out["basis"] == Basis::Exact.name() && sure != Basis::Exact {
                out[format!("{name}_basis")] = sure.name().into();
            }
            out[name] = value;
        }
        if let Id::Face(_, i) = id {
            out["thickness"] = json!(thickness(&part, i));
        }
    }
    if let [a, b] = *items && out["distance"] == 0. {
        out["overlap"] = overlap(scene, a, b).into();
    }
    if let Some(points) = closest {
        out["closest_points"] = json!(points.map(|p| p.to_array()));
    }
    Ok(out)
}

/// The name of the field, such as "angle_degrees" or "x_size".
pub fn field(value: &Value) -> String {
    value.name.to_lowercase().replace(' ', "_") + if value.kind == Kind::Angle { "_degrees" } else { "" }
}

/// One field for each value, such as "area" or "angle_degrees", and one more if it has another basis than the rest.
fn tell(out: &mut Json, values: &[Value], basis: Basis) {
    for value in values {
        let name = match value.name {
            "X" | "Y" | "Z" => "point".into(),
            "X size" | "Y size" | "Z size" => "size".into(),
            _ => field(value),
        };
        if value.basis != basis {
            out[format!("{name}_basis")] = value.basis.name().into();
        }
        if !matches!(name.as_str(), "point" | "size") {
            out[name] = json!(value.amount);
        } else if let Json::Array(list) = &mut out[&name] {
            list.push(json!(value.amount));
        } else {
            out[name] = json!([value.amount]);
        }
    }
}

/// What `list` and `neighbors` can say about a face.
pub const FACE_FIELDS: &[&str] = &["id", "type", "area", "radius", "half_angle_degrees", "ring_radius", "tube_radius", "point", "normal", "axis_point", "axis", "center", "edges", "basis", "area_basis", "problem"];

/// Which faces to list. What is `None` does not matter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter<'a> {
    pub body: Option<u32>,
    pub kind: Option<&'a str>,
    /// In mm, to a thousandth.
    pub radius: Option<f64>,
}

/// The faces that match, in ID order.
pub fn faces(scene: &Scene, filter: Filter) -> Vec<(Id, Face)> {
    let bodies = filter.body.map_or(0..scene.instances.len() as u32, |b| b..(b + 1).min(scene.instances.len() as u32));
    let wanted = |id: Id, f: &Face| {
        let kind = FACE_KINDS[f.kind as usize];
        let radius = f.radius * scale(&scene.instances[id.body() as usize].world);
        filter.kind.is_none_or(|k| k == kind) && filter.radius.is_none_or(|r| matches!(kind, "cylinder" | "sphere") && (radius - r).abs() <= 1e-3)
    };
    let of_body = |b: u32| scene.geometry(b).into_iter().flat_map(move |g| (0..).map(move |i| Id::Face(b, i)).zip(g.faces().iter().copied()));
    bodies.flat_map(of_body).filter(|(id, f)| wanted(*id, f)).collect()
}

/// The faces that match, from the first to the last of these, with everything about them. Those without a basis have
/// that of the list.
pub fn list(model: &Model, scene: &Scene, filter: Filter, range: std::ops::Range<usize>) -> Result<Json, String> {
    if model.structure.mesh {
        return Err(stl::NO_FACES.into());
    }
    if let Some(body) = filter.body {
        shot::check(model, scene, Id::Body(body))?;
    }
    let all = faces(scene, filter);
    let some = all.iter().take(range.end).skip(range.start);
    let some = some.map(|(id, _)| describe(model, scene, *id)).collect::<Result<Vec<_>, _>>()?;
    Ok(json!({ "count": all.len(), "basis": Basis::Exact.name(), "faces": some }))
}

/// The faces next to one, with the edges in between and how they meet there. `bend`: only at edges of this kind.
pub fn neighbors(model: &Model, scene: &Scene, face: Id, bend: Option<Bend>, filter: Filter, range: std::ops::Range<usize>) -> Result<Json, String> {
    shot::check(model, scene, face)?;
    let (Id::Face(b, f), Some(g)) = (face, scene.geometry(face.body())) else { return Err(format!("{face} is not a face. Faces look like b3.f17")) };
    let mut beside: BTreeMap<Id, BTreeMap<&str, Vec<Id>>> = BTreeMap::new();
    for (e, joint) in (0..).zip(features::joints(g)) {
        if let Some(Joint { faces, bend: found, .. }) = joint && let Some(side) = faces.iter().position(|x| *x == f) && bend.is_none_or(|b| b == found) {
            beside.entry(Id::Face(b, faces[1 - side])).or_default().entry(found.name()).or_default().push(Id::Edge(b, e));
        }
    }
    let all: Vec<_> = faces(scene, Filter { body: Some(b), ..filter }).into_iter().filter_map(|(id, _)| beside.remove_entry(&id)).collect();
    let tell = |(id, edges): &(Id, BTreeMap<&str, Vec<Id>>)| {
        let mut out = describe(model, scene, *id)?;
        out["edges"] = edges.iter().map(|(bend, ids)| (bend.to_string(), ranges(ids).into())).collect::<serde_json::Map<_, _>>().into();
        Ok::<_, String>(out)
    };
    let some = all.iter().take(range.end).skip(range.start).map(tell).collect::<Result<Vec<_>, _>>()?;
    Ok(json!({ "next_to": face.to_string(), "count": all.len(), "basis": Basis::Exact.name(), "faces": some }))
}

pub fn describe(model: &Model, scene: &Scene, id: Id) -> Result<Json, String> {
    let part = placed(model, scene, id)?;
    let Id::Face(_, i) = id else { return Err(format!("{id} is not a face")) };
    let face = part.geometry.faces()[i as usize];
    let basis = part.basis(id);
    let mut out = json!({ "id": id.to_string(), "type": FACE_KINDS[face.kind as usize] });
    if basis != Basis::Exact {
        out["basis"] = basis.name().into();
    }
    let mut values = one(model, scene, Item::Whole(id)).unwrap_or_default();
    values.retain(|v| v.name != "diameter"); // `report` says it. Here it would only repeat the radius
    tell(&mut out, &values, basis);
    if part.form(id).is_some() {
        place(&part, scene, id).0.into_iter().for_each(|(name, value)| out[name] = value);
    }
    if face.flags & FACE_FAILED != 0 {
        out["problem"] = "could not be displayed".into();
    }
    Ok(out)
}
