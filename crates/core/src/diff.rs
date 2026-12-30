//! What changed between two files. Bodies are matched by name, shape and place, and faces by what they look like, because
//! their numbers can all move when a part is edited.

use crate::features::{Feature, connected, triangles, wide};
use crate::inspect::{self, Matter};
use crate::mass::Mass;
use crate::measure::{Basis, scale};
use crate::model::{EDGE_KINDS, Edge, FACE_APPROXIMATE, FACE_FAILED, FACE_KINDS, FACE_REVERSED, FACE_ROUGH_AREA, Face, Geometry, Id, Instance, Model};
use crate::render::Scene;
use crate::reply::{cut, ranges, rounded, short};
use crate::stl::{self, room};
use glam::{DAffine3, DVec3, dvec3};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::PI;
use std::hash::BuildHasher;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
    /// The area is not exact. Then that of the triangles counts too.
    rough: bool,
    triangles: f64,
    /// Whether the material is around it, as in a hole. Only of a round face, and only if the body has an inside.
    inside: Option<bool>,
    /// The middle of a curved face, and three places along each of its edges.
    middle: Option<Near>,
    edges: Vec<Near>,
}

/// A point that was worked out from triangles or their sides, and how far away the real one can be.
#[derive(Clone, Copy)]
struct Near(DVec3, f64);

impl Near {
    fn meets(self, other: Self, slack: f64) -> bool {
        self.0.distance(other.0) <= self.1 + other.1 + slack
    }
}

/// The area of the triangles, and the middle of a curved face.
fn middle(g: &Geometry, f: &Face) -> (f64, Option<Near>) {
    let (mut area, mut sum, mut off) = (0., DVec3::ZERO, 0.);
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for t in triangles(g, f) {
        let ([a, b, c], [m, n, o]) = (t.map(|i| wide(g.positions()[i as usize])), t.map(|i| wide(g.normals()[i as usize])));
        let size = (b - a).cross(c - a).length() / 2.;
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        let bend = m.distance(n).max(n.distance(o)).max(o.distance(m));
        area += size;
        sum += (a + b + c) * size / 3.;
        // An arc is an eighth of its length times its bend away from the straight line. Twice that, to be sure.
        off += size * longest * bend / 4.;
        (low, high) = (low.min(a).min(b).min(c), high.max(a).max(b).max(c));
    }
    // What the triangles lack in area can all be on one side, and coarse ones can have too much on the other.
    let lacking = 3. * (f.area / area - 1.).abs() * low.distance(high);
    (area, (area > 0. && FACE_KINDS[f.kind as usize] != "plane").then(|| Near(g.origin() + sum / area, off / area + lacking)))
}

/// A quarter, a half and three quarters along an edge. The line through its points is shorter than the edge by some length.
/// If all of that is missing between two points, the edge can leave the line there by no more than this.
fn along(g: &Geometry, edge: &Edge) -> Vec<Near> {
    const PARTS: [f64; 3] = [0.25, 0.5, 0.75];
    if EDGE_KINDS[edge.kind as usize] == "line" {
        return PARTS.map(|part| Near(DVec3::from(edge.start).lerp(edge.end.into(), part), 0.)).into();
    }
    if edge.flags & FACE_APPROXIMATE != 0 {
        return vec![];
    }
    let points = &g.edge_points()[edge.first_point as usize..][..edge.point_count as usize];
    let pieces = || points.windows(2).map(|p| (wide(p[0]), wide(p[1])));
    let line: f64 = pieces().map(|(a, b)| a.distance(b)).sum();
    let missing = (edge.length - line).abs();
    let at = |part: f64| {
        let mut left = line * part;
        let (a, b) = pieces().find(|(a, b)| {
            left -= a.distance(*b);
            left <= 0.
        })?;
        let piece = a.distance(b);
        let place = if piece > 0. { b + (a - b) * (-left / piece) } else { b };
        Some(Near(g.origin() + place, (missing * (piece / 2. + missing)).sqrt() + missing))
    };
    PARTS.into_iter().filter_map(at).collect()
}

/// Whether the material is around a cylinder, cone, sphere or torus.
fn inside(g: &Geometry, f: &Face) -> Option<bool> {
    let kind = FACE_KINDS[f.kind as usize];
    if matches!(kind, "freeform" | "plane") || f.index_count == 0 {
        return None;
    }
    let (origin, axis) = (DVec3::from(f.origin) - g.origin(), DVec3::from(f.axis));
    let out = |&i: &u32| {
        let from = wide(g.positions()[i as usize]) - origin;
        let away = from - axis * from.dot(axis);
        wide(g.normals()[i as usize]).dot(match kind {
            "sphere" => from,
            "torus" => from - away.normalize_or_zero() * f.radius,
            _ => away,
        })
    };
    Some(triangles(g, f).as_flattened().iter().map(out).sum::<f64>() < 0.)
}

struct Shape {
    /// The smallest area first.
    looks: Vec<Look>,
    /// Faces differ by less than this if they are the same.
    slack: f64,
    /// With its error, if it is known.
    volume: Option<(f64, f64)>,
}

impl Shape {
    fn of(g: &Geometry, mass: &Mass) -> Self {
        // A surface without an inside can face either way.
        let mut uses = vec![0; g.edges().len()];
        g.face_edges().iter().for_each(|&e| uses[e as usize] += 1);
        let solid = uses.iter().all(|n| *n == 2);
        let look = |(face, f): (u32, &Face)| {
            let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            let mut reach = |p: DVec3| (low, high) = (low.min(p), high.max(p));
            let edges = || g.face_edges()[f.first_edge as usize..][..f.edge_count as usize].iter().map(|&e| &g.edges()[e as usize]);
            if f.edge_count > 0 {
                for edge in edges() {
                    let center = (EDGE_KINDS[edge.kind as usize] == "circle").then_some(edge.center);
                    [edge.start, edge.end].into_iter().chain(center).for_each(|p| reach(p.into()));
                }
            } else if FACE_KINDS[f.kind as usize] != "freeform" {
                reach(f.origin.into()); // a whole sphere or torus
            } else {
                [g.header.low, g.header.high].into_iter().for_each(|p| reach(p.into()));
            }
            let (triangles, middle) = middle(g, f);
            Look {
                face,
                kind: f.kind,
                failed: f.flags & FACE_FAILED != 0,
                low,
                high,
                sizes: [f.area, f.radius, f.radius2],
                rough: f.flags & FACE_ROUGH_AREA != 0,
                triangles,
                inside: inside(g, f).filter(|_| solid),
                middle,
                edges: edges().flat_map(|e| along(g, e)).collect(),
            }
        };
        let mut looks: Vec<Look> = (0..).zip(g.faces()).map(look).collect();
        looks.sort_by(|a, b| a.sizes[0].total_cmp(&b.sizes[0]));
        let size = DVec3::from(g.header.high).distance(DVec3::from(g.header.low));
        let slack = 1e-4 + 1e-6 * size;
        // As much as `check` allows for, and what it changes if all faces move by as much as they may.
        let error = |v: f64| v * if mass.basis == Basis::Exact { 1e-5 } else { 0.01 } + slack * looks.iter().map(|l| l.sizes[0]).sum::<f64>();
        let volume = mass.solid.as_ref().ok().map(|s| (s.volume, error(s.volume)));
        Self { looks, slack, volume }
    }

    /// The faces that only one of the two has. If not `strict`, a dent is equal to a bump.
    fn others(&self, new: &Self, strict: bool) -> [Vec<u32>; 2] {
        let slack = self.slack.max(new.slack);
        let mut taken = vec![false; new.looks.len()];
        let mut only = Vec::new();
        for look in &self.looks {
            // The areas are in order, so only a few come into question.
            let near = look.spare(look) + slack * slack;
            let first = new.looks.partition_point(|l| l.sizes[0] < look.sizes[0] - near);
            // A body without triangles has no box: it is infinite, and that is only equal to itself.
            let near_box = |a: DVec3, b: DVec3| a == b || a.abs_diff_eq(b, slack);
            let same = |l: &Look| {
                let radii = (l.sizes[1] - look.sizes[1]).abs().max((l.sizes[2] - look.sizes[2]).abs());
                (l.kind, l.failed) == (look.kind, look.failed) && radii < slack && look.same_area(l, slack * slack) && near_box(l.low, look.low) && near_box(l.high, look.high) && (!strict || l.curves_like(look, slack))
            };
            let candidates = new.looks[first..].iter().take_while(|l| l.sizes[0] <= look.sizes[0] + near);
            match (first..).zip(candidates).find(|(i, l)| !taken[*i] && same(l)) {
                Some((i, _)) => taken[i] = true,
                None => only.push(look.face),
            }
        }
        [only, new.looks.iter().zip(taken).filter(|(_, taken)| !taken).map(|(l, _)| l.face).collect()]
    }

    fn same_volume(&self, new: &Self) -> bool {
        self.volume.zip(new.volume).is_none_or(|((a, x), (b, y))| (a - b).abs() <= x + y)
    }
}

impl Look {
    /// How far the areas of two faces that are the same can be apart. As in `check`, up to 3 % if they are rough.
    fn spare(&self, other: &Self) -> f64 {
        self.sizes[0] * if self.rough && other.rough { 0.03 } else { 1e-5 }
    }

    fn same_area(&self, other: &Self, slack: f64) -> bool {
        let near = |[a, b]: [f64; 2]| (a - b).abs() <= 1e-5 * a + slack;
        let areas = [self.sizes[0], other.sizes[0]];
        near(areas) || (areas[0] - areas[1]).abs() <= self.spare(other) && near([self.triangles, other.triangles])
    }

    /// What cannot be told of one of them is no difference.
    fn curves_like(&self, other: &Self, slack: f64) -> bool {
        // Most often in the same order, so each one looks at its own place first.
        let found = |of: &[Near], all: &[Near]| of.iter().enumerate().all(|(i, a)| all[i..].iter().chain(&all[..i]).any(|b| a.meets(*b, slack)));
        self.inside.zip(other.inside).is_none_or(|(a, b)| a == b)
            && self.middle.zip(other.middle).is_none_or(|(a, b)| a.meets(b, slack))
            && (self.edges.len() != other.edges.len() || found(&self.edges, &other.edges) && found(&other.edges, &self.edges))
    }
}

/// The triangles of an STL file, to find those near a point.
struct Mesh<'a> {
    g: &'a Geometry,
    /// How far the surface that was exported can be from each triangle.
    off: Vec<f64>,
    /// Triangles that are near each other follow each other. Box `i` is around boxes `2i + 1` and `2i + 2`, which have half of
    /// its triangles each. With the largest `off` in it.
    order: Vec<u32>,
    boxes: Vec<([DVec3; 2], f64)>,
    /// How much volume the triangles can cut off where the surface bulges out, and add where it bulges in.
    lacks: [f64; 2],
}

impl<'a> Mesh<'a> {
    /// Triangles in the last boxes.
    const FEW: usize = 8;

    /// If `curves`, the triangles only stand for a curved surface that they came from. Else they are what is compared.
    fn of(g: &'a Geometry, slack: f64, curves: bool) -> Result<Self, &'static str> {
        let count = g.triangles();
        let mut mesh = Self { g, off: vec![0.; count], order: (0..count as u32).collect(), boxes: Vec::new(), lacks: [0.; 2] };
        if curves {
            mesh.allow(slack)?;
        }
        mesh.arrange(0, 0..count);
        Ok(mesh)
    }

    fn allow(&mut self, slack: f64) -> Result<(), &'static str> {
        /// Less than this is a curve in small steps, and more is a real edge. As `stl::SHARP`.
        const SMOOTH: f64 = 30.;
        /// From here on, a side can belong to the rim of something.
        const RIM: f64 = 10.;
        // How far an arc is from its chord, for the bend from one chord to the next.
        let rise = |length: f64, bend: f64| length * bend / 8.;
        let (g, count) = (self.g, self.off.len());
        let points = stl::corners(g)?;
        let (corners, different) = stl::points(&points)?;
        let mut places: Vec<DVec3> = room(different)?;
        // They are numbered in the order in which they come.
        corners.iter().zip(&points).for_each(|(n, p)| if *n as usize == places.len() { places.push(wide(*p)) });
        drop(points);
        let mut sides: Vec<([u32; 2], u32)> = room(count * 3)?;
        for (t, [a, b, c]) in (0..).zip(corners.as_chunks::<3>().0) {
            sides.extend([[a, b], [b, c], [c, a]].map(|[p, q]| ([*p.min(q), *p.max(q)], t)));
        }
        sides.sort_unstable();
        let (mut edges, mut level, mut curved) = (Vec::new(), Vec::new(), Vec::new());
        for same in sides.chunk_by(|a, b| a.0 == b.0) {
            let [([p, q], t), (_, u)] = *same else { continue };
            let [m, n] = [t, u].map(|t| self.across(t));
            let bend = m.angle_between(n);
            if bend < SMOOTH.to_radians() {
                let [from, to] = [p, q].map(|p| places[p as usize]);
                let off = rise(m.length().min(n.length()) / from.distance(to), bend);
                [t, u].into_iter().for_each(|t| self.off[t as usize] += off);
                // Three halves of what an even row of steps lacks at this side, and an even net too.
                let beyond = self.corners(u).iter().sum::<DVec3>() - to - 2. * from;
                self.lacks[usize::from(beyond.dot(m) > 0.)] += off * m.length().min(n.length());
                if off < slack / 4. {
                    level.push((t as usize, u as usize));
                } else {
                    // On the same side, so this is how much further one reaches from it than the other.
                    curved.extend([(t, m.length() / n.length()), (u, n.length() / m.length())]);
                }
            }
            if bend >= RIM.to_radians() {
                edges.extend([(p, q), (q, p)]);
            }
        }
        drop(sides);
        // Around a point, triangles can be so uneven that some seem to lie flat. The one that is furthest off counts for all.
        let mut around = vec![0_f64; places.len()];
        corners.iter().enumerate().for_each(|(i, p)| around[*p as usize] = around[*p as usize].max(self.off[i / 3]));
        // A round edge, such as the rim of a shallow dent, can be all that is curved there.
        edges.sort_unstable();
        for same in edges.chunk_by(|a, b| a.0 == b.0).filter(|same| same.len() <= 8) {
            for (i, (p, q)) in same.iter().enumerate() {
                for (_, r) in &same[..i] {
                    let [to, from] = [places[*q as usize] - places[*p as usize], places[*p as usize] - places[*r as usize]];
                    let bend = to.angle_between(from);
                    if bend < SMOOTH.to_radians() {
                        around[*p as usize] = around[*p as usize].max(rise(to.length().max(from.length()), bend));
                    }
                }
            }
        }
        // A flat piece that reaches much further than all that it bends into is a flat face, and not one step of a curve.
        let piece = connected(count, level);
        let mut reach = vec![f64::INFINITY; count];
        curved.into_iter().for_each(|(t, further)| reach[piece[t as usize]] = reach[piece[t as usize]].min(further));
        let mut size = vec![0; count];
        piece.iter().for_each(|p| size[*p] += 1);
        // On 19 shapes, each exported in five ways, the real distance was up to twice as much.
        for (t, corners) in corners.as_chunks::<3>().0.iter().enumerate() {
            let flat = reach[piece[t]] > 2.5 && size[piece[t]] > 1;
            self.off[t] = if flat { 0. } else { 3. * corners.map(|p| around[p as usize]).into_iter().fold(0., f64::max) };
        }
        Ok(())
    }

    fn corners(&self, t: u32) -> [DVec3; 3] {
        self.g.indices().as_chunks::<3>().0[t as usize].map(|i| wide(self.g.positions()[i as usize]))
    }

    /// Out of the material, and twice as long as its area.
    fn across(&self, t: u32) -> DVec3 {
        let [a, b, c] = self.corners(t);
        (b - a).cross(c - a)
    }

    /// Three times the middle of a triangle, and how large it is. Large ones have to be apart from small ones, or the box
    /// around a small one reaches as far as they do.
    fn place(&self, t: u32) -> [f64; 4] {
        let [a, b, c] = self.corners(t);
        let middle = a + b + c;
        [middle.x, middle.y, middle.z, 3. * (a.max(b).max(c) - a.min(b).min(c)).max_element()]
    }

    fn arrange(&mut self, at: usize, range: Range<usize>) {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (mut least, mut most, mut off) = ([f64::INFINITY; 4], [f64::NEG_INFINITY; 4], 0_f64);
        for &t in &self.order[range.clone()] {
            for p in self.corners(t) {
                (low, high) = (low.min(p), high.max(p));
            }
            off = off.max(self.off[t as usize]);
            let place = self.place(t);
            (least, most) = (std::array::from_fn(|i| least[i].min(place[i])), std::array::from_fn(|i| most[i].max(place[i])));
        }
        if self.boxes.len() <= at {
            self.boxes.resize(at + 1, ([DVec3::INFINITY, DVec3::NEG_INFINITY], 0.));
        }
        self.boxes[at] = ([low, high], off);
        if range.len() > Self::FEW {
            let widest = (0..4).max_by(|&i, &j| (most[i] - least[i]).total_cmp(&(most[j] - least[j]))).expect("four of them");
            let half = range.len() / 2;
            let mut order = std::mem::take(&mut self.order);
            order[range.clone()].select_nth_unstable_by(half, |a, b| self.place(*a)[widest].total_cmp(&self.place(*b)[widest]));
            self.order = order;
            self.arrange(2 * at + 1, range.start..range.start + half);
            self.arrange(2 * at + 2, range.start + half..range.end);
        }
    }

    /// How far a point is from the nearest triangle that is within `reach` of it, and faces the same way as `normal`.
    fn nearest(&self, point: DVec3, reach: f64, normal: Option<DVec3>) -> Option<f64> {
        let apart = |at: usize| {
            let ([low, high], off) = self.boxes[at];
            ((low - point).max(point - high).max(DVec3::ZERO).length(), off)
        };
        let mut best = None;
        let mut waiting = vec![(0, 0..self.order.len())];
        while let Some((at, range)) = waiting.pop() {
            let (far, off) = apart(at);
            if far > reach + off || best.is_some_and(|best| far >= best) {
                continue;
            }
            if range.len() > Self::FEW {
                let half = range.start + range.len() / 2;
                let mut parts = [(2 * at + 1, range.start..half), (2 * at + 2, half..range.end)];
                // The nearer one is looked at first.
                if apart(parts[0].0).0 < apart(parts[1].0).0 {
                    parts.reverse();
                }
                waiting.extend(parts);
                continue;
            }
            for &t in &self.order[range] {
                let far = away(point, self.corners(t));
                if far <= reach + self.off[t as usize] && best.is_none_or(|best| far < best) && normal.is_none_or(|n| faces_alike(n, self.across(t))) {
                    best = Some(far);
                }
            }
        }
        best
    }

    /// If all of it is on the other one, how far away it is at most. The corners are on the surface that was exported, but
    /// the middle of a triangle is beside it.
    fn lies_on(&self, other: &Self, slack: f64, turned: bool) -> Option<f64> {
        const PART: usize = 1000;
        let (next, good) = (AtomicUsize::new(0), AtomicBool::new(true));
        let far = |t: u32| {
            let (corners, across) = (self.corners(t), self.across(t));
            let longest = corners[0].distance(corners[1]).max(corners[1].distance(corners[2])).max(corners[2].distance(corners[0]));
            // One this narrow can face anywhere.
            let narrow = across.length() <= 4. * slack * longest;
            let middle = corners.iter().sum::<DVec3>() / 3.;
            let most = other.nearest(middle, slack + self.off[t as usize], (!narrow).then_some(if turned { -across } else { across }))?;
            corners.iter().try_fold(most, |most, p| Some(other.nearest(*p, slack, None)?.max(most)))
        };
        let work = || {
            let mut most = 0_f64;
            while let Some(part) = self.order.chunks(PART).nth(next.fetch_add(1, Ordering::Relaxed)).filter(|_| good.load(Ordering::Relaxed)) {
                match part.iter().try_fold(most, |most, t| Some(far(*t)?.max(most))) {
                    Some(further) => most = further,
                    None => good.store(false, Ordering::Relaxed),
                }
            }
            most
        };
        let most = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..std::thread::available_parallelism().map_or(1, |n| n.get())).map(|_| scope.spawn(work)).collect();
            threads.into_iter().map(|t| t.join().expect("no panic")).fold(0., f64::max)
        });
        good.into_inner().then_some(most)
    }
}

/// Not if one is turned around. At the rim of a round hole, the nearest triangle can be that of the wall.
fn faces_alike(a: DVec3, b: DVec3) -> bool {
    a.dot(b) > -0.9 * a.length() * b.length()
}

/// From a point to a triangle.
fn away(p: DVec3, corners: [DVec3; 3]) -> f64 {
    let [a, b, c] = corners;
    let across = (b - a).cross(c - a);
    let sides = [(a, b), (b, c), (c, a)];
    if across != DVec3::ZERO && sides.iter().all(|(from, to)| (*to - *from).cross(p - *from).dot(across) >= 0.) {
        return (p - a).dot(across).abs() / across.length();
    }
    let side = |(from, to): (DVec3, DVec3)| p.distance(from + (to - from) * ((p - from).dot(to - from) / (to - from).length_squared().max(f64::MIN_POSITIVE)).clamp(0., 1.));
    sides.map(side).into_iter().fold(f64::INFINITY, f64::min)
}

/// If two STL files are the same surface, how far apart they are at most, at the corners and middles of their triangles: 0 with
/// the same triangles, more with others that stand for it as well.
fn same_mesh(old: (&Geometry, &Mass), new: (&Geometry, &Mass)) -> Result<Option<f64>, &'static str> {
    let (volumes, [old, new]) = ([old.1, new.1].map(|m| m.solid.as_ref().ok().map(|s| s.volume)), [old.0, new.0]);
    let hasher = std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default();
    let hash = |g: &Geometry| {
        let one = |t: &[u32; 3]| {
            let mut corners = t.map(|i| g.positions()[i as usize].map(f32::to_bits));
            let lowest = (0..3).min_by_key(|i| corners[*i]).expect("three corners");
            corners.rotate_left(lowest);
            hasher.hash_one(corners)
        };
        g.indices().as_chunks::<3>().0.iter().fold(0, |all: u64, t| all.wrapping_add(one(t)))
    };
    if hash(old) == hash(new) {
        return Ok(Some(0.));
    }
    let [low, high] = [old.header.low, old.header.high].map(DVec3::from);
    let far = low.abs().max(high.abs()).max_element();
    // Many programs write six digits. Far from the origin, that would spoil the part itself.
    let slack = (1e-5 * far).min(1e-4 * low.distance(high)).max(3e-7 * far);
    // As many triangles in both come from the same settings. Then an edit is all that can have moved them, however little,
    // and allowing for curves would hide it.
    let curves = old.triangles() != new.triangles();
    let (old, new) = std::thread::scope(|scope| {
        let old = scope.spawn(|| Mesh::of(old, slack, curves));
        let new = Mesh::of(new, slack, curves);
        (old.join().expect("no panic"), new)
    });
    let (old, new) = (old?, new?);
    if let (true, [Some(a), Some(b)]) = (curves, volumes) {
        // The volume of the part itself is between these. Coarse triangles on a freeform surface can bend the wrong way, so
        // some of what they add counts as cut off, and the other way round.
        let range = |v: f64, mesh: &Mesh| {
            let [less, more] = mesh.lacks;
            [v - more - less / 4., v + less + more / 4.]
        };
        let ([a_low, a_high], [b_low, b_high]) = (range(a, &old), range(b, &new));
        let area = |mesh: &Mesh| mesh.order.iter().map(|t| mesh.across(*t).length() / 2.).sum::<f64>();
        let spare = slack * area(&old).max(area(&new));
        if a_low > b_high + spare || b_low > a_high + spare {
            return Ok(None);
        }
    }
    // All the wrong way round is still the same part.
    let most = [false, true].into_iter().find_map(|turned| Some(old.lies_on(&new, slack, turned)?.max(new.lies_on(&old, slack, turned)?)));
    // The numbers in the file are not better than this.
    Ok(most.map(|most| most.max(1e-7 * far)))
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
    let shapes = [old, new].map(|side| side.model.geometry.iter().zip(side.matter.masses).map(|(g, mass)| g.as_ref().filter(|_| !mesh).map(|g| Shape::of(g, mass))).collect::<Vec<_>>());

    // Bodies with the same faces have the same number, in both files. Also those that are alike but for dents and bumps.
    let mut others: HashMap<[usize; 2], [Vec<u32>; 2]> = HashMap::new();
    let mut kinds: HashMap<usize, Vec<usize>> = HashMap::new();
    for (b, shape) in shapes[1].iter().enumerate() {
        kinds.entry(shape.as_ref().map_or(0, |s| s.looks.len())).or_default().push(b);
    }
    let first = shapes[0].len();
    let (mut equal, mut alike) = (Vec::new(), Vec::new());
    for (a, shape) in shapes[0].iter().enumerate() {
        let Some(shape) = shape else { continue };
        for &b in kinds.get(&shape.looks.len()).into_iter().flatten() {
            let Some(other) = &shapes[1][b] else { continue };
            let apart = |i: usize| (shape.looks[i].sizes[0] - other.looks[i].sizes[0]).abs() > shape.looks[i].spare(&other.looks[i]) + shape.slack;
            // The smallest and the largest face tell most bodies apart.
            if !shape.looks.is_empty() && !apart(0) && !apart(shape.looks.len() - 1) && shape.others(other, false).iter().all(Vec::is_empty) {
                alike.push((a, first + b));
                if shape.same_volume(other) && shape.others(other, true).iter().all(Vec::is_empty) {
                    equal.push((a, first + b));
                }
            }
        }
    }
    let mut apart = 0.;
    if let (true, [Some(a)], [Some(b)]) = (mesh, &old.model.geometry[..], &new.model.geometry[..]) && let Some(most) = same_mesh((a, &old.matter.masses[0]), (b, &new.matter.masses[0]))? {
        equal.push((0, first));
        apart = most * new.scene.instances.first().map_or(1., |i| scale(&i.world));
    }
    let [class, alike] = [equal, alike].map(|pairs| connected(first + shapes[1].len(), pairs));

    // The bodies that fit best find each other first.
    let place = |side: &Side, b: usize| side.scene.instances[b].world.to_cols_array().map(|v| (v * 1e5).round() as i64);
    // The body of an STL file has the name of the file.
    let name = |side: &Side, b: usize| if mesh { String::new() } else { side.model.structure.nodes[side.scene.instances[b].node].name.clone() };
    let of = |class: &[usize], s: usize, side: &Side, b: usize| class[s * first + side.scene.instances[b].body];
    let shape = |s: usize, side: &Side, b: usize| of(&class, s, side, b);
    let mut left = [old, new].map(|side| (0..side.scene.instances.len()).collect::<Vec<_>>());
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    let (same, roughly) = (Some(&class), Some(&alike));
    for (by_name, by_shape, by_place) in [
        (true, same, true), (false, same, true), (true, same, false), (true, roughly, true), (false, roughly, true), (true, roughly, false),
        (true, None, true), (true, None, false), (false, same, false), (false, roughly, false), (false, None, true),
    ] {
        let key = |s: usize, side: &Side, b: usize| (by_name.then(|| name(side, b)), by_shape.map(|class| of(class, s, side, b)), by_place.then(|| place(side, b)));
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
                let [only_old, only_new] = others.entry([from.body, to.body]).or_insert_with(|| x.others(y, true));
                out["same_faces"] = (x.looks.len() - only_old.len()).into();
                only_old.sort_unstable();
                only_new.sort_unstable();
                let sides = [(old, from, x, &*only_old), (new, to, y, &*only_new)];
                let slack = x.slack.max(y.slack) * scale(&to.world);
                // Not those of features that are named already.
                let faces = |placed: bool, named: [&BTreeSet<u32>; 2]| {
                    Moves::of([0, 1].map(|s| {
                        let (side, i, shape, only) = sides[s];
                        let looks: Vec<&Look> = shape.looks.iter().filter(|l| only.binary_search(&l.face).is_ok() && !named[s].contains(&l.face)).collect();
                        side.model.geometry[i.body].as_ref().map_or(vec![], |g| Frame::of(i.world, placed).faces(g, &looks, slack))
                    }), slack)
                };
                // A feature with the same faces as before is the same, also if its triangles are others and make it a little longer.
                let kept = |f: &Feature, changed: &[u32]| f.faces.iter().all(|i| changed.binary_search(i).is_err());
                let count = |(side, i, _, changed): (&Side, &Instance, &Shape, &Vec<u32>)| {
                    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
                    side.matter.features[i.body].iter().filter(|f| kept(f, changed)).for_each(|f| *count.entry(f.name).or_default() += 1);
                    count
                };
                let [before, after] = sides.map(count);
                let features = |placed: bool| Moves::of(sides.map(|(side, i, _, changed)| Frame::of(i.world, placed).features(&side.matter.features[i.body], slack, |f| !(kept(f, changed) && before.get(f.name) == after.get(f.name)))), slack);
                // Perhaps only the part's origin is another one, and the assembly makes up for it.
                let none = BTreeSet::new();
                let stayed = |placed: bool| faces(placed, [&none; 2]).stayed + features(placed).stayed;
                let placed = only_old.len() == x.looks.len() && place(old, a) != place(new, b) && stayed(true) > stayed(false);
                let bodies = [a as u32, b as u32];
                let named = features(placed).tell_features(sides.map(|(side, i, ..)| &side.matter.features[i.body][..]), bodies, &mut out);
                let others = faces(placed, named.each_ref());
                let list = others.tell_faces(bodies);
                // Only if nothing is missing, nothing else changed.
                let whole = sides.iter().all(|(side, i, ..)| side.model.geometry[i.body].as_ref().is_some_and(|g| g.failed_faces() == 0 && !g.mesh_based()));
                out["other_changed_faces"] = if list.is_null() && whole { "none".into() } else { list };
                out["faces_only_outline_changed"] = json!(Some(others.stayed).filter(|n| *n > 0));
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
    if !list.is_empty() {
        differences(facts(old, None), facts(new, None), &mut whole);
    }
    out["whole"] = whole;
    if apart > 0. {
        // Rounded up, to two digits.
        let digit = 10_f64.powf(apart.log10().floor() - 1.);
        out["note"] = format!("other triangles, the same surface to within {} {}", rounded((apart / digit).ceil() * digit, 9), new.model.structure.units()).into();
    }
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

/// How the place of something can change although nobody moved it.
#[derive(Clone, Copy, PartialEq)]
enum Held {
    /// A hole, a pocket or a cylinder: along its axis, when somebody mills the face that it ends in.
    ByAxis,
    /// A plane: anywhere within itself.
    ByPlane,
    /// A sphere, a cone or a ring: not at all.
    ByPoint,
    /// The middle of a fillet or a chamfer moves with whatever it runs into.
    Loosely,
    /// Whether two freeform faces are on the same surface is not known.
    Unknown,
}

/// A feature or a face of one of the two files, as large as it is there.
struct Spot {
    /// Of its body.
    index: usize,
    name: &'static str,
    sizes: Vec<(&'static str, f64)>,
    /// The sizes, and what else has to be the same if one of these became the other. In units of what they may differ by.
    key: Vec<f64>,
    /// Those with the same key have the same number, in both files.
    kind: usize,
    basis: Basis,
    held: Held,
    /// What is compared, and what an answer says. In mm.
    at: DVec3,
    shown: DVec3,
    axis: Option<DVec3>,
    /// How far the middle of a freeform face can shift if only a part of it changed.
    loose: f64,
}

impl Spot {
    /// What counts of the way to the other one.
    fn across(&self, other: &Self) -> DVec3 {
        let way = other.at - self.at;
        let along = self.axis.map_or(DVec3::ZERO, |axis| axis * way.dot(axis));
        match self.held {
            Held::ByAxis => way - along,
            Held::ByPlane => along,
            _ => way,
        }
    }

    /// As much as two axes may differ in `features`.
    fn turned(&self, other: &Self) -> bool {
        self.axis.zip(other.axis).is_some_and(|(a, b)| a.distance(b) >= 1e-4)
    }

    fn as_large(&self, other: &Self) -> bool {
        self.name == other.name && self.sizes.len() == other.sizes.len() && self.sizes.iter().zip(&other.sizes).all(|(a, b)| a.0 == b.0) && self.key.iter().zip(&other.key).take(self.sizes.len()).all(|(a, b)| (a - b).abs() <= 1.)
    }

    /// Something else can have become of it at the same place.
    fn can_become(&self, other: &Self) -> bool {
        // A through hole can become a blind one, and the outside of a pin the inside of a hole.
        self.name.split(' ').next_back() == other.name.split(' ').next_back() && !matches!(self.held, Held::ByPlane | Held::Loosely)
    }

    /// Where along this line it is does not change along its axis or in its plane, and little else is there.
    fn mark(&self) -> f64 {
        let along = self.axis.map_or(DVec3::ZERO, |axis| axis * self.at.dot(axis));
        let fixed = match self.held {
            Held::ByAxis => self.at - along,
            Held::ByPlane => along,
            _ => self.at,
        };
        fixed.dot(dvec3(0.53, 0.62, 0.58))
    }
}

/// How one body is placed, and in which coordinates it is compared: beside its own origin, or where the assembly puts it.
#[derive(Clone, Copy)]
struct Frame {
    world: DAffine3,
    compared: DAffine3,
    scale: f64,
}

impl Frame {
    fn of(world: DAffine3, placed: bool) -> Self {
        let scale = scale(&world);
        Self { world, compared: if placed { world } else { DAffine3::from_scale(DVec3::splat(scale)) }, scale }
    }

    fn turn(&self, axis: DVec3) -> DVec3 {
        self.compared.transform_vector3(axis).normalize_or_zero()
    }

    /// What no rule fits is not among them. An answer has three digits after the point, so sizes may differ by half of the last.
    fn features(&self, all: &[Feature], slack: f64, wanted: impl Fn(&Feature) -> bool) -> Vec<Spot> {
        let spot = |(index, f): (usize, &Feature)| {
            let sizes: Vec<_> = f.sizes.iter().map(|(name, v)| (*name, v * if name.ends_with("degrees") { 1. } else { self.scale })).collect();
            Spot {
                index,
                name: f.name,
                key: sizes.iter().map(|s| s.1 / slack.max(5e-4)).collect(),
                sizes,
                kind: 0,
                basis: f.basis,
                held: if f.axis.is_some() { Held::ByAxis } else { Held::Loosely },
                at: self.compared.transform_point3(f.at),
                shown: self.world.transform_point3(f.at),
                axis: f.axis.map(|a| self.turn(a)),
                loose: 0.,
            }
        };
        all.iter().enumerate().filter(|(_, f)| f.name != "unknown" && f.at.is_finite() && wanted(f)).map(spot).collect()
    }

    fn faces(&self, g: &Geometry, looks: &[&Look], slack: f64) -> Vec<Spot> {
        // The material is around an inner one, as in a hole.
        const NAMES: [[&str; 3]; 6] = [
            ["freeform"; 3], ["plane"; 3], ["cylinder", "outer cylinder", "inner cylinder"], ["cone", "outer cone", "inner cone"], ["sphere", "outer sphere", "inner sphere"], ["torus", "outer torus", "inner torus"],
        ];
        let spot = |look: &&Look| {
            let f = &g.faces()[look.face as usize];
            let (origin, axis, middle) = (DVec3::from(f.origin), DVec3::from(f.axis).normalize_or_zero(), outline_middle(g, f));
            // The other way round it is the same axis.
            let either = if axis.to_array().into_iter().find(|v| v.abs() > 1e-6).is_some_and(|v| v < 0.) { -axis } else { axis };
            let on_axis = origin + axis * (middle - origin).dot(axis);
            let (held, at, shown, axis, sizes) = match FACE_KINDS[f.kind as usize] {
                "plane" => (Held::ByPlane, middle, middle, Some(if f.flags & FACE_REVERSED != 0 { -axis } else { axis }), vec![]),
                "cylinder" => (Held::ByAxis, on_axis, on_axis, Some(either), vec![("radius", f.radius * self.scale)]),
                "cone" => {
                    // Away from its tip.
                    let (axis, slope) = if f.radius2 < 0. { (-axis, -f.radius2.tan()) } else { (axis, f.radius2.tan()) };
                    (Held::ByPoint, origin - axis * (f.radius / slope.max(1e-9)), on_axis, Some(axis), vec![("half_angle_degrees", f.radius2.abs().to_degrees())])
                }
                "sphere" => (Held::ByPoint, origin, origin, None, vec![("radius", f.radius * self.scale)]),
                "torus" => (Held::ByPoint, origin, origin, Some(either), vec![("ring_radius", f.radius * self.scale), ("tube_radius", f.radius2 * self.scale)]),
                _ => (Held::Unknown, middle, middle, None, vec![]),
            };
            let held = if look.failed { Held::Unknown } else { held };
            let axis = axis.map(|a| self.turn(a));
            let mut key: Vec<f64> = sizes.iter().map(|(name, v)| v / if name.ends_with("degrees") { 1e-3 } else { slack }).collect();
            if matches!(held, Held::ByPlane | Held::Unknown) {
                // A plane became another one if it looks the same way and is as large, as a freeform face did.
                key.extend(axis.unwrap_or_default().to_array().map(|v| v / 1e-4));
                key.push((f.area * self.scale * self.scale).max(f64::MIN_POSITIVE).ln() / 1e-5);
            }
            Spot {
                index: look.face as usize,
                name: NAMES[f.kind as usize][look.inside.map_or(0, |inside| 1 + usize::from(inside))],
                sizes,
                key,
                kind: 0,
                basis: if held == Held::Unknown { Basis::Sampled } else { Basis::of(f.flags) },
                held,
                at: self.compared.transform_point3(at),
                shown: self.world.transform_point3(shown),
                axis,
                loose: if held == Held::Unknown { 0.02 * f.area.abs().sqrt() * self.scale } else { 0. },
            }
        };
        looks.iter().map(spot).collect()
    }
}

/// Of the box around its edges. Without any it is the center, or for a freeform face the middle of the box around its triangles.
fn outline_middle(g: &Geometry, f: &Face) -> DVec3 {
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let mut reach = |p: DVec3| (low, high) = (low.min(p), high.max(p));
    for &e in &g.face_edges()[f.first_edge as usize..][..f.edge_count as usize] {
        let edge = &g.edges()[e as usize];
        if EDGE_KINDS[edge.kind as usize] == "circle" && edge.length > 1.999 * PI * edge.radius {
            let far = (DVec3::ONE - DVec3::from(edge.axis) * DVec3::from(edge.axis)).max(DVec3::ZERO).map(f64::sqrt) * edge.radius;
            [far, -far].into_iter().for_each(|far| reach(DVec3::from(edge.center) + far));
        } else {
            [edge.start, edge.end].into_iter().for_each(|p| reach(p.into()));
            if EDGE_KINDS[edge.kind as usize] != "line" {
                g.edge_points()[edge.first_point as usize..][..edge.point_count as usize].iter().for_each(|p| reach(g.origin() + wide(*p)));
            }
        }
    }
    if f.edge_count == 0 && FACE_KINDS[f.kind as usize] == "freeform" {
        triangles(g, f).as_flattened().iter().for_each(|i| reach(g.origin() + wide(g.positions()[*i as usize])));
    }
    if low.x <= high.x { (low + high) / 2. } else { f.origin.into() }
}

/// What became of the features or the faces of a body.
struct Moves {
    spots: [Vec<Spot>; 2],
    /// Those of the new one that are where they were. Of faces: that are on a surface which was there before.
    stayed: usize,
    /// Another size, at the same place.
    resized: Vec<(usize, usize)>,
    moved: Vec<(usize, usize)>,
    /// Those that only one of the two has, and whether it is known where.
    only: [Vec<(usize, bool)>; 2],
}

impl Moves {
    fn of(mut spots: [Vec<Spot>; 2], slack: f64) -> Self {
        for spots in &mut spots {
            // Every export has its own order, and the answer should not.
            spots.sort_by_cached_key(|s| (s.name, s.sizes.iter().map(|(name, v)| (*name, thousandths(*v))).collect::<Vec<_>>(), s.at.to_array().map(thousandths)));
        }
        number(&mut spots);

        // First whatever is still at its place, then what got another size there.
        let [old, new] = &spots;
        let mut left = [old, new].map(|side| vec![true; side.len()]);
        let marks = [old, new].map(|side| {
            let mut marks: Vec<(f64, usize)> = side.iter().map(Spot::mark).zip(0..).collect();
            marks.sort_by(|a, b| a.0.total_cmp(&b.0));
            marks
        });
        let near = |a: &Spot, side: usize| {
            let (at, reach) = (a.mark(), 2. * (slack + a.loose) + 1e-4 * a.at.length());
            let first = marks[side].partition_point(|m| m.0 < at - reach);
            marks[side][first..].iter().take_while(move |m| m.0 <= at + reach).map(|m| m.1)
        };
        let here = |a: &Spot, b: &Spot, exactly: bool| if exactly { b.at - a.at } else { a.across(b) }.abs().max_element() <= slack + a.loose && !a.turned(b);
        let same = |a: &Spot, b: &Spot, exactly: bool| a.held != Held::Unknown && b.held != Held::Unknown && a.as_large(b) && here(a, b, exactly);
        let (mut stayed, mut resized) = (0, Vec::new());
        for (alike, named, exactly) in [(true, true, true), (true, true, false), (false, true, true), (false, true, false), (false, false, true), (false, false, false)] {
            for (i, a) in old.iter().enumerate() {
                // Many planes can lie in one, and any of them will do below.
                if !left[0][i] || a.held == Held::ByPlane {
                    continue;
                }
                let fits = |b: &Spot| if alike { same(a, b, exactly) } else { a.can_become(b) && (!named || a.name == b.name) && here(a, b, exactly) };
                let Some(j) = near(a, 1).filter(|&j| left[1][j] && fits(&new[j])).min_by(|&j, &k| a.at.distance(new[j].at).total_cmp(&a.at.distance(new[k].at))) else { continue };
                (left[0][i], left[1][j]) = (false, false);
                if alike { stayed += 1 } else { resized.push((i, j)) }
            }
            if alike && !exactly {
                // A groove makes two faces of one, and both are on the surface that was there before.
                for (side, spots) in [old, new].into_iter().enumerate() {
                    let others = [new, old][side];
                    for (i, a) in spots.iter().enumerate().filter(|(_, a)| matches!(a.held, Held::ByPlane | Held::ByPoint) || a.name.ends_with("cylinder")) {
                        if left[side][i] && near(a, 1 - side).any(|j| same(a, &others[j], false)) {
                            left[side][i] = false;
                            stayed += side;
                        }
                    }
                }
            }
        }

        // The rest moved, came or went.
        let mut rest = [(old, &left[0]), (new, &left[1])].map(|(side, left)| {
            let mut rest: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            side.iter().zip(left).enumerate().filter(|(_, (_, left))| **left).for_each(|(i, (s, _))| rest.entry(s.kind).or_default().push(i));
            rest
        });
        let mut only = [Vec::new(), Vec::new()];
        let mut moved = Vec::new();
        let mut pair = |from: usize, to: usize, most: usize| {
            let [a, b] = &mut rest;
            let (Some(a), Some(b)) = (a.get_mut(&from), b.get_mut(&to)) else { return };
            let both = a.len().min(b.len());
            if both == 0 {
                return;
            }
            if old[a[0]].held == Held::Loosely {
                // Nobody knows which ones are left.
                for (side, only) in [a, b].into_iter().zip(&mut only) {
                    only.extend(side.drain(..).skip(both).map(|i| (i, false)));
                }
            } else if both <= most {
                let [from, to] = [(&*a, old), (&*b, new)].map(|(side, spots)| side.iter().map(|i| spots[*i].at).collect::<Vec<_>>());
                let pairs: Vec<_> = pairs(&from, &to).into_iter().map(|(i, j)| (a[i], b[j])).collect();
                let (from, to): (BTreeSet<usize>, BTreeSet<usize>) = pairs.iter().copied().unzip();
                a.retain(|i| !from.contains(i));
                b.retain(|j| !to.contains(j));
                moved.extend(pairs);
            }
        };
        let kinds: BTreeSet<usize> = old.iter().map(|s| s.kind).collect();
        kinds.into_iter().for_each(|kind| pair(kind, kind, usize::MAX));
        // Most of them got another size where they were, so the others of these two kinds did too, and moved.
        let mut became: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        resized.iter().map(|(i, j)| (&old[*i], &new[*j])).filter(|(a, b)| a.name == b.name && a.held != Held::Unknown).for_each(|(a, b)| *became.entry((a.kind, b.kind)).or_default() += 1);
        let mut became: Vec<_> = became.into_iter().collect();
        became.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        became.into_iter().for_each(|((from, to), count)| pair(from, to, count));
        moved.sort_unstable();
        for (only, rest) in only.iter_mut().zip(rest) {
            only.extend(rest.into_values().flatten().map(|i| (i, true)));
            only.sort_unstable();
        }
        Self { spots, stayed, resized, moved, only }
    }

    /// The features, and the faces of those whose places are listed.
    fn tell_features(mut self, features: [&[Feature]; 2], bodies: [u32; 2], out: &mut Value) -> [BTreeSet<u32>; 2] {
        // Of these, one sees both sizes at the same place.
        for (i, j) in std::mem::take(&mut self.resized) {
            self.only[0].push((i, true));
            self.only[1].push((j, true));
        }
        self.only.iter_mut().for_each(|only| only.sort_unstable());
        let [old, new] = &self.spots;
        let faces = |side: usize, spots: &[&Spot]| spots.iter().flat_map(|s| &features[side][s.index].faces).copied().collect::<Vec<u32>>();
        let mut named = [BTreeSet::new(), BTreeSet::new()];

        let moved = grouped(self.moved.iter().map(|(i, j)| (&old[*i], &new[*j]))).into_iter().map(|(from, to)| {
            let mut out = way(&from, &to, "feature");
            for (side, (name, spots)) in [("old", &from), ("new", &to)].into_iter().enumerate() {
                out[name] = ids(bodies[side], &faces(side, &spots[..inspect::places(spots.len())]));
                named[side].extend(faces(side, spots));
            }
            out
        });
        out["features_moved"] = few(moved);
        for (side, name) in ["features_only_in_old", "features_only_in_new"].into_iter().enumerate() {
            let mut groups: BTreeMap<usize, Vec<(&Spot, bool)>> = BTreeMap::new();
            self.only[side].iter().map(|(i, known)| (&self.spots[side][*i], *known)).for_each(|(s, known)| groups.entry(s.kind).or_default().push((s, known)));
            out[name] = few(groups.into_values().map(|group| {
                let (spots, known): (Vec<_>, Vec<_>) = group.into_iter().unzip();
                let mut out = alike(&spots, "feature");
                if known[0] {
                    (out["at"], out["more_at"]) = places(&spots);
                    out["faces"] = ids(bodies[side], &faces(side, &spots[..inspect::places(spots.len())]));
                    named[side].extend(faces(side, &spots));
                }
                out
            }));
        }
        named
    }

    fn tell_faces(&self, bodies: [u32; 2]) -> Value {
        let [old, new] = &self.spots;
        let ids = |side: usize, spots: &[&Spot]| ids(bodies[side], &spots[..inspect::places(spots.len())].iter().map(|s| s.index as u32).collect::<Vec<_>>());
        let both = |pairs: &[(usize, usize)]| grouped(pairs.iter().map(|(i, j)| (&old[*i], &new[*j])));
        let moved = both(&self.moved).into_iter().map(|(from, to)| {
            let mut out = way(&from, &to, "face");
            (out["change"], out["old"], out["new"]) = ("moved".into(), ids(0, &from), ids(1, &to));
            out
        });
        let resized = both(&self.resized).into_iter().map(|(from, to)| {
            let mut out = became(alike(&from, "face"), alike(&to, "face"));
            (out["at"], out["more_at"]) = places(&to);
            (out["change"], out["old"], out["new"]) = ("changed".into(), ids(0, &from), ids(1, &to));
            out
        });
        let single = [("removed", "old"), ("added", "new")].into_iter().enumerate().flat_map(|(side, (change, name))| {
            // Planes that look elsewhere or are larger are no other kind here.
            let mut groups: BTreeMap<_, Vec<&Spot>> = BTreeMap::new();
            self.only[side].iter().map(|(i, _)| &self.spots[side][*i]).for_each(|s| groups.entry((s.name, s.sizes.iter().map(|v| thousandths(v.1)).collect::<Vec<_>>())).or_default().push(s));
            let ids = &ids;
            groups.into_values().map(move |spots| {
                let mut out = alike(&spots, "face");
                (out["at"], out["more_at"]) = places(&spots);
                (out["change"], out[name]) = (change.into(), ids(side, &spots));
                out
            })
        });
        few(moved.chain(resized).chain(single))
    }
}

/// Those with the same key get the same number. The order of the numbers is that of the keys.
fn number(spots: &mut [Vec<Spot>; 2]) {
    let mut all: Vec<(f64, &mut Spot)> = spots.iter_mut().flatten().map(|s| (s.key.iter().sum(), s)).collect();
    all.sort_by(|(x, a), (y, b)| (a.name, a.sizes.len()).cmp(&(b.name, b.sizes.len())).then(x.total_cmp(y)));
    // The first one of each, by the sum of its key: equal ones have nearly the same.
    let mut firsts: Vec<(f64, &'static str, Vec<f64>)> = Vec::new();
    for (sum, s) in all {
        let close = firsts.iter().enumerate().rev().take_while(|(_, first)| first.1 == s.name && sum - first.0 <= s.key.len() as f64);
        let known = close.filter(|(_, first)| first.2.len() == s.key.len() && first.2.iter().zip(&s.key).all(|(a, b)| (a - b).abs() <= 1.)).map(|(i, _)| i).next();
        s.kind = known.unwrap_or_else(|| {
            firsts.push((sum, s.name, s.key.clone()));
            firsts.len() - 1
        });
    }
}

/// Pairs of the same kinds that went equally far are one entry.
fn grouped<'a>(pairs: impl Iterator<Item = (&'a Spot, &'a Spot)>) -> Vec<(Vec<&'a Spot>, Vec<&'a Spot>)> {
    let sizes = |s: &Spot| s.sizes.iter().map(|v| thousandths(v.1)).collect::<Vec<_>>();
    let mut groups: BTreeMap<_, (Vec<&Spot>, Vec<&Spot>)> = BTreeMap::new();
    for (a, b) in pairs {
        let group = groups.entry((a.name, sizes(a), sizes(b), a.turned(b), thousandths(a.across(b).length()))).or_default();
        group.0.push(a);
        group.1.push(b);
    }
    groups.into_values().collect()
}

/// What they have in common. `what` they are is a feature or a face.
fn alike(spots: &[&Spot], what: &str) -> Value {
    let sizes: Vec<_> = spots[0].sizes.iter().map(|(name, v)| (*name, rounded(*v, 3))).collect();
    let mut out = json!({ what: spots[0].name, "count": spots.len() });
    inspect::sizes(&sizes, &mut out);
    if let Some(basis) = spots.iter().map(|s| s.basis).max().filter(|b| *b != Basis::Exact) {
        out["basis"] = basis.name().into();
    }
    out
}

/// Both values of what is another one now, the old one first.
fn became(mut out: Value, after: Value) -> Value {
    let names: BTreeSet<String> = [&out, &after].iter().flat_map(|e| e.as_object().expect("it is one").keys().cloned()).collect();
    for name in names.into_iter().filter(|name| name != "basis" && out.get(name) != after.get(name)).collect::<Vec<_>>() {
        out[&name] = json!([out[&name], after[&name]]);
    }
    if out.get("basis").is_none() && let Some(basis) = after.get("basis") {
        out["basis"] = basis.clone();
    }
    out
}

/// From where to where they went, and how far.
fn way(from: &[&Spot], to: &[&Spot], what: &str) -> Value {
    let (before, after) = (alike(from, what), alike(to, what));
    let mut out = if from[0].as_large(to[0]) { before } else { became(before, after) };
    (out["from"], out["more_at"]) = places(from);
    out["to"] = places(to).0;
    out["distance"] = rounded(from[0].across(to[0]).length(), 4).into();
    out["turned"] = json!(from[0].turned(to[0]).then_some(true));
    out
}

/// The first ones, and how many more there are.
fn places(spots: &[&Spot]) -> (Value, Value) {
    let shown = inspect::places(spots.len());
    (json!(spots.iter().take(shown).map(|s| s.shown.to_array().map(|v| rounded(v, 3))).collect::<Vec<_>>()), json!((spots.len() > shown).then(|| spots.len() - shown)))
}

/// In the order of their places, so that the first old one became the first new one.
fn ids(body: u32, faces: &[u32]) -> Value {
    ranges(&faces.iter().map(|f| Id::Face(body, *f)).collect::<Vec<_>>()).into()
}

fn thousandths(v: f64) -> i64 {
    (v * 1000.).round() as i64
}

/// The first entries, how many more there are, and how many features those stand for.
fn few(list: impl Iterator<Item = Value>) -> Value {
    const MOST: usize = 10;
    let mut list: Vec<Value> = list.collect();
    let more = list.split_off(list.len().min(MOST));
    if !more.is_empty() {
        list.push(json!({ "and_more": more.len(), "count": more.iter().filter_map(|e| e["count"].as_u64()).sum::<u64>() }));
    }
    if list.is_empty() { Value::Null } else { list.into() }
}

/// Which old place became which new one: with the least sum of the squares of all ways. So if all went the same way, each one
/// finds itself, also if another one is nearer.
fn pairs(old: &[DVec3], new: &[DVec3]) -> Vec<(usize, usize)> {
    // shortcut: the work grows with the third power, so many are paired in parts, along x, y and z. If some of them are gone
    // too, a few can get the wrong partner.
    const PART: usize = 50;
    let order = |places: &[DVec3]| {
        let low = places.iter().fold(DVec3::INFINITY, |low, p| low.min(*p));
        let mut order: Vec<usize> = (0..places.len()).collect();
        order.sort_by_cached_key(|i| (places[*i] - low).to_array().map(thousandths));
        order
    };
    let (from, to) = (order(old), order(new));
    let parts = old.len().max(new.len()).div_ceil(PART);
    let part = |of: &[usize], i: usize| of[of.len() * i / parts..of.len() * (i + 1) / parts].to_vec();
    (0..parts)
        .flat_map(|i| {
            let (a, b) = (part(&from, i), part(&to, i));
            let way = |i: usize, j: usize| old[a[i]].distance_squared(new[b[j]]);
            if a.len() <= b.len() {
                cheapest(a.len(), b.len(), way).into_iter().map(|(i, j)| (a[i], b[j])).collect::<Vec<_>>()
            } else {
                cheapest(b.len(), a.len(), |j, i| way(i, j)).into_iter().map(|(j, i)| (a[i], b[j])).collect()
            }
        })
        .collect()
}

/// Gives each row a column of its own, so that they cost the least together: the Hungarian method. No more rows than columns.
fn cheapest(rows: usize, columns: usize, cost: impl Fn(usize, usize) -> f64) -> Vec<(usize, usize)> {
    // Row and column 0 stand for "none yet".
    let (mut by_row, mut by_column) = (vec![0.; rows + 1], vec![0.; columns + 1]);
    let mut row_of = vec![0; columns + 1];
    for row in 1..=rows {
        row_of[0] = row;
        let (mut least, mut before, mut seen) = (vec![f64::INFINITY; columns + 1], vec![0; columns + 1], vec![false; columns + 1]);
        let mut at = 0;
        while row_of[at] != 0 {
            seen[at] = true;
            let r = row_of[at];
            for c in (1..=columns).filter(|c| !seen[*c]) {
                let more = cost(r - 1, c - 1) - by_row[r] - by_column[c];
                if more < least[c] {
                    (least[c], before[c]) = (more, at);
                }
            }
            let next = (1..=columns).filter(|c| !seen[*c]).min_by(|a, b| least[*a].total_cmp(&least[*b])).expect("no more rows than columns");
            let step = least[next];
            for c in 0..=columns {
                if seen[c] {
                    by_row[row_of[c]] += step;
                    by_column[c] -= step;
                } else {
                    least[c] -= step;
                }
            }
            at = next;
        }
        while at != 0 {
            row_of[at] = row_of[before[at]];
            at = before[at];
        }
    }
    (1..=columns).filter(|c| row_of[*c] != 0).map(|c| (row_of[c] - 1, c - 1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against every other way to pair 4 with 6, for places without any order.
    #[test]
    fn no_other_pairs_cost_less() {
        for seed in 0..200_u32 {
            let cost = |r: usize, c: usize| f64::from((seed * 7919 + r as u32 * 31 + c as u32 * 17 + 1).wrapping_mul(2_654_435_761) >> 20);
            let found = cheapest(4, 6, cost);
            let columns: BTreeSet<usize> = found.iter().map(|p| p.1).collect();
            assert_eq!((found.len(), columns.len(), found.iter().map(|p| p.0).collect::<BTreeSet<_>>().len()), (4, 4, 4));
            let all = (0..6_usize.pow(4)).map(|n| [n % 6, n / 6 % 6, n / 36 % 6, n / 216]).filter(|c| c.iter().collect::<BTreeSet<_>>().len() == 4);
            let least = all.map(|c| c.iter().enumerate().map(|(r, c)| cost(r, *c)).sum::<f64>()).fold(f64::INFINITY, f64::min);
            assert_eq!(found.iter().map(|(r, c)| cost(*r, *c)).sum::<f64>(), least);
        }
    }
}
