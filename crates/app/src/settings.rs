//! What the app remembers between starts, in `settings.json` beside the cache.

use serde::{Deserialize, Serialize};
use skimview_core::cache::Cache;
use skimview_core::camera::Up;
use skimview_core::render::{Colors, Style};
use skimview_core::Version;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

const MOST_RECENT: usize = 10;
pub const MOST_FRAMES: RangeInclusive<u32> = 10..=240;

/// How a model is shown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Display {
    pub style: Style,
    pub colors: Colors,
    pub edges: bool,
    pub floor: bool,
    pub up: Up,
    pub inches: bool,
    pub keep_cube: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self { style: Style::Solid, colors: Colors::Standard, edges: true, floor: true, up: Up::Z, inches: false, keep_cube: false }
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
    /// One file at a time, and Ctrl + arrows go through its folder. Otherwise every file has a tab.
    pub library: bool,
    /// Look for the edges and the holes of an STL file.
    pub stl_edges: bool,
    /// Go to another view at once, instead of gliding there.
    pub snap: bool,
    /// Never more pictures a second than this, or 60.
    pub most_frames: Option<u32>,
    /// How many pictures a second there are, in a corner of the view.
    pub show_frames: bool,
    /// Leave out what moves the section when it is dragged, and what turns it.
    pub no_arrow: bool,
    pub no_rings: bool,
    /// "Copy picture" also takes what is behind the model.
    pub copy_background: bool,
    /// The dark or the light theme, or whichever Windows has.
    pub dark: Option<bool>,
    pub recent: Vec<PathBuf>,
    /// In this window, the last one at the end.
    #[serde(skip)]
    opened: Vec<PathBuf>,
    /// The list was cleared here, before those.
    #[serde(skip)]
    cleared: bool,
    /// Left, top, width and height in pixels, when not maximized.
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    /// Ask GitHub for a new version at every start.
    pub check_for_updates: bool,
    /// What to open again after an update.
    pub reopen: Option<Reopen>,
}

/// What was open when the app closed for an update.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reopen {
    pub files: Vec<PathBuf>,
    /// Which of them was shown.
    pub tab: usize,
    /// The one that was closed.
    pub version: Version,
}

impl Settings {
    /// The file can say anything.
    pub fn frames(&self) -> u32 {
        self.most_frames.unwrap_or(60).clamp(*MOST_FRAMES.start(), *MOST_FRAMES.end())
    }

    fn file() -> Option<PathBuf> {
        Some(Cache::user().dir().parent()?.join("settings.json"))
    }

    /// Anything unreadable counts as not set.
    pub fn load() -> Self {
        let text = Self::file().and_then(|f| std::fs::read(f).ok());
        text.and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    /// Another window may have saved since this one started. Of that, only what was changed here is replaced, and where the
    /// last window was.
    fn after(&self, start: &Self, saved: Self) -> Self {
        fn changed<T: PartialEq>(here: T, start: T, saved: T) -> T {
            if here == start { saved } else { here }
        }
        let mut all = Self {
            display: changed(self.display, start.display, saved.display),
            middle_rotates: changed(self.middle_rotates, start.middle_rotates, saved.middle_rotates),
            scroll_reversed: changed(self.scroll_reversed, start.scroll_reversed, saved.scroll_reversed),
            library: changed(self.library, start.library, saved.library),
            stl_edges: changed(self.stl_edges, start.stl_edges, saved.stl_edges),
            snap: changed(self.snap, start.snap, saved.snap),
            most_frames: changed(self.most_frames, start.most_frames, saved.most_frames),
            show_frames: changed(self.show_frames, start.show_frames, saved.show_frames),
            no_arrow: changed(self.no_arrow, start.no_arrow, saved.no_arrow),
            no_rings: changed(self.no_rings, start.no_rings, saved.no_rings),
            copy_background: changed(self.copy_background, start.copy_background, saved.copy_background),
            dark: changed(self.dark, start.dark, saved.dark),
            check_for_updates: changed(self.check_for_updates, start.check_for_updates, saved.check_for_updates),
            reopen: changed(self.reopen.clone(), start.reopen.clone(), saved.reopen),
            window: self.window,
            maximized: self.maximized,
            ..saved
        };
        if self.cleared {
            all.recent.clear();
        }
        self.opened.iter().for_each(|path| all.opened(path));
        all
    }

    /// `start` is what `load` gave when this window opened.
    pub fn save(&self, start: &Self) {
        self.after(start, Self::load()).write();
    }

    /// Written to another name first, so that a full disk or a crash cannot leave half a file.
    fn write(&self) {
        let Some(file) = Self::file() else { return };
        let new = file.with_extension(format!("{}.tmp", std::process::id()));
        let text = serde_json::to_vec_pretty(self).expect("plain data");
        let written = std::fs::create_dir_all(file.parent().expect("has a folder")).and_then(|()| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, &file));
        if written.is_err() {
            let _ = std::fs::remove_file(new); // the next start just remembers less
        }
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
        self.opened.clear();
        self.cleared = true;
    }

    pub fn opened(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or(path.into());
        if path.to_str().is_none() {
            return; // Windows allows names that no text file can hold
        }
        self.opened.push(path.clone());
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
    fn two_windows_keep_what_the_other_one_changed() {
        let file = |n: i32| PathBuf::from(format!("C:/{n}.step"));
        let start = Settings { recent: (0..10).map(file).collect(), scroll_reversed: true, ..Default::default() };
        let [mut first, mut second] = [start.clone(), start.clone()];
        first.opened(&file(20));
        (first.middle_rotates, first.dark) = (true, Some(false));
        second.opened(&file(30));
        second.opened(&file(3));
        (second.scroll_reversed, second.maximized) = (false, true);
        let saved = second.after(&start, first.after(&start, start.clone()));
        assert!(saved.middle_rotates && saved.dark == Some(false) && !saved.scroll_reversed && saved.maximized);
        assert_eq!((saved.recent[..4].to_vec(), saved.recent.len()), (vec![file(3), file(30), file(20), file(0)], MOST_RECENT));
        // Nothing was changed here, so nothing is taken back.
        assert_eq!(start.after(&start, saved.clone()).recent, saved.recent);
        // Clearing the list also clears what other windows saved, but not what is opened later.
        second.clear_recent();
        second.opened(&file(40));
        assert_eq!(second.after(&start, saved).recent, [file(40)]);
    }

    #[test]
    fn nothing_goes_online_unless_it_was_switched_on() {
        let read = |text| serde_json::from_str::<Settings>(text).unwrap();
        assert!(!Settings::default().check_for_updates && !read("{}").check_for_updates);
        assert!(!read(r#"{"updates": true, "looked": 5}"#).check_for_updates, "a yes to something else, before the first release");
        let start = Settings { check_for_updates: true, ..Default::default() };
        let [mut first, second] = [start.clone(), start.clone()];
        first.check_for_updates = false;
        assert!(!second.after(&start, first.after(&start, start.clone())).check_for_updates, "another window has switched it off");
        assert!(start.after(&Settings::default(), Settings::default()).check_for_updates);
    }

    #[test]
    fn what_was_open_is_opened_once_after_an_update() {
        let before = Settings::default();
        let reopen = Some(Reopen { files: vec!["C:/a.step".into(), "C:/größe.stl".into()], tab: 1, version: [0, 1, 0] });
        let closing = Settings { reopen: reopen.clone(), ..Default::default() };
        let saved = closing.after(&before, before.clone());
        assert_eq!(saved.reopen, reopen);
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&saved).unwrap()).unwrap().reopen, reopen);
        let opened = Settings { reopen: None, ..saved.clone() };
        assert_eq!(opened.after(&saved, saved.clone()).reopen, None);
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
