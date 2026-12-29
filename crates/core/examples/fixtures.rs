//! Saves the small generated models as cache files, so that the fast tests never start the kernel.
//!
//!     cargo run --release --example fixtures -- benchmarks/generated crates/core/tests/fixtures

use skimview_core::cache::{Cache, LIMIT};
use skimview_core::load::{self, Kernel};
use std::path::PathBuf;

const MODELS: [&str; 22] = [
    "block", "cylinder", "cone", "sphere", "torus", "trimmed_distance", "nested_boxes", "spline_cylinder", "inch_block", "far_from_origin", "tiny", "nested_assembly_colors", "features", "features_v2", "nested_assembly_colors_v2", "halves", "dimple", "dome", "twist_left", "twist_right", "grooves", "floors",
];

fn main() -> Result<(), String> {
    let mut folders = std::env::args_os().skip(1).map(PathBuf::from);
    let (from, to) = folders.next().zip(folders.next()).ok_or("usage: fixtures MODELS OUTPUT")?;
    let cache = Cache::new(to, LIMIT);
    let kernel = Kernel::at("target/kernel/skimview-kernel.exe".into());
    let scratch = Cache::new(std::env::temp_dir().join("skimview-fixtures"), LIMIT);
    for name in MODELS {
        let model = load::open_with(&kernel, &scratch, &from.join(name).with_extension("step"), false, &mut |_| true)?;
        cache.store(name, &model).map_err(|e| e.to_string())?;
    }
    Ok(())
}
