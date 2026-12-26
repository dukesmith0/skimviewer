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
pub mod update;

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{PCWSTR, w};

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

/// Compares as numbers: 0.10.0 is newer than 0.9.0.
pub type Version = [u32; 3];

/// Three numbers with dots between them as we write them, and nothing else, because this comes from the network.
pub fn version(text: &str) -> Option<Version> {
    if text.len() > 20 || !text.bytes().all(|b| b == b'.' || b.is_ascii_digit()) {
        return None;
    }
    let numbers = text.split('.').map(|number| number.parse().ok().filter(|n: &u32| n.to_string() == number));
    numbers.collect::<Option<Vec<_>>>()?.try_into().ok()
}

/// So that the installer can ask people to close us before it updates or removes anything. Windows takes it back when this program ends.
/// Says whether another program of ours has done that too. It can be asked again.
pub fn mark_as_in_use() -> bool {
    mark(w!("SkimViewer"))
}

fn mark(name: PCWSTR) -> bool {
    static MARK: Mutex<Option<OwnedHandle>> = Mutex::new(None);
    let mut mark = MARK.lock().unwrap_or_else(|e| e.into_inner());
    *mark = None; // or this would only find itself
    // SAFETY: the name ends in a zero. What was just made is not closed by anybody else.
    unsafe {
        let made = CreateMutexW(None, false, name);
        let others = GetLastError() == ERROR_ALREADY_EXISTS;
        *mark = made.ok().map(|made| OwnedHandle::from_raw_handle(made.0));
        others
    }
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
    fn only_plain_versions_count_and_they_compare_as_numbers() {
        assert_eq!(version("0.10.0"), Some([0, 10, 0]));
        assert!(version("0.10.0") > version("0.9.0") && version("1.0.0") > version("0.99.99") && version("0.1.1") > version("0.1.0"));
        assert!(version(env!("CARGO_PKG_VERSION")).is_some(), "ours, or nothing could be compared with it");
        let long = "1".repeat(1 << 20);
        for bad in [
            "", ".", "..", "1", "1.2", "1.2.3.4", "1..3", "1.2.", "v1.2.3", "1.2.3-rc.1", "1.2.3+4", "+1.2.3", "-1.2.3", "1.2.3 ", " 1.2.3", "1.2.3\n", "1.2.3\n1.2.4", "1.2.3\0",
            "1.2.3/..", "https://github.com/1.2.3", "a.b.c", "0x1.2.3", "１.2.3", "1.2.4294967296", "00000000000000000.0.1", "01.2.3", "1.2.03", &long,
        ] {
            assert_eq!(version(bad), None, "{:?}", &bad[..bad.len().min(40)]);
        }
    }

    #[test]
    fn a_program_knows_whether_another_one_is_in_use() {
        let name = windows::core::HSTRING::from(format!("skimview test {}", std::process::id()));
        let mark = || mark(PCWSTR(name.as_ptr()));
        assert!(!mark() && !mark(), "it does not take itself for another one");
        // SAFETY: the name outlives the calls, and the handle is closed once.
        let other = unsafe { OwnedHandle::from_raw_handle(CreateMutexW(None, false, &name).unwrap().0) };
        assert!(mark() && mark());
        drop(other);
        assert!(!mark());
    }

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
