//! Puts a newer version in the place of this one, with the kind of installer that was used before. Nothing in here goes online.

use skimview_core::update::{BLOCKED, COPY, DAMAGED, DISK, FAILED, IN_USE, UNFINISHED, UPDATED, folder, runs};
use skimview_core::PRODUCT;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::ApplicationInstallationAndServicing::MsiEnumRelatedProductsW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_SETFOREGROUND, MessageBoxW};
use windows::core::{HSTRING, PWSTR, w};

/// Why there was no update, one of the reasons that the app knows.
pub type Failed = &'static str;

/// How long the app may take to close.
const PATIENCE: Duration = Duration::from_secs(30);

/// What tools/dist.ps1 puts into the folder, and Inno Setup's own two. tools/dist_check.py compares. The rest of the folder
/// may belong to somebody else.
const FILES: [&str; 11] = [
    "LICENSE.txt", "RUST_NOTICES.html", "THIRD_PARTY_NOTICES.txt", "skimview-update.exe", "skimview.exe", "skimview_thumbnail.dll", "skimviewer.exe", "step-file.ico", "stl-file.ico",
    "unins000.dat", "unins000.exe",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Installer {
    Exe,
    Msi,
}

impl Installer {
    pub fn file(self) -> &'static str {
        match self {
            Self::Exe => "SkimViewer-setup.exe",
            Self::Msi => "SkimViewer.msi",
        }
    }

    /// Which one Windows knows for this folder. None for a portable copy, and for one that was built here.
    pub fn of(app: &Path) -> Option<Self> {
        let mut text = [0u16; 1024];
        let mut bytes = size_of_val(&text) as u32;
        let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{E27CCB11-5A57-4FC0-9A2E-8779AB6022B5}_is1");
        // SAFETY: there is room for as many bytes as it says, and it ends with a zero.
        let known = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("InstallLocation"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut bytes)) }.is_ok();
        let exe = known.then(|| std::ffi::OsString::from_wide(&text[..(bytes as usize / 2).saturating_sub(1)]).into());

        let mut product = [0u16; 39];
        // SAFETY: a product code has 38 letters and a zero.
        let known = unsafe { MsiEnumRelatedProductsW(w!("{0BB6D5B5-0E9E-4C7B-9C1B-5B7E3F0C2A61}"), None, 0, PWSTR(product.as_mut_ptr())) } == 0;
        // The .msi always installs there, also an update.
        let msi = std::env::var_os("LOCALAPPDATA").filter(|_| known).map(|local| Path::new(&local).join("Programs").join(PRODUCT));
        Self::among(app, exe, msi)
    }

    fn among(app: &Path, exe: Option<PathBuf>, msi: Option<PathBuf>) -> Option<Self> {
        let app = app.canonicalize().ok()?;
        let here = |folder: Option<PathBuf>| folder.is_some_and(|folder| !folder.as_os_str().is_empty() && folder.canonicalize().is_ok_and(|folder| folder == app));
        if here(exe) { Some(Self::Exe) } else { here(msi).then_some(Self::Msi) }
    }

    /// Asks nothing and keeps every option that is on. Never without /norestart: Windows may otherwise restart the computer.
    fn command(self, file: &Path) -> Command {
        match self {
            Self::Exe => {
                let mut command = Command::new(file);
                command.args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]); // shows how far it is
                command
            }
            Self::Msi => {
                let windows = std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into());
                let mut command = Command::new(Path::new(&windows).join("System32/msiexec.exe"));
                // With /passive it would show how far it is, but might ask about programs that use a file.
                command.arg("/i").arg(file).args(["/qn", "/norestart"]);
                command
            }
        }
    }
}

fn outcome(ended: std::io::Result<Option<i32>>) -> Result<(), Failed> {
    match ended {
        Ok(Some(0 | 3010)) => Ok(()), // 3010: Windows replaces a file that Explorer still uses when it starts the next time
        Err(_) | Ok(Some(1625)) => Err(BLOCKED),
        Ok(_) => Err(UNFINISHED),
    }
}

/// This finds a damaged download. It proves nothing about who made the installer: whoever can change that on GitHub can
/// change the list of sums too. Only a signature would.
pub fn sha256(bytes: &[u8]) -> String {
    let mut sum = [0; 32];
    // SAFETY: both are plain memory, and it knows how long they are.
    let done = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut sum) };
    assert!(done.is_ok(), "Windows has SHA-256");
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The file, if it is the one with this SHA-256. For as long as this is open, nobody can change, replace or delete it.
fn held(file: &Path, sum: &str) -> Option<File> {
    let mut held = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ.0).open(file).ok()?;
    let mut bytes = Vec::new();
    held.read_to_end(&mut bytes).ok()?;
    (sha256(&bytes) == sum).then_some(held)
}

/// Those of our files that are there.
fn ours(folder: &Path) -> Vec<PathBuf> {
    let kernel = fs::read_dir(folder.join("kernel")).into_iter().flatten().flatten().map(|file| Path::new("kernel").join(file.file_name()));
    FILES.iter().map(PathBuf::from).filter(|file| folder.join(file).exists()).chain(kernel).collect()
}

/// Installs, and if that fails, brings back the old files. Inno Setup does not: by then it has deleted the old kernel.
fn replace(app: &Path, old: &Path, install: impl FnOnce() -> Result<(), Failed>) -> Result<(), Failed> {
    fs::create_dir_all(old.join("kernel")).map_err(|_| DISK)?;
    for file in ours(app) {
        fs::copy(app.join(&file), old.join(&file)).map_err(|_| DISK)?;
    }
    install().inspect_err(|_| {
        let _ = fs::create_dir_all(app.join("kernel"));
        for file in ours(old) {
            // Somebody may have started a new one just now, which ends at once. What stays in use was not replaced either.
            for _ in 0..100 {
                if fs::copy(old.join(&file), app.join(&file)).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    })
}

/// Explorer keeps the DLL for the thumbnails loaded for a while. Then Windows Installer cannot replace it, and gives up. But
/// it can be moved, as skimviewer.iss does. Not within the folder, where nobody would delete it when SkimViewer is removed.
fn set_aside(app: &Path, beside: &Path, install: impl FnOnce() -> Result<(), Failed>) -> Result<(), Failed> {
    for left in fs::read_dir(beside).into_iter().flatten().flatten() {
        let name = left.file_name();
        if name.to_string_lossy().starts_with("skimview_thumbnail ") {
            let _ = fs::remove_file(left.path()); // from an earlier update
        }
    }
    let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let (dll, old) = (app.join("skimview_thumbnail.dll"), beside.join(format!("skimview_thumbnail {now}.old")));
    let moved = fs::rename(&dll, &old).is_ok();
    let done = install();
    if moved {
        // If Explorer still has it, the next update deletes it.
        let _ = if done.is_ok() { fs::remove_file(&old) } else { fs::rename(&old, &dll) };
    }
    done
}

/// The kernel does not mark itself as in use. It may be at work for Explorer, or about to end after the app.
fn running(app: &Path) -> bool {
    ["skimviewer.exe", "skimview.exe", "skimview-update.exe", "kernel/skimview-kernel.exe"].iter().any(|program| runs(&app.join(program)))
}

/// Waits until no program of ours is open any more, nor whatever else is asked for.
fn closed(other: impl Fn() -> bool) -> bool {
    let began = Instant::now();
    loop {
        // SAFETY: the name outlives the call, and the handle is closed once.
        let open = other() || unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &HSTRING::from(PRODUCT)).and_then(|mark| CloseHandle(mark)) }.is_ok();
        if !open || began.elapsed() > PATIENCE {
            return !open;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Opens the app again. In its own folder, because the one that a program runs in cannot be deleted.
fn start(app: &Path, failed: Option<Failed>) -> Result<(), Failed> {
    let mut command = Command::new(app.join("skimviewer.exe"));
    command.args(failed.map_or(vec![UPDATED], |why| vec![FAILED, why])).current_dir(app);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(|_| BLOCKED)
}

/// This program cannot stay in the folder that is about to be replaced, so a copy of it does the rest.
pub fn hand_over(app: &Path, installer: Installer, bytes: &[u8], sum: &str) {
    let folder = folder();
    let handed = || {
        let _ = fs::remove_dir_all(&folder); // an earlier one may have been interrupted
        fs::create_dir_all(folder.parent()?).ok()?;
        fs::create_dir(&folder).ok()?; // it must be new
        fs::write(folder.join(installer.file()), bytes).ok()?;
        let copy = folder.join(COPY);
        fs::copy(std::env::current_exe().ok()?, &copy).ok()?;
        let mut command = Command::new(copy);
        command.arg("install").arg(app).arg(sum).current_dir(&folder).creation_flags(CREATE_NO_WINDOW.0);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
    };
    if handed().is_none() {
        closed(|| false); // this very program still runs
        let _ = start(app, Some(DISK));
    }
}

/// The copy says this and not the app, which would keep itself in use and stop the installer. Only as long as it takes
/// to read, because while this runs, others believe that the update is not over.
pub fn tell() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(8));
        std::process::exit(0);
    });
    let text = w!("SkimViewer is being updated, and opens again by itself. After that you can open your file.");
    // SAFETY: the texts end in a zero.
    unsafe { MessageBoxW(None, text, w!("SkimViewer"), MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

/// What the copy does: waits until the app is closed, installs the file beside it, and opens the app again in any case.
pub fn install(app: &Path, sum: &str) -> Result<(), Failed> {
    let here = std::env::current_exe().map_err(|_| UNFINISHED)?.with_file_name("");
    let update = || {
        if !closed(|| running(app)) {
            return Err(IN_USE);
        }
        let installer = Installer::of(app).ok_or(UNFINISHED)?;
        let file = here.join(installer.file());
        let _held = held(&file, sum).ok_or(DAMAGED)?;
        // Nobody stops it if it takes long, because half an installation is worse.
        let run = || outcome(installer.command(&file).status().map(|status| status.code()));
        match installer {
            Installer::Exe => replace(app, &here.join("old"), || run().and_then(|()| start(app, None))), // the new version has to start too
            Installer::Msi => set_aside(app, &here.with_file_name(""), run).and_then(|()| start(app, None)), // Windows itself brings back the rest
        }
    };
    update().inspect_err(|why| _ = start(app, Some(why)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use skimview_core::update::{BLOCKED, DISK, UNFINISHED};
    use std::fs;
    use std::io::Error;
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};

    /// A folder of its own, gone at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("skimview update {name} {}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn windows_knows_which_installer_was_used_for_this_very_folder() {
        let all = Folder::new("kinds");
        let [here, there] = ["Here", "There"].map(|name| all.0.join(name));
        [&here, &there].into_iter().for_each(|folder| fs::create_dir(folder).unwrap());
        // As Inno Setup writes it, and as somebody may have typed it.
        let like = |text: &str| Some(all.0.join(text));
        assert_eq!(Installer::among(&here, like("Here\\"), None), Some(Installer::Exe));
        assert_eq!(Installer::among(&here, like("hERE"), like("There")), Some(Installer::Exe));
        assert_eq!(Installer::among(&here, None, like("There\\..\\Here")), Some(Installer::Msi));
        assert_eq!(Installer::among(&here, like("There"), like("Here")), Some(Installer::Msi));
        for (exe, msi) in [(None, None), (like("There"), None), (None, like("There")), (like("gone"), like("gone")), (like(""), None)] {
            assert_eq!(Installer::among(&here, exe, msi), None, "a portable copy");
        }
        assert_eq!(Installer::among(&all.0.join("gone"), like("gone"), None), None);
    }

    /// One without it restarted the owner's computer once.
    #[test]
    fn no_installer_may_restart_the_computer_or_ask() {
        let file = Path::new("C:/a folder/file");
        let command = |installer: Installer| {
            let command = installer.command(file);
            (PathBuf::from(command.get_program()), command.get_args().map(|a| a.to_string_lossy().to_lowercase()).collect::<Vec<_>>())
        };
        let (program, args) = command(Installer::Exe);
        assert_eq!((program.as_path(), &args[..]), (file, &["/silent", "/suppressmsgboxes", "/norestart"].map(String::from)[..]));
        let (program, args) = command(Installer::Msi);
        assert!(program.is_absolute() && program.is_file() && program.ends_with("System32/msiexec.exe"), "{program:?}");
        assert_eq!(args, ["/i", "c:/a folder/file", "/qn", "/norestart"]);
    }

    #[test]
    fn sha256_is_the_one_that_everybody_has() {
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn a_kernel_at_work_is_waited_for() {
        let folder = Folder::new("running");
        let kernel = folder.0.join("kernel/skimview-kernel.exe");
        assert!(!running(&folder.0), "nothing is there");
        fs::create_dir(kernel.parent().unwrap()).unwrap();
        fs::copy(Path::new(&std::env::var_os("WINDIR").unwrap()).join("System32/cmd.exe"), &kernel).unwrap();
        let before = fs::read(&kernel).unwrap();
        assert!(!running(&folder.0));
        let mut child = Command::new(&kernel).arg("/d").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap(); // until nobody can write to it any more
        assert!(running(&folder.0));
        drop(child.stdin.take());
        child.wait().unwrap();
        assert!(!running(&folder.0) && fs::read(&kernel).unwrap() == before);
    }

    #[test]
    fn a_checked_file_stays_what_it_is_until_the_installer_is_done() {
        let folder = Folder::new("held");
        let [file, other] = ["setup.exe", "other.exe"].map(|name| folder.0.join(name));
        fs::copy(Path::new(&std::env::var_os("WINDIR").unwrap()).join("System32/hostname.exe"), &file).unwrap();
        fs::write(&other, "something else").unwrap();
        let sum = sha256(&fs::read(&file).unwrap());
        assert!(held(&other, &sum).is_none() && held(&folder.0.join("gone"), &sum).is_none() && held(&file, "").is_none());
        let open = held(&file, &sum).unwrap();
        assert!(fs::write(&file, "x").is_err() && fs::OpenOptions::new().append(true).open(&file).is_err(), "changed");
        assert!(fs::remove_file(&file).is_err() && fs::rename(&file, folder.0.join("away")).is_err() && fs::rename(&other, &file).is_err(), "replaced");
        assert!(fs::rename(&folder.0, folder.0.with_extension("away")).is_err(), "with its folder");
        assert!(Command::new(&file).output().unwrap().status.success(), "but it can be started");
        drop(open);
        fs::write(&file, "x").unwrap();
    }

    /// An .msi fails with 1603 while Explorer has it.
    #[test]
    fn a_dll_that_explorer_has_loaded_is_out_of_the_way_and_comes_back_after_a_failure() {
        let folder = Folder::new("aside");
        let [app, beside] = ["app", "beside"].map(|name| folder.0.join(name));
        [&app, &beside].into_iter().for_each(|folder| fs::create_dir(folder).unwrap());
        let dll = app.join("skimview_thumbnail.dll");
        fs::copy(Path::new(&std::env::var_os("WINDIR").unwrap()).join("System32/version.dll"), &dll).unwrap();
        fs::write(beside.join("settings.json"), "theirs").unwrap();
        let old = fs::read(&dll).unwrap();
        let left = || fs::read_dir(&beside).unwrap().count() - 1;
        // SAFETY: the name outlives the call, and nothing in the file is run.
        let loaded = unsafe { LoadLibraryExW(&HSTRING::from(dll.as_path()), None, DONT_RESOLVE_DLL_REFERENCES) }.unwrap();
        assert!(fs::write(&dll, "new").is_err() && fs::remove_file(&dll).is_err(), "Windows keeps it");
        // Windows Installer takes back what it wrote. If it could not, the old one still counts.
        for leaves in [false, true] {
            let fails = || {
                fs::write(&dll, "new").unwrap();
                if !leaves {
                    fs::remove_file(&dll).unwrap();
                }
                Err(UNFINISHED)
            };
            assert_eq!(set_aside(&app, &beside, fails), Err(UNFINISHED));
            assert_eq!((fs::read(&dll).unwrap() == old, left()), (true, 0));
        }
        let works = || fs::write(&dll, "new").map_err(|_| UNFINISHED);
        assert_eq!(set_aside(&app, &beside, works), Ok(()));
        assert_eq!((fs::read(&dll).unwrap(), left()), (b"new".to_vec(), 1), "Explorer still has the old one");
        // SAFETY: it was loaded once, and nothing uses it.
        unsafe { FreeLibrary(loaded) }.unwrap();
        assert_eq!((set_aside(&app, &beside, works), left()), (Ok(()), 0), "the next update deletes it");
        fs::remove_file(&dll).unwrap();
        assert_eq!((set_aside(&app, &beside, || Err(BLOCKED)), dll.exists(), left()), (Err(BLOCKED), false, 0), "there was none");
        assert_eq!(fs::read(beside.join("settings.json")).unwrap(), b"theirs");
    }

    /// What Inno Setup leaves behind if it fails halfway: the old kernel is gone, and some files are new.
    #[test]
    fn a_failed_update_leaves_the_old_version_as_it_was() {
        let folder = Folder::new("old");
        let [app, old] = ["app", "old"].map(|name| folder.0.join(name));
        fs::create_dir_all(app.join("kernel")).unwrap();
        let theirs = app.join("not ours.txt");
        let files = ["skimviewer.exe", "skimview.exe", "kernel/skimview-kernel.exe", "kernel/a.dll"].map(|name| app.join(name));
        files.iter().chain([&theirs]).for_each(|file| fs::write(file, "old").unwrap());
        let reads = |file: &PathBuf| fs::read_to_string(file).unwrap_or_default();
        let breaks = |why| {
            fs::remove_dir_all(app.join("kernel")).unwrap();
            fs::write(&files[0], "new").unwrap();
            let _ = fs::remove_file(&files[1]);
            fs::write(&theirs, "changed by them").unwrap();
            Err(why)
        };
        assert_eq!(replace(&app, &old, || breaks(UNFINISHED)), Err(UNFINISHED));
        assert!(files.iter().all(|file| reads(file) == "old"), "{:?}", files.each_ref().map(reads));
        assert!(reads(&theirs) == "changed by them" && !old.join("not ours.txt").exists(), "the folder may belong to somebody else");

        // Somebody tries to start the new one just then. It ends at once, but until then Windows lets nobody replace it.
        let mut started = None;
        let meanwhile = || {
            fs::copy(Path::new(&std::env::var_os("WINDIR").unwrap()).join("System32/cmd.exe"), &files[1]).unwrap();
            let mut child = Command::new(&files[1]).arg("/d").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
            started = Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(40));
                drop(child.stdin.take());
                child.wait().unwrap();
            }));
            breaks(UNFINISHED).or(Err(BLOCKED))
        };
        assert_eq!(replace(&app, &old, meanwhile), Err(BLOCKED));
        started.unwrap().join().unwrap();
        assert!(files.iter().all(|file| fs::read(file).unwrap() == b"old"));

        fs::remove_dir_all(&old).unwrap();
        assert_eq!(replace(&app, &old, || fs::write(&files[0], "new").map_err(|_| DISK)), Ok(()));
        assert_eq!(reads(&files[0]), "new");
        // Without a copy of everything, the installer must not even start.
        fs::write(folder.0.join("a file"), "").unwrap();
        assert_eq!(replace(&app, &folder.0.join("a file"), || panic!("nothing could be brought back")), Err(DISK));
    }

    #[test]
    fn only_a_finished_installer_counts() {
        assert_eq!((outcome(Ok(Some(0))), outcome(Ok(Some(3010)))), (Ok(()), Ok(())));
        for code in [1, 2, 4, 5, 7, 8, 1602, 1603, 1618, 1638, 1641] {
            assert_eq!(outcome(Ok(Some(code))), Err(UNFINISHED), "{code}");
        }
        assert_eq!(outcome(Ok(None)), Err(UNFINISHED));
        // Smart App Control, a rule of the company, and a virus scanner
        for code in [4551, 1260, 225] {
            assert_eq!(outcome(Err(Error::from_raw_os_error(code))), Err(BLOCKED), "{code}");
        }
        assert_eq!(outcome(Ok(Some(1625))), Err(BLOCKED));
    }
}
