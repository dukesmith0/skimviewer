//! One window for all files. Whoever starts the app again hands its files to the window that is there, through a named
//! pipe: a part of Windows for programs on the same computer, and no network.

use skimview_core::PRODUCT;
use std::fs::{File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId, NMPWAIT_WAIT_FOREVER, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::{HSTRING, Owned, w};

/// More than that is no list of files.
const MOST: u32 = 1 << 20;

/// Another copy of the app and another person at this computer have windows of their own.
pub fn name() -> String {
    let (mut hash, mut session) = (DefaultHasher::new(), 0);
    // SAFETY: the number outlives the call. Without an answer it stays 0.
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    (std::env::current_exe().ok(), session).hash(&mut hash);
    format!(r"\\.\pipe\{PRODUCT} {:016x}", hash.finish())
}

/// Whether a window has opened them. Waits while that window is busy, until it has answered or is gone.
pub fn give(name: &str, files: &[PathBuf]) -> bool {
    let full = files.iter().map(|f| std::path::absolute(f).unwrap_or(f.clone()));
    let text: Vec<u8> = full.flat_map(|f| f.as_os_str().encode_wide().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>()).collect();
    let list = [&(text.len() as u32).to_le_bytes(), &text[..]].concat();
    let mut pipe = loop {
        match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name) {
            Ok(pipe) => break pipe,
            // Explorer starts the app once for each file, all at the same time, and only one is served at a time.
            // SAFETY: the name outlives the call. It ends when the pipe is free, and also when it is gone.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && unsafe { WaitNamedPipeW(&HSTRING::from(name), NMPWAIT_WAIT_FOREVER) }.as_bool() => {}
            Err(_) => return false,
        }
    };
    let mut window = 0;
    // Only whoever was started last may bring a window to the front, and may pass that on.
    // SAFETY: the pipe is open, and the number outlives the call.
    let _ = unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut window).and_then(|()| AllowSetForegroundWindow(window)) };
    // That everything was written or read says nothing: the window may close before it opens them.
    pipe.write_all(&list).and_then(|()| pipe.read_exact(&mut [0])).is_ok()
}

/// The window's end of it, for the first one that asks. From now on others can hand files over, and wait until they are taken.
// shortcut: when that window closes, one that was started without a file does not take its place. Files then open a new
// window. If that bothers somebody, ask again whenever a window gets the focus.
pub fn claim(name: &str) -> Option<File> {
    let kind = PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    let mut owner = PSECURITY_DESCRIPTOR::default();
    // Only for this person. Windows would let everybody at this computer connect, and whoever has a file would wait behind them.
    // SAFETY: the text outlives the call, and what it makes is freed at the end of this function.
    let _owner = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:(A;;FA;;;OW)"), SDDL_REVISION_1, &mut owner, None).ok()?;
        Owned::new(HLOCAL(owner.0))
    };
    let rules = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: owner.0, bInheritHandle: false.into() };
    // SAFETY: the name and the rules outlive the call.
    let pipe = unsafe { CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, kind, 1, 1, 1 << 16, 0, Some(&rules)) };
    // SAFETY: it was just opened, and nobody else closes it.
    (!pipe.is_invalid()).then(|| unsafe { File::from_raw_handle(pipe.0) })
}

/// What `give` sends: how many bytes, then the names. The pipe does not end there, because the sender waits for an answer.
fn read(pipe: &mut impl Read) -> Option<Vec<PathBuf>> {
    let mut size = [0; 4];
    pipe.read_exact(&mut size).ok()?;
    let mut bytes = vec![0; Some(u32::from_le_bytes(size)).filter(|&size| size <= MOST)? as usize];
    pipe.read_exact(&mut bytes).ok()?;
    let text: Vec<u16> = bytes.as_chunks().0.iter().map(|&two| u16::from_le_bytes(two)).collect();
    Some(text.split(|&c| c == 0).filter(|f| !f.is_empty()).map(|f| std::ffi::OsString::from_wide(f).into()).collect())
}

/// Takes files until the window closes. `take` waits until they are open, and says no if the window closes before that.
pub fn listen(mut pipe: File, closing: Arc<AtomicBool>, take: impl Fn(Vec<PathBuf>) -> bool + Send + 'static) {
    std::thread::spawn(move || loop {
        let handle = HANDLE(pipe.as_raw_handle());
        // SAFETY: the pipe stays open. Somebody may have been faster, and is connected already.
        if unsafe { ConnectNamedPipe(handle, None) }.is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
            return;
        }
        if closing.load(Ordering::Relaxed) {
            return; // whoever is there finds the pipe gone, and opens a window
        }
        if let Some(files) = read(&mut pipe) {
            if !take(files) {
                return; // the same
            }
            let _ = pipe.write_all(&[1]).and_then(|()| pipe.sync_all()); // waits until the answer was read, or nobody is there
        }
        // SAFETY: as above.
        let _ = unsafe { DisconnectNamedPipe(handle) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    #[test]
    fn one_window_takes_the_files_of_everybody() {
        let name = format!("{} {}", name(), std::process::id());
        let file = |name: &str| std::env::temp_dir().join(name);
        assert!(!give(&name, &[file("a.step")]), "nobody is there");
        let pipe = claim(&name).unwrap();
        assert!(claim(&name).is_none(), "there is one window already");
        let (sender, files) = channel();
        let closing = Arc::new(AtomicBool::new(false));
        listen(pipe, closing.clone(), move |f| sender.send(f).is_ok());
        assert!(give(&name, &[file("größe 零件.step"), file("b.stl")]));
        assert_eq!(files.recv_timeout(Duration::from_secs(5)).unwrap(), [file("größe 零件.step"), file("b.stl")]);
        // Many at once, as from Explorer. None is lost.
        let one = |i: i32| assert!(give(&name, &[file(&format!("{i}.stl"))]));
        std::thread::scope(|all| (0..12).for_each(|i| _ = all.spawn(move || one(i))));
        let mut got: Vec<PathBuf> = (0..12).flat_map(|_| files.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), 12);
        // A window that is closing takes nothing more, and leaves its place to the next one.
        closing.store(true, Ordering::Relaxed);
        assert!(!give(&name, &[file("late.stl")]) && files.try_recv().is_err());
        assert!(claim(&name).is_some());
    }

    /// The window closes at another moment in every round: before somebody comes, while the files are on their way, or after
    /// it has opened them.
    #[test]
    fn whoever_brings_a_file_knows_whether_it_was_opened() {
        for round in 0..300 {
            let (name, file) = (format!("{} {} {round}", name(), std::process::id()), PathBuf::from(format!("C:\\{round}.step")));
            let closing = Arc::new(AtomicBool::new(false));
            let (sender, files) = channel();
            listen(claim(&name).unwrap(), closing.clone(), move |files| {
                let (opened, answer) = channel();
                sender.send((files, opened)).is_ok() && answer.recv().is_ok()
            });
            let window = std::thread::spawn(move || {
                let end = Instant::now() + Duration::from_micros(round % 100 * 3);
                let mut open = Vec::new();
                while Instant::now() < end {
                    if let Ok((files, opened)) = files.try_recv() {
                        open.extend(files);
                        opened.send(()).unwrap();
                    }
                }
                closing.store(true, Ordering::Relaxed);
                open
            });
            let given = give(&name, std::slice::from_ref(&file));
            assert_eq!(window.join().unwrap(), Vec::from_iter(given.then_some(file)), "round {round}");
            assert!(!give(&name, &["C:\\late.step".into()]), "the window is gone");
        }
    }

    #[test]
    fn a_list_that_is_cut_off_or_too_long_is_refused() {
        let list = |size: u32, bytes: &[u8]| read(&mut [&size.to_le_bytes(), bytes].concat().as_slice());
        assert_eq!(list(8, b"a\0b\0\0\0c\0"), Some(vec!["ab".into(), "c".into()]));
        assert_eq!(list(8, b"a\0b\0\0\0c"), None);
        assert_eq!(list(MOST, &vec![1; MOST as usize]).map(|files| files.len()), Some(1));
        assert_eq!(list(MOST + 1, &vec![1; MOST as usize + 1]), None);
        assert_eq!(read(&mut [8, 0].as_slice()), None);
    }
}
