use glam::DAffine3;
use skimview_core::load::Kernel;
use skimview_core::model::{Geometry, Model, Node, aligned};
use skimview_core::stl;
use std::path::Path;

#[allow(dead_code)] // not every test program uses it
pub fn model(name: &str) -> Model {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name).with_extension("skim");
    skimview_core::load::open(&path, false, &mut |_| true).unwrap()
}

/// A saved model as it would be after a trip through an STL file, without some of its triangles.
#[allow(dead_code)] // not every test program uses it
pub fn mesh(name: &str, without: usize) -> Model {
    let mut mesh = stl::read(&stl::write(&model(name), None).unwrap()).unwrap();
    mesh.corners.drain(..without * 3);
    let mut model = Model::new(mesh.structure(name));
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

#[allow(dead_code)] // not every test program uses it
pub fn nodes(places: &[DAffine3]) -> Vec<Node> {
    let node = |place: &DAffine3| {
        let (m, t) = (place.matrix3.transpose().to_cols_array_2d(), place.translation.to_array());
        Node { body: 0, transform: Some(std::array::from_fn(|i| if i % 4 == 3 { t[i / 4] } else { m[i / 4][i % 4] })), ..Default::default() }
    };
    places.iter().map(node).collect()
}
