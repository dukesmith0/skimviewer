//! Opens a model: from the cache, or by running the kernel in a process of its own.

use crate::cache::{self, Cache};
use crate::model::{self, Geometry, Model, Stated, Structure, Summary};
use crate::section::Section;
use crate::stl;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::core::PCWSTR;

/// How long the kernel may stay silent before it is stopped. One hard body can take minutes.
const SILENCE: Duration = Duration::from_secs(300);
/// One body larger than this is refused. A body of a million triangles is about 50 MB.
const LARGEST_BODY: usize = 1 << 30;
/// All names and placements together. A million placed parts, the most that the kernel sends, take about 350 MB.
const LARGEST_STRUCTURE: usize = 512 << 20;
/// Allowed error, as a share of the model's size. The usual one is a tenth of it.
const COARSE: &str = "0.005";
/// For a picture of a few hundred pixels.
const ROUGH: &str = "0.01";
const STOPPED: &str = "stopped";

/// What arrives while a file is being converted. A cached file sends nothing.
///
/// Whoever receives it returns whether to go on. If not, the kernel is stopped and `open` returns an error.
pub enum Event {
    /// Nothing new, but this is a chance to stop. Several times a second.
    Waiting,
    Structure(Structure),
    /// Replaces any earlier version of the same body.
    Body(Geometry),
}

/// How the kernel is run. The defaults are right for everything except tests.
pub struct Kernel {
    pub program: PathBuf,
    /// In bytes. The kernel is stopped when it needs more.
    pub memory: usize,
    pub silence: Duration,
    /// Every other program goes first.
    pub in_background: bool,
}

impl Kernel {
    /// The kernel that belongs to this program: in a folder beside it, or in development one level up.
    pub fn find() -> Result<Self, String> {
        Self::near(&std::env::current_exe().map_err(|e| e.to_string())?)
    }

    pub fn near(program: &Path) -> Result<Self, String> {
        let name = format!("{}-kernel.exe", crate::CLI);
        let mut candidates = program.ancestors().skip(1).take(2).map(|dir| dir.join("kernel").join(&name));
        candidates.find(|p| p.is_file()).map(Self::at).ok_or_else(|| format!("{name} is missing. Reinstall {}", crate::PRODUCT))
    }

    pub fn at(program: PathBuf) -> Self {
        let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: `status` is a valid structure with its size filled in.
        let total = unsafe { GlobalMemoryStatusEx(&mut status) }.map_or(8 << 30, |()| status.ullTotalPhys);
        Self { program, memory: (total as usize / 2).max(2 << 30), silence: SILENCE, in_background: false }
    }
}

/// Names the contents of a file, so that one can tell whether an answer is still about the same ones.
pub fn hash(path: &Path) -> io::Result<String> {
    Ok(blake3::Hash::from(cache::digest(File::open(path)?)?).to_hex()[..12].to_string())
}

/// Opens a STEP or STL file, or a cache file by its own path. `preview` asks for quick versions first.
pub fn open(path: &Path, preview: bool, on: &mut dyn FnMut(Event) -> bool) -> Result<Model, String> {
    let ends_in = |name| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(name));
    if ends_in(stl::EXTENSION) {
        return open_stl(path, preview, on);
    }
    if ends_in(cache::EXTENSION) {
        return Cache::load_file(path).map_err(|e| format!("cannot open {}: {e}", path.display()));
    }
    open_with(&Kernel::find()?, &Cache::user(), path, preview, on)
}

/// A STEP file with fewer triangles than usual, for export. It does not go into the cache.
pub fn coarse(path: &Path) -> Result<Model, String> {
    if [stl::EXTENSION, cache::EXTENSION].iter().any(|name| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(name))) {
        return Err("Only a STEP file can be exported with fewer triangles".into());
    }
    convert(&Kernel::find()?, path, &["--fine", COARSE], None, &mut |_| true).map(|(model, _)| model)
}

/// For a thumbnail: the first rough version of everything that can be seen, only as long as somebody has patience, and
/// without adding to the cache. The bytes come without a name, so their start says what they are.
pub fn quickly(kernel: &dyn Fn() -> Result<Kernel, String>, cache: &Cache, bytes: &[u8], patience: Duration) -> Result<Model, String> {
    if !bytes.trim_ascii_start().starts_with(b"ISO-10303-21") {
        let mesh = stl::read(bytes).map_err(|e| e.to_string())?;
        let mut model = Model::new(mesh.structure(""));
        model.geometry[0] = Some(mesh.body().map_err(|e| e.to_string())?);
        return Ok(model);
    }
    let until = Instant::now() + patience;
    let kernel = kernel()?;
    let key = File::open(&kernel.program).and_then(|program| Cache::key(bytes, program)).map_err(|e| e.to_string())?;
    if let Some(model) = cache.load(&key) {
        return Ok(model);
    }
    // Windows asks again each time somebody looks at the folder. After an hour it may have been that the computer was busy.
    let slow = cache.path(&key, cache::SLOW);
    if slow.metadata().and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|ago| ago < Duration::from_secs(3600))) {
        return Err("this file took too long the last time".into());
    }
    // The kernel reads files. If this process is ended before it can delete the copy, the cache does so later.
    let copy = cache.prepare(&key).map_err(|e| e.to_string())?;
    let written = std::fs::write(&copy, bytes).map_err(|e| e.to_string());
    let (mut model, mut missing) = (None, HashSet::new());
    let end = written.and_then(|()| {
        convert(&kernel, &copy, &["--preview", "--coarse", ROUGH], None, &mut |event| {
            match (event, &mut model) {
                (Event::Structure(structure), _) => {
                    missing = structure.instances().iter().filter(|i| !i.hidden).map(|i| i.body).collect();
                    model = Some(Model::new(structure));
                }
                (Event::Body(geometry), Some(model)) => {
                    let body = geometry.header.body as usize;
                    // Before the repair, half of the faces can be missing. Then the next version is soon there.
                    if geometry.header.stage > 0 || geometry.failed_faces() == 0 {
                        missing.remove(&body);
                    }
                    model.geometry[body] = Some(geometry);
                }
                _ => {}
            }
            (model.is_none() || !missing.is_empty()) && Instant::now() < until
        })
    });
    if Instant::now() >= until {
        let _ = File::create(&slow);
    }
    // A kernel that was just stopped may hold it for a moment.
    while std::fs::remove_file(&copy).is_err() && copy.exists() && Instant::now() < until + Duration::from_secs(1) {
        std::thread::sleep(Duration::from_millis(20));
    }
    model.filter(|_| missing.is_empty()).ok_or_else(|| end.err().unwrap_or(STOPPED.into()))
}

/// Without the kernel, and without the cache, whose file would be larger than the STL.
/// With `preview`, somebody looks at it. Then its triangles come once more in a better order, which takes a moment.
fn open_stl(path: &Path, preview: bool, on: &mut dyn FnMut(Event) -> bool) -> Result<Model, String> {
    let cannot = |e: &dyn std::fmt::Display| format!("cannot open {}: {e}", path.display());
    let mut send = |event| if on(event) { Ok(()) } else { Err(STOPPED.to_string()) };
    let mut file = File::open(path).map_err(|e| cannot(&e))?;
    let size = file.metadata().map_err(|e| cannot(&e))?.len();
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size.min(stl::LARGEST as u64) as usize + 1).map_err(|_| cannot(&stl::NO_ROOM))?;
    // In parts, because somebody may be leafing through a folder.
    while bytes.len() <= stl::LARGEST && (&mut file).take(64 << 20).read_to_end(&mut bytes).map_err(|e| cannot(&e))? > 0 {
        send(Event::Waiting)?;
    }
    let mesh = stl::read(&bytes).map_err(|e| cannot(&e))?;
    let title = stl::title(&bytes, mesh.text);
    drop(bytes);
    let mut model = Model::new(mesh.structure(&path.file_stem().unwrap_or_default().to_string_lossy()));
    model.structure.file.stated.push(Stated { name: "text at the start".into(), value: title, ..Default::default() });
    // Before the structure, so that both come together and nobody sees an empty view.
    let body = mesh.body().map_err(|e| cannot(&e))?;
    (model.geometry[0], model.summary.unreadable) = (Some(body.clone()), mesh.unreadable);
    send(Event::Structure(model.structure.clone()))?;
    send(Event::Body(body.clone()))?;
    drop(mesh);
    // Without enough memory for it, the first version is still good.
    if let (true, Ok(better)) = (preview, stl::tidy(&body)) {
        model.geometry[0] = Some(better.clone());
        send(Event::Body(better))?;
    }
    Ok(model)
}

pub fn open_with(kernel: &Kernel, cache: &Cache, path: &Path, preview: bool, on: &mut dyn FnMut(Event) -> bool) -> Result<Model, String> {
    let cannot = |e: io::Error| format!("cannot open {}: {e}", path.display());
    let key_now = || Cache::key(File::open(path)?, File::open(&kernel.program)?);
    let key = key_now().map_err(cannot)?;
    if let Some(model) = cache.load(&key) {
        return Ok(model);
    }
    if !on(Event::Waiting) {
        return Err(STOPPED.into()); // somebody is leafing through a folder
    }
    // The cache only saves time. Without it, for example on a full disk, the file must still open.
    let exact = cache.prepare(&key).ok();
    let how: &[&str] = if preview { &["--preview"] } else { &[] };
    let result = convert(kernel, path, how, exact.as_deref(), on);
    // If the file was saved in the meantime, nobody knows which version this is.
    let keep = result.as_ref().is_ok_and(|r| r.1) && key_now().is_ok_and(|now| now == key);
    if let Some(exact) = exact {
        if keep {
            let _ = cache.publish(&exact, &key, cache::EXACT);
        }
        let _ = std::fs::remove_file(&exact);
    }
    let (mut model, _) = result?;
    if keep {
        let _ = cache.store(&key, &model);
        model.exact = Some(cache.path(&key, cache::EXACT)).filter(|p| p.is_file());
    }
    Ok(model)
}

/// Where the exact shapes of this file are, if they were at `exact`. Reads it again if the cache has been emptied.
pub fn exact(path: &Path, exact: Option<&Path>, on: &mut dyn FnMut(Event) -> bool) -> Result<PathBuf, String> {
    let exact = exact.ok_or("the exact shapes of this file could not be kept, so this cannot be measured")?;
    if !exact.is_file() && open(path, false, on)?.exact.as_deref() != Some(exact) {
        return Err("the file has changed. Open it again".into());
    }
    Ok(exact.to_path_buf())
}

/// If the kernel found the exact shapes damaged, they are deleted, so that they are made again. Not by the kernel, because
/// only we know that the file is from the cache.
fn or_remake<T>(exact: &Path, result: Result<T, String>) -> Result<T, String> {
    const DAMAGED: &str = "the exact geometry cannot be read. Open the file again"; // as in kernel/src/exact.cpp
    if result.as_ref().is_err_and(|e| e == DAMAGED) && exact.extension().is_some_and(|e| e == cache::EXACT) {
        let _ = std::fs::remove_file(exact);
    }
    result
}

/// Lets the kernel work out the volume, area and center of mass of every body. The JSON is described in kernel/src/exact.h.
pub fn mass(kernel: &Kernel, exact: &Path, wanted: &mut dyn FnMut() -> bool) -> Result<model::Bytes, String> {
    or_remake(exact, answer(kernel, "mass", exact, &[], wanted))
}

/// Lets the kernel work out the distance between two items. What they and the answer look like is in kernel/src/exact.h.
pub fn measure(kernel: &Kernel, exact: &Path, question: [&str; 3], wanted: &mut dyn FnMut() -> bool) -> Result<model::Bytes, String> {
    or_remake(exact, answer(kernel, "measure", exact, &question.map(OsStr::new), wanted))
}

/// For what has one record as its answer.
fn answer(kernel: &Kernel, command: &str, file: &Path, arguments: &[&OsStr], wanted: &mut dyn FnMut() -> bool) -> Result<model::Bytes, String> {
    let answer = run(kernel, command, file, arguments, &mut |record| match record {
        Some(record) => Ok(Some(record.payload)),
        None if wanted() => Ok(None),
        None => Err(STOPPED.into()),
    });
    answer.map(|(payload, _)| payload)
}

/// Lets the kernel work out where planes cut bodies. A cut is the body's number in the file, and the plane in the body's
/// own coordinates. `take` gets the number of a cut and its outline, with the faces that the cut makes, and `None` in between.
/// It returns whether to go on. If some cannot be worked out, the error at the end says how many.
pub fn outlines(kernel: &Kernel, exact: &Path, cuts: &[(usize, Section)], take: &mut dyn FnMut(Option<(usize, Geometry)>) -> bool) -> Result<(), String> {
    const MOST: usize = 200; // a command line has an end
    let mut failed = 0;
    for (part, cuts) in cuts.chunks(MOST).enumerate() {
        let names: Vec<String> = cuts.iter().map(|(body, plane)| format!("{body}:{plane}")).collect();
        let arguments: Vec<&OsStr> = names.iter().map(OsStr::new).collect();
        let mut next = |record| -> Result<Option<()>, &'static str> {
            let found = match record {
                None => None,
                Some(Record { kind: 2, payload }) => {
                    let length = payload.len();
                    let outline = Geometry::parse(payload, 0..length)?;
                    let cut = outline.header.body as usize;
                    if cut >= cuts.len() {
                        return Err("an outline of nothing");
                    }
                    if outline.header.stage != model::FINE {
                        failed += 1;
                        return Ok(None);
                    }
                    Some((part * MOST + cut, outline))
                }
                Some(Record { kind: 3, .. }) => return Ok(Some(())),
                Some(_) => return Err("records in the wrong order"),
            };
            Ok(if take(found) { None } else { Err(STOPPED)? })
        };
        or_remake(exact, run(kernel, "section", exact, &arguments, &mut |record| next(record).map_err(str::to_string)))?;
    }
    match failed {
        0 => Ok(()),
        1 => Err("the lines of 1 cut could not be worked out".into()),
        n => Err(format!("the lines of {n} cuts could not be worked out")),
    }
}

/// Also returns whether another try would give the same. With more memory, faces that failed may work.
/// `how` is for the kernel.
fn convert(kernel: &Kernel, path: &Path, how: &[&str], exact: Option<&Path>, on: &mut dyn FnMut(Event) -> bool) -> Result<(Model, bool), String> {
    let mut arguments: Vec<&OsStr> = how.iter().map(OsStr::new).collect();
    let exact = exact.map(any_length);
    if let Some(exact) = &exact {
        arguments.extend(["--exact".as_ref(), exact.as_os_str()]);
    }
    let mut model: Option<Model> = None;
    let (model, short_of_memory) = run(kernel, "load", path, &arguments, &mut |record| {
        let next = match record {
            Some(record) => accept(&mut model, record, on).map_err(|e| format!("the STEP converter sent something unreadable: {e}"))?,
            None if on(Event::Waiting) => Next::Go,
            None => Next::Stop,
        };
        match next {
            Next::Go => Ok(None),
            Next::Stop => Err(STOPPED.into()),
            Next::Done => Ok(model.take()),
        }
    })?;
    let lost = model.structure.lost_faces + model.structure.missing_parts > 0;
    let failed = lost || model.geometry.iter().flatten().any(|g| g.failed_faces() > 0);
    Ok((model, !failed || !short_of_memory))
}

/// The same file by a path that every Windows takes, however long it is. A new file needs its folder. Some drives cannot
/// say it, and then the path stays as it is.
fn any_length(path: &Path) -> PathBuf {
    let new = || Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?));
    path.canonicalize().ok().or_else(new).unwrap_or_else(|| path.to_path_buf())
}

/// Starts the kernel on a file and hands over what it sends, until `take` has what it wants. In between, `take` gets `None`
/// several times a second, as a chance to stop with an error. Also returns whether the kernel ran short of memory.
fn run<T>(kernel: &Kernel, what: &str, file: &Path, arguments: &[&OsStr], take: &mut dyn FnMut(Option<Record>) -> Result<Option<T>, String>) -> Result<(T, bool), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL_PRIORITY: u32 = 0x4000;
    let mut command = Command::new(&kernel.program);
    command.arg(what).arg(any_length(file)).args(arguments).creation_flags(if kernel.in_background { CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY } else { CREATE_NO_WINDOW });
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| format!("cannot start the STEP converter: {e}"))?;
    // Ends the kernel when dropped, and when this process ends for any reason.
    let job = Job::around(&child, kernel.memory).map_err(|e| {
        let _ = child.kill();
        format!("cannot limit the STEP converter: {e}")
    })?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let complaint = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.by_ref().take(4096).read_to_end(&mut text);
        let _ = io::copy(&mut stderr, &mut io::sink()); // keep reading, or the kernel would get stuck
        String::from_utf8_lossy(&text).trim().trim_start_matches("error: ").to_string()
    });
    let (sender, records) = sync_channel(4);
    std::thread::spawn(move || {
        while let Some(record) = read_record(&mut stdout).transpose() {
            if sender.send(record).is_err() {
                break;
            }
        }
    });

    // Every way out of here drops the job, which ends the kernel.
    let mut heard = Instant::now();
    loop {
        let record = match records.recv_timeout(kernel.silence.min(Duration::from_millis(100))) {
            Ok(Ok(record)) => {
                heard = Instant::now();
                Some(record)
            }
            Ok(Err(e)) if e.kind() == io::ErrorKind::InvalidData => return Err("one part of this file is too large to show".into()),
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) if heard.elapsed() >= kernel.silence => return Err("the STEP converter stopped responding".into()),
            Err(RecvTimeoutError::Timeout) => None,
        };
        if let Some(found) = take(record)? {
            return Ok((found, job.hit_the_limit(kernel.memory)));
        }
    }
    let Some(code) = exit_code(&mut child, Duration::from_secs(5)) else {
        return Err("the STEP converter stopped responding".into());
    };
    if job.hit_the_limit(kernel.memory) {
        let limit = kernel.memory as f64 / f64::from(1 << 30);
        return Err(format!("this file needs more than the {limit:.1} GB of memory that the STEP converter may use"));
    }
    match complaint.join() {
        Ok(text) if code == 2 && !text.is_empty() => Err(text),
        _ => Err(format!("the STEP converter crashed on this file (code {code:#x})")),
    }
}

fn exit_code(child: &mut Child, patience: Duration) -> Option<i32> {
    let began = Instant::now();
    while began.elapsed() < patience {
        if let Ok(Some(status)) = child.try_wait() {
            return status.code();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

struct Record {
    kind: u32,
    payload: model::Bytes,
}

fn read_record(from: &mut impl Read) -> io::Result<Option<Record>> {
    let mut head = [0u8; 8];
    let first = from.read(&mut head)?;
    if first == 0 {
        return Ok(None);
    }
    from.read_exact(&mut head[first..])?;
    let [kind, length]: [u32; 2] = bytemuck::cast(head);
    if length as usize > if kind == 1 { LARGEST_STRUCTURE } else { LARGEST_BODY } {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(Record { kind, payload: model::aligned(length as usize, |to| from.read_exact(to))? }))
}

fn accept(model: &mut Option<Model>, record: Record, on: &mut dyn FnMut(Event) -> bool) -> Result<Next, String> {
    let length = record.payload.len();
    match (record.kind, model) {
        (1, model @ None) => {
            let structure = Structure::parse(&record.payload)?;
            *model = Some(Model::new(structure.clone()));
            Ok(if on(Event::Structure(structure)) { Next::Go } else { Next::Stop })
        }
        (2, Some(model)) => {
            let geometry = Geometry::parse(record.payload, 0..length)?;
            let slot = model.geometry.get_mut(geometry.header.body as usize).ok_or("a body that is not in the list")?;
            if slot.as_ref().is_some_and(|had| had.header.stage >= geometry.header.stage) {
                return Err("a body that is no better than the one before".into());
            }
            *slot = Some(geometry.clone());
            Ok(if on(Event::Body(geometry)) { Next::Go } else { Next::Stop })
        }
        (3, Some(model)) => {
            model.summary = Summary::parse(&record.payload)?;
            model.check_complete()?;
            Ok(Next::Done)
        }
        _ => Err("records in the wrong order".into()),
    }
}

#[derive(Debug, PartialEq)]
enum Next {
    Go,
    Stop,
    Done,
}

struct Job(HANDLE);

impl Job {
    fn around(child: &Child, memory: usize) -> windows::core::Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION { ProcessMemoryLimit: memory, ..Default::default() };
        limits.BasicLimitInformation.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        // SAFETY: the job handle is ours, the structure matches the class and size given, and `child` is alive.
        unsafe {
            let job = Self(CreateJobObjectW(None, PCWSTR::null())?);
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32)?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle()))?;
            Ok(job)
        }
    }

    /// Windows does not say which allocation was refused, only how much was in use at the most.
    fn hit_the_limit(&self, memory: usize) -> bool {
        let mut used = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: the structure matches the class and size given.
        let known = unsafe {
            QueryInformationJobObject(Some(self.0), JobObjectExtendedLimitInformation, (&raw mut used).cast(), size_of_val(&used) as u32, None)
        };
        known.is_ok() && used.PeakProcessMemoryUsed >= memory / 10 * 9
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and is closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::block;

    const STRUCTURE: &[u8] = br#"{"bodies":[{"name":"a","color":0,"part_id":"","description":"","material":"","layers":[],"properties":[]}],"nodes":[{"name":"a","parent":-1,"body":0}]}"#;

    fn stream(records: &[(u32, &[u8])]) -> Vec<u8> {
        records.iter().flat_map(|(kind, data)| [&kind.to_le_bytes()[..], &(data.len() as u32).to_le_bytes(), data].concat()).collect()
    }

    fn receive(mut bytes: &[u8]) -> Result<(Model, bool), String> {
        let (mut model, mut done) = (None, false);
        while let Some(record) = read_record(&mut bytes).map_err(|e| e.to_string())? {
            done |= accept(&mut model, record, &mut |_| true)? == Next::Done;
        }
        Ok((model.ok_or("nothing")?, done))
    }

    #[test]
    fn a_whole_stream_becomes_a_model() {
        let (model, done) = receive(&stream(&[(1, STRUCTURE), (2, &block()), (3, br#"{"envelope":[[0,0,0],[1,1,1]]}"#)])).unwrap();
        assert!(done && model.geometry[0].is_some() && model.summary.envelope.is_some());
    }

    #[test]
    fn bad_streams_are_refused() {
        let done: &[u8] = br#"{"envelope":[[0,0,0],[1,1,1]]}"#;
        let mut other_body = block();
        other_body[0] = 1;
        let mut coarse = block();
        coarse[4] = 1;
        for (what, records) in [
            ("a body before the structure", stream(&[(2, &block())])),
            ("two structures", stream(&[(1, STRUCTURE), (1, STRUCTURE)])),
            ("an unknown kind", stream(&[(1, STRUCTURE), (9, b"")])),
            ("a body that is not in the list", stream(&[(1, STRUCTURE), (2, &other_body)])),
            ("the end without all bodies", stream(&[(1, STRUCTURE), (3, done)])),
            ("the end with only a coarse body", stream(&[(1, STRUCTURE), (2, &coarse), (3, done)])),
            ("the same body again", stream(&[(1, STRUCTURE), (2, &block()), (2, &block()), (3, done)])),
            ("a body that gets coarser", stream(&[(1, STRUCTURE), (2, &block()), (2, &coarse), (3, done)])),
            ("an endless record", [&1u32.to_le_bytes()[..], &u32::MAX.to_le_bytes()].concat()),
            ("a cut-off record", stream(&[(1, STRUCTURE)])[..20].to_vec()),
        ] {
            assert!(receive(&records).is_err(), "accepted {what}");
        }
    }
}
