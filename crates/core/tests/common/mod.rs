use glam::DAffine3;
use skimview_core::load::Kernel;
use skimview_core::model::{Model, Node};
use std::path::Path;

#[allow(dead_code)] // not every test program uses it
pub fn model(name: &str) -> Model {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name).with_extension("skim");
    skimview_core::load::open(&path, false, &mut |_| true).unwrap()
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

#[allow(dead_code)] // not every test program uses it
pub fn nodes(places: &[DAffine3]) -> Vec<Node> {
    let node = |place: &DAffine3| {
        let (m, t) = (place.matrix3.transpose().to_cols_array_2d(), place.translation.to_array());
        Node { body: 0, transform: Some(std::array::from_fn(|i| if i % 4 == 3 { t[i / 4] } else { m[i / 4][i % 4] })), ..Default::default() }
    };
    places.iter().map(node).collect()
}
