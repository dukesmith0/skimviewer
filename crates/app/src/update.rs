//! New versions. The app has no network code. It starts a small program of its own for that, only for whoever wants that,
//! and takes nothing from it but a version and a few fixed words.

use crate::app::App;
use crate::dialogs::filled;
use crate::theme;
use crate::ui::Ask;
use egui::{Align2, Area, Frame, Id as Key, Rect, Ui, vec2};
use skimview_core::update::{COPY, TELL, under_way};
use skimview_core::{PRODUCT, Version, version};
use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// The newest version, if any is published, and whether an installer can put it in the place of this one. Or what to say
/// to whoever asked.
pub type Answer = Result<Option<(Version, bool)>, &'static str>;

/// The program gives up by itself before that.
pub const PATIENCE: Duration = Duration::from_secs(15);

const SILENT: &str = "GitHub cannot be reached. Try again later";
const MISSING: &str = "skimview-update.exe does not start. Install SkimViewer again";
/// Also what it says when it is put after "because".
pub const NO_PROGRAM: &str = "skimview-update.exe does not start";

/// What the box at the bottom right is about.
pub enum Notice {
    /// `never` is "Don't ask again".
    Newer { version: Version, installed: bool, never: bool },
    Fetching(Version, Fetching),
    /// The other program only waits until this window is closed.
    Closing,
    /// Why there was no update.
    Failed(&'static str),
}

/// The other program at work. It stops when this is dropped.
pub struct Fetching {
    pub tell: ChildStdin,
    pub said: Receiver<String>,
}

pub fn text([a, b, c]: Version) -> String {
    format!("{a}.{b}.{c}")
}

/// Without a window of its own.
fn start(updater: &mut Command, input: Stdio) -> std::io::Result<Child> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    updater.creation_flags(CREATE_NO_WINDOW).stdin(input).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()
}

/// Waits, so not on the thread of the window.
pub fn ask(updater: &mut Command, patience: Duration) -> Answer {
    let mut child = start(updater, Stdio::null()).map_err(|_| MISSING)?;
    let began = Instant::now();
    while child.try_wait().is_ok_and(|ended| ended.is_none()) && began.elapsed() < patience {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill(); // does nothing if it has ended
    if !child.wait().is_ok_and(|status| status.success()) {
        return Err(SILENT);
    }
    let mut text = String::new();
    child.stdout.take().expect("stdout is piped").take(100).read_to_string(&mut text).map_err(|_| SILENT)?;
    understood(text.trim_ascii_end())
}

fn understood(text: &str) -> Answer {
    if text.is_empty() {
        return Ok(None);
    }
    let (number, installed) = text.strip_suffix(" installed").map_or((text, false), |number| (number, true));
    version(number).map(|new| Some((new, installed))).ok_or(SILENT)
}

/// Lets the other program fetch the installer. Its first line says how that went.
pub fn fetch(updater: &mut Command, wake: impl Fn() + Send + 'static) -> Option<Fetching> {
    let mut child = start(updater, Stdio::piped()).ok()?;
    let (tell, output) = child.stdin.take().zip(child.stdout.take())?;
    let (sender, said) = channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(output.take(100)).read_line(&mut line);
        let _ = sender.send(line.trim_ascii_end().to_string());
        wake();
    });
    Some(Fetching { tell, said })
}

/// For whoever starts the app during an update. A message of our own would keep this program in use, and stop the installer.
pub fn tell(folder: &Path) {
    let _ = start(Command::new(folder.join(COPY)).arg(TELL).current_dir(folder), Stdio::null());
}

/// Deletes what an update needed, but not before it is over.
pub fn clean(folder: &Path) {
    for _ in 0..3000 {
        if !under_way(folder) && (std::fs::remove_dir_all(folder).is_ok() || !folder.exists()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The box about new versions, and how much room it takes at the bottom right.
pub fn show(ui: &Ui, app: &mut App, rect: Rect) -> (Option<Ask>, f32) {
    let Some(mut notice) = app.notice.take() else { return (None, 0.) };
    if matches!(notice, Notice::Closing) {
        app.notice = Some(notice);
        return (Some(Ask::Exit), 0.);
    }
    // The number of the one that was clicked.
    let buttons = |ui: &mut Ui, names: &[&'static str]| ui.horizontal(|ui| names.iter().enumerate().filter(|(_, name)| ui.add(filled(ui, name)).clicked()).map(|(i, _)| i).last()).inner;
    let shown = Area::new(Key::unique("updates")).constrain_to(rect).anchor(Align2::RIGHT_BOTTOM, vec2(-10., -12.)).show(ui.ctx(), |ui| {
        ui.set_max_width(220.); // beside the toolbar in a window as large as at the first start
        let content = |ui: &mut Ui| match &mut notice {
            Notice::Newer { version, installed, never } => {
                ui.label(format!("{PRODUCT} {} is available", text(*version)));
                ui.weak(concat!("You have ", env!("CARGO_PKG_VERSION")));
                ui.label(if *installed { "Do you want to update now?" } else { "Do you want to download it now?" });
                ui.weak(if *installed {
                    "SkimViewer closes for up to a minute, and opens again with your files."
                } else {
                    "This copy was not installed, so the page on GitHub opens in your browser."
                });
                if app.settings.check_for_updates {
                    ui.scope(|ui| {
                        theme::switches(ui);
                        ui.checkbox(never, "Don't ask again");
                    });
                }
                buttons(ui, &[if *installed { "Update" } else { "Download" }, "Later"])
            }
            Notice::Fetching(version, _) => {
                ui.label(format!("Downloading {PRODUCT} {}…", text(*version)));
                ui.weak("SkimViewer then closes for up to a minute, and opens again with your files.");
                buttons(ui, &["Cancel"])
            }
            Notice::Failed(why) => {
                ui.label(format!("{PRODUCT} was not updated, because {why}."));
                ui.weak(concat!("You still have ", env!("CARGO_PKG_VERSION"), ". The new version is also on GitHub."));
                buttons(ui, &["Download", "Close"])
            }
            Notice::Closing => None,
        };
        Frame::popup(ui.style()).show(ui, content).inner
    });
    let mut ask = None;
    match (notice, shown.inner) {
        (notice, None) => app.notice = Some(notice),
        (Notice::Newer { version, installed, never }, Some(button)) => {
            app.settings.check_for_updates &= !never;
            match (button, installed) {
                (0, true) => app.update(version),
                (0, false) => ask = Some(Ask::Download),
                _ => {}
            }
        }
        (Notice::Failed(_), Some(0)) => ask = Some(Ask::Download),
        _ => {} // the other program stops, because nobody can tell it to go on any more
    }
    (ask, shown.response.rect.height() + ui.spacing().item_spacing.y)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use skimview_core::update::{INSTALL, READY};
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;

    /// Windows' command line in place of the program that goes online.
    pub fn stand_in(command: &str) -> Command {
        let mut cmd = Command::new("cmd");
        cmd.args(["/d", "/c"]).raw_arg(command);
        cmd
    }

    /// What a stand-in has written, as soon as it is there.
    pub fn heard(file: &Path) -> String {
        let began = Instant::now();
        loop {
            match std::fs::read_to_string(file) {
                Ok(text) if text.ends_with('\n') => return text.trim().to_string(),
                _ => assert!(began.elapsed() < Duration::from_secs(5), "it still waits"),
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// All at once, because starting it takes most of the time.
    fn say(all: &[(&str, Answer)], patience: u64) {
        std::thread::scope(|threads| {
            for (command, answer) in all {
                threads.spawn(move || assert_eq!(ask(&mut stand_in(command), Duration::from_millis(patience)), *answer, "{command}"));
            }
        });
    }

    #[test]
    fn a_version_is_all_that_is_taken_from_the_other_program() {
        assert_eq!((understood("0.10.0"), understood("0.10.0 installed")), (Ok(Some(([0, 10, 0], false))), Ok(Some(([0, 10, 0], true)))));
        for bad in ["hello", "installed", " installed", "0.10.0 installed installed", "0.10.0  installed", "0.10.0 Installed", "1.2.3\r\n1.2.4", "https://example.org/1.2.3", "1.2.3-beta"] {
            assert_eq!(understood(bad), Err(SILENT), "{bad:?}");
        }
        // The last one says a version, but then fails.
        say(&[("echo 0.10.0 installed", Ok(Some(([0, 10, 0], true)))), ("rem", Ok(None)), ("echo 1.2.3& exit 1", Err(SILENT))], 5000);
    }

    #[test]
    fn a_program_that_hangs_or_is_missing_ends_the_wait() {
        let began = Instant::now();
        // Counting in steps of 0 never ends, and writes more than anybody reads.
        say(&[("for /l %i in (1,0,2) do @echo 1.2.3", Err(SILENT))], 30);
        assert!(began.elapsed() < Duration::from_secs(5));
        assert_eq!(ask(&mut Command::new("C:/there is no/skimview-update.exe"), Duration::from_secs(5)), Err(MISSING));
        assert!(fetch(&mut Command::new("C:/there is no/skimview-update.exe"), || ()).is_none());
    }

    /// The other program goes on when it is told to, and hears it when nobody wants it any more.
    #[test]
    fn a_fetched_installer_waits_for_a_word() {
        let folder = std::env::temp_dir().join(format!("skimview fetch {}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let start = |name: &str| fetch(stand_in(&format!("echo {READY}& set heard=nothing& set /p heard=& call echo %^heard%> {name}")).current_dir(&folder), || ()).unwrap();
        let [mut wanted, cancelled] = ["wanted", "cancelled"].map(start);
        assert_eq!(wanted.said.recv_timeout(Duration::from_secs(5)).unwrap(), READY);
        writeln!(wanted.tell, "{INSTALL}").unwrap();
        drop(cancelled);
        assert_eq!((heard(&folder.join("wanted")).as_str(), heard(&folder.join("cancelled")).as_str()), (INSTALL, "nothing"));
        clean(&folder); // they are still about to end
    }

    /// Somebody opens a file while the installer works. What is in there may be all that is left of the old version.
    #[test]
    fn nothing_is_deleted_before_the_update_is_over() {
        let folder = std::env::temp_dir().join(format!("skimview clean later {}", std::process::id()));
        std::fs::create_dir_all(folder.join("old/kernel")).unwrap();
        let files = ["old/skimviewer.exe", "old/kernel/a.dll", "SkimViewer.msi"].map(|name| folder.join(name));
        files.iter().for_each(|file| std::fs::write(file, "x").unwrap());
        std::fs::write(folder.join(COPY), "x").unwrap();
        let runs = std::fs::OpenOptions::new().read(true).share_mode(1).open(folder.join(COPY)).unwrap(); // like Windows, only for reading
        std::thread::scope(|threads| {
            threads.spawn(|| clean(&folder));
            std::thread::sleep(Duration::from_millis(60));
            assert!(files.iter().all(|file| file.exists()));
            drop(runs);
        });
        assert!(!folder.exists());
    }

    #[test]
    fn nothing_is_left_of_an_update() {
        let folder = std::env::temp_dir().join(format!("skimview clean {}", std::process::id()));
        std::fs::create_dir_all(folder.join("old/kernel")).unwrap();
        std::fs::write(folder.join("old/kernel/a.dll"), "x").unwrap();
        // The other program ends a moment later.
        let open = std::fs::File::open(folder.join("old/kernel/a.dll")).unwrap();
        let busy = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            drop(open);
        });
        clean(&folder);
        busy.join().unwrap();
        assert!(!folder.exists());
        clean(&folder); // there is nothing to wait for
    }
}
