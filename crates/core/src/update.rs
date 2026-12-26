//! What the app and skimview-update.exe have to agree on. Neither the network nor the installers are in here.

use crate::PRODUCT;
use crate::cache::Cache;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;

/// What the other program says when only the installer is left to do, and what it then waits for.
pub const READY: &str = "ready";
pub const INSTALL: &str = "install";
/// What installs is a copy in `folder()`, because the program itself is replaced. It has another name, because only the app may
/// know that one, which tools/network_check.py proves.
pub const COPY: &str = "SkimViewer update.exe";
/// The app gets this and one of the reasons below when it is opened again and there was no update.
pub const FAILED: &str = "--update-failed";
/// Or this, when it is opened again and there was one. An older version says it to a newer one, so these two stay as they are.
pub const UPDATED: &str = "--updated";
/// To the copy: tell whoever has just started the app.
pub const TELL: &str = "tell";

/// Why there was no update, to be read after "because". The other program says one of these, and the app shows nothing else.
pub const IN_USE: &str = "another window or an assistant is still using it";
pub const DOWNLOAD: &str = "the new version could not be downloaded";
pub const DAMAGED: &str = "the download is damaged";
pub const UNSIGNED: &str = "the new version is not signed by the maker of SkimViewer";
pub const DISK: &str = "the disk is full or cannot be written to";
pub const BLOCKED: &str = "Windows did not let the installer start";
pub const UNFINISHED: &str = "the installer did not finish";
const REASONS: [&str; 7] = [IN_USE, DOWNLOAD, DAMAGED, UNSIGNED, DISK, BLOCKED, UNFINISHED];

pub fn reason(said: &str) -> Option<&'static str> {
    REASONS.into_iter().find(|reason| *reason == said)
}

/// Windows lets nobody change a program that runs.
pub fn runs(program: &Path) -> bool {
    OpenOptions::new().write(true).open(program).is_err_and(|e| e.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32))
}

/// Whether a new version is being installed. Until that is over, every program of ours that starts has to end at once: the installer
/// cannot replace one that runs, and what is in the folder may be all that is left of the old version.
pub fn under_way(folder: &Path) -> bool {
    runs(&folder.join(COPY))
}

/// Beside the settings, only there during an update. The app deletes it afterwards, so nothing else may ever have this name.
pub fn folder() -> PathBuf {
    Cache::user().dir().with_file_name(format!("{PRODUCT} update"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn an_update_is_under_way_while_the_copy_runs() {
        let folder = std::env::temp_dir().join(format!("skimview under way {}", std::process::id()));
        assert!(!under_way(&folder), "there is no folder");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!under_way(&folder));
        std::fs::copy(Path::new(&std::env::var_os("WINDIR").unwrap()).join("System32/cmd.exe"), folder.join(COPY)).unwrap();
        assert!(!under_way(&folder), "it was interrupted, and nobody waits for it");
        let mut copy = Command::new(folder.join(COPY)).arg("/d").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap(); // until nobody can write to it any more
        assert!(under_way(&folder));
        drop(copy.stdin.take());
        copy.wait().unwrap();
        assert!(!under_way(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
