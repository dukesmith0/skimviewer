//! What Windows knows about SkimViewer, for this person only and without admin rights: the types of files it opens, the small
//! pictures in Explorer and the command `skimview`. The installer, the uninstaller and Preferences all come here.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, LPARAM, WIN32_ERROR, WPARAM};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR, ASSOCSTR_FRIENDLYAPPNAME, ASSOCSTR_PROGID, AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const APP: &str = "SkimViewer";
/// The ending, our name for the type, what people read, and its icon.
pub const TYPES: [(&str, &str, &str, &str); 3] = [
    (".step", "SkimViewer.step", "STEP model", "step-file.ico"),
    (".stp", "SkimViewer.step", "STEP model", "step-file.ico"),
    (".stl", "SkimViewer.stl", "STL model", "stl-file.ico"),
];
/// Must be the one in crates/thumbnail/src/lib.rs.
const THUMBNAILS: &str = "{56E19C19-E431-45F8-A846-761EAC2D0D19}";
/// Windows' own name for whatever makes thumbnails.
const PROVIDER: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";

const CLASSES: &str = r"Software\Classes";
const CAPABILITIES: &str = r"Software\SkimViewer\Capabilities";
const REGISTERED: &str = r"Software\RegisteredApplications";
const ENVIRONMENT: &str = "Environment";
/// Where a type keeps the name of the program that it had before us.
const BEFORE: &str = "Before SkimViewer";

/// What is switched on, for the programs in this folder. If the folder was moved, or another copy was registered since,
/// that is nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Switches {
    /// In the order of `TYPES`.
    pub types: [bool; 3],
    pub thumbnails: bool,
    pub command: bool,
}

/// What Windows does when somebody double-clicks a file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opens {
    Us,
    Another,
    /// Or a program that cannot be found, because it was removed or its drive is not connected.
    Nobody,
}

impl Switches {
    /// As the installers call them, with spaces or commas between them.
    pub fn named<'a>(names: impl Iterator<Item = &'a OsStr>) -> Result<Self, String> {
        let mut on = Self::default();
        let names: Vec<_> = names.map(|name| name.to_string_lossy().to_lowercase()).collect();
        for name in names.iter().flat_map(|name| name.split(',')).filter(|name| !name.is_empty()) {
            let switch = match name {
                "step" => &mut on.types[0],
                "stp" => &mut on.types[1],
                "stl" => &mut on.types[2],
                "thumbnails" => &mut on.thumbnails,
                "command" => &mut on.command,
                _ => return Err(format!("{name} is not one of step, stp, stl, thumbnails, command")),
            };
            *switch = true;
        }
        Ok(on)
    }
}

#[derive(Clone)]
pub struct Registration {
    /// Before every key. Empty, except in the tests, which must not change what this computer opens its files with.
    before: String,
    /// Where the programs are.
    folder: PathBuf,
}

impl Registration {
    /// For the programs beside this one.
    pub fn here() -> Self {
        let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf())).unwrap_or_default();
        Self { before: String::new(), folder }
    }

    pub fn now(&self) -> Switches {
        let is = |key: &str, name: &str, text: &str| self.get(key, name).is_some_and(|v| v.0.eq_ignore_ascii_case(text));
        Switches {
            types: TYPES.map(|(ending, id, ..)| is(&format!(r"{CAPABILITIES}\FileAssociations"), ending, id) && is(&format!(r"{CLASSES}\{id}\shell\open\command"), "", &self.open())),
            thumbnails: is(&thumbnail_class(), "", &self.file("skimview_thumbnail.dll")),
            command: self.path().is_some_and(|(path, _)| entries(&path).any(|e| same(e, &self.folder))),
        }
    }

    /// What is off already stays as it is, because it may belong to another copy. If one part fails, the others still
    /// happen. Afterwards, `tell`.
    pub fn change(&self, to: Switches) -> Result<(), String> {
        let now = self.now();
        let command = if now.command == to.command { Ok(()) } else { self.command(to.command) };
        let types = self.types(now.types, to.types);
        let thumbnails = if now.thumbnails || to.thumbnails { self.thumbnails(to.thumbnails, to.types) } else { Ok(()) };
        command.and(types).and(thumbnails)
    }

    pub fn opens(&self, ending: &str) -> Opens {
        // A test must not depend on what this computer opens its files with. Windows does not name a type that has no key.
        let class = || self.get(&format!(r"{CLASSES}\{ending}"), "").map(|v| v.0).filter(|id| self.holds(&format!(r"{CLASSES}\{id}")).is_some());
        let id = if self.before.is_empty() { asked(ending, ASSOCSTR_PROGID) } else { class() }.unwrap_or_default();
        if is_ours(&id) {
            Opens::Us
        } else if !id.is_empty() && (!self.before.is_empty() || asked(ending, ASSOCSTR_FRIENDLYAPPNAME).is_some()) {
            Opens::Another
        } else {
            Opens::Nobody
        }
    }

    /// So that Explorer looks again, and terminals that are opened from now on know the command. Takes a second for each
    /// program that does not answer.
    pub fn tell(&self) {
        if !self.before.is_empty() {
            return; // nothing has changed for Windows
        }
        // SAFETY: neither call keeps anything, and the text outlives the second.
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("Environment").as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None);
        }
    }

    fn file(&self, name: &str) -> String {
        self.folder.join(name).display().to_string()
    }

    fn open(&self) -> String {
        format!("\"{}\" \"%1\"", self.file("skimviewer.exe"))
    }

    fn types(&self, was: [bool; 3], on: [bool; 3]) -> Result<(), String> {
        for (((ending, id, title, icon), was), on) in TYPES.into_iter().zip(was).zip(on) {
            let (class, offered) = (format!(r"{CLASSES}\{ending}"), format!(r"{CLASSES}\{ending}\OpenWithProgids"));
            if on {
                let free = self.opens(ending) == Opens::Nobody;
                let ours = format!(r"{CLASSES}\{id}");
                self.set(&ours, "", title)?;
                self.set(&format!(r"{ours}\DefaultIcon"), "", &self.file(icon))?;
                // Otherwise Explorer opens nothing when more than 15 files are selected.
                self.set(&format!(r"{ours}\shell\open"), "MultiSelectModel", "Player")?;
                self.set(&format!(r"{ours}\shell\open\command"), "", &self.open())?;
                self.set(&offered, id, "")?;
                self.set(&format!(r"{CAPABILITIES}\FileAssociations"), ending, id)?;
                // Only where nobody has chosen anything. Everything else is up to the person, in Windows' settings.
                if free {
                    if let Some((old, _)) = self.get(&class, "").filter(|v| !is_ours(&v.0)) {
                        self.set(&class, BEFORE, &old)?;
                    }
                    self.set(&class, "", id)?;
                }
            } else if was {
                self.remove_value(&offered, id)?;
                self.remove_value(&format!(r"{CAPABILITIES}\FileAssociations"), ending)?;
                if self.get(&class, "").is_some_and(|v| v.0 == id) {
                    match self.get(&class, BEFORE).filter(|v| !is_ours(&v.0)) {
                        Some((old, _)) => self.set(&class, "", &old)?,
                        None => self.remove_value(&class, "")?,
                    }
                }
                self.remove_value(&class, BEFORE)?;
            }
        }
        for id in ["SkimViewer.step", "SkimViewer.stl"] {
            let any = |which: [bool; 3]| TYPES.iter().zip(which).any(|(t, on)| on && t.1 == id);
            if any(was) && !any(on) {
                self.remove(&format!(r"{CLASSES}\{id}"))?;
            }
        }
        if on.contains(&true) {
            self.set(CAPABILITIES, "ApplicationName", APP)?;
            self.set(CAPABILITIES, "ApplicationDescription", "Shows and measures STEP and STL files")?;
            self.set(REGISTERED, APP, CAPABILITIES)
        } else if was.contains(&true) && self.holds(&format!(r"{CAPABILITIES}\FileAssociations")).is_none() {
            // Otherwise another copy still has some of the types.
            self.remove_value(REGISTERED, APP)?;
            self.remove(r"Software\SkimViewer")
        } else {
            Ok(())
        }
    }

    /// In two places: under our types, which counts when SkimViewer opens them, and under the endings, for when it does not.
    fn thumbnails(&self, on: bool, types: [bool; 3]) -> Result<(), String> {
        let ours = TYPES.iter().zip(types).filter(|(_, registered)| *registered || !on).map(|(t, _)| format!(r"{CLASSES}\{}\ShellEx\{PROVIDER}", t.1));
        let endings = TYPES.iter().map(|t| format!(r"{CLASSES}\SystemFileAssociations\{}\ShellEx\{PROVIDER}", t.0));
        if on {
            let class = thumbnail_class();
            self.set(&class, "", &self.file("skimview_thumbnail.dll"))?;
            self.set(&class, "ThreadingModel", "Apartment")?;
        } else {
            self.remove(&format!(r"{CLASSES}\CLSID\{THUMBNAILS}"))?;
        }
        for place in ours.chain(endings) {
            match (on, self.get(&place, "")) {
                (true, None) => self.set(&place, "", THUMBNAILS)?,
                (false, Some((id, _))) if id == THUMBNAILS => self.remove(&place)?,
                _ => {} // another program's
            }
        }
        Ok(())
    }

    /// At the end of the person's own PATH. Everything else in it stays letter for letter, also `%NAMES%`.
    fn command(&self, on: bool) -> Result<(), String> {
        let (path, kind) = self.read(ENVIRONMENT, "Path")?.unwrap_or((String::new(), REG_EXPAND_SZ));
        let there = entries(&path).any(|e| same(e, &self.folder));
        let new = match (on, there) {
            (true, false) => {
                let folder = self.folder.display();
                if path.is_empty() || path.ends_with(';') { format!("{path}{folder}{}", &path[path.len().saturating_sub(1)..]) } else { format!("{path};{folder}") }
            }
            (false, true) => path.split(';').filter(|e| !same(e, &self.folder)).collect::<Vec<_>>().join(";"),
            _ => return Ok(()),
        };
        if new.is_empty() { self.remove_value(ENVIRONMENT, "Path") } else { self.write(ENVIRONMENT, "Path", &new, kind) }
    }

    fn path(&self) -> Option<(String, REG_VALUE_TYPE)> {
        self.get(ENVIRONMENT, "Path")
    }

    fn get(&self, key: &str, name: &str) -> Option<(String, REG_VALUE_TYPE)> {
        self.read(key, name).ok().flatten()
    }

    /// A text as it is written there, with the names of variables in it. Nothing if it is not there. An error if it is there
    /// and cannot be read, so that nobody writes over it.
    fn read(&self, key: &str, name: &str) -> Result<Option<(String, REG_VALUE_TYPE)>, String> {
        let odd = || format!("{name} in {key} cannot be read, so it stays as it is");
        let (key, name) = (HSTRING::from(format!("{}{key}", self.before)), HSTRING::from(name));
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let (mut kind, mut bytes) = (REG_SZ, 0);
        // SAFETY: the strings end in a zero, and the numbers outlive the call.
        let there = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, flags, Some(&mut kind), None, Some(&mut bytes)) };
        if [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&there) {
            return Ok(None);
        }
        there.ok().map_err(|_| odd())?;
        let mut text = vec![0u16; bytes as usize / 2 + 1];
        bytes = size_of_val(&text[..]) as u32;
        // SAFETY: as above, and there is room for as many bytes as it says.
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, flags, Some(&mut kind), Some(text.as_mut_ptr().cast()), Some(&mut bytes)) }.ok().map_err(|_| odd())?;
        text.truncate(text.iter().position(|&c| c == 0).unwrap_or(text.len()));
        Ok(Some((String::from_utf16(&text).map_err(|_| odd())?, kind)))
    }

    fn set(&self, key: &str, name: &str, text: &str) -> Result<(), String> {
        self.write(key, name, text, REG_SZ)
    }

    fn write(&self, key: &str, name: &str, text: &str, kind: REG_VALUE_TYPE) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let key = format!("{}{key}", self.before);
        // SAFETY: the strings end in a zero, and the text outlives the call and is as long as it says.
        let done = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(&key), &HSTRING::from(name), kind.0, Some(wide.as_ptr().cast()), size_of_val(&wide[..]) as u32) };
        fine(done, &key)
    }

    fn remove_value(&self, key: &str, name: &str) -> Result<(), String> {
        let full = format!("{}{key}", self.before);
        // SAFETY: both strings end in a zero and outlive the call.
        fine(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(&full), &HSTRING::from(name)) }, &full)?;
        self.tidy(key)
    }

    /// With everything in it.
    fn remove(&self, key: &str) -> Result<(), String> {
        assert!(key.contains("SkimViewer") || key.contains(THUMBNAILS) || key.contains(PROVIDER), "{key} is not ours");
        self.delete(key)?;
        self.tidy(key.rsplit_once('\\').map_or("", |(parent, _)| parent))
    }

    /// Goes up from here and takes away what is empty now, so that nothing is left of us.
    fn tidy(&self, mut key: &str) -> Result<(), String> {
        while !key.is_empty() && self.holds(key) == Some(0) {
            self.delete(key)?;
            key = key.rsplit_once('\\').map_or("", |(parent, _)| parent);
        }
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let key = format!("{}{key}", self.before);
        // SAFETY: the string ends in a zero and outlives the call.
        fine(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&key)) }, &key)
    }

    /// How many keys and values are in a key, if it is there.
    fn holds(&self, key: &str) -> Option<u32> {
        let (mut open, mut keys, mut values) = (HKEY::default(), 0, 0);
        // SAFETY: the string ends in a zero, the numbers outlive the calls, and the key is closed once, only if it was opened.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(format!("{}{key}", self.before)), None, KEY_READ, &mut open).is_err() {
                return None;
            }
            let asked = RegQueryInfoKeyW(open, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None);
            let _ = RegCloseKey(open);
            asked.is_ok().then_some(keys + values)
        }
    }
}

fn is_ours(id: &str) -> bool {
    TYPES.iter().any(|t| t.1 == id)
}

fn thumbnail_class() -> String {
    format!(r"{CLASSES}\CLSID\{THUMBNAILS}\InprocServer32")
}

fn entries(path: &str) -> impl Iterator<Item = &str> {
    path.split(';')
}

/// Whether an entry of the PATH is this folder.
fn same(entry: &str, folder: &Path) -> bool {
    let plain = |text: &str| text.trim().trim_matches('"').trim_end_matches('\\').to_lowercase();
    plain(entry) == plain(&folder.display().to_string())
}

/// Windows knows best which of the many places in the registry counts.
fn asked(ending: &str, what: ASSOCSTR) -> Option<String> {
    let mut text = [0u16; 260];
    let mut size = text.len() as u32;
    // SAFETY: the ending ends in a zero, and there is room for as many letters as it says.
    unsafe { AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, what, &HSTRING::from(ending), PCWSTR::null(), Some(PWSTR(text.as_mut_ptr())), &mut size) }.ok().ok()?;
    Some(String::from_utf16_lossy(text.split(|&c| c == 0).next().unwrap_or_default()))
}

/// What is gone already does not have to be removed.
fn fine(code: WIN32_ERROR, key: &str) -> Result<(), String> {
    if [ERROR_SUCCESS, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&code) { Ok(()) } else { Err(format!("Windows does not allow a change of {key}: {}", windows::core::Error::from(code.to_hresult()).message())) }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::System::Registry::{REG_MULTI_SZ, RRF_RT_ANY};

    /// A place in the registry that only this test has, and that is gone afterwards.
    pub struct Corner(pub Registration);

    impl Corner {
        pub fn another_program_opens(&self, ending: &str) {
            self.0.set(&format!(r"{CLASSES}\{ending}"), "", "Other.program").unwrap();
            self.0.set(&format!(r"{CLASSES}\Other.program"), "", "It is there").unwrap();
        }

        pub fn new(name: &str) -> Self {
            Self(Registration { before: format!(r"Software\SkimViewer test {} {name}\", std::process::id()), folder: r"C:\Tools\Skim Viewer".into() })
        }
    }

    impl Drop for Corner {
        fn drop(&mut self) {
            self.0.before.pop(); // the key of this test itself has no backslash
            self.0.delete("").unwrap();
        }
    }

    const ALL: Switches = Switches { types: [true; 3], thumbnails: true, command: true };

    #[test]
    fn everything_can_be_switched_on_and_leaves_nothing_behind() {
        let corner = Corner::new("all");
        let r = &corner.0;
        assert_eq!(r.now(), Switches::default());
        r.change(ALL).unwrap();
        assert_eq!(r.now(), ALL);
        let default = |ending: &str| r.get(&format!(r"{CLASSES}\{ending}"), "").map(|v| v.0);
        assert_eq!(TYPES.map(|t| default(t.0).unwrap()), ["SkimViewer.step", "SkimViewer.step", "SkimViewer.stl"]);
        assert_eq!(r.get(r"Software\Classes\SkimViewer.stl\shell\open\command", "").unwrap().0, r#""C:\Tools\Skim Viewer\skimviewer.exe" "%1""#);
        r.change(ALL).unwrap(); // an update
        assert_eq!(r.path().unwrap().0, r"C:\Tools\Skim Viewer");
        r.change(Switches::default()).unwrap();
        assert_eq!(r.now(), Switches::default());
        assert!(TYPES.iter().all(|t| default(t.0).is_none() && r.opens(t.0) == Opens::Nobody));
        r.set("Somebody", "", "else").unwrap();
        r.remove_value("Somebody", "").unwrap();
        assert!(["Somebody", "Software", ENVIRONMENT].iter().all(|key| r.holds(key).is_none()), "not even an empty key");
    }

    #[test]
    fn another_program_keeps_what_it_has() {
        let corner = Corner::new("other");
        let r = &corner.0;
        let (class, pictures) = (r"Software\Classes\.stl", format!(r"Software\Classes\SystemFileAssociations\.stl\ShellEx\{PROVIDER}"));
        corner.another_program_opens(".stl");
        r.set(&pictures, "", "{another one}").unwrap();
        let still = || (r.get(class, "").unwrap().0, r.get(&pictures, "").unwrap().0) == ("Other.program".into(), "{another one}".into());
        r.change(ALL).unwrap();
        assert!(still());
        assert_eq!(TYPES.map(|t| r.opens(t.0)), [Opens::Us, Opens::Us, Opens::Another]);
        r.change(Switches::default()).unwrap();
        assert!(still());
    }

    /// Such as one on a drive that is not connected now.
    #[test]
    fn a_program_that_cannot_be_found_gets_its_type_back() {
        let corner = Corner::new("gone");
        let r = &corner.0;
        let class = r"Software\Classes\.stl";
        r.set(class, "", "Gone.stl").unwrap();
        for _ in 0..2 {
            r.change(ALL).unwrap(); // the second one is an update
            assert_eq!(r.get(class, "").unwrap().0, "SkimViewer.stl");
        }
        r.change(Switches::default()).unwrap();
        assert_eq!((r.get(class, "").unwrap().0.as_str(), r.holds(class)), ("Gone.stl", Some(1)));
    }

    #[test]
    fn our_own_name_is_never_the_program_before() {
        let corner = Corner::new("own name");
        let r = &corner.0;
        let (step, stl) = (r"Software\Classes\.step", r"Software\Classes\.stl");
        r.set(stl, "", "Gone.stl").unwrap();
        r.change(ALL).unwrap();
        for id in ["SkimViewer.step", "SkimViewer.stl"] {
            r.remove(&format!(r"{CLASSES}\{id}")).unwrap(); // somebody cleaned up, and Windows finds nobody for the ending
        }
        assert_eq!(TYPES.map(|t| r.opens(t.0)), [Opens::Nobody; 3]);
        r.change(ALL).unwrap();
        assert_eq!((r.get(step, BEFORE), r.get(stl, BEFORE).unwrap().0.as_str()), (None, "Gone.stl"));
        r.set(step, BEFORE, "SkimViewer.step").unwrap(); // 0.1.1 did
        r.change(Switches::default()).unwrap();
        assert_eq!((r.holds(step), r.get(stl, "").unwrap().0.as_str()), (None, "Gone.stl"));
    }

    #[test]
    fn thumbnails_also_go_from_types_that_another_copy_has_now() {
        let corner = Corner::new("thumbnails");
        let r = &corner.0;
        let other = Registration { before: r.before.clone(), folder: r"D:\SkimViewer".into() };
        r.change(ALL).unwrap();
        let types = Switches { types: [true; 3], ..Default::default() };
        other.change(types).unwrap();
        r.change(Switches::default()).unwrap();
        assert_eq!(other.now(), types);
        assert!(TYPES.iter().all(|t| r.holds(&format!(r"{CLASSES}\{}\ShellEx", t.1)).is_none()));
    }

    /// Such as an installed one and a portable one.
    #[test]
    fn a_copy_in_another_folder_takes_over_and_gives_nothing_away() {
        let corner = Corner::new("copy");
        let r = &corner.0;
        let other = Registration { before: r.before.clone(), folder: r"D:\SkimViewer".into() };
        r.change(ALL).unwrap();
        assert_eq!(other.now(), Switches::default());
        other.change(Switches::default()).unwrap();
        assert_eq!(r.now(), ALL, "nothing here belongs to the other one");
        other.change(ALL).unwrap();
        assert_eq!((other.now(), r.now()), (ALL, Switches { command: true, ..Default::default() }), "both folders can be in the PATH");
        r.change(Switches::default()).unwrap();
        assert_eq!(other.now(), ALL);
        // One type goes to the first copy and is switched off there. The second one still has to know the others.
        let stl = Switches { types: [false, false, true], ..Default::default() };
        r.change(stl).unwrap();
        r.change(Switches::default()).unwrap();
        assert_eq!(other.now().types, [true, true, false]);
        other.change(Switches::default()).unwrap();
        assert!(r.holds("Software").is_none(), "nothing is left behind");
    }

    #[test]
    fn the_installer_names_what_it_wants() {
        let named = |names: &[&str]| Switches::named(names.iter().map(OsStr::new));
        assert_eq!(named(&["step", "stp", "stl", "thumbnails", "command"]), Ok(ALL));
        assert_eq!(named(&["stl"]), Ok(Switches { types: [false, false, true], ..Default::default() }));
        assert_eq!(named(&[]), Ok(Switches::default()));
        assert_eq!(named(&["STL"]), named(&["stl"]));
        // PowerShell breaks an option of msiexec that has spaces in it.
        assert_eq!(named(&["step,stp,stl,thumbnails,command"]), Ok(ALL));
        assert_eq!(named(&["step,", "stp"]), named(&["step", "stp"]));
        assert!(named(&["stl", ".obj"]).is_err());
    }

    /// Both have the same name for Windows.
    #[test]
    fn step_stays_when_only_stp_is_switched_off() {
        let corner = Corner::new("stp");
        let r = &corner.0;
        r.change(ALL).unwrap();
        let types = [true, false, false];
        r.change(Switches { types, ..ALL }).unwrap();
        assert_eq!(r.now().types, types);
        assert!(r.get(r"Software\Classes\SkimViewer.step\shell\open\command", "").is_some() && r.get(r"Software\Classes\SkimViewer.stl", "").is_none());
    }

    #[test]
    fn a_path_that_cannot_be_read_stays_and_does_not_stop_the_rest() {
        let corner = Corner::new("odd path");
        let r = &corner.0;
        for (kind, text) in [(REG_MULTI_SZ, r"C:\a;C:\b".encode_utf16().chain([0, 0]).collect::<Vec<u16>>()), (REG_SZ, vec![b'C' as u16, 0xD800, 0])] {
            let bytes: Vec<u8> = text.iter().flat_map(|c| c.to_le_bytes()).collect();
            let key = HSTRING::from(format!("{}{ENVIRONMENT}", r.before));
            // SAFETY: the strings end in a zero, and the bytes outlive the call and are as many as it says.
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, w!("Path"), kind.0, Some(bytes.as_ptr().cast()), bytes.len() as u32) }.ok().unwrap();
            assert!(r.change(ALL).is_err());
            assert_eq!(r.now(), Switches { command: false, ..ALL }, "the rest is on");
            let (mut after, mut size) = (vec![0u8; 100], 100);
            // SAFETY: as above, and there is room for as many bytes as it says.
            unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, w!("Path"), RRF_RT_ANY, None, Some(after.as_mut_ptr().cast()), Some(&mut size)) }.ok().unwrap();
            assert_eq!(after[..size as usize], bytes[..], "not a letter is different");
            r.change(Switches::default()).unwrap();
        }
    }

    #[test]
    fn the_rest_of_the_path_stays_letter_for_letter() {
        let corner = Corner::new("path");
        let r = &corner.0;
        let command = |on| r.change(Switches { command: on, ..Default::default() }).unwrap();
        for (kind, before, on) in [
            (REG_EXPAND_SZ, r"%USERPROFILE%\bin;C:\a b;", r"%USERPROFILE%\bin;C:\a b;C:\Tools\Skim Viewer;"),
            (REG_SZ, r"C:\a;;C:\ä", r"C:\a;;C:\ä;C:\Tools\Skim Viewer"),
        ] {
            r.write(ENVIRONMENT, "Path", before, kind).unwrap();
            command(true);
            assert_eq!(r.path().unwrap(), (on.to_string(), kind));
            command(true);
            assert_eq!(r.path().unwrap().0, on, "never twice");
            command(false);
            assert_eq!(r.path().unwrap(), (before.to_string(), kind));
        }
        r.remove_value(ENVIRONMENT, "Path").unwrap();
        command(true);
        assert_eq!(r.path().unwrap(), (r"C:\Tools\Skim Viewer".into(), REG_EXPAND_SZ));
        command(false);
        assert_eq!(r.path(), None);
        // Somebody else wrote it in another way.
        r.write(ENVIRONMENT, "Path", r#"C:\a;"c:\tools\skim viewer\";C:\b"#, REG_SZ).unwrap();
        assert!(r.now().command);
        command(false);
        assert_eq!(r.path().unwrap().0, r"C:\a;C:\b");
    }
}
