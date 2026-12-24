//! Everything the app, the command line and the MCP server share.

pub mod model;

/// The product's name. Change it here and in `PRODUCT_CLI` in kernel/CMakeLists.txt.
pub const PRODUCT: &str = "SkimViewer";
/// The command's name, and the start of every executable's name.
pub const CLI: &str = "skimview";
pub mod cache;
