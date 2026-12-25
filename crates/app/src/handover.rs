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
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_READ_ATTRIBUTES, PIPE_ACCESS_INBOUND, SECURITY_IDENTIFICATION};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::HSTRING;

/// More than that is no list of files.
const MOST: u64 = 1 << 20;

/// Another copy of the app and another person at this computer have windows of their own.
pub fn name() -> String {
    let (mut hash, mut session) = (DefaultHasher::new(), 0);
    // SAFETY: the number outlives the call. Without an answer it stays 0.
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    (std::env::current_exe().ok(), session).hash(&mut hash);
    format!(r"\\.\pipe\{PRODUCT} {:016x}", hash.finish())
}

/// Whether a window took them.
pub fn give(name: &str, files: &[PathBuf]) -> bool {
    let full = files.iter().map(|f| std::path::absolute(f).unwrap_or(f.clone()));
    let text: Vec<u8> = full.flat_map(|f| f.as_os_str().encode_wide().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>()).collect();
    // Explorer starts the app once for each file, all at the same time, and only one is served at a time.
    for _ in 0..1000 {
        match OpenOptions::new().write(true).access_mode(GENERIC_WRITE | FILE_READ_ATTRIBUTES.0).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name) {
            Ok(mut pipe) => {
                let mut window = 0;
                // Only whoever was started last may bring a window to the front, and may pass that on.
                // SAFETY: the pipe is open, and the number outlives the call.
                let _ = unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut window).and_then(|()| AllowSetForegroundWindow(window)) };
                return pipe.write_all(&text).and_then(|()| pipe.sync_all()).is_ok(); // waits until all of it was read
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => return false,
        }
    }
    false
}

const GENERIC_WRITE: u32 = 0x4000_0000;

/// The window's end of it, for the first one that asks. From now on others can hand files over, and wait until they are taken.
// shortcut: when that window closes, one that was started without a file does not take its place. Files then open a new
// window. If that bothers somebody, ask again whenever a window gets the focus.
pub fn claim(name: &str) -> Option<File> {
    let kind = PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // SAFETY: the name outlives the call. Without other rules, only this person may write to it.
    let pipe = unsafe { CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, kind, 1, 0, 1 << 16, 0, None) };
    // SAFETY: it was just opened, and nobody else closes it.
    (!pipe.is_invalid()).then(|| unsafe { File::from_raw_handle(pipe.0) })
}

/// Takes files until the window closes.
pub fn listen(mut pipe: File, closing: Arc<AtomicBool>, take: impl Fn(Vec<PathBuf>) + Send + 'static) {
    std::thread::spawn(move || loop {
        let handle = HANDLE(pipe.as_raw_handle());
        // SAFETY: the pipe stays open. Somebody may have been faster, and is connected already.
        if unsafe { ConnectNamedPipe(handle, None) }.is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
            return;
        }
        if closing.load(Ordering::Relaxed) {
            return; // whoever is there finds the pipe gone, and opens a window
        }
        let mut bytes = Vec::new();
        let read = (&mut pipe).take(MOST).read_to_end(&mut bytes);
        // SAFETY: as above.
        let _ = unsafe { DisconnectNamedPipe(handle) };
        let text: Vec<u16> = bytes.as_chunks().0.iter().map(|&two| u16::from_le_bytes(two)).collect();
        let files: Vec<PathBuf> = text.split(|&c| c == 0).filter(|f| !f.is_empty()).map(|f| std::ffi::OsString::from_wide(f).into()).collect();
        if read.is_ok() && !files.is_empty() {
            take(files);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn one_window_takes_the_files_of_everybody() {
        let name = format!("{} {}", name(), std::process::id());
        let file = |name: &str| std::env::temp_dir().join(name);
        assert!(!give(&name, &[file("a.step")]), "nobody is there");
        let pipe = claim(&name).unwrap();
        assert!(claim(&name).is_none(), "there is one window already");
        let (sender, files) = channel();
        let closing = Arc::new(AtomicBool::new(false));
        listen(pipe, closing.clone(), move |f| sender.send(f).unwrap());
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
}
