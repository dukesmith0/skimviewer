use skimview_core::model::Model;
use skimview_core::load::Kernel;
use std::path::Path;

#[allow(dead_code)] // not every test program uses it
pub fn model(name: &str) -> Model {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name).with_extension("skim");
    skimview_core::load::open(&path, false, &mut |_| ()).unwrap()
}

/// Built by `just kernel`.
#[allow(dead_code)] // not every test program uses it
pub fn kernel() -> Kernel {
    Kernel::at(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/kernel/skimview-kernel.exe"))
}
