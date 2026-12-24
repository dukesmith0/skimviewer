//! What the app remembers between starts, in `settings.json` beside the cache.

use serde::{Deserialize, Serialize};
use skimview_core::cache::Cache;
use skimview_core::camera::Up;
use skimview_core::render::{Colors, Style};
use std::path::{Path, PathBuf};

const MOST_RECENT: usize = 10;

/// How a model is shown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    pub style: Style,
    pub colors: Colors,
    pub edges: bool,
    /// Look for the edges and the holes of an STL file.
    pub stl_edges: bool,
    pub floor: bool,
    pub up: Up,
    pub inches: bool,
    pub keep_cube: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self { style: Style::Solid, colors: Colors::Standard, edges: true, stl_edges: false, floor: false, up: Up::Z, inches: false, keep_cube: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// When the app starts.
    pub display: Display,
    /// The middle button rotates and the left one pans, instead of the other way round.
    pub middle_rotates: bool,
    /// Scrolling up moves closer.
    pub scroll_reversed: bool,
    pub recent: Vec<PathBuf>,
    /// Left, top, width and height in pixels, when not maximized.
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
}

impl Settings {
    fn file() -> Option<PathBuf> {
        Some(Cache::user().dir().parent()?.join("settings.json"))
    }

    /// Anything unreadable counts as not set.
    pub fn load() -> Self {
        let text = Self::file().and_then(|f| std::fs::read(f).ok());
        text.and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    /// Written to another name first, so that a full disk or a crash cannot leave half a file.
    pub fn save(&self) {
        let Some(file) = Self::file() else { return };
        let new = file.with_extension(format!("{}.tmp", std::process::id()));
        let text = serde_json::to_vec_pretty(self).expect("plain data");
        let written = std::fs::create_dir_all(file.parent().expect("has a folder")).and_then(|()| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, &file));
        if written.is_err() {
            let _ = std::fs::remove_file(new); // the next start just remembers less
        }
    }

    pub fn opened(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or(path.into());
        if path.to_str().is_none() {
            return; // Windows allows names that no text file can hold
        }
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path);
        self.recent.truncate(MOST_RECENT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_an_older_version_still_count() {
        let old: Settings = serde_json::from_str(r#"{"recent": ["C:/a.step"], "maximized": true, "display": {"inches": true}}"#).unwrap();
        assert!(old.maximized && old.recent.len() == 1 && old.display == Display { inches: true, ..Default::default() });
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&old).unwrap()).unwrap(), old);
    }

    #[test]
    fn recent_files_are_listed_once_and_newest_first() {
        let mut settings = Settings::default();
        (0..12).for_each(|i| settings.opened(Path::new(&format!("C:/{i}.step"))));
        settings.opened(Path::new("C:/5.step"));
        assert_eq!(settings.recent.len(), MOST_RECENT);
        assert_eq!(settings.recent[..2], [PathBuf::from("C:/5.step"), PathBuf::from("C:/11.step")]);
        let strange: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x43, 0x3a, 0x5c, 0xd800]);
        settings.opened(Path::new(&strange));
        assert!(serde_json::to_string(&settings).is_ok());
        assert_eq!(settings.recent.iter().filter(|p| p.ends_with("5.step")).count(), 1);
    }
}
