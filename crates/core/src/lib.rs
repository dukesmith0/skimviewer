//! Everything the app, the command line and the MCP server share.

pub mod annotate;
pub mod cache;
pub mod camera;
pub mod load;
pub mod measure;
pub mod model;
pub mod render;
pub mod section;
pub mod shot;

/// The product's name. Change it here and in `PRODUCT_CLI` in kernel/CMakeLists.txt.
pub const PRODUCT: &str = "SkimViewer";
/// The command's name, and the start of every executable's name.
pub const CLI: &str = "skimview";
