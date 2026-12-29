//! Draws a model with Direct3D 11, to a texture of its own.

use crate::camera::{Camera, corners, extent};
use crate::model::{FACE_KINDS, Face, Geometry, Id, Instance, Model, Structure};
use crate::section::{self, Look, Section};
use bytemuck::{Pod, Zeroable, cast_slice};
use glam::{DMat3, DVec2, DVec3, IVec2, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::slice;
use std::sync::Arc;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIAdapter;
use windows::core::{Interface, PCSTR};

type Result<T> = windows::core::Result<T>;

/// Four samples per pixel: the most that every Direct3D 11 device supports for all formats used here.
const SAMPLES: u32 = 4;
/// Parts without a color in the file. Clear in front of the light and the dark background.
const PLAIN: u32 = 0xffa4_9f9a;
/// More lines around the selected faces than this would keep the graphics card busy, because it looks for each one.
const MOST_OUTLINES: usize = 500;
/// So many indices of a large mesh are drawn or left out together.
const BLOCK: usize = 3 * 4096;

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
    };
}

/// Vertex and pixel shader for the app's panels: positions in pixels, colors blended the way egui wants it.
pub const PANEL_SHADERS: [&[u8]; 2] = [shader!("panel_vs"), shader!("panel_ps")];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Solid,
    Transparent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Colors {
    /// As in the file.
    #[default]
    Standard,
    /// A different color for every different part.
    Parts,
    /// As in the file, with reflections.
    Realistic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub camera: Camera,
    pub width: u32,
    pub height: u32,
    pub style: Style,
    pub edges: bool,
    pub palette: Palette,
    /// Pixels per point: 1 for images, more on high-resolution screens.
    pub scale: f32,
    pub floor: Option<Floor>,
    pub section: Option<Section>,
    /// What a click would take: a body, a face or an edge. Lighter than what is highlighted.
    pub hovered: Option<Id>,
    /// What is highlighted has the full color of the accent and thick lines around it, for whoever only gets the picture.
    /// Without this it is only tinted.
    pub outline: bool,
}

/// The colors of what is not part of the model, as linear red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: [f32; 3],
    /// What is selected.
    pub accent: [f32; 3],
    /// Cut faces that are to stand out.
    pub cut: [f32; 3],
    pub grid: [f32; 3],
    pub edge: [f32; 3],
}

/// Of pictures that nobody's theme may change, so that they can be repeated.
impl Default for Palette {
    fn default() -> Self {
        Self { background: linear(BACKGROUND), accent: [1., 0.36, 0.], cut: linear([0xE0, 0x7A, 0x2F]), grid: linear([0xD3, 0xD7, 0xDA]), edge: [0.004, 0.005, 0.007] }
    }
}

/// Red, green and blue as they are written in files and on the screen.
pub const BACKGROUND: [u8; 3] = [0xE9, 0xEB, 0xED];

pub fn linear(color: [u8; 3]) -> [f32; 3] {
    color.map(|c| f32::from(c) / 255.).map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) })
}

/// A grid of lines under the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    pub middle: DVec3,
    /// Along the lines, one cell long.
    pub cell: [DVec3; 2],
    /// How many cells it is until the lines have faded away.
    pub reach: f64,
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    /// An edge if one is near enough, else a face.
    pub id: Id,
    pub point: DVec3,
}

impl View {
    pub fn aspect(&self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }

    /// Or nothing but their cuts.
    fn shows_bodies(&self) -> bool {
        self.section.is_none_or(|s| !s.look.only)
    }
}

/// What is shown, and how.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    /// One per placed body.
    pub hidden: Vec<bool>,
    pub highlighted: Vec<Id>,
    pub colors: Colors,
}

pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and alpha, one byte each, from the top left.
    pub rgba: Vec<u8>,
}

/// What is visible at each pixel.
pub struct Ids {
    pub width: u32,
    pub height: u32,
    /// Body and face, both one higher than in `Id`. Zeros where there is nothing.
    pub data: Vec<[u32; 2]>,
}

/// The number of the face that a section makes. It is the same for every body.
pub const CAP: u32 = u32::MAX - 1;

impl Ids {
    pub fn iter(&self) -> impl Iterator<Item = Option<(u32, u32)>> {
        self.data.iter().map(|&[body, face]| (body > 0).then(|| (body - 1, face - 1)))
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    clip: Mat4,
    view: Mat4,
    pixels: [f32; 2],
    pixels_per_mm: f32,
    edge_width: f32,
    edge_bias: f32,
    highlight_count: u32,
    pass: u32,
    finish: u32,
    edge_strength: f32,
    veil: f32,
    /// The placed body, and its face, its edge with the top bit, or all bits for the whole body.
    hovered: [u32; 2],
    /// For each direction of the floor: the cell at the top left pixel, cells per pixel right and down, and the reach.
    floor: [[f32; 4]; 2],
    /// Normal and offset of the section, relative to the scene's center.
    cut: [f32; 4],
    accent: [f32; 4],
    grid: [f32; 4],
    edge: [f32; 4],
    /// Of all cuts. Without alpha, each has that of its body.
    paint: [f32; 4],
    outlined: u32,
    flat_faces: u32,
    beside: f32,
    outward: f32,
}

/// Covers one body's cut.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Cap {
    corner: [f32; 3],
    color: u32,
    across: [f32; 3],
    id: u32,
    up: [f32; 3],
    highlighted: u32,
    /// Of the lines of its hatching, in mm.
    spacing: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuInstance {
    rows: [[f32; 4]; 3],
    color: u32,
    state: u32,
    first_face: u32,
    first_segment: u32,
    id: u32,
    size: f32,
    pad: [u32; 2],
}

/// Bodies that were uploaded together and share buffers.
struct Batch {
    vertices: [Option<ID3D11Buffer>; 3],
    indices: ID3D11Buffer,
    /// Face colors, edge points, segments.
    tables: [Option<ID3D11ShaderResourceView>; 3],
    /// If it is on its own.
    body: Option<Geometry>,
}

struct Loaded {
    batch: Arc<Batch>,
    first_vertex: i32,
    first_index: u32,
    indices: u32,
    first_face: u32,
    first_segment: u32,
    segments: u32,
    /// Runs of triangles that are near each other: how many indices, and a ball around them. Only for a tidied STL.
    blocks: Vec<(u32, DVec3, f64)>,
}

/// What a picture, or a part of it, can show.
struct Sight {
    middle: DVec3,
    axes: DMat3,
    half: DVec2,
    /// 1 for what the section keeps, and -1 for what it cuts away.
    section: Option<(Section, f64)>,
}

impl Sight {
    /// Of a part of the picture, which may stick out of it.
    fn new(view: &View, (left, top): (i32, i32), width: u32, height: u32) -> Self {
        let size = DVec2::new(width.into(), height.into());
        let middle = view.camera.point(DVec2::new(left.into(), top.into()) + size / 2., view.width, view.height);
        let half = size / 2. * view.camera.height / f64::from(view.height);
        Self { middle, axes: view.camera.axes, half, section: view.section.map(|s| (s, 1.)) }
    }

    /// Whether anything in this ball may be seen.
    fn sees(&self, (at, radius): (DVec3, f64)) -> bool {
        let away = self.axes.transpose() * (at - self.middle);
        away.truncate().abs().cmple(self.half + radius).all() && self.section.is_none_or(|(s, side)| s.above(at) * side <= radius)
    }
}

/// Which instances of one body to draw, as a range of `Prepared::order`.
struct Run {
    body: usize,
    first: u32,
    count: u32,
}

/// Instances, sorted by body.
struct Drawn {
    order: ID3D11Buffer,
    runs: Vec<Run>,
}

/// The exact lines of the cuts, as `edge_vs` wants them.
struct Lines {
    /// How many outlines there were.
    of: usize,
    tables: [Option<ID3D11ShaderResourceView>; 5],
    order: ID3D11Buffer,
    /// How many pieces each body has.
    pieces: Vec<u32>,
}

/// Everything needed to draw one section.
struct Cuts {
    plane: (DVec3, f64),
    /// Of what is kept, and of what is cut away, at least a part.
    sides: [Drawn; 2],
    lines: Option<Lines>,
    caps: Option<ID3D11ShaderResourceView>,
    order: ID3D11Buffer,
    /// 0, 1, 2 and so on, one for each cap.
    numbers: ID3D11Buffer,
    /// Cut bodies, and cut bodies without an inside, which cannot be filled.
    bodies: [Vec<u32>; 2],
    /// Bodies whose cuts do not overlap, and which of the caps are theirs.
    groups: Vec<(Vec<Run>, Range<u32>)>,
}

struct Prepared {
    instances: Option<ID3D11ShaderResourceView>,
    highlights: Option<ID3D11ShaderResourceView>,
    highlight_count: u32,
    all: Drawn,
    /// Positions on the graphics card are relative to this point.
    center: DVec3,
    /// Around every visible instance: its middle and radius.
    balls: Vec<Option<(DVec3, f64)>>,
    /// From the center to the end of the model.
    reach: f64,
    /// What is nearer to the section than this lies in it.
    beside: f64,
    cuts: Option<Cuts>,
    /// Whether a picture shows this. It is also made when somebody only asks what is under the mouse.
    drawn: bool,
}

/// From corner to corner of a body as it is placed. An STL file in meters is enlarged 1000 times.
fn size(bounds: &[Option<(DVec3, DVec3)>], instance: &Instance) -> f64 {
    bounds[instance.body].map_or(0., |(low, high)| low.distance(high) * instance.world.matrix3.x_axis.length())
}

impl Cuts {
    /// How many bodies have their exact lines on the card.
    fn traced(&self) -> usize {
        self.lines.as_ref().map_or(0, |l| l.of)
    }
}

impl Prepared {
    fn kept(&self, view: &View) -> &Drawn {
        self.cuts.as_ref().filter(|_| view.section.is_some()).map_or(&self.all, |cuts| &cuts.sides[0])
    }

    /// The section's normal and offset, relative to the center.
    fn cut(&self, section: &Section) -> (DVec3, f64) {
        (section.normal(), -section.above(self.center))
    }
}

pub struct Scene {
    pub instances: Vec<Instance>,
    /// From an STL file, whose sizes are never called exact.
    mesh: bool,
    placed: Vec<Vec<u32>>,
    geometry: Vec<Option<Geometry>>,
    /// Where the section cuts a placed body: the plane in the body's own coordinates, the lines, and the faces that it
    /// makes. For measuring only.
    pub outline: BTreeMap<u32, (Section, Geometry)>,
    bounds: Vec<Option<(DVec3, DVec3)>>,
    /// Whether a body has an inside. Worked out when it is cut for the first time.
    closed: Vec<Option<bool>>,
    /// Whether all triangles of an STL are the wrong way round. Worked out for its first section.
    inward: Option<bool>,
    loaded: Vec<Option<Loaded>>,
    /// Bodies to upload before the next picture.
    waiting: BTreeSet<usize>,
    show: Show,
    prepared: Option<Prepared>,
    /// What `loaded` and `prepared` belong to.
    device: Option<ID3D11Device>,
}

/// How far along the line of sight a triangle is, if that goes through it. The corners are relative to a point of the line.
fn crossing([a, b, c]: [DVec3; 3], toward_viewer: DVec3) -> Option<f64> {
    // On which side of each edge the line passes. A little beyond the edge still counts, for lines between two triangles.
    let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| p.cross(q).dot(toward_viewer));
    let area: f64 = sides.iter().sum();
    let inside = area != 0. && sides.iter().all(|s| s / area > -1e-3);
    inside.then(|| (a * sides[1] + b * sides[2] + c * sides[0]).dot(toward_viewer) / area)
}

impl Scene {
    pub fn new(structure: &Structure) -> Self {
        let instances = structure.instances();
        let mut placed = vec![Vec::new(); structure.bodies.len()];
        for (i, instance) in instances.iter().enumerate() {
            placed[instance.body].push(i as u32);
        }
        let show = Show { hidden: instances.iter().map(|i| i.hidden).collect(), ..Default::default() };
        let count = structure.bodies.len();
        let loaded = (0..count).map(|_| None).collect();
        Self { placed, outline: BTreeMap::new(), geometry: vec![None; count], bounds: vec![None; count], closed: vec![None; count], inward: None, loaded, waiting: BTreeSet::new(), show, prepared: None, device: None, mesh: structure.mesh, instances }
    }

    pub fn of(model: &Model) -> Self {
        let mut scene = Self::new(&model.structure);
        model.geometry.iter().flatten().for_each(|g| scene.add(g.clone()));
        scene
    }

    /// Replaces any earlier version of the same body.
    pub fn add(&mut self, geometry: Geometry) {
        let body = geometry.header.body as usize;
        if body < self.geometry.len() {
            self.bounds[body] = geometry.bounds();
            self.closed[body] = None;
            self.inward = None;
            self.geometry[body] = Some(geometry);
            self.waiting.insert(body);
            self.prepared = None;
        }
    }

    /// Takes over the placements, after `Structure::set_units`.
    pub fn place(&mut self, structure: &Structure) {
        self.instances = structure.instances();
        self.outline.clear();
        self.prepared = None;
    }

    /// Gives its memory on the graphics card back. The next picture brings everything there again.
    pub fn rest(&mut self) {
        self.device = None;
        self.loaded.fill_with(|| None);
        self.prepared = None;
    }

    /// Since the last picture. The exact lines of a cut arrive later than the cut.
    pub fn changed(&self) -> bool {
        self.prepared.as_ref().is_none_or(|p| !p.drawn || p.cuts.as_ref().is_some_and(|cuts| cuts.traced() != self.outline.len()))
    }

    pub fn show(&self) -> &Show {
        &self.show
    }

    pub fn set_show(&mut self, show: Show) {
        if show != self.show {
            self.show = show;
            self.prepared = None;
        }
    }

    /// The bodies that the section of the last picture cuts, and which of them could not be filled, as they have holes.
    pub fn cuts(&self) -> (Vec<Id>, Vec<Id>) {
        let bodies = self.prepared.as_ref().and_then(|p| p.cuts.as_ref()).map_or([&[][..]; 2], |c| [&c.bodies[0], &c.bodies[1]]);
        let [cut, open] = bodies.map(|b| b.iter().copied().map(Id::Body).collect());
        (cut, open)
    }

    pub fn geometry(&self, instance: u32) -> Option<&Geometry> {
        let body = self.instances.get(instance as usize)?.body;
        self.geometry[body].as_ref()
    }

    /// The nearest edge of these faces that is within `reach` pixels and can be seen. `front` is the face at a pixel.
    fn near_edge(&self, view: &View, faces: impl IntoIterator<Item = (u32, u32)>, pixel: DVec2, reach: f64, front: impl Fn(DVec2) -> Option<(u32, u32)>) -> Option<Pick> {
        let toward = view.camera.axes.z_axis;
        let through = view.camera.point(pixel, view.width, view.height);
        // An edge lies on the faces it belongs to, so only what is clearly nearer hides it.
        let two_pixels = 2. * view.camera.height / f64::from(view.height);
        let section = view.section.map(|mut s| { s.offset += self.beside(); s });
        let hidden = |at: DVec2, point: DVec3| front(at).and_then(|face| self.hit(face, point, toward, view.section)).is_some_and(|hit| (hit - point).dot(toward) > two_pixels);
        let mut best: Option<(f64, Pick)> = None;
        for (body, face) in faces {
            let (Some(g), world) = (self.geometry(body), self.instances[body as usize].world) else { continue };
            let Some(face) = g.faces().get(face as usize) else { continue };
            let near = self.near(body, through, [view.camera.axes.x_axis, view.camera.axes.y_axis], reach * view.camera.height / f64::from(view.height));
            for &e in &g.face_edges()[face.first_edge as usize..][..face.edge_count as usize] {
                let edge = g.edges()[e as usize];
                let points = &g.edge_points()[edge.first_point as usize..][..edge.point_count as usize];
                for pair in points.windows(2).filter(|pair| near(pair)) {
                    let pair = [pair[0], pair[1]].map(|p| world.transform_point3(g.origin() + DVec3::from(p.map(f64::from))));
                    let Some([from, to]) = section.map_or(Some(pair), |s| s.kept(pair)) else { continue };
                    let [a, b] = [from, to].map(|p| view.camera.pixel(p, view.width, view.height));
                    let along = ((pixel - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0., 1.);
                    let (at, point) = (a.lerp(b, along), from.lerp(to, along));
                    let distance = at.distance(pixel);
                    if distance <= reach && best.is_none_or(|(d, _)| distance < d) && !hidden(at, point) {
                        best = Some((distance, Pick { id: Id::Edge(body, e), point }));
                    }
                }
            }
        }
        best.map(|(_, pick)| pick)
    }

    /// Whether the box around some points of a body is within `reach` mm of a line of sight, seen along it. Rounded in favor
    /// of yes, and ten times as fast as looking exactly: a face can have a million triangles, for every move of the mouse.
    fn near(&self, body: u32, through: DVec3, sides: [DVec3; 2], reach: f64) -> impl Fn(&[[f32; 3]]) -> bool {
        let instance = &self.instances[body as usize];
        let (world, origin) = (instance.world, self.geometry(body).map_or(DVec3::ZERO, Geometry::origin));
        let start = world.transform_point3(origin) - through;
        let far = self.bounds[instance.body].map_or(0., |(low, high)| (low - origin).abs().max((high - origin).abs()).length());
        let rows = sides.map(|side| (world.matrix3.transpose() * side).extend(side.dot(start)));
        let reach = rows.map(|row| (reach + 1e-6 * (row.truncate().length() * far + row.w.abs())) as f32);
        let rows = rows.map(|row| row.as_vec4());
        move |points| {
            (0..2).all(|i| {
                let (low, high) = points.iter().map(|p| rows[i].dot(Vec3::from(*p).extend(1.))).fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)));
                // `hit` looks a little beyond the edges of a triangle.
                let spare = reach[i] + (high - low) * 0.004;
                low <= spare && high >= -spare
            })
        }
    }

    /// What is nearer to a section than this lies in it: in the picture, for the numbers and for the kernel. As little as 32 bits
    /// allow. With them, the card puts a point of a face at most half as far beside it.
    pub fn beside(&self) -> f64 {
        if let Some(prepared) = &self.prepared {
            return prepared.beside;
        }
        let boxes = self.instances.iter().filter_map(|i| Some((self.bounds[i.body]?, i.world)));
        let all = extent(boxes.flat_map(|((low, high), world)| corners(low, high).map(|p| world.transform_point3(p))));
        all.map_or(0., |(low, high)| {
            // The numbers in an STL file count from its origin, and those of the others from the middle of each body.
            let far = if self.mesh { low.abs().max(high.abs()).max_element() } else { 0. };
            (2.5e-7 * far.max(low.distance(high) / 2.)).max(1e-7) // OCCT sees no less
        })
    }

    /// The same section, which knows what lies in it.
    pub fn level(&self, mut section: Section) -> Section {
        section.beside = self.beside();
        section
    }

    /// Where the line of sight through `through` first meets what is left of this face.
    pub fn hit(&self, (body, face): (u32, u32), through: DVec3, toward_viewer: DVec3, section: Option<Section>) -> Option<DVec3> {
        let away = |s: Section, along: f64| s.above(through + toward_viewer * along);
        if let (Some(section), CAP) = (section, face) {
            let along = -away(section, 0.) / section.normal().dot(toward_viewer);
            return along.is_finite().then(|| through + toward_viewer * along);
        }
        let (g, world) = (self.geometry(body)?, self.instances.get(body as usize)?.world);
        let face = g.faces().get(face as usize)?;
        let point = |i: u32| world.transform_point3(g.origin() + DVec3::from(g.positions()[i as usize].map(f64::from))) - through;
        let (triangles, _) = g.indices()[face.first_index as usize..][..face.index_count as usize].as_chunks::<3>();
        let near = self.near(body, through, toward_viewer.any_orthonormal_pair().into(), 0.);
        let distances = triangles.iter().filter(|t| near(&t.map(|i| g.positions()[i as usize]))).filter_map(|t| crossing(t.map(point), toward_viewer));
        distances.filter(|&d| section.is_none_or(|s| away(s, d) <= self.beside())).max_by(f64::total_cmp).map(|d| through + toward_viewer * d)
    }

    /// The face that the section makes at this point of it, once the kernel has sent its outline.
    fn cut_face(&self, body: u32, point: DVec3) -> Option<Id> {
        let (plane, g) = self.outline.get(&body)?;
        let there = self.instances[body as usize].world.inverse().transform_point3(point) - g.origin();
        let corner = |i: u32| DVec3::from(g.positions()[i as usize].map(f64::from)) - there;
        let here = |face: &Face| g.indices()[face.first_index as usize..][..face.index_count as usize].as_chunks::<3>().0.iter().any(|t| crossing(t.map(corner), plane.normal()).is_some());
        (0..).zip(g.faces()).find(|(_, face)| here(face)).map(|(f, _)| Id::CutFace(body, f))
    }

    /// Of the faces that have none of their own.
    fn color(&self, instance: &Instance) -> u32 {
        match self.show.colors {
            Colors::Parts => distinct_color(instance.body),
            _ if instance.color == 0 => PLAIN,
            _ => instance.color,
        }
    }

    /// Of the inside. If all faces have the same color, it is meant for the whole body.
    fn inner_color(&self, instance: &Instance) -> u32 {
        let faces = self.geometry[instance.body].as_ref().map_or(&[][..], |g| g.faces());
        match faces.first() {
            Some(first) if first.color != 0 && self.show.colors != Colors::Parts && faces.iter().all(|f| f.color == first.color) => first.color,
            _ => self.color(instance),
        }
    }

    pub fn visible(&self) -> impl Iterator<Item = u32> {
        (0..self.instances.len() as u32).filter(|&i| !self.show.hidden[i as usize])
    }

    /// The size of a placed body, and whether it is exact. A turned or unfinished body is measured by its triangles.
    pub fn envelope(&self, instance: u32) -> Option<(DVec3, DVec3, bool)> {
        let Instance { world, body, .. } = &self.instances[instance as usize];
        let g = self.geometry[*body].as_ref()?;
        // Moves and quarter turns: the box of the turned body is the turned box.
        let straight = world.matrix3.to_cols_array().iter().all(|v| v.abs() < 1e-12 || (v.abs() - 1.).abs() < 1e-12);
        let exact = straight && !g.mesh_based() && g.header.low != g.header.high;
        let points: Vec<DVec3> = if straight {
            self.points(&[Id::Body(instance)])
        } else {
            g.positions().iter().map(|p| world.transform_point3(g.origin() + DVec3::from(p.map(f64::from)))).collect()
        };
        extent(points).map(|(low, high)| (low, high, exact))
    }

    /// Corner points around everything that is shown, or around the bodies, faces and edges given.
    pub fn points(&self, of: &[Id]) -> Vec<DVec3> {
        let all: Vec<Id>;
        let of = if of.is_empty() {
            all = self.visible().map(Id::Body).collect();
            &all
        } else {
            of
        };
        let mut out = Vec::new();
        for id in of {
            let Some(instance) = self.instances.get(id.body() as usize) else { continue };
            let cut = matches!(id, Id::Cut(..) | Id::CutFace(..));
            let Some(g) = (if cut { self.outline.get(&id.body()).map(|o| &o.1) } else { self.geometry[instance.body].as_ref() }) else { continue };
            let mut add = |p: DVec3| out.push(instance.world.transform_point3(p));
            match *id {
                Id::Body(_) => self.bounds[instance.body].iter().for_each(|&(low, high)| corners(low, high).into_iter().for_each(&mut add)),
                Id::Face(_, f) | Id::CutFace(_, f) => {
                    let Some(face) = g.faces().get(f as usize) else { continue };
                    for &i in &g.indices()[face.first_index as usize..][..face.index_count as usize] {
                        add(g.origin() + DVec3::from(g.positions()[i as usize].map(f64::from)));
                    }
                }
                Id::Edge(_, e) | Id::Cut(_, e) => {
                    let Some(edge) = g.edges().get(e as usize) else { continue };
                    for p in &g.edge_points()[edge.first_point as usize..][..edge.point_count as usize] {
                        add(g.origin() + DVec3::from(p.map(f64::from)));
                    }
                }
            }
        }
        out
    }
}

pub struct Renderer {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub software: bool,
    surface_vs: ID3D11VertexShader,
    screen_vs: ID3D11VertexShader,
    edge_vs: ID3D11VertexShader,
    /// These four once more for an STL with a section.
    surface_ps: [ID3D11PixelShader; 2],
    id_ps: [ID3D11PixelShader; 2],
    layers_ps: [ID3D11PixelShader; 2],
    ghost_ps: [ID3D11PixelShader; 2],
    blend_ps: ID3D11PixelShader,
    floor_ps: ID3D11PixelShader,
    edge_ps: ID3D11PixelShader,
    inside_vs: ID3D11VertexShader,
    inside_ps: ID3D11PixelShader,
    cap_vs: ID3D11VertexShader,
    cap_ps: ID3D11PixelShader,
    cap_id_ps: ID3D11PixelShader,
    surface_layout: ID3D11InputLayout,
    edge_layout: ID3D11InputLayout,
    frame: ID3D11Buffer,
    rasterizer: ID3D11RasterizerState,
    /// The same, with everything as deep as it is.
    level: ID3D11RasterizerState,
    depth_write: ID3D11DepthStencilState,
    depth_read: ID3D11DepthStencilState,
    depth_off: ID3D11DepthStencilState,
    find_inside: ID3D11DepthStencilState,
    fill_inside: ID3D11DepthStencilState,
    over: ID3D11BlendState,
    layers: ID3D11BlendState,
    targets: Option<Targets>,
}

struct Targets {
    width: u32,
    height: u32,
    color: Target,
    depth: ID3D11DepthStencilView,
    /// `depth` also has a stencil.
    stencil: bool,
    /// The finished picture, one sample per pixel.
    resolved: ID3D11Texture2D,
    layers: Option<[Target; 2]>,
}

struct Target {
    texture: ID3D11Texture2D,
    view: ID3D11RenderTargetView,
    /// For the ones that a later step reads.
    read: Option<ID3D11ShaderResourceView>,
}

/// Runs a Direct3D "create" call, which returns its result through a pointer.
pub fn made<T>(create: impl FnOnce(*mut Option<T>) -> Result<()>) -> Result<T> {
    let mut out = None;
    create(&mut out)?;
    out.ok_or_else(windows::core::Error::empty)
}

fn too_large<E>(_: E) -> windows::core::Error {
    windows::Win32::Foundation::E_OUTOFMEMORY.into()
}

impl Renderer {
    /// `software` draws without a graphics card, as also happens when there is none.
    pub fn new(software: bool) -> Result<Self> {
        let create = |kind| -> Result<(ID3D11Device, ID3D11DeviceContext)> {
            let (mut device, mut context) = (None, None);
            // SAFETY: both out pointers are valid for the call.
            unsafe {
                D3D11CreateDevice(
                    None::<&IDXGIAdapter>,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&[D3D_FEATURE_LEVEL_11_0]),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )?;
            }
            Ok((device.ok_or_else(windows::core::Error::empty)?, context.ok_or_else(windows::core::Error::empty)?))
        };
        let hardware = if software { None } else { create(D3D_DRIVER_TYPE_HARDWARE).ok() };
        let software = hardware.is_none();
        let (device, context) = hardware.map_or_else(|| create(D3D_DRIVER_TYPE_WARP), Ok)?;
        Self::with(device, context, software)
    }

    fn with(d: ID3D11Device, context: ID3D11DeviceContext, software: bool) -> Result<Self> {
        let element = |name: &'static std::ffi::CStr, format, slot, instanced| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(name.as_ptr().cast()),
            Format: format,
            InputSlot: slot,
            InputSlotClass: if instanced { D3D11_INPUT_PER_INSTANCE_DATA } else { D3D11_INPUT_PER_VERTEX_DATA },
            InstanceDataStepRate: u32::from(instanced),
            ..Default::default()
        };
        let layout = [
            element(c"POSITION", DXGI_FORMAT_R32G32B32_FLOAT, 0, false),
            element(c"NORMAL", DXGI_FORMAT_R32G32B32_FLOAT, 1, false),
            element(c"FACE", DXGI_FORMAT_R32_UINT, 2, false),
            element(c"INSTANCE", DXGI_FORMAT_R32_UINT, 3, true),
        ];
        let depth = |test: bool, write: bool| D3D11_DEPTH_STENCIL_DESC {
            DepthEnable: test.into(),
            DepthWriteMask: if write { D3D11_DEPTH_WRITE_MASK_ALL } else { D3D11_DEPTH_WRITE_MASK_ZERO },
            DepthFunc: D3D11_COMPARISON_LESS_EQUAL,
            ..Default::default()
        };
        let stencil = |found, op| D3D11_DEPTH_STENCILOP_DESC { StencilFailOp: op, StencilDepthFailOp: op, StencilPassOp: op, StencilFunc: found };
        let with_stencil = |base, side| D3D11_DEPTH_STENCIL_DESC { StencilEnable: true.into(), StencilReadMask: 1, StencilWriteMask: 1, FrontFace: side, BackFace: side, ..base };
        let find_inside = with_stencil(depth(false, false), stencil(D3D11_COMPARISON_ALWAYS, D3D11_STENCIL_OP_INVERT));
        // Leaves zeros, for the next bodies.
        let fill_inside = with_stencil(depth(true, true), stencil(D3D11_COMPARISON_NOT_EQUAL, D3D11_STENCIL_OP_ZERO));
        let mix = |source, destination, source_alpha, destination_alpha| D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: source,
            DestBlend: destination,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: source_alpha,
            DestBlendAlpha: destination_alpha,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let mut over = D3D11_BLEND_DESC::default();
        over.RenderTarget[0] = mix(D3D11_BLEND_SRC_ALPHA, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_INV_SRC_ALPHA);
        let mut layers = D3D11_BLEND_DESC { IndependentBlendEnable: true.into(), ..Default::default() };
        layers.RenderTarget[0] = mix(D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_ONE, D3D11_BLEND_ONE);
        layers.RenderTarget[1] = mix(D3D11_BLEND_ZERO, D3D11_BLEND_INV_SRC_COLOR, D3D11_BLEND_ZERO, D3D11_BLEND_ONE);
        let rasterizer = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            // Edges are as wide as a few pixels, so on a slope they would sink into their own faces. Moving slopes back,
            // and not all edges forward, keeps what is behind a thin sheet hidden.
            SlopeScaledDepthBias: 2.,
            DepthClipEnable: true.into(),
            MultisampleEnable: true.into(),
            ..Default::default()
        };
        let frame = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Frame>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        // SAFETY: every description and shader outlives its call, and `made` passes a valid out pointer.
        unsafe {
            Ok(Self {
                surface_vs: made(|o| d.CreateVertexShader(shader!("surface_vs"), None, Some(o)))?,
                screen_vs: made(|o| d.CreateVertexShader(shader!("screen_vs"), None, Some(o)))?,
                edge_vs: made(|o| d.CreateVertexShader(shader!("edge_vs"), None, Some(o)))?,
                surface_ps: [made(|o| d.CreatePixelShader(shader!("surface_ps"), None, Some(o)))?, made(|o| d.CreatePixelShader(shader!("mesh_surface_ps"), None, Some(o)))?],
                id_ps: [made(|o| d.CreatePixelShader(shader!("id_ps"), None, Some(o)))?, made(|o| d.CreatePixelShader(shader!("mesh_id_ps"), None, Some(o)))?],
                layers_ps: [made(|o| d.CreatePixelShader(shader!("layers_ps"), None, Some(o)))?, made(|o| d.CreatePixelShader(shader!("mesh_layers_ps"), None, Some(o)))?],
                ghost_ps: [made(|o| d.CreatePixelShader(shader!("ghost_ps"), None, Some(o)))?, made(|o| d.CreatePixelShader(shader!("mesh_ghost_ps"), None, Some(o)))?],
                blend_ps: made(|o| d.CreatePixelShader(shader!("blend_ps"), None, Some(o)))?,
                floor_ps: made(|o| d.CreatePixelShader(shader!("floor_ps"), None, Some(o)))?,
                edge_ps: made(|o| d.CreatePixelShader(shader!("edge_ps"), None, Some(o)))?,
                inside_vs: made(|o| d.CreateVertexShader(shader!("inside_vs"), None, Some(o)))?,
                inside_ps: made(|o| d.CreatePixelShader(shader!("inside_ps"), None, Some(o)))?,
                cap_vs: made(|o| d.CreateVertexShader(shader!("cap_vs"), None, Some(o)))?,
                cap_ps: made(|o| d.CreatePixelShader(shader!("cap_ps"), None, Some(o)))?,
                cap_id_ps: made(|o| d.CreatePixelShader(shader!("cap_id_ps"), None, Some(o)))?,
                surface_layout: made(|o| d.CreateInputLayout(&layout, shader!("surface_vs"), Some(o)))?,
                edge_layout: made(|o| d.CreateInputLayout(&layout[3..], shader!("edge_vs"), Some(o)))?,
                frame: made(|o| d.CreateBuffer(&frame, None, Some(o)))?,
                rasterizer: made(|o| d.CreateRasterizerState(&rasterizer, Some(o)))?,
                level: made(|o| d.CreateRasterizerState(&D3D11_RASTERIZER_DESC { SlopeScaledDepthBias: 0., ..rasterizer }, Some(o)))?,
                depth_write: made(|o| d.CreateDepthStencilState(&depth(true, true), Some(o)))?,
                depth_read: made(|o| d.CreateDepthStencilState(&depth(true, false), Some(o)))?,
                depth_off: made(|o| d.CreateDepthStencilState(&depth(false, false), Some(o)))?,
                find_inside: made(|o| d.CreateDepthStencilState(&find_inside, Some(o)))?,
                fill_inside: made(|o| d.CreateDepthStencilState(&fill_inside, Some(o)))?,
                over: made(|o| d.CreateBlendState(&over, Some(o)))?,
                layers: made(|o| d.CreateBlendState(&layers, Some(o)))?,
                device: d,
                context,
                software,
                targets: None,
            })
        }
    }

    /// The driver was updated, restarted or removed. Only a new `Renderer` can draw again.
    pub fn lost(&self) -> bool {
        // SAFETY: a plain question to the device.
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }

    /// Gives back the memory for the last picture. The next one takes a little longer.
    pub fn forget_picture(&mut self) {
        self.targets = None;
    }

    pub fn buffer<T: Pod>(&self, data: &[T], bind: D3D11_BIND_FLAG) -> Result<ID3D11Buffer> {
        let zero = [T::zeroed()];
        let data = if data.is_empty() { &zero } else { data }; // Direct3D has no empty buffers
        let structured = bind == D3D11_BIND_SHADER_RESOURCE;
        let description = D3D11_BUFFER_DESC {
            ByteWidth: size_of_val(data).try_into().map_err(too_large)?,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: bind.0 as u32,
            MiscFlags: if structured { D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32 } else { 0 },
            StructureByteStride: if structured { size_of::<T>() as u32 } else { 0 },
            ..Default::default()
        };
        let initial = D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr().cast(), ..Default::default() };
        // SAFETY: `ByteWidth` is the size of `data`, which outlives the call.
        made(|o| unsafe { self.device.CreateBuffer(&description, Some(&initial), Some(o)) })
    }

    fn table<T: Pod>(&self, data: &[T]) -> Result<Option<ID3D11ShaderResourceView>> {
        let buffer = self.buffer(data, D3D11_BIND_SHADER_RESOURCE)?;
        // SAFETY: a structured buffer needs no description.
        made(|o| unsafe { self.device.CreateShaderResourceView(&buffer, None, Some(o)) }).map(Some)
    }

    /// Many bodies in one go are much faster than one by one.
    fn upload(&self, scene: &mut Scene) -> Result<()> {
        const MOST_VERTICES: usize = 4 << 20;
        let bodies: Vec<Geometry> = scene.waiting.iter().filter_map(|&b| scene.geometry[b].clone()).collect();
        let mut start = 0;
        while start < bodies.len() {
            let (mut end, mut vertices) = (start, 0);
            while end < bodies.len() && vertices < MOST_VERTICES {
                vertices += bodies[end].positions().len();
                end += 1;
            }
            self.upload_batch(scene, &bodies[start..end])?;
            start = end;
        }
        scene.waiting.clear();
        Ok(())
    }

    fn upload_batch(&self, scene: &mut Scene, bodies: &[Geometry]) -> Result<()> {
        /// A large body is on its own, and is not copied: that would take another gigabyte for ten million triangles.
        fn joined<'a, T: Pod>(bodies: &'a [Geometry], part: impl Fn(&'a Geometry) -> &'a [T]) -> Cow<'a, [T]> {
            if let [one] = bodies { part(one).into() } else { bodies.iter().flat_map(part).copied().collect::<Vec<_>>().into() }
        }
        let (mut first_vertex, mut first_index) = (0, 0);
        let (mut face_of, mut colors) = (Vec::<u32>::new(), Vec::<u32>::new());
        let (mut points, mut segments) = (Vec::<[f32; 3]>::new(), Vec::<[u32; 3]>::new());
        let mut starts = Vec::new();
        for g in bodies {
            starts.push((first_vertex as i32, first_index as u32, colors.len() as u32, segments.len() as u32));
            face_of.resize(first_vertex + g.positions().len(), 0);
            let mut looks = vec![Vec3::ZERO; g.edges().len()];
            for (f, face) in g.faces().iter().enumerate() {
                for &i in &g.indices()[face.first_index as usize..][..face.index_count as usize] {
                    face_of[first_vertex + i as usize] = f as u32;
                }
                colors.push(face.color);
                if let ("plane", Some(&corner)) = (FACE_KINDS[face.kind as usize], g.indices().get(face.first_index as usize)) {
                    let normal = Vec3::from(g.normals()[corner as usize]);
                    g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().for_each(|&e| looks[e as usize] += normal);
                }
            }
            // shortcut: not for an STL, which does not know its flat faces. Of what is cut away, edges in the plane are left there
            for ((e, edge), look) in g.edges().iter().enumerate().zip(looks) {
                let first = points.len() as u32 + edge.first_point;
                let look = look.normalize_or_zero().to_array().iter().rev().fold(0, |all, v| all << 10 | (v * 511.) as i32 as u32 & 1023);
                segments.extend((1..edge.point_count).map(|i| [first + i - 1, e as u32, look]));
            }
            points.extend_from_slice(g.edge_points());
            first_vertex += g.positions().len();
            first_index += g.indices().len();
        }
        let body = if let [one] = bodies { Some(one.clone()) } else { None };
        // An STL gets its edges later. Its triangles stay where they are.
        let earlier = body.as_ref().and_then(|b| scene.loaded[b.header.body as usize].as_ref().filter(|l| l.batch.body.as_ref().is_some_and(|old| old.same_triangles(b) && old.faces().len() == 1 && b.faces().len() == 1)));
        let (vertices, indices) = match earlier {
            Some(old) => (old.batch.vertices.clone(), old.batch.indices.clone()),
            None => {
                let vertices = [
                    Some(self.buffer(&joined(bodies, Geometry::positions), D3D11_BIND_VERTEX_BUFFER)?),
                    Some(self.buffer(&joined(bodies, Geometry::normals), D3D11_BIND_VERTEX_BUFFER)?),
                    Some(self.buffer(&face_of, D3D11_BIND_VERTEX_BUFFER)?),
                ];
                (vertices, self.buffer(&joined(bodies, Geometry::indices), D3D11_BIND_INDEX_BUFFER)?)
            }
        };
        let batch = Arc::new(Batch {
            vertices,
            indices,
            body,
            tables: [self.table(&colors)?, self.table(&points)?, self.table(&segments)?],
        });
        let ends = starts.iter().skip(1).map(|s| s.3).chain([segments.len() as u32]);
        // As they come in most files, the triangles of a run are all over the model.
        let mesh = scene.mesh;
        let tidied = |g: &Geometry| mesh && g.positions().len() < g.indices().len();
        for ((g, &(first_vertex, first_index, first_face, first_segment)), end) in bodies.iter().zip(&starts).zip(ends) {
            let (batch, indices) = (batch.clone(), g.indices().len() as u32);
            let around = |run: &[u32]| {
                let (low, high) = extent(run.iter().map(|&i| DVec3::from(g.positions()[i as usize].map(f64::from)))).expect("no run is empty");
                (run.len() as u32, (low + high) / 2., low.distance(high) / 2.)
            };
            let blocks = if tidied(g) { g.indices().chunks(BLOCK).map(around).collect() } else { Vec::new() };
            scene.loaded[g.header.body as usize] = Some(Loaded { batch, first_vertex, first_index, indices, first_face, first_segment, segments: end - first_segment, blocks });
        }
        Ok(())
    }

    fn prepare(&self, scene: &mut Scene, view: &View) -> Result<()> {
        self.prepare_bodies(scene, view)?;
        view.section.map_or(Ok(()), |section| self.cut(scene, &section))
    }

    fn prepare_bodies(&self, scene: &mut Scene, view: &View) -> Result<()> {
        let camera = &view.camera;
        if scene.device.as_ref() != Some(&self.device) {
            scene.device = Some(self.device.clone());
            scene.loaded.fill_with(|| None);
            scene.waiting = (0..scene.geometry.len()).filter(|&b| scene.geometry[b].is_some()).collect();
            scene.prepared = None;
        }
        // The card counts in 32 bits: seven digits, so a point is only good for pictures not too far away from it.
        let good = |center: DVec3| center.distance(camera.target) <= camera.height * 1000.;
        if scene.prepared.as_ref().is_some_and(|p| good(p.center)) {
            return Ok(());
        }
        self.upload(scene)?;
        let middle = extent(scene.points(&[])).map_or(DVec3::ZERO, |(low, high)| (low + high) / 2.);
        let center = if good(middle) { middle } else { camera.target };
        let mut state = vec![if scene.show.colors == Colors::Parts { 8 } else { 0 }; scene.instances.len()];
        let mut highlights: Vec<[u32; 2]> = Vec::new();
        for id in &scene.show.highlighted {
            let Some(state) = state.get_mut(id.body() as usize) else { continue };
            *state |= match *id {
                Id::Body(_) => 1,
                Id::Face(b, f) => {
                    highlights.push([b, f]);
                    2
                }
                Id::Edge(b, e) => {
                    highlights.push([b, e | 1 << 31]);
                    4
                }
                Id::Cut(..) | Id::CutFace(..) => 0,
            };
        }
        // So that a selected face can also be told by the lines around it, and not only by its color.
        let around = |id: &Id| {
            let (&Id::Face(b, f), true) = (id, view.outline) else { return None };
            let g = scene.geometry(b)?;
            let face = g.faces().get(f as usize)?;
            Some(g.face_edges()[face.first_edge as usize..][..face.edge_count as usize].iter().map(move |e| [b, e | 1 << 30]))
        };
        for outline in scene.show.highlighted.iter().filter_map(around).flatten().take(MOST_OUTLINES) {
            state[outline[0] as usize] |= 4;
            highlights.push(outline);
        }
        let mut data = vec![GpuInstance::zeroed(); scene.instances.len()];
        for (i, (instance, out)) in scene.instances.iter().zip(&mut data).enumerate() {
            let (Some(body), Some(geometry)) = (&scene.loaded[instance.body], &scene.geometry[instance.body]) else { continue };
            let at = instance.world.transform_point3(geometry.origin()) - center;
            let m = instance.world.matrix3;
            *out = GpuInstance {
                rows: std::array::from_fn(|r| [m.x_axis[r] as f32, m.y_axis[r] as f32, m.z_axis[r] as f32, at[r] as f32]),
                color: scene.color(instance),
                state: state[i],
                first_face: body.first_face,
                first_segment: body.first_segment,
                id: i as u32,
                size: size(&scene.bounds, instance) as f32,
                pad: [0; 2],
            };
        }
        let ball = |(instance, hidden): (&Instance, &bool)| {
            let (low, high) = scene.bounds[instance.body].filter(|_| !hidden)?;
            let (low, high) = extent(corners(low, high).map(|p| instance.world.transform_point3(p)))?;
            Some(((low + high) / 2., low.distance(high) / 2.))
        };
        let balls: Vec<_> = scene.instances.iter().zip(&scene.show.hidden).map(ball).collect();
        let reach = balls.iter().flatten().map(|(middle, radius)| middle.distance(center) + radius).fold(0., f64::max);
        let all = self.drawn(scene, |_| true)?;
        scene.prepared = Some(Prepared {
            instances: self.table(&data)?,
            highlights: self.table(&highlights)?,
            highlight_count: highlights.len() as u32,
            all,
            center,
            balls,
            reach,
            beside: scene.beside(),
            cuts: None,
            drawn: false,
        });
        Ok(())
    }

    fn drawn(&self, scene: &Scene, wanted: impl Fn(usize) -> bool) -> Result<Drawn> {
        let mut order: Vec<u32> = Vec::new();
        let mut runs = Vec::new();
        for (body, placed) in scene.placed.iter().enumerate().filter(|(b, _)| scene.loaded[*b].is_some()) {
            let first = order.len() as u32;
            order.extend(placed.iter().filter(|&&i| !scene.show.hidden[i as usize] && wanted(i as usize)));
            let count = order.len() as u32 - first;
            if count > 0 {
                runs.push(Run { body, first, count });
            }
        }
        Ok(Drawn { order: self.buffer(&order, D3D11_BIND_VERTEX_BUFFER)?, runs })
    }

    /// Sends the exact lines of the cuts to the card, whenever more of them have arrived.
    fn trace(&self, scene: &mut Scene) -> Result<()> {
        let Some(prepared) = &mut scene.prepared else { return Ok(()) };
        let (center, Some(cuts)) = (prepared.center, &mut prepared.cuts) else { return Ok(()) };
        if cuts.traced() == scene.outline.len() {
            return Ok(());
        }
        let (mut points, mut segments) = (Vec::<[f32; 3]>::new(), Vec::<[u32; 3]>::new());
        let (mut bodies, mut pieces) = (Vec::new(), Vec::new());
        for (&id, (_, g)) in scene.outline.iter().filter(|(id, _)| !scene.show.hidden[**id as usize]) {
            let (instance, first_segment) = (&scene.instances[id as usize], segments.len());
            for (e, edge) in (0..).zip(g.edges()) {
                let first = points.len() as u32 + edge.first_point;
                segments.extend((1..edge.point_count).map(|i| [first + i - 1, e, 0]));
            }
            points.extend(g.edge_points().iter().map(|p| (instance.world.transform_point3(g.origin() + DVec3::from(p.map(f64::from))) - center).as_vec3().to_array()));
            let size = size(&scene.bounds, instance) as f32;
            bodies.push(GpuInstance { rows: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]], first_segment: first_segment as u32, id, size, ..Zeroable::zeroed() });
            pieces.push((segments.len() - first_segment) as u32);
        }
        let numbers: Vec<u32> = (0..bodies.len() as u32).collect();
        let tables = [self.table(&bodies)?, None, None, self.table(&points)?, self.table(&segments)?];
        cuts.lines = Some(Lines { of: scene.outline.len(), tables, order: self.buffer(&numbers, D3D11_BIND_VERTEX_BUFFER)?, pieces });
        Ok(())
    }

    /// Finds the bodies that the section cuts, and what is needed to fill them.
    fn cut(&self, scene: &mut Scene, section: &Section) -> Result<()> {
        let plane = (section.normal(), section.offset);
        let Some(center) = scene.prepared.as_ref().filter(|p| p.cuts.as_ref().is_none_or(|c| c.plane != plane)).map(|p| p.center) else { return Ok(()) };
        let prepared = scene.prepared.as_ref().expect("just looked");
        let (cut, beside, reach) = (prepared.cut(section), prepared.beside, prepared.reach);
        let axes = section.axes();
        if let (true, None, Some(Some(mesh))) = (scene.mesh, scene.inward, scene.geometry.first()) {
            scene.inward = Some(section::inward(mesh));
        }
        let mut found: Vec<(u32, [DVec2; 2])> = Vec::new();
        let mut bodies = [Vec::new(), Vec::new()];
        let mut sides = vec![[true; 2]; scene.instances.len()];
        for i in 0..scene.instances.len() {
            let instance = &scene.instances[i];
            let (Some((low, high)), Some(geometry), false) = (scene.bounds[instance.body], &scene.geometry[instance.body], scene.show.hidden[i]) else { continue };
            let points = corners(low, high).map(|p| instance.world.transform_point3(p) - center);
            let height = |p: &DVec3| p.dot(cut.0) - cut.1;
            let (mut below, mut above) = (points.iter().any(|p| height(p) < -beside), points.iter().any(|p| height(p) > beside));
            // Seen from any other direction than its own axes, a box is larger than what is in it.
            let mut own = section.seen_from(&instance.world);
            if below && above && own.normal().abs().max_element() < 1. - 1e-12 {
                own.offset -= own.normal().dot(geometry.origin());
                let (normal, offset) = (own.normal().as_vec3(), own.offset as f32);
                let beside = (beside / instance.world.matrix3.x_axis.length()) as f32;
                let all = geometry.positions();
                // A few first: near one end of a large STL, almost all points are on one side.
                let reaches = |side: f32| all.iter().step_by(997).chain(all).any(|p| (Vec3::from(*p).dot(normal) - offset) * side > beside);
                (below, above) = (reaches(-1.), reaches(1.));
            }
            sides[i] = [below || !above, above || !below];
            if !below || !above {
                continue;
            }
            bodies[0].push(i as u32);
            if !*scene.closed[instance.body].get_or_insert_with(|| section::closed(geometry)) {
                bodies[1].push(i as u32);
                continue;
            }
            let around = extent(points.map(|p| DVec3::new(p.dot(axes[0]), p.dot(axes[1]), 0.))).expect("eight points");
            let spare = size(&scene.bounds, instance) * 1e-3;
            found.push((i as u32, [around.0.truncate() - spare, around.1.truncate() + spare]));
        }
        let groups = section::groups(&found.iter().map(|f| f.1).collect::<Vec<_>>());
        let mut found: Vec<_> = groups.into_iter().zip(found).collect();
        found.sort_by_key(|(group, (i, _))| (*group, scene.instances[*i as usize].body));
        let mut caps = Vec::with_capacity(found.len());
        let highlighted: HashSet<Id> = scene.show.highlighted.iter().copied().collect();
        let mut parts: Vec<(Vec<Run>, Range<u32>)> = Vec::new();
        for (at, &(group, (i, [low, high]))) in (0..).zip(&found) {
            let instance = &scene.instances[i as usize];
            let to_f32 = |v: DVec3| v.as_vec3().to_array();
            caps.push(Cap {
                // Below the faces that lie in the plane.
                corner: to_f32(cut.0 * (cut.1 - beside) + axes[0] * low.x + axes[1] * low.y),
                color: scene.inner_color(instance),
                across: to_f32(axes[0] * (high.x - low.x)),
                id: i,
                up: to_f32(axes[1] * (high.y - low.y)),
                highlighted: highlighted.contains(&Id::Body(i)).into(),
                // Belongs to the part and not to the picture, so that the lines stay where they are while zooming.
                // Neighbours differ, and a small part also gets a few lines.
                spacing: ((reach / 40.).min(size(&scene.bounds, instance) / 12.) * (1. + 0.35 * f64::from(i / 2 % 3))) as f32,
            });
            if at == 0 || group != found[at as usize - 1].0 {
                parts.push((Vec::new(), at..at));
            }
            let (runs, range) = parts.last_mut().expect("just added");
            range.end += 1;
            match runs.last_mut() {
                Some(run) if run.body == instance.body => run.count += 1,
                _ => runs.push(Run { body: instance.body, first: at, count: 1 }),
            }
        }
        let order: Vec<u32> = found.iter().map(|f| f.1.0).collect();
        let numbers: Vec<u32> = (0..caps.len() as u32).collect();
        let sides = [self.drawn(scene, |i| sides[i][0])?, self.drawn(scene, |i| sides[i][1])?];
        let cuts = Cuts { plane, sides, lines: None, bodies, caps: self.table(&caps)?, order: self.buffer(&order, D3D11_BIND_VERTEX_BUFFER)?, numbers: self.buffer(&numbers, D3D11_BIND_VERTEX_BUFFER)?, groups: parts };
        scene.prepared.as_mut().expect("just looked").cuts = Some(cuts);
        Ok(())
    }

    pub fn texture(&self, width: u32, height: u32, samples: u32, format: DXGI_FORMAT, bind: u32) -> Result<ID3D11Texture2D> {
        let staging = bind == 0;
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
            Usage: if staging { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT },
            BindFlags: bind,
            CPUAccessFlags: if staging { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
            MiscFlags: 0,
        };
        // SAFETY: the description outlives the call.
        made(|o| unsafe { self.device.CreateTexture2D(&description, None, Some(o)) })
    }

    fn target(&self, width: u32, height: u32, samples: u32, format: DXGI_FORMAT, extra: D3D11_BIND_FLAG) -> Result<Target> {
        let texture = self.texture(width, height, samples, format, (D3D11_BIND_RENDER_TARGET | extra).0 as u32)?;
        // SAFETY: without a description the view takes the texture's own format and size.
        let view = made(|o| unsafe { self.device.CreateRenderTargetView(&texture, None, Some(o)) })?;
        let readable = extra == D3D11_BIND_SHADER_RESOURCE;
        // SAFETY: as above.
        let read = readable.then(|| made(|o| unsafe { self.device.CreateShaderResourceView(&texture, None, Some(o)) })).transpose()?;
        Ok(Target { texture, view, read })
    }

    fn depth(&self, width: u32, height: u32, samples: u32, stencil: bool) -> Result<ID3D11DepthStencilView> {
        let format = if stencil { DXGI_FORMAT_D32_FLOAT_S8X24_UINT } else { DXGI_FORMAT_D32_FLOAT };
        let texture = self.texture(width, height, samples, format, D3D11_BIND_DEPTH_STENCIL.0 as u32)?;
        // SAFETY: as in `target`.
        made(|o| unsafe { self.device.CreateDepthStencilView(&texture, None, Some(o)) })
    }

    fn targets(&mut self, view: &View) -> Result<()> {
        let (w, h, stencil) = (view.width, view.height, view.section.is_some());
        if self.targets.as_ref().is_none_or(|t| (t.width, t.height, t.stencil) != (w, h, stencil)) {
            self.targets = None; // free the old ones first
            self.targets = Some(Targets {
                width: w,
                height: h,
                color: self.target(w, h, SAMPLES, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, D3D11_BIND_FLAG(0))?,
                depth: self.depth(w, h, SAMPLES, stencil)?,
                stencil,
                resolved: self.texture(w, h, 1, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, D3D11_BIND_SHADER_RESOURCE.0 as u32)?,
                layers: None,
            });
        }
        if view.style == Style::Transparent && self.targets.as_ref().is_some_and(|t| t.layers.is_none()) {
            let layers = [
                self.target(w, h, SAMPLES, DXGI_FORMAT_R16G16B16A16_FLOAT, D3D11_BIND_SHADER_RESOURCE)?,
                self.target(w, h, SAMPLES, DXGI_FORMAT_R16_FLOAT, D3D11_BIND_SHADER_RESOURCE)?,
            ];
            self.targets.as_mut().expect("just made").layers = Some(layers);
        }
        Ok(())
    }

    /// Draws the picture. Get it with `image`, or use the texture that is returned.
    pub fn draw(&mut self, scene: &mut Scene, view: &View) -> Result<ID3D11Texture2D> {
        self.prepare(scene, view)?;
        self.trace(scene)?;
        self.targets(view)?;
        let prepared = scene.prepared.as_ref().expect("prepared above");
        let targets = self.targets.as_ref().expect("made above");
        let c = &self.context;
        let [r, g, b] = view.palette.background;
        let transparent = view.style == Style::Transparent;
        let cuts = prepared.cuts.as_ref().filter(|_| view.section.is_some());
        let bodies = view.shows_bodies();
        let color = [Some(targets.color.view.clone())];
        let sight = Sight::new(view, (0, 0), view.width, view.height);
        // SAFETY: all objects bound here belong to this device and live until the end of the call.
        unsafe {
            c.ClearRenderTargetView(&targets.color.view, &[r, g, b, 1.]);
            c.ClearDepthStencilView(&targets.depth, D3D11_CLEAR_DEPTH.0 | D3D11_CLEAR_STENCIL.0, 1., 0);
            self.begin(0., 0., view);
            let above = view.floor.is_some_and(|f| f.cell[0].cross(f.cell[1]).dot(view.camera.axes.z_axis) > 0.);
            if above {
                self.floor(prepared, scene, view, &color);
            }

            if bodies && (!transparent || !scene.show.highlighted.is_empty()) {
                self.set_frame(prepared, scene, view, u32::from(transparent));
                c.OMSetRenderTargets(Some(&color), &targets.depth);
                c.OMSetDepthStencilState(&self.depth_write, 0);
                c.OMSetBlendState(None, None, u32::MAX);
                self.surfaces(scene, prepared, prepared.kept(view), &sight, &self.surface_ps);
            }
            self.caps(scene, prepared, view, &sight, (&color, &targets.depth), &self.cap_ps);
            if let (true, Some(cuts), Some(Section { look: Look { ghost: true, .. }, .. })) = (bodies, cuts, view.section) {
                // Its surfaces hide so little that their order does not matter, so it needs no layers.
                self.set_frame_of(prepared, scene, view, 0, true);
                c.OMSetRenderTargets(Some(&color), &targets.depth);
                c.OMSetDepthStencilState(&self.depth_read, 0);
                c.OMSetBlendState(&self.over, None, u32::MAX);
                let away = Sight { section: view.section.map(|s| (s, -1.)), ..sight };
                self.surfaces(scene, prepared, &cuts.sides[1], &away, &self.ghost_ps);
            }
            if let (true, Some([sum, hidden])) = (bodies && transparent, &targets.layers) {
                c.ClearRenderTargetView(&sum.view, &[0.; 4]);
                c.ClearRenderTargetView(&hidden.view, &[1.; 4]);
                c.OMSetRenderTargets(Some(&[Some(sum.view.clone()), Some(hidden.view.clone())]), &targets.depth);
                c.OMSetDepthStencilState(&self.depth_read, 0);
                c.OMSetBlendState(&self.layers, None, u32::MAX);
                self.set_frame(prepared, scene, view, 2);
                self.surfaces(scene, prepared, prepared.kept(view), &sight, &self.layers_ps);

                c.OMSetRenderTargets(Some(&color), None);
                c.OMSetDepthStencilState(&self.depth_off, 0);
                c.OMSetBlendState(&self.over, None, u32::MAX);
                c.PSSetShaderResources(0, Some(&[sum.read.clone(), hidden.read.clone()]));
                c.IASetInputLayout(None);
                c.VSSetShader(&self.screen_vs, None);
                c.PSSetShader(&self.blend_ps, None);
                c.Draw(3, 0);
                c.PSSetShaderResources(0, Some(&[None, None]));
            }
            if bodies && (view.edges || !scene.show.highlighted.is_empty() || matches!(view.hovered, Some(Id::Edge(..)))) {
                self.set_frame(prepared, scene, view, u32::from(!view.edges));
                c.OMSetRenderTargets(Some(&color), &targets.depth);
                c.OMSetDepthStencilState(&self.depth_read, 0);
                c.OMSetBlendState(&self.over, None, u32::MAX);
                self.edges(scene, prepared, prepared.kept(view));
            }
            if let Some(lines) = cuts.and_then(|c| c.lines.as_ref()) {
                // They lie in the plane, which itself is cut away.
                self.set_frame(prepared, scene, &View { section: None, style: Style::Solid, hovered: None, ..*view }, 0);
                c.OMSetRenderTargets(Some(&color), &targets.depth);
                c.OMSetDepthStencilState(&self.depth_read, 0);
                c.OMSetBlendState(&self.over, None, u32::MAX);
                c.IASetInputLayout(&self.edge_layout);
                c.VSSetShader(&self.edge_vs, None);
                c.PSSetShader(&self.edge_ps, None);
                c.VSSetShaderResources(0, Some(&lines.tables));
                c.IASetVertexBuffers(3, 1, Some(&Some(lines.order.clone())), Some(&4), Some(&0));
                for (i, pieces) in (0..).zip(&lines.pieces) {
                    c.DrawInstanced(pieces * 6, 1, 0, i);
                }
            }
            if !above && view.floor.is_some() {
                self.floor(prepared, scene, view, &color);
            }
            c.OMSetRenderTargets(None, None);
            c.ResolveSubresource(&targets.resolved, 0, &targets.color.texture, 0, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB);
        }
        scene.prepared.as_mut().expect("prepared above").drawn = true;
        Ok(targets.resolved.clone())
    }

    /// Which body and face is visible at each pixel. Transparent bodies count as solid.
    pub fn ids(&mut self, scene: &mut Scene, view: &View) -> Result<Ids> {
        self.ids_in(scene, view, (0, 0), view.width, view.height)
    }

    /// The same for a part of the picture, which may stick out of it.
    pub fn ids_in(&mut self, scene: &mut Scene, view: &View, corner: (i32, i32), width: u32, height: u32) -> Result<Ids> {
        Ok(self.ids_and_depth(scene, view, corner, width, height)?.0)
    }

    fn ids_and_depth(&mut self, scene: &mut Scene, view: &View, (left, top): (i32, i32), width: u32, height: u32) -> Result<(Ids, ID3D11DepthStencilView)> {
        self.prepare(scene, view)?;
        let prepared = scene.prepared.as_ref().expect("prepared above");
        let target = self.target(width, height, 1, DXGI_FORMAT_R32G32_UINT, D3D11_BIND_FLAG(0))?;
        let depth = self.depth(width, height, 1, view.section.is_some())?;
        // Under the mouse are only a few of the bodies, and it moves often.
        let sight = Sight::new(view, (left, top), width, height);
        let near = self.drawn(scene, |i| prepared.balls[i].is_some_and(|ball| sight.sees(ball)))?;
        let c = &self.context;
        // SAFETY: as in `draw`.
        unsafe {
            c.ClearRenderTargetView(&target.view, &[0.; 4]);
            c.ClearDepthStencilView(&depth, D3D11_CLEAR_DEPTH.0 | D3D11_CLEAR_STENCIL.0, 1., 0);
            self.begin(-(left as f32), -(top as f32), view);
            c.RSSetState(&self.level);
            self.set_frame(prepared, scene, view, 0);
            let color = [Some(target.view.clone())];
            c.OMSetRenderTargets(Some(&color), &depth);
            c.OMSetDepthStencilState(&self.depth_write, 0);
            c.OMSetBlendState(None, None, u32::MAX);
            if view.shows_bodies() {
                self.surfaces(scene, prepared, &near, &sight, &self.id_ps);
            }
            self.caps(scene, prepared, view, &sight, (&color, &depth), &self.cap_id_ps);
            c.OMSetRenderTargets(None, None);
        }
        Ok((Ids { width, height, data: self.read(&target.texture, width, height, DXGI_FORMAT_R32G32_UINT)? }, depth))
    }

    /// What is under the pointer, or up to `reach` pixels from it if that is an edge.
    pub fn pick(&mut self, scene: &mut Scene, view: &View, pixel: DVec2, reach: u32) -> Result<Option<Pick>> {
        let size = 2 * reach + 1;
        let corner = pixel.floor().as_ivec2() - reach as i32;
        let ids = self.ids_in(scene, view, (corner.x, corner.y), size, size)?;
        let faces: BTreeSet<(u32, u32)> = ids.iter().flatten().collect();
        let front = |at: DVec2| {
            let at = at.floor().as_ivec2() - corner;
            let inside = at.min_element() >= 0 && at.max_element() < size as i32;
            inside.then(|| ids.iter().nth((at.y * size as i32 + at.x) as usize)?).flatten()
        };
        let edge = scene.near_edge(view, faces, pixel, f64::from(reach), front);
        Ok(edge.or_else(|| {
            let (body, face) = ids.iter().nth(ids.data.len() / 2)??;
            let point = scene.hit((body, face), view.camera.point(pixel, view.width, view.height), view.camera.axes.z_axis, view.section)?;
            Some(Pick { id: if face == CAP { scene.cut_face(body, point).unwrap_or(Id::Body(body)) } else { Id::Face(body, face) }, point })
        }))
    }

    /// The point under a pixel. If nothing is there, the point as deep as the nearest thing that is up to `reach` pixels away.
    pub fn depth_near(&mut self, scene: &mut Scene, view: &View, pixel: DVec2, reach: u32) -> Result<Option<DVec3>> {
        for reach in [0, reach] {
            let size = 2 * reach + 1;
            let corner = pixel.floor().as_ivec2() - reach as i32;
            let (ids, depth) = self.ids_and_depth(scene, view, (corner.x, corner.y), size, size)?;
            let away = |i: usize| (IVec2::new(i as i32 % size as i32, i as i32 / size as i32) - reach as i32).length_squared();
            let Some((nearest, _)) = ids.iter().enumerate().filter(|(_, id)| id.is_some()).min_by_key(|(i, _)| away(*i)) else { continue };
            // SAFETY: a plain question to the view.
            let texture = unsafe { depth.GetResource() }?.cast()?;
            // Looking for the triangle would take 20 ms if there are a million.
            let (format, step) = if view.section.is_some() { (DXGI_FORMAT_R32G8X24_TYPELESS, 2) } else { (DXGI_FORMAT_R32_TYPELESS, 1) };
            let depth = f64::from(self.read::<f32>(&texture, size, size, format)?[nearest * step]);
            let (near, far) = view.camera.depths(scene.prepared.as_ref().expect("prepared for the picture").balls.iter().flatten().copied(), view.aspect());
            let through = view.camera.point(pixel, view.width, view.height);
            let toward = view.camera.axes.z_axis;
            return Ok(Some(through + toward * (near + depth * (far - near) - (through - view.camera.target).dot(toward))));
        }
        Ok(None)
    }

    /// The picture that `draw` made last, still on the graphics card.
    pub fn picture(&self) -> Option<ID3D11Texture2D> {
        self.targets.as_ref().map(|t| t.resolved.clone())
    }

    /// The picture that `draw` made last.
    pub fn image(&self) -> Result<Image> {
        let t = self.targets.as_ref().ok_or_else(windows::core::Error::empty)?;
        self.photo(&t.resolved, t.width, t.height)
    }

    /// A picture with nothing behind the model, not even the floor. The colors are already multiplied by the alpha.
    pub fn cut_out(&mut self, scene: &mut Scene, view: &View) -> Result<Image> {
        let mut on = |background| {
            self.draw(scene, &View { floor: None, palette: Palette { background: [background; 3], ..view.palette }, ..*view })?;
            self.image()
        };
        // What shows more of a white background than of a black one is that much transparent.
        let (mut black, white) = (on(0.)?, on(1.)?);
        for (b, w) in black.rgba.as_chunks_mut::<4>().0.iter_mut().zip(white.rgba.as_chunks::<4>().0) {
            b[3] = 255 - (0..3).map(|i| w[i].saturating_sub(b[i])).max().expect("three colors");
        }
        Ok(black)
    }

    /// What is in a texture of four bytes a pixel.
    pub fn photo(&self, texture: &ID3D11Texture2D, width: u32, height: u32) -> Result<Image> {
        Ok(Image { width, height, rgba: self.read(texture, width, height, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB)? })
    }

    /// `T` is a pixel, or a part of one.
    fn read<T: Pod>(&self, texture: &ID3D11Texture2D, width: u32, height: u32, format: DXGI_FORMAT) -> Result<Vec<T>> {
        let copy = self.texture(width, height, 1, format, 0)?;
        let pixel = if matches!(format, DXGI_FORMAT_R32G32_UINT | DXGI_FORMAT_R32G8X24_TYPELESS) { 8 } else { 4 };
        let row = width as usize * pixel / size_of::<T>();
        let mut out = Vec::with_capacity(row * height as usize);
        // SAFETY: Map gives `height` rows of `RowPitch` bytes, of which the first `row` are pixels, until Unmap.
        // They start at a multiple of 16 bytes.
        unsafe {
            self.context.CopyResource(&copy, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..height as usize {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(start.cast::<T>(), row));
            }
            self.context.Unmap(&copy, 0);
        }
        Ok(out)
    }

    unsafe fn begin(&self, left: f32, top: f32, view: &View) {
        let viewport = D3D11_VIEWPORT { TopLeftX: left, TopLeftY: top, Width: view.width as f32, Height: view.height as f32, MaxDepth: 1., ..Default::default() };
        // SAFETY: the caller keeps the device's objects alive.
        unsafe {
            self.context.RSSetViewports(Some(&[viewport]));
            self.context.RSSetState(&self.rasterizer);
            self.context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetConstantBuffers(0, Some(&[Some(self.frame.clone())]));
            self.context.PSSetConstantBuffers(0, Some(&[Some(self.frame.clone())]));
        }
    }

    unsafe fn set_frame(&self, prepared: &Prepared, scene: &Scene, view: &View, pass: u32) {
        // SAFETY: the same.
        unsafe { self.set_frame_of(prepared, scene, view, pass, false) };
    }

    /// `ghost` is what the section cuts away.
    unsafe fn set_frame_of(&self, prepared: &Prepared, scene: &Scene, view: &View, pass: u32, ghost: bool) {
        let side = if ghost { -1. } else { 1. };
        let solid = |[r, g, b]: [f32; 3]| [r, g, b, 1.];
        let camera = &view.camera;
        let pixels_per_mm = f64::from(view.height) / camera.height;
        let (near, far) = camera.depths(prepared.balls.iter().flatten().copied(), view.aspect());
        let frame = Frame {
            clip: camera.clip(prepared.center, (near, far), view.aspect()).transpose(),
            view: Mat4::from_mat3(DMat3::as_mat3(&camera.axes)),
            pixels: [view.width as f32, view.height as f32],
            pixels_per_mm: (pixels_per_mm / f64::from(view.scale)) as f32,
            edge_width: 1.3 * view.scale,
            edge_bias: (0.1 * f64::from(view.scale) / pixels_per_mm / (near - far)) as f32 + 1e-6,
            highlight_count: prepared.highlight_count,
            pass,
            finish: u32::from(scene.show.colors == Colors::Realistic),
            // Seen through each other, full-strength edges would hide the shape.
            edge_strength: if view.style == Style::Transparent { 0.3 } else { 0.85 },
            veil: if ghost { 0.2 } else { 1. },
            hovered: match view.hovered {
                Some(Id::Body(b)) => [b, u32::MAX],
                Some(Id::Face(b, f)) => [b, f],
                Some(Id::Edge(b, e)) => [b, e | 1 << 31],
                Some(Id::Cut(..) | Id::CutFace(..)) | None => [u32::MAX; 2],
            },
            cut: view.section.map_or([0., 0., 0., 1.], |s| {
                let (normal, offset) = prepared.cut(&s);
                (normal * side).extend(offset * side).as_vec4().to_array()
            }),
            accent: solid(view.palette.accent),
            grid: solid(view.palette.grid),
            edge: solid(view.palette.edge),
            paint: if view.section.is_some_and(|s| s.look.contrast) { solid(view.palette.cut) } else { [0.; 4] },
            outlined: view.outline.into(),
            flat_faces: scene.mesh.into(),
            beside: prepared.beside as f32,
            outward: if scene.inward == Some(true) { -1. } else { 1. },
            floor: view.floor.map_or([[0.; 4]; 2], |f| floor_lines(&f, view).map(|line| line.map(|v| v as f32))),
        };
        // SAFETY: the buffer is exactly one `Frame` long.
        unsafe { self.context.UpdateSubresource(&self.frame, 0, None, (&raw const frame).cast(), 0, 0) };
    }

    /// The floor is below everything, so it is drawn first when seen from above, and last when seen from below.
    unsafe fn floor(&self, prepared: &Prepared, scene: &Scene, view: &View, color: &[Option<ID3D11RenderTargetView>]) {
        let c = &self.context;
        // SAFETY: as in `draw`.
        unsafe {
            self.set_frame(prepared, scene, view, 0);
            c.OMSetRenderTargets(Some(color), None);
            c.OMSetDepthStencilState(&self.depth_off, 0);
            c.OMSetBlendState(&self.over, None, u32::MAX);
            c.IASetInputLayout(None);
            c.VSSetShader(&self.screen_vs, None);
            c.PSSetShader(&self.floor_ps, None);
            c.Draw(3, 0);
        }
    }

    unsafe fn surfaces(&self, scene: &Scene, prepared: &Prepared, drawn: &Drawn, sight: &Sight, pixel_shader: &[ID3D11PixelShader; 2]) {
        let c = &self.context;
        // SAFETY: the strides match the layouts, and every range was computed from the uploaded data.
        unsafe {
            c.IASetInputLayout(&self.surface_layout);
            c.VSSetShader(&self.surface_vs, None);
            c.PSSetShader(&pixel_shader[usize::from(scene.mesh && sight.section.is_some())], None);
            self.runs(scene, prepared, (&drawn.order, &drawn.runs), |body, run| self.triangles(scene, body, run, sight));
        }
    }

    /// Of a large mesh only what can be seen, and the nearest first. Then most of what is hidden is never lit.
    unsafe fn triangles(&self, scene: &Scene, body: &Loaded, run: &Run, sight: &Sight) {
        // SAFETY: the blocks together are exactly the body's indices.
        let draw = |indices: u32, first: u32| unsafe { self.context.DrawIndexedInstanced(indices, run.count, body.first_index + first, body.first_vertex, run.first) };
        if body.blocks.is_empty() {
            return draw(body.indices, 0);
        }
        let world = &scene.instances[0].world; // an STL is one body in one place
        let scale = world.matrix3.x_axis.length();
        let balls = body.blocks.iter().map(|(_, middle, radius)| (world.transform_point3(*middle), radius * scale));
        let mut seen: Vec<(f64, usize)> = balls.enumerate().filter(|(_, ball)| sight.sees(*ball)).map(|(i, (at, _))| (at.dot(sight.axes.z_axis), i)).collect();
        seen.sort_by(|a, b| b.0.total_cmp(&a.0));
        seen.iter().for_each(|&(_, i)| draw(body.blocks[i].0, (i * BLOCK) as u32));
    }

    unsafe fn edges(&self, scene: &Scene, prepared: &Prepared, drawn: &Drawn) {
        let c = &self.context;
        // SAFETY: as in `surfaces`.
        unsafe {
            c.IASetInputLayout(&self.edge_layout);
            c.VSSetShader(&self.edge_vs, None);
            c.PSSetShader(&self.edge_ps, None);
            self.runs(scene, prepared, (&drawn.order, &drawn.runs), |body, run| {
                c.DrawInstanced(body.segments * 6, run.count, 0, run.first);
            });
        }
    }

    /// Fills what the section has cut open.
    unsafe fn caps(&self, scene: &Scene, prepared: &Prepared, view: &View, sight: &Sight, (color, depth): (&[Option<ID3D11RenderTargetView>], &ID3D11DepthStencilView), pixel_shader: &ID3D11PixelShader) {
        let (Some(cuts), Some(section)) = (&prepared.cuts, view.section) else { return };
        // From behind, the body itself is in front of its cut.
        if view.style == Style::Solid && !section.look.only && section.normal().dot(view.camera.axes.z_axis) < 0. {
            return;
        }
        let c = &self.context;
        // SAFETY: as in `surfaces`. `numbers` has one number for each cap.
        unsafe {
            self.set_frame(prepared, scene, view, 0);
            c.OMSetBlendState(None, None, u32::MAX);
            for (runs, caps) in &cuts.groups {
                c.OMSetRenderTargets(None, depth);
                c.OMSetDepthStencilState(&self.find_inside, 0);
                c.IASetInputLayout(&self.surface_layout);
                c.VSSetShader(&self.inside_vs, None);
                c.PSSetShader(&self.inside_ps, None);
                self.runs(scene, prepared, (&cuts.order, runs), |body, run| self.triangles(scene, body, run, sight));
                c.OMSetRenderTargets(Some(color), depth);
                c.OMSetDepthStencilState(&self.fill_inside, 0);
                c.IASetInputLayout(&self.edge_layout);
                c.VSSetShader(&self.cap_vs, None);
                c.PSSetShader(pixel_shader, None);
                c.VSSetShaderResources(0, Some(slice::from_ref(&cuts.caps)));
                c.IASetVertexBuffers(3, 1, Some(&Some(cuts.numbers.clone())), Some(&4), Some(&0));
                c.DrawInstanced(6, caps.len() as u32, 0, caps.start);
            }
        }
    }

    unsafe fn runs(&self, scene: &Scene, prepared: &Prepared, (order, runs): (&ID3D11Buffer, &[Run]), mut draw: impl FnMut(&Loaded, &Run)) {
        let mut bound: Option<&Arc<Batch>> = None;
        for run in runs {
            let Some(body) = &scene.loaded[run.body] else { continue };
            if bound.is_none_or(|b| !Arc::ptr_eq(b, &body.batch)) {
                let [colors, points, segments] = body.batch.tables.clone();
                let tables = [prepared.instances.clone(), prepared.highlights.clone(), colors, points, segments];
                let [positions, normals, faces] = body.batch.vertices.clone();
                let buffers = [positions, normals, faces, Some(order.clone())];
                // SAFETY: all of them belong to this device, and the strides match the layouts.
                unsafe {
                    self.context.VSSetShaderResources(0, Some(&tables));
                    self.context.IASetVertexBuffers(0, 4, Some(buffers.as_ptr()), Some([12, 12, 4, 4].as_ptr()), Some([0; 4].as_ptr()));
                    self.context.IASetIndexBuffer(&body.batch.indices, DXGI_FORMAT_R32_UINT, 0);
                }
                bound = Some(&body.batch);
            }
            draw(body, run);
        }
    }
}

/// In a parallel projection the cell under a pixel changes by the same amount from each pixel to the next.
fn floor_lines(floor: &Floor, view: &View) -> [[f64; 4]; 2] {
    let normal = floor.cell[0].cross(floor.cell[1]).normalize();
    let toward = view.camera.axes.z_axis;
    let at = |x: f64, y: f64| {
        let p = view.camera.point(DVec2::new(x, y), view.width, view.height) - floor.middle;
        p - toward * (p.dot(normal) / toward.dot(normal))
    };
    let (start, right, down) = (at(0., 0.), at(1., 0.), at(0., 1.));
    if toward.dot(normal).abs() < 0.01 {
        return [[0.; 4]; 2]; // seen from the side it is only a line
    }
    floor.cell.map(|cell| {
        let along = cell / cell.length_squared();
        [start.dot(along), (right - start).dot(along), (down - start).dot(along), floor.reach]
    })
}

/// Colors that differ for the first few dozen parts and are never dark or gray.
pub fn distinct_color(n: usize) -> u32 {
    let hue = (n as f64 * 0.618_033_988_75 + 0.55).fract() * 6.;
    let (saturation, value) = [(0.55, 0.88), (0.75, 0.78), (0.40, 0.95)][n / 5 % 3];
    let channel = |shift: f64| {
        let k = (shift + hue) % 6.;
        ((value - value * saturation * k.min(4. - k).clamp(0., 1.)) * 255.) as u32
    };
    channel(5.) | channel(3.) << 8 | channel(1.) << 16 | 0xff << 24
}

pub fn png(image: &Image) -> std::result::Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let rgb: Vec<u8> = cast_slice::<u8, [u8; 4]>(&image.rgba).iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    encoder.write_header()?.write_image_data(&rgb)?;
    Ok(out)
}
