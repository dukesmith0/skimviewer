//! Reads STL files. They hold triangles and nothing else: no unit, no faces, no exact shapes.

use crate::model::{Edge, FACE_APPROXIMATE, FINE, Face, FileInfo, Geometry, Header, Model, Node, Part, Structure, aligned, counted};
use bytemuck::{Zeroable, bytes_of, cast_slice};
use glam::{DVec3, Vec3};
use serde::Serialize;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::io::Write;

/// The triangles as they are in the file.
#[derive(Debug, PartialEq)]
pub struct Mesh {
    /// Three for each triangle. All of them finite.
    pub corners: Vec<[f32; 3]>,
    pub text: bool,
    /// Triangles that are not in `corners`, because a number is missing, not a number or too large.
    pub unreadable: usize,
}

/// What is wrong with a mesh, and what belongs together.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Defects {
    pub pieces: usize,
    /// Sides that belong to one triangle only: the mesh has a hole there.
    pub open_edges: usize,
    /// Sides that belong to more than two triangles.
    pub crowded_edges: usize,
    /// Triangles with two equal corners. They cover nothing, and their sides do not count. One whose three corners are
    /// in a line covers nothing either, but it can hold its neighbors together.
    pub collapsed: usize,
    /// Sides whose two triangles do not agree on which way is out.
    pub turned_edges: usize,
    /// Pieces that face inward, inside the box of one that faces outward. Only if the mesh is closed and its triangles agree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hollows: Option<usize>,
    /// Pieces that face inward anywhere else, which must be a mistake.
    #[serde(skip)]
    pub inside_out: usize,
}

/// The ending of the files, without the dot.
pub const EXTENSION: &str = "stl";
pub const NO_ROOM: &str = "there is not enough memory for this file";
pub const NO_FACES: &str = "An STL file has triangles but no faces, so this is not supported. Use b1 for the whole body";
/// Room for 85 million triangles. The numbers of points and sides fit into 31 bits then.
pub const LARGEST: usize = 4 << 30;
/// Where two triangles meet at more than this angle, one sees an edge. The cosine of 30°.
const SHARP: f32 = 0.866;
/// More edges than this, on a mesh where they are everywhere, would only hide it.
const MANY_EDGES: usize = 20_000;
const HEAD: usize = 84;
const RECORD: usize = 50;

pub fn read(file: &[u8]) -> Result<Mesh, String> {
    if file.is_empty() {
        return Err("the file is empty".into());
    }
    if file.len() > LARGEST {
        return Err("the file is larger than 4 GB, which is too large to show".into());
    }
    let count = file.get(80..HEAD).map(|n| u32::from_le_bytes(n.try_into().expect("four bytes")) as usize);
    let size = count.map(|n| HEAD + n * RECORD); // fits, because usize has 64 bits
    // Many binary files start with "solid", so only the size can tell.
    if size != Some(file.len()) {
        let text = read_text(file);
        if !matches!(text, Ok(None)) {
            return text.map(|mesh| mesh.expect("not None"));
        }
    }
    let (Some(count), Some(size)) = (count, size) else {
        return Err("this is not an STL file: it is too short, and it has no triangles as text".into());
    };
    if size > file.len() {
        let there = (file.len() - HEAD) / RECORD;
        return Err(format!("the file is damaged or not an STL file: it should have {count} triangles, but it ends after {there}"));
    }
    if count == 0 {
        return Err("the file has no triangles".into());
    }
    let mut mesh = Mesh { corners: room(count * 3)?, text: false, unreadable: 0 };
    for record in file[HEAD..size].as_chunks::<RECORD>().0 {
        let number = |i: usize| f32::from_le_bytes([record[i], record[i + 1], record[i + 2], record[i + 3]]);
        // The first three are the normal, which is often wrong. The last two bytes are sometimes a color.
        mesh.add([12, 24, 36].map(|i| [number(i), number(i + 4), number(i + 8)]));
    }
    mesh.finished()
}

/// The line of text at the start, where some programs write a name or their own.
pub fn title(file: &[u8], text: bool) -> String {
    let start = if text {
        let line = file.strip_prefix(b"\xef\xbb\xbf").unwrap_or(file).trim_ascii_start();
        let line = line.split(|b| matches!(b, b'\n' | b'\r')).next().unwrap_or_default();
        line.get(5..).filter(|_| line[..5].eq_ignore_ascii_case(b"solid")).unwrap_or_default()
    } else {
        file[..file.len().min(HEAD - 4)].split(|b| *b == 0).next().unwrap_or_default()
    };
    String::from_utf8_lossy(start).replace(char::is_control, " ").trim().into()
}

/// The number of triangles in a binary file.
pub fn count(file: &[u8]) -> usize {
    file.len().saturating_sub(HEAD) / RECORD
}

/// A binary file with these placed bodies.
pub fn write(model: &Model, bodies: &[u32]) -> Result<Vec<u8>, String> {
    let instances = model.structure.instances();
    let bodies = bodies.iter().map(|&b| &instances[b as usize]).map(|i| model.geometry[i.body].as_ref().filter(|g| g.header.stage == FINE).map(|g| (g, i.world)));
    let bodies: Vec<_> = bodies.collect::<Option<_>>().ok_or("the model is not complete")?;
    let count = bodies.iter().map(|(g, _)| g.triangles()).sum::<usize>();
    let number = u32::try_from(count).map_err(|_| "these are too many triangles for an STL file")?;
    if number == 0 {
        return Err("there are no triangles to export".into()); // no program can open such a file
    }
    let mut out = Vec::new();
    out.try_reserve_exact(HEAD + count * RECORD).map_err(|_| "there is not enough memory")?;
    // Must not begin with "solid", or some programs take the file for text.
    let unit = if model.structure.units() == "mm" { ". Lengths are in mm" } else { "" };
    out.extend(format!("Written by {}{unit}", crate::PRODUCT).bytes());
    out.resize(HEAD - 4, 0);
    out.extend(number.to_le_bytes());
    for (g, world) in bodies {
        let point = |i: u32| world.transform_point3(g.origin() + DVec3::from(g.positions()[i as usize].map(f64::from))).as_vec3().to_array();
        let mirrored = world.matrix3.determinant() < 0.;
        for triangle in g.indices().as_chunks::<3>().0 {
            let mut corners = triangle.map(point);
            if mirrored {
                corners.swap(1, 2);
            }
            out.extend(normal(&corners).to_array().iter().chain(corners.as_flattened()).flat_map(|v| v.to_le_bytes()));
            out.extend([0; 2]);
        }
    }
    Ok(out)
}

/// `None` if there is no triangle in it, so that it cannot be a text file.
fn read_text(file: &[u8]) -> Result<Option<Mesh>, String> {
    let mut mesh = Mesh { corners: Vec::new(), text: true, unreadable: 0 };
    let mut corners = [[0f32; 3]; 3];
    let mut have = None; // corners of the triangle that is being read
    let mut at = if file.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
    let word = |at: &mut usize| {
        *at += file[*at..].iter().position(|b| !b.is_ascii_whitespace())?;
        let length = file[*at..].iter().position(u8::is_ascii_whitespace).unwrap_or(file.len() - *at);
        *at += length;
        Some(&file[*at - length..*at])
    };
    let line = |at: usize| 1 + file[..at].iter().filter(|b| **b == b'\n').count();
    while let Some(next) = word(&mut at) {
        let is = |name: &str| next.eq_ignore_ascii_case(name.as_bytes());
        if is("solid") || is("endsolid") {
            // A name follows, which can be any words.
            at += file[at..].iter().position(|b| matches!(b, b'\n' | b'\r')).unwrap_or(file.len() - at);
        } else if is("facet") {
            if have.is_some() {
                return Err(format!("a triangle has no end before line {}", line(at)));
            }
            have = Some(0);
        } else if is("vertex") {
            let Some(n) = &mut have else { continue };
            if *n == 3 {
                return Err(format!("line {}: a triangle has more than three corners", line(at)));
            }
            for value in &mut corners[*n] {
                *value = word(&mut at).map_or(f32::NAN, number);
            }
            *n += 1;
        } else if is("endfacet") {
            match have.take() {
                Some(3) => {
                    mesh.corners.try_reserve(3).map_err(|_| NO_ROOM)?;
                    mesh.add(corners);
                }
                Some(n) => return Err(format!("line {}: a triangle has {n} corners instead of 3", line(at))),
                None => {}
            }
        }
    }
    if mesh.corners.is_empty() && mesh.unreadable == 0 {
        return Ok(None);
    }
    if have.is_some() {
        return Err(format!("the file ends in the middle of a triangle, after {} good ones", mesh.corners.len() / 3));
    }
    mesh.finished().map(Some)
}

/// Not a number if it is not one. Some programs write a comma, as their country does.
fn number(word: &[u8]) -> f32 {
    let Ok(word) = std::str::from_utf8(word) else { return f32::NAN };
    word.parse().or_else(|_| word.replacen(',', ".", 1).parse()).unwrap_or(f32::NAN)
}

impl Defects {
    /// Whether every side belongs to exactly two triangles, so that there is an inside.
    pub fn closed(&self) -> bool {
        self.open_edges == 0 && self.crowded_edges == 0
    }

    /// For people. Empty if nothing is wrong.
    pub fn notes(&self) -> Vec<String> {
        let notes = [
            counted(self.open_edges, "open edge", "open edges"),
            counted(self.crowded_edges, "edge is shared by more than two triangles", "edges are shared by more than two triangles"),
            counted(self.turned_edges, "edge is between triangles that face opposite ways", "edges are between triangles that face opposite ways"),
        ];
        notes.into_iter().flatten().collect()
    }
}

impl Mesh {
    /// A file is one body, which gets this name.
    pub fn structure(&self, name: &str) -> Structure {
        let file = FileInfo { schema: format!("STL, {}", if self.text { "text" } else { "binary" }), ..Default::default() };
        let (part, node) = (Part { name: name.into(), ..Default::default() }, Node { name: name.into(), body: 0, ..Default::default() });
        Structure { file, mesh: true, bodies: vec![part], nodes: vec![node], ..Default::default() }
    }

    fn add(&mut self, corners: [[f32; 3]; 3]) {
        if corners.as_flattened().iter().all(|v| v.is_finite()) {
            // Adding 0 makes 0 of -0, so that equal points have equal bytes.
            self.corners.extend(corners.map(|c| c.map(|v| v + 0.)));
        } else {
            self.unreadable += 1;
        }
    }

    fn finished(self) -> Result<Self, String> {
        if self.corners.is_empty() { Err(format!("none of the {} triangles in the file can be read", self.unreadable)) } else { Ok(self) }
    }

    /// The triangles as they are, without any edges.
    pub fn body(&self) -> Result<Geometry, String> {
        body(&self.corners, &[], None)
    }
}

/// Rust ends the program if there is no memory for a `Vec`, unless it is asked in this way.
pub(crate) fn room<T>(length: usize) -> Result<Vec<T>, &'static str> {
    let mut list = Vec::new();
    list.try_reserve_exact(length).map_err(|_| NO_ROOM)?;
    Ok(list)
}

/// For each corner, the number of its point. Equal points get the same number. Also how many points there are.
pub(crate) fn points(corners: &[[f32; 3]]) -> Result<(Vec<u32>, usize), &'static str> {
    const NONE: u32 = u32::MAX;
    // A table of our own, because it has to hold millions of points. The start is random, so that nobody can make a
    // file in which all points end up in the same place.
    let slots = (corners.len() * 3 / 2).next_power_of_two();
    let seed = RandomState::new().hash_one(0) | 1;
    let mut table = room(slots)?; // the first corner with that point
    table.resize(slots, NONE);
    let mut numbers = room(corners.len())?;
    let mut count = 0;
    for (i, corner) in corners.iter().enumerate() {
        let hash = corner.iter().fold(seed, |h, v| (h ^ u64::from(v.to_bits())).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29).wrapping_mul(seed));
        let mut slot = (hash ^ hash >> 32) as usize & (slots - 1);
        let number = loop {
            match table[slot] {
                NONE => {
                    table[slot] = i as u32;
                    count += 1;
                    break count as u32 - 1;
                }
                first if corners[first as usize] == *corner => break numbers[first as usize],
                _ => slot = (slot + 1) & (slots - 1),
            }
        };
        numbers.push(number);
    }
    Ok((numbers, count))
}

/// Of each triangle, one after the other.
pub(crate) fn corners(raw: &Geometry) -> Result<Vec<[f32; 3]>, &'static str> {
    let mut corners = room(raw.indices().len())?;
    corners.extend(raw.indices().iter().map(|&i| raw.positions()[i as usize]));
    Ok(corners)
}

/// The same triangles with their edges, and what is wrong with them.
pub fn check(raw: &Geometry) -> Result<(Geometry, Defects), String> {
    let corners = corners(raw)?;
    let (found, edges) = defects(&corners)?;
    Ok((body(&corners, &edges, Some(raw))?, found))
}

/// The same triangles, for drawing them again and again: near ones follow each other and share their corners. Many files
/// have them in almost any order, and then the graphics card works out three times as many corners.
/// The normal of a triangle is that of its first corner, which is no other one's first. Those of the other two mean nothing.
pub fn tidy(raw: &Geometry) -> Result<Geometry, String> {
    let positions = raw.positions();
    let (triangles, _) = raw.indices().as_chunks::<3>();
    let (low, high) = [raw.header.low, raw.header.high].map(DVec3::from).into();
    let cells = 1023. / (high - low).max(DVec3::splat(f64::MIN_POSITIVE));
    // Along a curve that fills space (Morton): the bits of x, y and z take turns.
    let spread = |v: u32| (0..10).fold(0, |all, bit| all | u64::from(v >> bit & 1) << (3 * bit));
    let place = |t: &[u32; 3]| {
        let middle = t.iter().map(|&i| Vec3::from(positions[i as usize]).as_dvec3()).sum::<DVec3>() / 3.;
        let cell = ((middle - low) * cells).as_uvec3();
        spread(cell.x) | spread(cell.y) << 1 | spread(cell.z) << 2
    };
    let mut order: Vec<u64> = room(triangles.len())?;
    order.extend(triangles.iter().zip(0..).map(|(t, i)| place(t) << 32 | i));
    order.sort_unstable();

    const NONE: u32 = u32::MAX;
    let (numbers, count) = points(positions)?;
    let mut newest: Vec<u32> = room(count)?; // of the vertices at each point
    newest.resize(count, NONE);
    let most = count + triangles.len(); // one at each point, and at most one more for each triangle
    let (mut vertices, mut normals) = (room::<[f32; 3]>(most)?, room::<[f32; 3]>(most)?);
    let mut indices = room(triangles.len() * 3)?;
    for i in order {
        let t = triangles[i as u32 as usize];
        let corners = t.map(|i| positions[i as usize]);
        let at = t.map(|i| numbers[i as usize] as usize);
        // Best a corner that is there and has no normal yet, then a new one.
        let free = |i: &usize| newest[at[*i]] != NONE && normals[newest[at[*i]] as usize] == [0.; 3];
        let first = (0..3).find(free).or_else(|| (0..3).find(|i| newest[at[*i]] == NONE)).unwrap_or(0);
        for i in [first, (first + 1) % 3, (first + 2) % 3] {
            let mut vertex = newest[at[i]];
            if vertex == NONE || i == first && normals[vertex as usize] != [0.; 3] {
                vertex = vertices.len() as u32;
                newest[at[i]] = vertex;
                vertices.push(corners[i]);
                normals.push([0.; 3]);
            }
            if i == first {
                normals[vertex as usize] = normal(&corners).to_array();
            }
            indices.push(vertex);
        }
    }
    let header = Header { vertices: vertices.len() as u32, ..raw.header };
    let parts: [&[u8]; 5] = [bytes_of(&header), cast_slice(raw.faces()), cast_slice(&vertices), cast_slice(&normals), cast_slice(&indices)];
    let length = parts.iter().map(|p| p.len()).sum();
    let bytes = aligned(length, |mut to| parts.iter().try_for_each(|part| to.write_all(part)));
    Ok(Geometry::parse(bytes.map_err(|_| NO_ROOM)?, 0..length)?)
}

type Line = [[f32; 3]; 2];

fn before(a: &[f32; 3], b: &[f32; 3]) -> std::cmp::Ordering {
    let [x, y, z] = [0, 1, 2].map(|i| a[i].total_cmp(&b[i]));
    x.then(y).then(z)
}

/// Triangles that hang together. The volume is six times too large, and below 0 if they face inward.
struct Piece {
    volume: f64,
    low: DVec3,
    high: DVec3,
}

/// What is wrong with these triangles, and their sharp edges.
pub fn defects(corners: &[[f32; 3]]) -> Result<(Defects, Vec<Line>), String> {
    let (numbers, count) = points(corners)?;
    let mut found = Defects::default();
    let mut parent: Vec<u32> = room(count)?;
    parent.extend(0..count as u32);
    let mut root = |mut i: u32, to: Option<u32>| {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        if let Some(to) = to {
            parent[i as usize] = to;
        }
        i
    };
    // Each side as its lower point, its higher point and its direction, so that sorting brings equal ones together.
    // With its triangle.
    let mut sides: Vec<(u64, u32)> = room(numbers.len())?;
    for (n, triangle) in numbers.as_chunks::<3>().0.iter().zip(0..) {
        let collapsed = n[0] == n[1] || n[1] == n[2] || n[2] == n[0];
        found.collapsed += usize::from(collapsed);
        for (from, to) in [(n[0], n[1]), (n[1], n[2]), (n[2], n[0])] {
            let to_root = root(to, None);
            root(from, Some(to_root));
            if !collapsed {
                sides.push((u64::from(from.min(to)) << 33 | u64::from(from.max(to)) << 1 | u64::from(from > to), triangle));
            }
        }
    }
    found.pieces = (0..count as u32).filter(|&i| root(i, None) == i).count();
    sides.sort_unstable();
    // From its lowest corner on, so that the last digit does not depend on which one comes first.
    let normal = |triangle: u32| {
        let mut own: [_; 3] = corners[triangle as usize * 3..][..3].try_into().expect("three corners");
        let lowest = (0..3).min_by(|a, b| before(&own[*a], &own[*b])).expect("three corners");
        own.rotate_left(lowest);
        normal(&own)
    };
    let mut edges = Vec::new();
    let mut different = 0;
    for same in sides.chunk_by(|a, b| a.0 >> 1 == b.0 >> 1) {
        different += 1;
        let seen = match same {
            [_] => {
                found.open_edges += 1;
                true
            }
            [(a, s), (b, t)] => {
                let turned = a == b;
                found.turned_edges += usize::from(turned);
                let (m, n) = (normal(*s), normal(*t));
                // A triangle without area has no direction, and so no angle.
                m != Vec3::ZERO && n != Vec3::ZERO && m.dot(if turned { -n } else { n }) < SHARP
            }
            _ => {
                found.crowded_edges += 1;
                true
            }
        };
        if seen {
            let (side, triangle) = same[0];
            let ends = [side >> 33, side >> 1 & 0x7fff_ffff].map(|point| {
                let corner = (0..3).map(|i| triangle as usize * 3 + i).find(|&i| u64::from(numbers[i]) == point);
                corners[corner.expect("a side ends at corners of its triangle")]
            });
            edges.try_reserve(1).map_err(|_| NO_ROOM)?;
            edges.push(ends);
        }
    }
    if edges.len() > MANY_EDGES && edges.len() > different / 4 {
        edges.clear();
    }
    // Their numbers must not depend on the order of the triangles, which is another one in the app.
    edges.iter_mut().for_each(|ends: &mut Line| ends.sort_unstable_by(before));
    edges.sort_unstable_by(|a, b| before(&a[0], &b[0]).then(before(&a[1], &b[1])));
    if found.closed() && found.turned_edges == 0 {
        let mut pieces: HashMap<u32, Piece> = HashMap::new();
        for (n, triangle) in numbers.as_chunks::<3>().0.iter().zip(corners.as_chunks::<3>().0) {
            let points = triangle.map(|p| DVec3::from(p.map(f64::from)));
            let piece = pieces.entry(root(n[0], None)).or_insert(Piece { volume: 0., low: points[0], high: points[0] });
            let [a, b, c] = points.map(|p| p - DVec3::from(corners[0].map(f64::from)));
            piece.volume += a.dot(b.cross(c));
            (piece.low, piece.high) = points.iter().fold((piece.low, piece.high), |(l, h), p| (l.min(*p), h.max(*p)));
        }
        let mut pieces: Vec<Piece> = pieces.into_values().collect();
        let whole: f64 = pieces.iter().map(|p| p.volume).sum();
        // All the wrong way round is still a good mesh.
        pieces.iter_mut().for_each(|p| p.volume *= if whole < 0. { -1. } else { 1. });
        pieces.sort_by(|a, b| b.volume.total_cmp(&a.volume));
        // Less than this is lost in the rounding, and does not matter to the sum.
        let least = 1e-6 * pieces.iter().map(|p| p.volume.abs()).sum::<f64>();
        // shortcut: only looks into the 1000 largest pieces. A tree of boxes, if a real file ever has more with hollows
        let around: Vec<&Piece> = pieces.iter().take(1000).take_while(|p| p.volume > least).collect();
        let hollow = |p: &&Piece| around.iter().any(|a| p.low.cmpge(a.low).all() && p.high.cmple(a.high).all());
        let (hollows, others): (Vec<_>, Vec<_>) = pieces.iter().filter(|p| p.volume < -least).partition(hollow);
        (found.hollows, found.inside_out) = (Some(hollows.len()), others.len());
    }
    Ok((found, edges))
}

/// One face, because an STL does not know any. Its positions are the ones in the file, which have 32 bits anyway.
/// `raw` is the version whose triangles it shares.
fn body(corners: &[[f32; 3]], edges: &[[[f32; 3]; 2]], raw: Option<&Geometry>) -> Result<Geometry, String> {
    let (triangles, _) = corners.as_chunks::<3>();
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for corner in corners {
        (low, high) = (low.min(Vec3::from(*corner)), high.max(Vec3::from(*corner)));
    }
    let area = triangles.iter().map(|t| across(t).length() / 2.).sum();
    let header = Header {
        body: 0,
        stage: FINE,
        vertices: raw.map_or(corners.len() as u32, |raw| raw.header.vertices),
        indices: corners.len() as u32,
        faces: 1,
        edges: edges.len() as u32,
        edge_points: edges.len() as u32 * 2,
        face_edges: edges.len() as u32,
        origin: [0.; 3],
        low: low.as_dvec3().to_array(),
        high: high.as_dvec3().to_array(),
    };
    let face = Face { index_count: header.indices, edge_count: header.edges, flags: FACE_APPROXIMATE, area, ..Zeroable::zeroed() };
    let lines: Vec<Edge> = (0..)
        .zip(edges)
        .map(|(i, ends)| {
            let [start, end] = ends.map(|p| Vec3::from(p).as_dvec3());
            let axis = (end - start).normalize_or_zero().into();
            Edge { kind: 1, first_point: i * 2, point_count: 2, flags: FACE_APPROXIMATE, length: start.distance(end), center: start.into(), axis, start: start.into(), end: end.into(), ..Zeroable::zeroed() }
        })
        .collect();
    let own = if raw.is_none() { corners } else { &[] };
    let parts: [&[u8]; 4] = [bytes_of(&header), bytes_of(&face), cast_slice(&lines), cast_slice(own)];
    let length = parts.iter().map(|p| p.len()).sum::<usize>() + own.len() * 16 + edges.len() * 28;
    let bytes = aligned(length, |mut to| {
        let mut write = |from: &[u8]| {
            let (here, rest) = std::mem::take(&mut to).split_at_mut(from.len());
            here.copy_from_slice(from);
            to = rest;
        };
        parts.iter().for_each(|part| write(part));
        own.as_chunks::<3>().0.iter().for_each(|t| write(cast_slice(&[normal(t).to_array(); 3])));
        write(cast_slice(edges));
        (0..own.len() as u32).for_each(|i| write(bytes_of(&i)));
        (0..header.edges).for_each(|i| write(bytes_of(&i)));
        Ok(())
    });
    let bytes = bytes.map_err(|_| NO_ROOM)?;
    Ok(raw.map_or_else(|| Geometry::parse(bytes.clone(), 0..length), |raw| raw.on(bytes.clone(), 0..length))?)
}

/// Points out of the material, and is twice as long as the area of the triangle.
fn across(corners: &[[f32; 3]]) -> glam::DVec3 {
    let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(corners[i]).as_dvec3());
    (b - a).cross(c - a)
}

/// Zero if the triangle has no area. The normals in the file are often wrong.
fn normal(corners: &[[f32; 3]]) -> Vec3 {
    across(corners).normalize_or_zero().as_vec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twelve triangles, all facing outward.
    fn cube(at: f32) -> Vec<[[f32; 3]; 3]> {
        let point = |i: usize| [at + (i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32];
        let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        sides.iter().flat_map(|s| [[s[0], s[1], s[2]], [s[0], s[2], s[3]]]).map(|t| t.map(point)).collect()
    }

    fn binary(title: &str, triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
        let mut out = title.as_bytes().to_vec();
        out.resize(80, 0);
        out.extend((triangles.len() as u32).to_le_bytes());
        for t in triangles {
            // A normal that is wrong, and two bytes that some programs use for a color.
            out.extend([0f32, 0., -1.].iter().chain(t.as_flattened()).flat_map(|v| v.to_le_bytes()));
            out.extend([0xff, 0x7f]);
        }
        out
    }

    fn text(triangles: &[[[f32; 3]; 3]]) -> String {
        let facet = |t: &[[f32; 3]; 3]| {
            let corners = t.map(|c| format!("      vertex {:?} {:e} {}\n", c[0], c[1], c[2])).concat();
            format!("  facet normal 0 0 -1\n    outer loop\n{corners}    endloop\n  endfacet\n")
        };
        format!("solid a\n{}endsolid a\n", triangles.iter().map(facet).collect::<String>())
    }

    fn corners(triangles: &[[[f32; 3]; 3]]) -> Vec<[f32; 3]> {
        triangles.as_flattened().to_vec()
    }

    #[test]
    fn binary_files_are_read_whatever_their_title_says() {
        for title in ["", "solid part", "solid\nfacet normal 0 0 1\nouter loop\nvertex"] {
            assert_eq!(read(&binary(title, &cube(0.))), Ok(Mesh { corners: corners(&cube(0.)), text: false, unreadable: 0 }), "{title:?}");
        }
        for (file, text, says) in [
            (binary("solid part 7", &cube(0.)), false, "solid part 7"),
            (binary(&"x".repeat(80), &cube(0.)), false, &"x".repeat(80)),
            (binary("", &cube(0.)), false, ""),
            (b"\xef\xbb\xbf\n SOLID  bracket v2 \r\nfacet".to_vec(), true, "bracket v2"),
            (b"solid\nfacet".to_vec(), true, ""),
            (b"facet".to_vec(), true, ""),
            (b"so".to_vec(), true, ""),
            (vec![], false, ""),
        ] {
            assert_eq!(title(&file, text), says);
        }
        let longer = [binary("", &cube(0.)), vec![0; 7]].concat();
        assert_eq!(read(&longer).unwrap().corners.len(), 36, "bytes after the end");
    }

    #[test]
    fn untidy_text_is_read() {
        let tidy = text(&cube(0.5));
        let (start, _) = tidy.split_once("endsolid").unwrap();
        for (what, file) in [
            ("tidy", tidy.clone()),
            ("uppercase", tidy.to_uppercase()),
            ("CRLF", tidy.replace('\n', "\r\n")),
            ("CR", tidy.replace('\n', "\r")),
            ("tabs", tidy.replace("  ", "\t")),
            ("no endsolid", start.into()),
            ("byte order mark", format!("\u{feff}{tidy}")),
            ("no name", tidy.replace("solid a", "solid")),
            ("a name with keywords", tidy.replace("solid a", "solid facet vertex 1 2 3 endfacet")),
            ("comma decimals", tidy.replace('.', ",")),
            ("an extra line", tidy.replace("solid a\n", "solid a\ncolor 1 0 0\n")),
        ] {
            assert_eq!(read(file.as_bytes()), Ok(Mesh { corners: corners(&cube(0.5)), text: true, unreadable: 0 }), "{what}");
        }
        let two = [text(&cube(0.)), text(&cube(5.))].concat();
        assert_eq!(read(two.as_bytes()).unwrap().corners, corners(&[cube(0.), cube(5.)].concat()), "several objects");
    }

    #[test]
    fn bad_files_give_a_clear_error() {
        let good = binary("solid", &cube(0.));
        let mut four_billion = good.clone();
        four_billion[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        let words = text(&cube(0.));
        let nowhere = [[[f32::NAN; 3]; 3]];
        for (file, says) in [
            (vec![], "empty"),
            (b"hello".to_vec(), "not an STL file"),
            (good[..84].to_vec(), "ends after 0"),
            (good[..84 + 50 * 5 + 20].to_vec(), "should have 12 triangles, but it ends after 5"),
            (four_billion, "should have 4294967295 triangles, but it ends after 12"),
            (binary("", &[]), "no triangles"),
            (b"solid a\nendsolid a\n".to_vec(), "not an STL file"),
            (words[..words.len() / 2 + 40].into(), "in the middle of a triangle"),
            (words.replacen("vertex", "vertex 1 2 3 vertex", 1).into(), "line 6: a triangle has more than three corners"),
            (words.replacen("vertex", "corner", 1).into(), "line 8: a triangle has 2 corners"),
            (words.replacen("endfacet", "", 1).into(), "no end before line 9"),
            (binary("", &nowhere), "none of the 1 triangles"),
            (text(&nowhere).into(), "none of the 1 triangles"),
        ] {
            let error = read(&file).unwrap_err();
            assert!(error.contains(says), "{error:?} does not say {says:?}");
        }
    }

    #[test]
    fn no_cut_off_file_is_a_crash() {
        for file in [binary("solid", &cube(0.)), text(&cube(0.)).into()] {
            for length in 0..file.len() {
                let _ = read(&file[..length]);
            }
        }
    }

    #[test]
    fn triangles_that_are_nowhere_are_counted() {
        let mut triangles = cube(0.);
        triangles[3][1][2] = f32::NAN;
        triangles[7][0][0] = f32::INFINITY;
        for file in [binary("", &triangles), text(&triangles).into()] {
            let mesh = read(&file).unwrap();
            assert_eq!((mesh.corners.len(), mesh.unreadable), (30, 2));
        }
    }

    fn checked(mesh: &Mesh) -> (Geometry, Defects) {
        check(&mesh.body().unwrap()).unwrap()
    }

    fn defects(triangles: &[[[f32; 3]; 3]]) -> [usize; 5] {
        let Defects { pieces, open_edges, crowded_edges, collapsed, turned_edges, .. } = checked(&read(&binary("", triangles)).unwrap()).1;
        [pieces, open_edges, crowded_edges, collapsed, turned_edges]
    }

    #[test]
    fn defects_are_counted() {
        let whole = cube(0.);
        assert_eq!(defects(&whole), [1, 0, 0, 0, 0]);
        assert_eq!(defects(&whole[1..]), [1, 3, 0, 0, 0], "a hole");
        assert_eq!(defects(&[cube(0.), cube(5.)].concat()), [2, 0, 0, 0, 0]);
        let mut beside = cube(0.);
        beside.iter_mut().flatten().for_each(|corner| corner[0] += 1.);
        // The square between them has four sides and a diagonal.
        assert_eq!(defects(&[cube(0.), beside].concat()), [1, 0, 5, 0, 0]);
        let mut turned = whole.clone();
        turned[0].swap(0, 1);
        assert_eq!(defects(&turned), [1, 0, 0, 0, 3]);
        let line = [[0.; 3], [1., 0., 0.], [2., 0., 0.]];
        assert_eq!(defects(&[line]), [1, 3, 0, 0, 0], "it may close a gap between others");
        let edge = [whole[0][0], whole[0][1], whole[0][1]];
        assert_eq!(defects(&[whole.clone(), vec![edge]].concat()), [1, 0, 0, 1, 0], "nothing is crowded by a triangle that covers nothing");
        assert_eq!(defects(&[[[1.; 3]; 3]]), [1, 0, 0, 1, 0], "a point");
        let mut zero = whole.clone();
        zero.iter_mut().flatten().flatten().filter(|v| **v == 0.).step_by(2).for_each(|v| *v = -0.);
        assert_eq!(defects(&zero), [1, 0, 0, 0, 0], "0 and -0 are the same");
    }

    #[test]
    fn a_mesh_becomes_a_body() {
        let mesh = read(&binary("", &cube(0.))).unwrap();
        let raw = mesh.body().unwrap();
        assert_eq!((raw.header.stage, raw.triangles(), raw.faces().len(), raw.edges().len()), (FINE, 12, 1, 0));
        assert_eq!(raw.positions(), mesh.corners);
        let (whole, _) = check(&raw).unwrap();
        assert!(whole.same_triangles(&raw) && !whole.same_triangles(&mesh.body().unwrap()), "they are not kept twice");
        assert_eq!((whole.header.stage, whole.triangles(), whole.edges().len()), (FINE, 12, 12), "the diagonals are not edges");
        assert!(whole.edges().iter().all(|e| e.length == 1.) && whole.faces()[0].area == 6.);
        assert_eq!(whole.bounds(), Some((glam::DVec3::ZERO, glam::DVec3::ONE)));
        for (corner, normal) in whole.positions().iter().zip(whole.normals()) {
            let outward = Vec3::from(*corner) - Vec3::splat(0.5);
            assert!(Vec3::from(*normal).length() == 1. && Vec3::from(*normal).dot(outward) == 0.5, "{corner:?} {normal:?}");
        }
        let (open, _) = checked(&read(&binary("", &cube(0.)[1..])).unwrap());
        assert_eq!(open.edges().len(), 13, "the hole is seen: its diagonal too");
        let mut turned = cube(0.);
        turned[0].swap(0, 1);
        assert_eq!(checked(&read(&binary("", &turned)).unwrap()).0.edges().len(), 12, "a triangle that faces the wrong way is still flat");
    }

    #[test]
    fn near_triangles_come_together_and_share_their_corners() {
        // Half a wave of 60 x 60 squares with a sharp fold, a hole and a triangle that covers nothing, in a wild order.
        let point = |x: usize, y: usize| [x as f32, y as f32, if x < 30 { (y as f32 / 9.).sin() } else { x as f32 }];
        let mut triangles: Vec<_> = (0..3600).flat_map(|i| {
            let (x, y) = (i * 1999 % 3600 / 60, i * 1999 % 60);
            [[point(x, y), point(x + 1, y), point(x + 1, y + 1)], [point(x + 1, y + 1), point(x, y + 1), point(x, y)]]
        }).collect();
        triangles.truncate(7100);
        triangles.push([point(3, 3), point(3, 3), point(4, 4)]);
        let raw = read(&binary("", &triangles)).unwrap().body().unwrap();
        let tidied = tidy(&raw).unwrap();
        // Each triangle once, facing the same way, with its own normal at its first corner.
        let all = |g: &Geometry| {
            let mut all: Vec<_> = g.indices().as_chunks::<3>().0.iter().map(|t| {
                let mut corners = t.map(|i| g.positions()[i as usize]);
                let own = normal(&corners).to_array();
                assert!(own == [0.; 3] || g.normals()[t[0] as usize] == own, "{corners:?}");
                let least = (0..3).min_by(|a, b| before(&corners[*a], &corners[*b])).unwrap();
                corners.rotate_left(least);
                corners.map(|c| c.map(f32::to_bits))
            }).collect();
            all.sort_unstable();
            all
        };
        assert!(all(&tidied) == all(&raw));
        let triangles = raw.triangles();
        assert!(tidied.positions().len() < triangles * 21 / 20, "{} corners for {triangles} triangles", tidied.positions().len());
        let far = |g: &Geometry| g.indices().chunks(3 * 64).filter(|run| {
            let (low, high) = run.iter().map(|&i| Vec3::from(g.positions()[i as usize])).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(p), h.max(p)));
            (high - low).truncate().max_element() > 20.
        }).count();
        assert!(far(&tidied) < 15 && far(&raw) > 100, "{} and {} of 111 runs of 64 triangles are spread out", far(&tidied), far(&raw));
        // The command line does not sort them, and must have the same names for the edges.
        let ((a, found), (b, same)) = (check(&raw).unwrap(), check(&tidied).unwrap());
        let ends = |g: &Geometry| g.edges().iter().map(|e| (e.start, e.end)).collect::<Vec<_>>();
        assert!(ends(&a).len() > 100 && ends(&a) == ends(&b) && format!("{found:?}") == format!("{same:?}"));
        assert!(b.same_triangles(&tidied) && crate::section::closed(&raw) == crate::section::closed(&tidied));
    }

    #[test]
    fn round_and_rough_meshes_are_not_covered_with_edges() {
        // A field of 200 x 200 squares: a gentle wave, and noise.
        let field = |height: &dyn Fn(i32, i32) -> f32| {
            let point = |x: i32, y: i32| [x as f32, y as f32, height(x, y)];
            let squares = (0..200).flat_map(|x| (0..200).map(move |y| (x, y)));
            let triangles: Vec<_> = squares.flat_map(|(x, y)| [[point(x, y), point(x + 1, y), point(x + 1, y + 1)], [point(x, y), point(x + 1, y + 1), point(x, y + 1)]]).collect();
            checked(&read(&binary("", &triangles)).unwrap()).0.edges().len()
        };
        assert_eq!(field(&|x, _| (x as f32 / 20.).sin()), 800, "only the outline");
        assert_eq!(field(&|x, y| ((x * 12_989 + y * 78_233) as f32).sin() * 9.), 0);
    }

    /// `benchmarks/stl` is only on the owner's PC.
    #[test]
    #[ignore = "reads 150 MB"]
    fn real_files_match_what_is_expected() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/stl");
        let folder = std::env::var_os("SKIMVIEW_STL").map_or(folder, Into::into);
        let expected: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("expected.json")).unwrap()).unwrap();
        for (name, expected) in expected["files"].as_object().unwrap() {
            let bytes = std::fs::read(folder.join(name)).unwrap();
            let began = std::time::Instant::now();
            let mesh = read(&bytes);
            let Some(triangles) = expected["triangles"].as_u64() else {
                assert!(mesh.unwrap_err().contains("empty"), "{name}");
                continue;
            };
            let mesh = mesh.unwrap();
            let reading = began.elapsed();
            let raw = mesh.body().unwrap();
            let there = began.elapsed();
            let (body, found) = check(&raw).unwrap();
            println!("{name}: read in {reading:?}, body in {:?}, checked in {:?}, {} edges, {found:?}", there - reading, began.elapsed() - there, body.edges().len());
            assert_eq!((mesh.corners.len() as u64, mesh.text, mesh.unreadable), (triangles * 3, expected["format"] == "ascii", 0), "{name}");
            for i in 0..3 {
                let values = || mesh.corners.iter().map(|c| f64::from(c[i]));
                let size = values().fold(f64::MIN, f64::max) - values().fold(f64::MAX, f64::min);
                let wanted = expected["envelope"][i].as_f64().unwrap();
                assert!((size - wanted).abs() < 1e-4, "{name}: {size} instead of {wanted}");
            }
            let counts = [found.pieces, found.open_edges, found.crowded_edges, found.collapsed].map(|n| n as u64);
            let wanted = ["connected_pieces", "open_edges", "edges_shared_by_over_2", "degenerate_triangles"].map(|k| expected[k].as_u64().unwrap());
            assert_eq!(counts, wanted, "{name}: pieces, open edges, crowded edges, collapsed triangles");
        }
    }
}
