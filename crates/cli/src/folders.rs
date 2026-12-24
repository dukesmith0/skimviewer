//! Where an AI assistant may read. It may be tricked into asking for anything, so everything else is refused.

use std::path::{Path, PathBuf};

pub struct Folders(Vec<Folder>);

struct Folder {
    given: PathBuf,
    real: PathBuf,
}

impl Folders {
    pub fn new(folders: &[PathBuf]) -> Result<Self, String> {
        let folder = |given: &PathBuf| {
            let given = std::path::absolute(given).map_err(|e| format!("cannot use the folder {}: {e}", given.display()))?;
            let real = given.canonicalize().ok().filter(|p| p.is_dir()).ok_or_else(|| format!("there is no folder {}", given.display()))?;
            Ok(Folder { given, real })
        };
        folders.iter().map(folder).collect::<Result<_, String>>().map(Self)
    }

    /// The file, if it really is in an allowed folder.
    pub fn find(&self, file: &Path) -> Result<PathBuf, String> {
        let list = || self.0.iter().map(|f| f.given.display().to_string()).collect::<Vec<_>>().join(", ");
        let refused = || format!("{} is not in a folder this server may read: {}. The person who set up the server can add one with --allow.", file.display(), list());
        // `absolute` only works on the text. Nothing may touch the disk before the first check:
        // looking at \\server\share would already send the user's sign-in details to that server.
        let path = std::path::absolute(self.0[0].given.join(file)).map_err(|_| refused())?;
        self.follow(&path, 0).ok_or_else(refused)?;
        let real = path.canonicalize().map_err(|_| format!("There is no file {}. Relative paths start at {}.", path.display(), self.0[0].given.display()))?;
        if !self.0.iter().any(|f| inside(&real, &f.real)) {
            return Err(refused());
        }
        if !real.is_file() {
            return Err(format!("{} is not a file.", path.display()));
        }
        Ok(path)
    }

    /// Where the links in this path lead, if they all stay in the allowed folders. Goes by their text, because opening
    /// a link to \\server\share would contact that server.
    fn follow(&self, path: &Path, links: usize) -> Option<PathBuf> {
        let allowed = |p: &Path| self.0.iter().any(|f| inside(p, &f.given) || inside(p, &plain(&f.real)));
        if links > 32 || !allowed(path) {
            return None;
        }
        // From the top down, without the allowed folder itself.
        let below: Vec<&Path> = path.ancestors().take_while(|p| allowed(p)).collect();
        for at in below.into_iter().rev().skip(1) {
            if let Ok(target) = std::fs::read_link(at) {
                let target = std::path::absolute(at.parent()?.join(target)).ok()?;
                let rest = path.strip_prefix(at).ok()?;
                return self.follow(&target.components().chain(rest.components()).collect::<PathBuf>(), links + 1);
            }
        }
        Some(path.to_path_buf())
    }
}

/// Windows ignores letter case in paths.
fn inside(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components().map(|c| c.as_os_str().to_ascii_lowercase());
    folder.components().map(|c| c.as_os_str().to_ascii_lowercase()).all(|part| parts.next() == Some(part))
}

/// `\\?\C:\models` as people write it.
fn plain(path: &Path) -> PathBuf {
    path.to_str().and_then(|p| p.strip_prefix(r"\\?\")).filter(|p| !p.starts_with("UNC")).map_or_else(|| path.to_path_buf(), PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_judged_by_folder_and_not_by_letters() {
        let folder = Path::new(r"C:\models");
        for good in [r"C:\models\a.step", r"c:\MODELS\sub\a.step"] {
            assert!(inside(Path::new(good), folder), "{good}");
        }
        for bad in [r"C:\models2\a.step", r"C:\a.step", r"D:\models\a.step", r"\\server\models\a.step", r"\\.\pipe\a"] {
            assert!(!inside(Path::new(bad), folder), "{bad}");
        }
    }

    #[test]
    fn a_tricked_assistant_cannot_leave_the_folder() {
        let folders = Folders::new(&[std::env::temp_dir()]).unwrap();
        for bad in [r"..\..\secret.step", r"\\server\share\a.step", "//server/share/a.step", r"C:\Windows\win.ini", r"\\?\C:\Windows\win.ini", r"\\.\pipe\a", "NUL", ""] {
            let error = folders.find(Path::new(bad)).unwrap_err();
            assert!(error.contains("--allow") || error.contains("no file") || error.contains("not a file"), "{bad}: {error}");
        }
        assert!(folders.find(Path::new("missing.step")).unwrap_err().starts_with("There is no file"));
    }
}
