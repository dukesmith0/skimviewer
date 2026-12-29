//! How faces meet, and which of them are a hole, a fillet, a chamfer or a pocket. Only rules of geometry, and "unknown"
//! where none fits. All of this is in the body's own coordinates, so a mirrored copy gives the same.

use crate::measure::Basis;
use crate::model::{Edge, FACE_KINDS, FACE_REVERSED, Face, Geometry, Model, RECOGNIZED};
use glam::DVec3;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Of the material at an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Bend {
    /// Like an edge of a box.
    Convex,
    /// Like the corner where a wall meets the floor.
    Concave,
    /// One face runs on into the other.
    Tangent,
    /// It changes along the edge, or cannot be told.
    Unknown,
}

impl Bend {
    pub const NAMES: [&str; 4] = ["convex", "concave", "tangent", "unknown"];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// An edge between two different faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    pub faces: [u32; 2],
    pub bend: Bend,
    /// Degrees from one face to the other. 0 is flat.
    pub turn: f64,
}

/// Up to this many degrees, two faces run into each other.
const SMOOTH: f64 = 1.;

/// For each edge. `None` for one that does not have two faces.
pub fn joints(g: &Geometry) -> Vec<Option<Joint>> {
    let mut sides = vec![Vec::new(); g.edges().len()];
    for (f, face) in (0..).zip(g.faces()) {
        for &e in edges_of(g, face) {
            if !sides[e as usize].contains(&f) {
                sides[e as usize].push(f);
            }
        }
    }
    // Both faces have the points of their edge as corners, one in each direction. A few places along it are enough.
    type Key = [[u32; 3]; 2];
    let bits = |p: [f32; 3]| p.map(|v| (v + 0.).to_bits()); // there are two zeros
    let mut places: HashMap<Key, usize> = HashMap::new();
    let mut found: Vec<Vec<(u32, bool, DVec3)>> = Vec::new();
    let mut of_edge = vec![Vec::new(); g.edges().len()];
    for (e, edge) in g.edges().iter().enumerate().filter(|(e, _)| sides[*e].len() == 2) {
        let points = &g.edge_points()[edge.first_point as usize..][..edge.point_count as usize];
        let last = points.len().saturating_sub(1); // the number of its pieces
        for i in BTreeSet::from([last / 5, last / 2, last * 4 / 5]).into_iter().filter(|i| *i < last) {
            let key = [bits(points[i]), bits(points[i + 1])];
            of_edge[e].push(found.len());
            places.insert(key, found.len());
            places.insert([key[1], key[0]], found.len());
            found.push(Vec::new());
        }
    }
    let starts: HashMap<usize, [u32; 3]> = places.iter().map(|(key, i)| (*i, key[0].min(key[1]))).collect();
    for (f, face) in (0..).zip(g.faces()) {
        // The tip of a cone faces in no direction.
        let tip = |p: DVec3| FACE_KINDS[face.kind as usize] == "cone" && (p + g.origin() - DVec3::from(face.origin)).cross(DVec3::from(face.axis)).length() < 1e-4 + 1e-6 * p.length();
        for triangle in triangles(g, face) {
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let [from, to] = [triangle[a], triangle[b]].map(|i| bits(g.positions()[i as usize]));
                if let Some(&place) = places.get(&[from, to]) {
                    let ends = [triangle[a], triangle[b]].into_iter().filter(|i| !tip(wide(g.positions()[*i as usize])));
                    let normal = ends.map(|i| wide(g.normals()[i as usize])).sum::<DVec3>();
                    found[place].push((f, starts[&place] == from, normal.normalize_or_zero()));
                }
            }
        }
    }
    let point = |b: [u32; 3]| wide(b.map(f32::from_bits));
    let mut along = vec![DVec3::ZERO; found.len()];
    places.iter().filter(|(key, i)| key[0] == starts[i]).for_each(|(key, i)| along[*i] = point(key[1]) - point(key[0]));
    let bend = |place: usize| {
        let [(_, a_first, a), (_, b_first, b)] = found[place][..] else { return (Bend::Unknown, 0.) };
        let turn = a.angle_between(b).to_degrees();
        if a_first == b_first || !turn.is_finite() || turn > 179. {
            return (Bend::Unknown, 0.);
        }
        // The triangles run around their face with its inside on the left. So this points from the edge into the second.
        let into = b.cross(if b_first { along[place] } else { -along[place] });
        (if turn < SMOOTH { Bend::Tangent } else if a.dot(into) < 0. { Bend::Convex } else { Bend::Concave }, turn)
    };
    let joint = |(sides, places): (Vec<u32>, Vec<usize>)| {
        let faces = <[u32; 2]>::try_from(sides).ok()?;
        let all: Vec<_> = places.into_iter().map(bend).collect();
        let same = all.first().filter(|first| all.iter().all(|b| b.0 == first.0));
        Some(Joint { faces, bend: same.map_or(Bend::Unknown, |b| b.0), turn: all.iter().map(|b| b.1).fold(0., f64::max) })
    };
    sides.into_iter().zip(of_edge).map(joint).collect()
}

fn edges_of<'a>(g: &'a Geometry, face: &Face) -> &'a [u32] {
    &g.face_edges()[face.first_edge as usize..][..face.edge_count as usize]
}

pub fn triangles<'a>(g: &'a Geometry, face: &Face) -> &'a [[u32; 3]] {
    g.indices()[face.first_index as usize..][..face.index_count as usize].as_chunks::<3>().0
}

pub fn wide(v: [f32; 3]) -> DVec3 {
    DVec3::from(v.map(f64::from))
}

/// Some faces that belong together, and what they are.
#[derive(Clone, Debug)]
pub struct Feature {
    pub name: &'static str,
    /// The rule that fits, or why none does.
    pub why: &'static str,
    /// In mm, or in degrees if the name ends with that. A name can come more than once.
    pub sizes: Vec<(&'static str, f64)>,
    pub basis: Basis,
    pub faces: Vec<u32>,
    /// Where a hole opens, the middle of a pocket's floor, or the middle of the faces.
    pub at: DVec3,
    /// Into a hole or a pocket.
    pub axis: Option<DVec3>,
}

/// Faces that are one cylinder, cone, sphere or torus, also if the file has them in pieces.
struct Round {
    faces: Vec<u32>,
    kind: &'static str,
    /// On the axis, or the center of a sphere.
    point: DVec3,
    axis: DVec3,
    radius: f64,
    /// Of a torus, that of the tube.
    radius2: f64,
    /// The material is around it, as in a hole.
    inside: bool,
    /// Degrees around the axis.
    turn: f64,
    /// Along the axis.
    low: f64,
    high: f64,
    /// Distances from the axis at the lower and the upper end.
    ends: [f64; 2],
    fitted: bool,
}

impl Round {
    fn coaxial(&self, other: &Self) -> bool {
        let slack = 1e-4 + 1e-6 * self.radius.max(other.radius);
        self.axis.cross(other.axis).length() < 1e-4 && self.point.distance(other.point) < slack
    }

    fn same(&self, other: &Self) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4 + 1e-6 * a.abs();
        let place = if self.kind == "sphere" { self.point.distance(other.point) < 1e-4 } else { self.coaxial(other) };
        // The radius of a cone depends on where one looks.
        (self.kind, self.inside) == (other.kind, other.inside) && place && near(self.radius2, other.radius2) && (self.kind == "cone" || near(self.radius, other.radius))
    }

    fn full(&self) -> bool {
        self.turn >= 360.
    }

    fn narrow(&self) -> f64 {
        self.ends[0].min(self.ends[1])
    }

    fn wide(&self) -> f64 {
        self.ends[0].max(self.ends[1])
    }

    /// Of a cone, over its tip.
    fn angle(&self) -> f64 {
        2. * (self.wide() - self.narrow()).atan2(self.high - self.low).to_degrees()
    }

    fn is_tip(&self) -> bool {
        self.kind == "cone" && self.narrow() < 1e-3 * self.wide()
    }
}

struct Body<'a> {
    g: &'a Geometry,
    joints: Vec<Option<Joint>>,
    /// The edges of each face that lead to another one.
    around: Vec<Vec<u32>>,
}

impl Body<'_> {
    fn kind(&self, f: u32) -> &'static str {
        FACE_KINDS[self.g.faces()[f as usize].kind as usize]
    }

    fn points(&self, f: u32) -> impl Iterator<Item = (DVec3, DVec3)> {
        triangles(self.g, &self.g.faces()[f as usize]).as_flattened().iter().map(|&i| (wide(self.g.positions()[i as usize]), wide(self.g.normals()[i as usize])))
    }

    /// The other face, the edge and how they meet, for each edge of a face.
    fn beside(&self, f: u32) -> impl Iterator<Item = (u32, u32, Joint)> {
        self.around[f as usize].iter().map(move |&e| {
            let joint = self.joints[e as usize].expect("only those are in the list");
            (joint.faces[usize::from(joint.faces[0] == f)], e, joint)
        })
    }

    fn line(&self, e: u32) -> impl Iterator<Item = DVec3> {
        let Edge { first_point, point_count, .. } = self.g.edges()[e as usize];
        self.g.edge_points()[first_point as usize..][..point_count as usize].iter().map(|p| wide(*p))
    }

    /// Out of the material.
    fn normal(&self, plane: u32) -> DVec3 {
        let Face { axis, flags, .. } = self.g.faces()[plane as usize];
        DVec3::from(axis) * if flags & FACE_REVERSED != 0 { -1. } else { 1. }
    }

    fn fitted(&self, f: u32) -> bool {
        self.g.faces()[f as usize].flags & RECOGNIZED != 0
    }

    fn round(&self, f: u32) -> Option<Round> {
        let face = self.g.faces()[f as usize];
        let kind = self.kind(f);
        if matches!(kind, "freeform" | "plane") || face.index_count == 0 {
            return None;
        }
        // Two axes in opposite directions are the same one, and so are two points on it.
        let axis = DVec3::from(face.axis).normalize_or_zero();
        let axis = if axis.to_array().into_iter().find(|v| v.abs() > 1e-6).is_some_and(|v| v < 0.) { -axis } else { axis };
        let middle = DVec3::from(face.origin) - self.g.origin();
        let point = if matches!(kind, "sphere" | "torus") { middle } else { middle - axis * middle.dot(axis) };
        let (mut low, mut high, mut ends, mut out) = (f64::INFINITY, f64::NEG_INFINITY, [0.; 2], 0.);
        for (p, normal) in self.points(f) {
            let height = (p - point).dot(axis);
            let away = p - point - axis * height;
            if height < low {
                (low, ends[0]) = (height, away.length());
            }
            if height > high {
                (high, ends[1]) = (height, away.length());
            }
            out += normal.dot(match kind {
                "sphere" => p - point,
                "torus" => p - point - away.normalize_or_zero() * face.radius,
                _ => away,
            });
        }
        Some(Round { faces: vec![f], kind, point, axis, radius: face.radius, radius2: face.radius2, inside: out < 0., turn: 0., low, high, ends, fitted: self.fitted(f) })
    }

    /// Degrees around the axis that these faces cover.
    fn turn(&self, round: &Round) -> f64 {
        let points = |triangle: &[u32; 3]| triangle.map(|i| wide(self.g.positions()[i as usize]));
        self.covered(round, round.faces.iter().flat_map(|f| triangles(self.g, &self.g.faces()[*f as usize])).map(points))
    }

    /// These faces and all that one reaches from them.
    fn spread(&self, mut all: BTreeSet<u32>, to: impl Fn(u32, Bend) -> bool) -> BTreeSet<u32> {
        let mut next = Vec::from_iter(all.iter().copied());
        while let Some(f) = next.pop() {
            next.extend(self.beside(f).filter(|b| to(b.0, b.2.bend)).map(|b| b.0).filter(|f| all.insert(*f)));
        }
        all
    }

    /// Something stands on the axis and reaches up to `level`, a height along it, so that this is a groove around it.
    fn boss(&self, parts: &[&Round], level: f64, bore: &[u32], closing: &[u32]) -> bool {
        let round = parts[0];
        let height = |p: DVec3| (p - round.point).dot(round.axis);
        let away = |p: DVec3| p - round.point - round.axis * height(p);
        let wide_there = |r: &&Round| r.ends[0] + (r.ends[1] - r.ends[0]) * (level - r.low) / (r.high - r.low);
        let radius = parts.iter().filter(|r| r.low <= level && level <= r.high).map(wide_there).fold(f64::INFINITY, f64::min);
        let cut = |f: u32| {
            triangles(self.g, &self.g.faces()[f as usize]).iter().filter_map(move |triangle| {
                let p = triangle.map(|i| wide(self.g.positions()[i as usize]));
                let normal: DVec3 = triangle.iter().map(|i| wide(self.g.normals()[*i as usize])).sum();
                let mut ends = [(0, 1), (1, 2), (2, 0)].into_iter().map(|(a, b)| (p[a], p[b])).filter(|(a, b)| (height(*a) > level) != (height(*b) > level)).map(|(a, b)| a.lerp(b, (level - height(a)) / (height(b) - height(a))));
                let [a, b] = [ends.next()?, ends.next()?];
                let outward = (normal - round.axis * normal.dot(round.axis)).normalize_or_zero().dot(away(a + b - round.point).normalize_or_zero()) > 0.1;
                (outward && away(a).length().max(away(b).length()) < radius - 1e-4).then_some([a, b, b])
            })
        };
        // A boss can have steps and chamfers, so every edge leads on. What is this close to the axis at that height is in the hole.
        let near = |f: u32| self.points(f).any(|(p, _)| away(p).length() < radius);
        let inner = self.spread(closing.iter().copied().collect(), |f, _| !bore.contains(&f) && near(f));
        let mut standing: BTreeSet<u32> = inner.into_iter().filter(|f| cut(*f).next().is_some()).collect();
        // One thing at a time. It takes up less than half a turn if it is beside the axis. A round boss can have slits.
        let mut thing: BTreeSet<u32> = standing.iter().copied().filter(|f| self.round(*f).is_some_and(|r| !r.inside && r.kind != "sphere" && r.coaxial(round))).collect();
        while let Some(&any) = standing.first() {
            let whole = self.spread(if thing.is_empty() { BTreeSet::from([any]) } else { thing }, |f, _| standing.contains(&f));
            if self.covered(round, whole.iter().flat_map(|f| cut(*f))) > 180. {
                return true;
            }
            standing.retain(|f| !whole.contains(f));
            thing = BTreeSet::new();
        }
        false
    }

    /// Degrees around the axis that these triangles cover.
    fn covered(&self, round: &Round, triangles: impl Iterator<Item = [DVec3; 3]>) -> f64 {
        let first = round.axis.any_orthonormal_vector();
        let second = round.axis.cross(first);
        let angle = |p: DVec3| (p - round.point).dot(second).atan2((p - round.point).dot(first)).to_degrees();
        let mut seen = [false; 360];
        for triangle in triangles {
            let [a, b, c] = triangle.map(angle);
            let turned = |v: f64| (v - a + 540.).rem_euclid(360.) - 180.;
            let (from, to) = (turned(b).min(turned(c)).min(0.), turned(b).max(turned(c)).max(0.));
            // A little less than it is. Otherwise two slits would close.
            for degree in (a + from + 0.01).floor() as i32..=(a + to - 0.01).floor() as i32 {
                seen[degree.rem_euclid(360) as usize] = true;
            }
        }
        seen.iter().filter(|s| **s).count() as f64
    }

    fn middle(&self, faces: &[u32]) -> DVec3 {
        let (low, high) = faces.iter().flat_map(|f| self.points(*f)).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), (p, _)| (l.min(p), h.max(p)));
        if low.x <= high.x { (low + high) / 2. } else { DVec3::ZERO }
    }

    fn unknown(&self, faces: Vec<u32>, why: &'static str) -> Feature {
        Feature { name: "unknown", why, sizes: vec![], basis: Basis::Exact, at: self.middle(&faces), faces, axis: None }
    }
}

/// Puts everything that is connected into one group. Returns the group of each.
pub fn connected(count: usize, pairs: impl IntoIterator<Item = (usize, usize)>) -> Vec<usize> {
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    let mut of: Vec<usize> = (0..count).collect();
    for (a, b) in pairs {
        let (a, b) = (root(&mut of, a), root(&mut of, b));
        of[a.max(b)] = a.min(b);
    }
    (0..count).map(|i| root(&mut of, i)).collect()
}

/// Of every unique body.
pub fn of(model: &Model) -> Vec<Vec<Feature>> {
    let bodies = &model.geometry;
    if model.structure.mesh {
        return vec![vec![]; bodies.len()];
    }
    let next = AtomicUsize::new(0);
    let work = || std::iter::from_fn(|| Some(next.fetch_add(1, Ordering::Relaxed)).filter(|i| *i < bodies.len())).map(|i| (i, bodies[i].as_ref().map_or(vec![], find))).collect::<Vec<_>>();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(bodies.len());
    let mut all: Vec<_> = std::thread::scope(|scope| {
        let others: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        others.into_iter().flat_map(|t| t.join().expect("no panic")).collect()
    });
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, found)| found).collect()
}

/// All holes, fillets, chamfers and pockets of a body, and the curved faces that are none of them.
pub fn find(g: &Geometry) -> Vec<Feature> {
    let joints = joints(g);
    let around = g.faces().iter().map(|face| {
        let edges: BTreeSet<u32> = edges_of(g, face).iter().copied().filter(|e| joints[*e as usize].is_some()).collect();
        edges.into_iter().collect()
    });
    let body = Body { g, around: around.collect(), joints };
    let count = g.faces().len();

    // The pieces of a cylinder become one.
    let single: Vec<Option<Round>> = (0..count as u32).map(|f| body.round(f)).collect();
    let pairs = body.joints.iter().flatten().filter(|j| j.bend == Bend::Tangent).map(|j| (j.faces[0] as usize, j.faces[1] as usize));
    let pairs = pairs.filter(|(a, b)| matches!((&single[*a], &single[*b]), (Some(a), Some(b)) if a.same(b)));
    let group = connected(count, pairs);
    let mut rounds: Vec<Round> = Vec::new();
    let mut round_of: Vec<Option<usize>> = vec![None; count];
    for (f, round) in single.into_iter().enumerate() {
        let Some(round) = round else { continue };
        if let Some(i) = round_of[group[f]] {
            let whole = &mut rounds[i];
            whole.faces.push(f as u32);
            whole.fitted |= round.fitted;
            if round.low < whole.low {
                (whole.low, whole.ends[0]) = (round.low, round.ends[0]);
            }
            if round.high > whole.high {
                (whole.high, whole.ends[1]) = (round.high, round.ends[1]);
            }
            round_of[f] = Some(i);
        } else {
            round_of[f] = Some(rounds.len());
            rounds.push(round);
        }
    }
    rounds.iter_mut().for_each(|r| r.turn = body.turn(r));

    let mut out = Vec::new();
    let mut named = vec![false; count];
    let mut add = |feature: Feature, named: &mut Vec<bool>| {
        feature.faces.iter().for_each(|f| named[*f as usize] = true);
        out.push(feature);
    };
    let holes = holes(&body, &rounds, &round_of);
    let mut bored = vec![false; count];
    for hole in holes {
        hole.faces.iter().for_each(|f| bored[*f as usize] = true);
        add(hole, &mut named);
    }
    for round in &rounds {
        if !round.faces.iter().any(|f| named[*f as usize]) {
            add(rounded(&body, &rounds, &round_of, round), &mut named);
        }
    }
    for f in (0..count as u32).filter(|f| body.kind(*f) == "plane" && !bored[*f as usize]) {
        if let Some(found) = chamfer(&body, f).or_else(|| pocket(&body, &rounds, &round_of, &bored, f)) {
            add(found, &mut named);
        }
    }
    let freeform: Vec<u32> = (0..count as u32).filter(|f| body.kind(*f) == "freeform" && !named[*f as usize]).collect();
    if !freeform.is_empty() {
        add(body.unknown(freeform, "freeform faces, and no rule is for them"), &mut named);
    }
    out.iter_mut().for_each(|f| f.at += g.origin());
    out
}

/// Cylinders and cones with the material around them that share an axis and touch, or have a flat ring in between.
fn holes(body: &Body, rounds: &[Round], round_of: &[Option<usize>]) -> Vec<Feature> {
    let bore = |i: usize| rounds[i].inside && rounds[i].full() && matches!(rounds[i].kind, "cylinder" | "cone");
    let bore_of = |f: u32| round_of[f as usize].filter(|i| bore(*i));
    let across = |plane: u32, axis: DVec3| body.kind(plane) == "plane" && body.normal(plane).cross(axis).length() < 1e-4;
    let mut pairs = Vec::new();
    for joint in body.joints.iter().flatten() {
        if let [Some(a), Some(b)] = joint.faces.map(bore_of) && a != b && rounds[a].coaxial(&rounds[b]) {
            pairs.push((a, b));
        }
    }
    let mut rings: Vec<(u32, usize)> = Vec::new();
    for f in (0..round_of.len() as u32).filter(|f| body.kind(*f) == "plane") {
        let touching = |bend: Bend| body.beside(f).filter(move |b| b.2.bend == bend).filter_map(|b| bore_of(b.0)).collect::<BTreeSet<_>>();
        for (&a, &b) in touching(Bend::Concave).iter().flat_map(|a| touching(Bend::Convex).into_iter().map(move |b| (a, b))).collect::<Vec<_>>().iter().map(|(a, b)| (*a, b)) {
            if rounds[a].coaxial(&rounds[b]) && across(f, rounds[a].axis) {
                pairs.push((a, b));
                rings.push((f, a));
            }
        }
    }
    let group = connected(rounds.len(), pairs);
    let stacks: BTreeSet<usize> = (0..rounds.len()).filter(|i| bore(*i)).map(|i| group[i]).collect();
    let hole = |stack: usize| {
        let mut parts: Vec<&Round> = (0..rounds.len()).filter(|i| group[*i] == stack && bore(*i)).map(|i| &rounds[i]).collect();
        parts.sort_by(|a, b| (a.low + a.high).total_cmp(&(b.low + b.high)));
        let mut faces: Vec<u32> = parts.iter().flat_map(|r| &r.faces).copied().chain(rings.iter().filter(|r| group[r.1] == stack).map(|r| r.0)).collect();
        faces.sort_unstable();
        faces.dedup();
        let (point, axis) = (parts[0].point, parts[0].axis);
        let height = |p: DVec3| (p - point).dot(axis);
        let low = parts.iter().map(|r| r.low).fold(f64::INFINITY, f64::min);
        let high = parts.iter().map(|r| r.high).fold(f64::NEG_INFINITY, f64::max);

        // What is at the lower and at the upper end.
        #[derive(Clone, Copy, PartialEq)]
        enum End {
            Nothing,
            Open,
            Closed,
            Unclear,
        }
        let mut ends = [End::Nothing; 2];
        let (mut closing, mut flat) = (Vec::new(), true);
        for tip in parts.iter().filter(|r| r.is_tip()) {
            ends[usize::from(tip.ends[1] < tip.ends[0])] = End::Closed;
        }
        for (other, edge, joint) in faces.iter().flat_map(|f| body.beside(*f)).filter(|b| !faces.contains(&b.0)) {
            let (from, to) = body.line(edge).map(height).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
            let end = &mut ends[usize::from(from + to > low + high)];
            let beside = round_of[other as usize].map(|i| &rounds[i]);
            let found = match joint.bend {
                Bend::Convex => End::Open,
                Bend::Concave if across(other, axis) || beside.is_some_and(|r| r.inside && r.coaxial(parts[0])) => End::Closed,
                Bend::Tangent if beside.is_some_and(|r| r.inside && matches!(r.kind, "sphere" | "torus")) => End::Closed,
                Bend::Tangent if beside.is_some_and(|r| !r.inside && r.kind == "torus") => End::Open,
                _ => End::Unclear,
            };
            if found == End::Closed {
                closing.push(other);
            }
            flat &= to - from < 1e-3;
            // A hole that comes in from the side does not open the end.
            *end = match (*end, found) {
                (End::Nothing, new) => new,
                (End::Unclear, _) | (_, End::Unclear) => End::Unclear,
                (End::Closed, _) | (_, End::Closed) => End::Closed,
                _ => End::Open,
            };
        }
        let closed = ends.iter().filter(|e| **e == End::Closed).count();
        if ends.iter().any(|e| matches!(e, End::Nothing | End::Unclear)) || closed == 2 {
            return body.unknown(faces, if closed == 2 { "round inside and closed at both ends" } else { "round inside, but its ends do not tell whether it goes through" });
        }
        // How far out the upper and the lower end are.
        let width = |up: bool| parts.iter().filter(|r| if up { r.high >= high - 1e-4 } else { r.low <= low + 1e-4 }).map(|r| r.ends[usize::from(up)]).fold(0., f64::max);
        // A mark, a ring or a groove in the floor leaves it a hole. A little under half, so that rounding does not decide about a boss of half the depth.
        let level = low + (high - low) * if ends[0] == End::Closed { 0.49 } else { 0.51 };
        let around_boss = closed == 1 && body.boss(&parts, level, &faces, &closing);
        faces.extend(closing.into_iter().filter(|f| body.kind(*f) == "plane"));
        faces.sort_unstable();
        faces.dedup();
        if around_boss {
            return body.unknown(faces, "round inside, around a boss");
        }

        let bores: Vec<&&Round> = parts.iter().filter(|r| r.kind == "cylinder").collect();
        let (start, end) = parts.iter().filter(|r| !r.is_tip()).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), r| (l.min(r.low), h.max(r.high)));
        let Some(main) = bores.iter().min_by(|a, b| a.radius.total_cmp(&b.radius)) else {
            return body.unknown(faces, "a cone inside, and no cylinder with it");
        };
        let mut sizes = vec![("diameter", 2. * main.radius), ("depth", end - start)];
        for other in bores.iter().filter(|r| r.radius > main.radius + 1e-4) {
            let narrower = |r: &&&&Round| r.radius < other.radius - 1e-4;
            let between = bores.iter().any(|r| narrower(&r) && r.high <= other.low + 1e-4) && bores.iter().any(|r| narrower(&r) && r.low >= other.high - 1e-4);
            let names = if between { ["groove_diameter", "groove_width"] } else { ["counterbore_diameter", "counterbore_depth"] };
            sizes.extend([(names[0], 2. * other.radius), (names[1], other.high - other.low)]);
        }
        for cone in parts.iter().filter(|r| r.kind == "cone") {
            if cone.is_tip() {
                sizes.push(("tip_angle_degrees", cone.angle()));
            } else if ends[usize::from(cone.ends[1] > cone.ends[0])] == End::Open {
                sizes.extend([("countersink_diameter", 2. * cone.wide()), ("countersink_angle_degrees", cone.angle())]);
            } else {
                return body.unknown(faces, "round inside, and wider further in");
            }
        }
        // From the open end. If both are, from the wider one.
        let from_top = if closed == 1 { ends[1] == End::Open } else { width(true) >= width(false) - 1e-4 };
        let fitted = parts.iter().any(|r| r.fitted);
        Feature {
            name: if closed == 0 { "through hole" } else { "blind hole" },
            why: if closed == 0 { "a full cylinder inside the material, open at both ends" } else { "a full cylinder inside the material, closed at one end" },
            sizes,
            basis: if !flat { Basis::Sampled } else if fitted { Basis::Fitted } else { Basis::Exact },
            faces,
            at: point + axis * if from_top { high } else { low },
            axis: Some(if from_top { -axis } else { axis }),
        }
    };
    stacks.into_iter().map(hole).collect()
}

/// A cylinder, cone, sphere or torus that is no hole.
fn rounded(body: &Body, rounds: &[Round], round_of: &[Option<usize>], round: &Round) -> Feature {
    let faces = round.faces.clone();
    let beside: Vec<_> = faces.iter().flat_map(|f| body.beside(*f)).filter(|b| !faces.contains(&b.0)).collect();
    // Pieces of one cylinder count once.
    let whole = |f: u32| round_of[f as usize].map_or(f, |i| rounds[i].faces[0]);
    let smooth = |along: bool| {
        let parallel = |e: u32| {
            let mut points = body.line(e);
            let first = points.next();
            first.zip(points.last()).is_some_and(|(a, b)| (b - a).normalize_or_zero().dot(round.axis).abs() > 0.9)
        };
        beside.iter().filter(|b| b.2.bend == Bend::Tangent && (!along || parallel(b.1))).map(|b| whole(b.0)).collect::<BTreeSet<u32>>().len()
    };
    let basis = if round.fitted { Basis::Fitted } else { Basis::Exact };
    let fillet = |radius: f64| Feature {
        name: "fillet",
        why: if round.inside { "runs smoothly into the faces on both sides, in an inner corner" } else { "runs smoothly into the faces on both sides, on an outer edge" },
        sizes: vec![("radius", radius)],
        basis,
        at: body.middle(&faces),
        faces: faces.clone(),
        axis: None,
    };
    let bent = || rounds.iter().any(|r| r.kind == "cylinder" && r.inside != round.inside && !r.full() && r.coaxial(round) && r.low < round.high && r.high > round.low);
    let why = match round.kind {
        "cylinder" if round.full() && round.inside => unreachable!("that is a hole, or it is unknown already"),
        "cylinder" if round.full() => "round on the outside: a boss, a pin, a shaft or the body itself",
        "cylinder" if round.turn >= 170. => "half round or more: the end of a slot, or a rounded end",
        "cylinder" if smooth(true) >= 2 && bent() => "inner and outer curve have the same axis: bent sheet metal, or two fillets",
        "cylinder" if smooth(true) >= 2 => return fillet(round.radius),
        "torus" if smooth(false) >= 2 => return fillet(round.radius2),
        "sphere" if smooth(false) >= 3 => return fillet(round.radius),
        "cone" if round.full() && !round.inside => match cone_chamfer(round, &beside) {
            Some((leg, angle)) => {
                return Feature { name: "chamfer", why: "a narrow cone at the edge of a round part", sizes: vec![("leg", leg), ("angle_degrees", angle)], ..fillet(0.) };
            }
            None => "a cone on the outside, too wide for a chamfer",
        },
        "cylinder" => "a part of a cylinder that does not run smoothly into the faces on both sides",
        "cone" => "a cone, and no rule fits",
        "sphere" => "a sphere, and no rule fits",
        _ => "a torus, and no rule fits",
    };
    body.unknown(faces, why)
}

/// The two faces next to a chamfer are much larger than it is.
const NARROW: f64 = 0.25;

/// Its size along the axis, and its angle to the axis.
fn cone_chamfer(round: &Round, beside: &[(u32, u32, Joint)]) -> Option<(f64, f64)> {
    let (height, across) = (round.high - round.low, round.wide() - round.narrow());
    let edges = beside.iter().filter(|b| b.2.bend == Bend::Convex && (10. ..80.).contains(&b.2.turn)).count();
    (edges >= 2 && edges == beside.len() && height.hypot(across) <= NARROW * round.wide()).then(|| (height, across.atan2(height).to_degrees()))
}

fn chamfer(body: &Body, f: u32) -> Option<Feature> {
    let normal = body.normal(f);
    // The two longest edges, which are straight and run side by side.
    let ends = |e: u32| {
        let Edge { start, end, .. } = body.g.edges()[e as usize];
        [DVec3::from(start) - body.g.origin(), DVec3::from(end) - body.g.origin()]
    };
    let mut lines: Vec<_> = body.beside(f).filter(|b| body.g.edges()[b.1 as usize].kind == 1 && b.2.bend == Bend::Convex && (10. ..80.).contains(&b.2.turn)).collect();
    lines.sort_by(|a, b| body.g.edges()[b.1 as usize].length.total_cmp(&body.g.edges()[a.1 as usize].length));
    let [first, second, ..] = lines[..] else { return None };
    let along = (ends(first.1)[1] - ends(first.1)[0]).normalize_or_zero();
    let other = (ends(second.1)[1] - ends(second.1)[0]).normalize_or_zero();
    if along.cross(other).length() > 1e-3 || first.0 == second.0 {
        return None;
    }
    let width = (ends(second.1)[0] - ends(first.1)[0]).cross(along).length();
    // How far a face goes on, square to the edge.
    let extent = |f: u32| {
        let square = if body.kind(f) == "plane" { body.normal(f).cross(along).normalize_or_zero() } else { normal.cross(along) };
        let (low, high) = body.points(f).map(|(p, _)| p.dot(square)).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        high - low
    };
    let length = body.g.edges()[second.1 as usize].length;
    let corner = 180. - first.2.turn - second.2.turn;
    if width < 1e-6 || length < width || corner < 30. || [first.0, second.0].into_iter().any(|f| width > NARROW * extent(f)) {
        return None;
    }
    let leg = |turn: f64| width * turn.to_radians().sin() / corner.to_radians().sin();
    let legs = [leg(second.2.turn), leg(first.2.turn)];
    let mut sizes = vec![("leg", legs[0].min(legs[1]))];
    if (legs[0] - legs[1]).abs() > 1e-3 {
        sizes.push(("leg", legs[0].max(legs[1])));
    }
    sizes.push(("angle_degrees", first.2.turn.min(second.2.turn)));
    Some(Feature {
        name: "chamfer",
        why: "a narrow flat face between two larger ones, sloping away from both",
        sizes,
        basis: if body.fitted(f) { Basis::Fitted } else { Basis::Exact },
        faces: vec![f],
        at: body.middle(&[f]),
        axis: None,
    })
}

/// `floor` is a flat face with walls all around it.
fn pocket(body: &Body, rounds: &[Round], round_of: &[Option<usize>], bored: &[bool], floor: u32) -> Option<Feature> {
    let normal = body.normal(floor);
    let round = |f: u32| round_of[f as usize].map(|i| &rounds[i]);
    let (mut walls, mut corners) = (BTreeSet::new(), BTreeSet::new());
    for (other, _, joint) in body.beside(floor) {
        match joint.bend {
            Bend::Concave => drop(walls.insert(other)),
            Bend::Tangent if round(other).is_some_and(|r| r.inside && !r.full()) => drop(corners.insert(other)),
            Bend::Convex if bored[other as usize] => {} // a hole in the floor
            _ => return None,
        }
    }
    if walls.len() + corners.len() < 2 {
        return None;
    }
    // Between two rounded edges there can be a piece of a ball, which touches the floor in one point only.
    let balls: Vec<u32> = corners.iter().flat_map(|c| body.beside(*c)).filter(|b| b.2.bend == Bend::Tangent && round(b.0).is_some_and(|r| r.inside && r.kind == "sphere")).map(|b| b.0).collect();
    corners.extend(balls);
    let beyond: Vec<u32> = corners.iter().flat_map(|c| body.beside(*c)).map(|b| b.0).filter(|f| *f != floor && !corners.contains(f)).collect();
    walls.extend(beyond);
    let height = |f: u32| body.points(f).map(|(p, _)| p.dot(normal)).fold(f64::NEG_INFINITY, f64::max);
    let ground = height(floor);
    // Walls stand up, and at the top there is an edge and no ceiling.
    let upright = walls.iter().all(|w| body.points(*w).all(|(_, n)| n.dot(normal).abs() < 0.5));
    let open = walls.iter().any(|w| body.beside(*w).any(|b| b.2.bend == Bend::Convex && b.0 != floor));
    let ceiling = walls.iter().flat_map(|w| body.beside(*w)).any(|b| b.2.bend != Bend::Convex && body.kind(b.0) == "plane" && body.normal(b.0).dot(normal) < -0.5);
    if !upright || !open || ceiling {
        return None;
    }
    let along = body.around[floor as usize].iter().map(|e| body.g.edges()[*e as usize]).filter(|e| e.kind == 1).max_by(|a, b| a.length.total_cmp(&b.length));
    let along = along.map_or(normal.any_orthonormal_vector(), |e| (DVec3::from(e.end) - DVec3::from(e.start)).normalize_or_zero());
    let ground_faces: Vec<u32> = corners.iter().copied().chain([floor]).collect();
    let extent = |d: DVec3| {
        let (low, high) = ground_faces.iter().flat_map(|f| body.points(*f)).map(|(p, _)| p.dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        high - low
    };
    // Only the outline tells the depth, and not an island. It has the point that is farthest out.
    let edges = &body.around[floor as usize];
    let mut corner = HashMap::new();
    let ends = edges.iter().enumerate().flat_map(|(i, e)| {
        let Edge { first_point, point_count, .. } = body.g.edges()[*e as usize];
        [first_point, first_point + point_count - 1].map(|p| (i, body.g.edge_points()[p as usize].map(f32::to_bits)))
    });
    let pairs: Vec<_> = ends.map(|(i, p)| (i, *corner.entry(p).or_insert(i))).collect();
    let line = connected(edges.len(), pairs);
    let out = |i: &usize| body.line(edges[*i]).map(|p| p.dot(along)).fold(f64::NEG_INFINITY, f64::max);
    let farthest = (0..edges.len()).max_by(|a, b| out(a).total_cmp(&out(b)))?;
    let outline: BTreeSet<u32> = body.beside(floor).zip(&line).filter(|(_, l)| **l == line[farthest]).map(|(b, _)| b.0).collect();
    let outline = body.spread(outline, |f, _| walls.contains(&f) || corners.contains(&f));
    let heights: Vec<f64> = walls.iter().filter(|w| outline.contains(w)).map(|w| height(*w) - ground).collect();
    let (least, most) = heights.iter().fold((f64::INFINITY, 0.), |(l, h): (f64, f64), v| (l.min(*v), h.max(*v)));
    let mut sizes = vec![("length", extent(along)), ("width", extent(normal.cross(along))), ("depth", least)];
    if most - least > 1e-3 {
        sizes.push(("depth", most));
    }
    let mut faces: Vec<u32> = walls.iter().copied().chain(ground_faces).collect();
    faces.sort_unstable();
    Some(Feature {
        name: "pocket",
        why: "a flat floor with walls all around, open above",
        sizes,
        // The corners of round walls are only as good as the triangles.
        basis: if faces.iter().all(|f| body.kind(*f) == "plane") { Basis::Exact } else { Basis::Sampled },
        at: body.middle(&[floor]),
        faces,
        axis: Some(-normal),
    })
}
