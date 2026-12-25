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

use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::w;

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

/// So that the installer can ask people to close us before it updates or removes anything. Windows takes it back when this program ends.
pub fn mark_as_in_use() {
    // Safety: the name ends in a zero, and nothing else happens with the answer.
    let _ = unsafe { CreateMutexW(None, false, w!("SkimViewer")) };
}

/// Opens files in the app, which is beside this program and stays when this program ends. If it is open already, that
/// window takes them.
pub fn open_window(files: &[PathBuf]) -> Result<(), String> {
    let full = |file: &PathBuf| std::fs::File::open(file).and_then(|_| std::path::absolute(file)).map_err(|e| format!("cannot open {}: {e}", file.display()));
    let files = files.iter().map(full).collect::<Result<Vec<_>, _>>()?;
    let name = format!("{}.exe", PRODUCT.to_lowercase());
    let app = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(&name);
    if !app.is_file() {
        return Err(format!("{name} is not beside this program. Install {PRODUCT} again"));
    }
    // Otherwise the app would hold them open, and whoever reads our output would wait until its window is closed.
    for ours in [std::io::stdin().as_raw_handle(), std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
        // Safety: these handles stay open for as long as this program runs. Without one, this only fails.
        let _ = unsafe { SetHandleInformation(HANDLE(ours), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) };
    }
    // In its own folder, because the one it runs in cannot be renamed or deleted.
    let folder = app.parent().unwrap_or(Path::new("."));
    let started = Command::new(&app).args(files).current_dir(folder).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    started.map(drop).map_err(|e| format!("cannot start {name}: {e}"))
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
