//! Looks for new versions on GitHub, and installs them. The only program of ours that goes online. The app starts it, and only
//! for whoever wants that.
//!
//! - Without anything, it prints the number of the newest version, and "installed" if an installer has put us here, and
//!   can do that with the newer one. Nothing if none is published
//! - With a number, it fetches the installer of that version and prints "ready", or why not. It goes on when it reads "install",
//!   and stops when nobody is there any more
//! - With "install", our folder and a SHA-256, it installs what is beside it. It says that to a copy of itself
//! - With "tell", that copy says that an update is under way

mod github;
mod install;
mod signature;

use github::{LARGEST, REPOSITORY, SIGNATURE, SUMS};
use install::{Failed, Installer};
use skimview_core::update::{DAMAGED, DOWNLOAD, INSTALL, READY, TELL, UNFINISHED};
use skimview_core::{Version, version};
use std::ffi::OsString;
use std::path::Path;
use std::process::exit;
use std::sync::mpsc::channel;
use std::time::Duration;

/// For everything that looking for a new version needs. Windows only limits each step on its own.
const PATIENCE: Duration = Duration::from_secs(10);

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let app = std::env::current_exe().map(|exe| exe.with_file_name("")).unwrap_or_default();
    let done = match &args[..] {
        [] => look(&app),
        [tell] if tell == TELL => {
            install::tell();
            Ok(())
        }
        [wanted] => update(&wanted.to_string_lossy(), &app).inspect_err(|why| println!("{why}")).map_err(String::from),
        [install, app, sum] if install == "install" => install::install(Path::new(app), &sum.to_string_lossy()).map_err(String::from),
        _ => Err("only SkimViewer itself uses this program".into()),
    };
    if let Err(problem) = done {
        eprintln!("{problem}");
        exit(1);
    }
}

fn look(app: &Path) -> Result<(), String> {
    skimview_core::mark_as_in_use();
    std::thread::spawn(|| {
        std::thread::sleep(PATIENCE);
        exit(1);
    });
    if let Some([a, b, c]) = github::newest(REPOSITORY)? {
        println!("{a}.{b}.{c}{}", if Installer::of(app).is_some() { " installed" } else { "" });
    }
    Ok(())
}

/// Going back to an older version is nothing that anybody can ask for.
fn newer(wanted: &str) -> Option<Version> {
    version(wanted).filter(|wanted| Some(*wanted) > version(env!("CARGO_PKG_VERSION")))
}

/// Everything stays in memory until the app closes, so that nothing is left behind if somebody cancels.
fn update(wanted: &str, app: &Path) -> Result<(), Failed> {
    let (sender, told) = channel();
    std::thread::spawn(move || {
        let mut word = String::new();
        let _ = std::io::stdin().read_line(&mut word);
        if word.trim_end() != INSTALL {
            exit(1);
        }
        let _ = sender.send(());
    });
    let (new, installer) = newer(wanted).zip(Installer::of(app)).ok_or(UNFINISHED)?;
    let fetch = |file, most| github::download(REPOSITORY, new, file, most).map_err(|problem| {
        eprintln!("{problem}");
        DOWNLOAD
    });
    let list = fetch(SUMS, 1 << 16)?;
    let sum = signature::signed_sum(&signature::KEYS, &list, installer.file(), new, &fetch(SIGNATURE, 1 << 10)?)?;
    let bytes = fetch(installer.file(), LARGEST)?;
    if install::sha256(&bytes) != sum {
        return Err(DAMAGED);
    }
    println!("{READY}");
    if told.recv().is_ok() {
        install::hand_over(app, installer, &bytes, &sum);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_ever_fetched() {
        let [a, b, c] = version(env!("CARGO_PKG_VERSION")).unwrap();
        assert_eq!(newer(&format!("{a}.{b}.{}", c + 1)), Some([a, b, c + 1]));
        assert_eq!(newer(&format!("{}.0.0", a + 1)), Some([a + 1, 0, 0]));
        for not in [format!("{a}.{b}.{c}"), "0.0.1".into(), format!("v{}.0.0", a + 1), format!("0{}.0.0", a + 1), format!("{}.0.0/../x", a + 1), String::new()] {
            assert_eq!(newer(&not), None, "{not}");
        }
    }
}
