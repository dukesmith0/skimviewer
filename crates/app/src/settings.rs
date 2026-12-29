//! What the app remembers between starts, in `settings.json` beside the cache.

use serde::{Deserialize, Serialize};
use skimview_core::cache::Cache;
use skimview_core::camera::Up;
use skimview_core::render::{Colors, Style};
use skimview_core::Version;
use std::io::ErrorKind;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MOST_RECENT: usize = 10;
pub const MOST_FRAMES: RangeInclusive<u32> = 10..=240;
/// Without another change, before it is saved.
const PAUSE: Duration = Duration::from_secs(2);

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
    /// In this window since it was last saved, the last one at the end.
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

    pub fn load() -> Self {
        Self::file().and_then(|file| Self::read(&file).ok()).unwrap_or_default()
    }

    /// What makes no sense counts as not set. An error means that another program has the file at the moment.
    fn read(file: &Path) -> std::io::Result<Self> {
        match std::fs::read(file) {
            Ok(text) => Ok(serde_json::from_slice(&text).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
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

    /// Written to another name first, so that a full disk or a crash cannot leave half a file. Says whether that worked.
    fn write(&self, file: &Path) -> bool {
        let new = file.with_extension(format!("{}.tmp", std::process::id()));
        let text = serde_json::to_vec_pretty(self).expect("plain data");
        let written = std::fs::create_dir_all(file.parent().expect("has a folder")).and_then(|()| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, file));
        if written.is_err() {
            let _ = std::fs::remove_file(new); // the next start just remembers less
        }
        written.is_ok()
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

/// What this window has saved, and when it does so again. Windows ends without telling the app, so it cannot wait for its end.
pub struct Saved {
    file: Option<PathBuf>,
    /// As they were here when they were last saved, or when this window opened.
    start: Settings,
    /// At the last look.
    seen: Settings,
    pub due: Option<Instant>,
}

impl Saved {
    pub fn new(start: Settings) -> Self {
        Self { file: Settings::file(), seen: start.clone(), start, due: None }
    }

    /// Before every pause of the app.
    pub fn look(&mut self, settings: &mut Settings, now: Instant) {
        let before = &self.seen;
        // The next start of the app and other windows have to know these at once.
        if (before.library, before.check_for_updates, &before.reopen) != (settings.library, settings.check_for_updates, &settings.reopen) {
            self.save(settings);
        } else if *settings != self.seen {
            self.seen = settings.clone();
            self.due = Some(now + PAUSE);
        } else if self.due.is_some_and(|due| due <= now) {
            self.save_changes(settings);
        }
    }

    pub fn save_changes(&mut self, settings: &mut Settings) {
        self.due = None;
        if *settings != self.start {
            self.save(settings);
        }
    }

    pub fn save(&mut self, settings: &mut Settings) {
        self.due = None;
        let Some(file) = &self.file else { return };
        // Until this function ends. Two windows can save in the same moment, and the later one has to read what the other wrote.
        let turn = std::fs::File::options().write(true).create(true).truncate(false).open(file.with_extension("lock"));
        let _ = turn.as_ref().map(|turn| turn.lock());
        if Settings::read(file).is_ok_and(|saved| settings.after(&self.start, saved).write(file)) {
            (settings.opened, settings.cleared) = (Vec::new(), false); // they are in the list now
            self.start = settings.clone();
        }
        self.seen = settings.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two windows that opened with the same settings.
    fn two_windows(name: &str, start: &Settings) -> (PathBuf, [(Settings, Saved); 2]) {
        let folder = std::env::temp_dir().join(format!("skimviewer {name} {}", std::process::id()));
        let file = folder.join("settings.json");
        assert!(start.write(&file));
        (folder, std::array::from_fn(|_| (start.clone(), Saved { file: Some(file.clone()), ..Saved::new(start.clone()) })))
    }

    #[test]
    fn two_windows_that_save_in_turn_take_nothing_back() {
        let file = |n: i32| PathBuf::from(format!("C:/{n}.step"));
        let (folder, [(mut first, mut a), (mut second, mut b)]) = two_windows("in turn", &Settings { recent: vec![file(0)], ..Default::default() });
        let on_disk = || Settings::read(&folder.join("settings.json")).unwrap();
        first.snap = true;
        first.opened(&file(1));
        a.save(&mut first);
        second.snap = true;
        b.save(&mut second);
        second.snap = false;
        second.no_rings = true;
        second.clear_recent();
        second.opened(&file(2));
        b.save(&mut second);
        first.no_arrow = true;
        first.opened(&file(3));
        a.save(&mut first);
        let now = on_disk();
        assert_eq!((now.snap, now.no_rings, now.no_arrow), (false, true, true));
        assert_eq!(now.recent, [file(3), file(2)], "the file from before the list was cleared stays away");
        second.show_frames = true;
        b.save(&mut second);
        assert_eq!((on_disk().recent, on_disk().no_arrow), (vec![file(3), file(2)], true), "cleared only once");

        // What could not be saved is still to be saved: the file cannot be read, and then not be written.
        first.opened(&file(4));
        first.no_arrow = false;
        std::fs::create_dir(folder.join("a folder")).unwrap();
        for blocked in [folder.join("a folder"), folder.join("settings.json/no folder")] {
            a.file = Some(blocked);
            a.save(&mut first);
        }
        a.file = b.file.clone();
        a.save_changes(&mut first);
        assert_eq!((on_disk().recent, on_disk().no_arrow), (vec![file(4), file(3), file(2)], false));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn two_windows_that_save_at_the_same_moment_lose_nothing() {
        for round in 0..20 {
            let (folder, windows) = two_windows(&format!("same moment {round}"), &Settings::default());
            let gate = std::sync::Barrier::new(2);
            std::thread::scope(|s| {
                for (name, (mut settings, mut saved)) in ["C:/a.step", "C:/b.step"].into_iter().zip(windows) {
                    let gate = &gate;
                    s.spawn(move || {
                        settings.opened(Path::new(name));
                        gate.wait();
                        saved.save(&mut settings);
                    });
                }
            });
            assert_eq!(Settings::read(&folder.join("settings.json")).unwrap().recent.len(), 2, "round {round}");
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn a_change_is_saved_once_after_a_pause() {
        let (folder, [(mut settings, mut saved), _]) = two_windows("pause", &Settings::default());
        let file = folder.join("settings.json");
        std::fs::remove_file(&file).unwrap(); // so that every writing shows
        let begin = Instant::now();
        let mut look = |edit: fn(&mut Settings), seconds: f64| {
            edit(&mut settings);
            saved.look(&mut settings, begin + Duration::from_secs_f64(seconds));
            let due = saved.due.map(|due| (due - begin).as_secs_f64());
            (due, std::fs::remove_file(&file).is_ok())
        };
        assert_eq!(look(|_| (), 0.), (None, false));
        assert_eq!(look(|s| s.window = Some([1; 4]), 1.), (Some(3.), false));
        assert_eq!(look(|s| s.window = Some([2; 4]), 2.5), (Some(4.5), false), "only the last one counts");
        assert_eq!(look(|_| (), 4.), (Some(4.5), false));
        assert_eq!(look(|_| (), 4.5), (None, true));
        assert_eq!(look(|_| (), 100.), (None, false), "then it sleeps");
        look(|s| s.snap = true, 101.);
        look(|s| s.snap = false, 102.);
        assert_eq!(look(|_| (), 104.), (None, false), "as it was before");
        assert_eq!(look(|s| s.library = true, 105.), (None, true), "at once");
        saved.save_changes(&mut settings);
        assert!(!file.exists());
        settings.opened(Path::new("C:/a.step"));
        saved.save_changes(&mut settings);
        assert_eq!(Settings::read(&file).unwrap().recent, [PathBuf::from("C:/a.step")]);
        std::fs::remove_dir_all(folder).unwrap();
    }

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
