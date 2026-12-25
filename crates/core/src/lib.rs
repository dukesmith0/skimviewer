//! Everything the app, the command line and the MCP server share.

pub mod annotate;
pub mod cache;
pub mod camera;
pub mod check;
pub mod cut;
pub mod diff;
pub mod features;
pub mod inspect;
pub mod load;
pub mod mass;
pub mod measure;
pub mod model;
pub mod render;
pub mod reply;
pub mod section;
pub mod shot;
pub mod stl;
pub mod thumbnail;

use std::path::Path;

/// The product's name. Change it here and in `PRODUCT_CLI` in kernel/CMakeLists.txt.
pub const PRODUCT: &str = "SkimViewer";
/// The command's name, and the start of every executable's name.
pub const CLI: &str = "skimview";

/// Is this a place for something made from `source`? The ending keeps a slip of the hand from replacing a model.
pub fn writable(path: &Path, ending: &str, source: &Path) -> Result<(), String> {
    let cannot = |why: String| Err(format!("cannot write {}: {why}", path.display()));
    if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(ending)) {
        return cannot(format!("choose a name that ends in .{ending}"));
    }
    if path.canonicalize().is_ok_and(|there| source.canonicalize().is_ok_and(|file| file == there)) {
        return cannot("that is the file to export".into());
    }
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if folder.is_dir() { Ok(()) } else { cannot(format!("there is no folder {}", folder.display())) }
}

/// The ending of a file that is not finished.
const PART: &str = "part";

/// Writes beside the old file and then takes its place, so that a full disk never leaves half a file.
pub fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{PART}", std::process::id()));
    let part = path.with_file_name(name);
    std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, path)).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("cannot write {}: {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_leaves_nothing_behind_and_the_old_file_alone() {
        let folder = std::env::temp_dir().join(format!("skimview save {}", std::process::id()));
        std::fs::create_dir_all(folder.join("folder.png")).unwrap();
        save(&folder.join("a.png"), b"old").unwrap();
        save(&folder.join("a.png"), b"new").unwrap();
        assert_eq!(std::fs::read(folder.join("a.png")).unwrap(), b"new");
        assert!(save(&folder.join("folder.png"), b"no").unwrap_err().contains("cannot write"));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "no .part file is left");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
