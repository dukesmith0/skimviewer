use glam::DAffine3;
use skimview_core::camera::Camera;
use skimview_core::load::Kernel;
use skimview_core::model::{FACE_FAILED, Face, Geometry, Header, Model, Node, aligned};
use skimview_core::render::{CAP, Palette, Renderer, Scene, Style, View};
use skimview_core::section::Section;
use skimview_core::stl;
use std::path::Path;

#[allow(dead_code)] // not every test program uses it
pub fn model(name: &str) -> Model {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name).with_extension("skim");
    skimview_core::load::open(&path, false, &mut |_| true).unwrap()
}

/// An STL file with every body.
#[allow(dead_code)] // not every test program uses it
pub fn exported(model: &Model) -> Vec<u8> {
    stl::write(model, &(0..model.structure.instances().len() as u32).collect::<Vec<_>>()).unwrap()
}

/// A saved model as it would be after a trip through an STL file, without some of its triangles.
#[allow(dead_code)] // not every test program uses it
pub fn mesh(name: &str, without: usize) -> Model {
    mesh_of(&model(name), |corners| _ = corners.drain(..without * 3))
}

/// Every body of a model as it would be after a trip through an STL file, with other triangles.
#[allow(dead_code)] // not every test program uses it
pub fn mesh_of(model: &Model, change: impl FnOnce(&mut Vec<[f32; 3]>)) -> Model {
    let mut mesh = stl::read(&exported(model)).unwrap();
    change(&mut mesh.corners);
    let mut model = Model::new(mesh.structure("mesh"));
    model.geometry[0] = Some(mesh.body().unwrap());
    model
}

/// An STL file with cubes. For each one where it is along x, how long its sides are, and which of its 12 triangles are
/// turned around. The first two lie at its low end in x, the next two at the high one.
#[allow(dead_code)] // not every test program uses it
pub fn cubes(each: &[(f32, f32, &[usize])]) -> Model {
    let sides = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
    let mut mesh = stl::Mesh { corners: vec![], text: false, unreadable: 0 };
    for (x, side, turned) in each {
        let point = |i: usize| [4, 2, 1].map(|bit| if i & bit == 0 { -side / 2. } else { side / 2. });
        for (i, [a, b, c]) in sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).enumerate() {
            let triangle = if turned.contains(&i) { [a, c, b] } else { [a, b, c] };
            mesh.corners.extend(triangle.map(point).map(|[along, y, z]| [x + along, y, z]));
        }
    }
    let mut model = Model::new(mesh.structure("cubes"));
    model.geometry[0] = Some(mesh.body().unwrap());
    model
}

/// Built by `just kernel`.
#[allow(dead_code)] // not every test program uses it
pub fn kernel() -> Kernel {
    Kernel::at(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/kernel/skimview-kernel.exe"))
}

/// The first body of a saved model, once at each of these places.
#[allow(dead_code)] // not every test program uses it
pub fn placed(name: &str, places: &[DAffine3]) -> Model {
    let mut model = model(name);
    model.structure.nodes = nodes(places);
    model
}

/// The first body of a saved model without the triangles of one face, so that it has no inside.
#[allow(dead_code)] // not every test program uses it
pub fn without_face(name: &str, face: usize) -> Model {
    let mut model = model(name);
    let g = model.geometry[0].as_ref().unwrap();
    let (face, mut block) = (g.faces()[face], g.block().to_vec());
    let indices = block.len() - 4 * (g.face_edges().len() + g.indices().len()) + 4 * face.first_index as usize;
    block[indices..][..4 * face.index_count as usize].fill(0); // triangles without a size
    let length = block.len();
    model.geometry[0] = Some(Geometry::parse(aligned(length, |to| { to.copy_from_slice(&block); Ok(()) }).unwrap(), 0..length).unwrap());
    model
}

/// The first body of a saved model, with one face that could not be converted: it is marked, and has no triangles.
#[allow(dead_code)] // not every test program uses it
pub fn failed_face(name: &str, face: usize) -> Model {
    altered(name, |header, faces, _, indices| {
        let lost = faces[face];
        indices.drain(lost.first_index as usize..(lost.first_index + lost.index_count) as usize);
        header.indices -= lost.index_count;
        (faces[face].index_count, faces[face].flags) = (0, lost.flags | FACE_FAILED);
        faces[face + 1..].iter_mut().for_each(|f| f.first_index -= lost.index_count);
    })
}

/// The first body of a saved model with other faces, points or triangles.
#[allow(dead_code)] // not every test program uses it
pub fn altered(name: &str, change: impl FnOnce(&mut Header, &mut [Face], &mut [[f32; 3]], &mut Vec<u32>)) -> Model {
    use bytemuck::{bytes_of, cast_slice};
    let mut model = model(name);
    let g = model.geometry[0].as_ref().unwrap();
    let (mut header, mut faces, mut positions, mut indices) = (g.header, g.faces().to_vec(), g.positions().to_vec(), g.indices().to_vec());
    change(&mut header, &mut faces, &mut positions, &mut indices);
    let parts = [bytes_of(&header), cast_slice(&faces), cast_slice(g.edges()), cast_slice(&positions), cast_slice(g.normals()), cast_slice(g.edge_points()), cast_slice(&indices), cast_slice(g.face_edges())];
    let block = parts.concat();
    model.geometry[0] = Some(Geometry::parse(aligned(block.len(), |to| { to.copy_from_slice(&block); Ok(()) }).unwrap(), 0..block.len()).unwrap());
    model
}

#[allow(dead_code)] // not every test program uses it
pub fn nodes(places: &[DAffine3]) -> Vec<Node> {
    let node = |place: &DAffine3| {
        let (m, t) = (place.matrix3.transpose().to_cols_array_2d(), place.translation.to_array());
        Node { body: 0, transform: Some(std::array::from_fn(|i| if i % 4 == 3 { t[i / 4] } else { m[i / 4][i % 4] })), ..Default::default() }
    };
    places.iter().map(node).collect()
}

/// The filled area of each body's cut in mm², counted in pixels, looking straight at the plane.
#[allow(dead_code)] // not every test program uses it
pub fn cut_areas(model: &Model, section: Section) -> Vec<f64> {
    let (toward, mut scene) = (section.normal(), Scene::of(model));
    let mut camera = Camera::angles(toward.x.atan2(-toward.y).to_degrees(), toward.z.asin().to_degrees());
    camera.fit(scene.points(&[]), 1.);
    let view = View { camera, width: 1600, height: 1600, style: Style::Solid, edges: true, palette: Palette::default(), scale: 1., floor: None, section: Some(section), hovered: None, outline: true };
    let ids = Renderer::new(true).unwrap().ids(&mut scene, &view).unwrap();
    let mut out = vec![0.; scene.instances.len()];
    ids.iter().flatten().filter(|(_, face)| *face == CAP).for_each(|(body, _)| out[body as usize] += (camera.height / 1600.).powi(2));
    out
}
