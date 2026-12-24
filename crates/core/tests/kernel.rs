//! What happens when the kernel misbehaves. This program plays the kernel itself when it is started with `load`.

mod common;

use skimview_core::cache::{Cache, LIMIT};
use skimview_core::load::{Event, Kernel, open_with};
use skimview_core::model::Model;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const STRUCTURE: &[u8] = br#"{"bodies":[{"name":"a","color":0,"part_id":"","description":"","material":"","layers":[],"properties":[]}],"nodes":[{"name":"a","parent":-1,"body":0}]}"#;

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "load") {
        misbehave(Path::new(&args.next().unwrap()).file_stem().unwrap().to_str().unwrap());
    }
    let folder = std::env::temp_dir().join(format!("skimview-kernel-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    pretend(&folder);
    two_at_once(&folder);
    damaged_and_missing(&folder);
    changed_while_reading(&folder);
    preview(&folder);
    stopped(&folder);
    memory_limit(&folder);
    killed(&folder);
    std::fs::remove_dir_all(&folder).unwrap();
    println!("all kernel tests passed");
}

fn misbehave(how: &str) -> ! {
    let mut out = std::io::stdout();
    let mut send = |kind: u32, length: usize, data: &[u8]| {
        out.write_all(&[&kind.to_le_bytes()[..], &(length as u32).to_le_bytes(), data].concat()).unwrap();
        out.flush().unwrap();
    };
    send(1, STRUCTURE.len(), STRUCTURE);
    match how {
        "exits" => std::process::exit(0),
        "aborts" => std::process::abort(),
        "complains" => {
            eprintln!("error: this file is about cheese");
            std::process::exit(2)
        }
        "shouts" => {
            (0..20_000).for_each(|_| eprintln!("a long line of nonsense that would fill a pipe nobody reads"));
            std::process::exit(2)
        }
        "stops in a record" => send(2, 1000, &[0; 500]),
        "sends garbage" => send(2, 1000, &[0xff; 1000]),
        "promises 4 GB" => send(2, u32::MAX as usize, &[]),
        "finishes early" => send(3, 2, b"{}"),
        _ => {}
    }
    if how == "stops in a record" {
        std::process::exit(0);
    }
    std::thread::sleep(Duration::from_secs(60)); // silent, until it is stopped
    std::process::exit(0)
}

fn open(kernel: &Kernel, folder: &Path, file: &Path) -> Result<Model, String> {
    open_with(kernel, &Cache::new(folder.join("cache"), LIMIT), file, false, &mut |_| true)
}

fn cached(folder: &Path) -> usize {
    std::fs::read_dir(folder.join("cache")).map_or(0, |files| files.count())
}

fn pretend(folder: &Path) {
    let kernel = Kernel { silence: Duration::from_millis(700), ..Kernel::at(std::env::current_exe().unwrap()) };
    for (how, message) in [
        ("exits", "crashed"),
        ("aborts", "crashed"),
        ("complains", "this file is about cheese"),
        ("shouts", "nonsense"),
        ("stops in a record", "crashed"),
        ("sends garbage", "unreadable"),
        ("promises 4 GB", "too large"),
        ("finishes early", "unreadable"),
        ("goes silent", "stopped responding"),
    ] {
        let file = folder.join(how).with_extension("step");
        std::fs::write(&file, how).unwrap();
        let began = Instant::now();
        let error = open(&kernel, folder, &file).err().unwrap_or_else(|| panic!("{how}: accepted"));
        assert!(error.contains(message), "{how}: {error}");
        assert!(began.elapsed() < Duration::from_secs(8), "{how}: took {:?}", began.elapsed());
        assert_eq!(cached(folder), 0, "{how}: left files in the cache");
    }
    assert_eq!(children(), Vec::<u32>::new(), "kernels are still running");
}

/// Processes started by this one that are still running.
fn children() -> Vec<u32> {
    std::thread::sleep(Duration::from_millis(300));
    let query = format!("(Get-CimInstance Win32_Process -Filter 'ParentProcessId={}' | Where-Object Name -match 'kernel').ProcessId", std::process::id());
    let out = Command::new("powershell").args(["-NoProfile", "-Command", &query]).output().unwrap();
    String::from_utf8(out.stdout).unwrap().split_whitespace().map(|id| id.parse().unwrap()).collect()
}

fn generated(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../benchmarks/generated").join(name)
}

fn two_at_once(folder: &Path) {
    let kernel = common::kernel();
    let file = folder.join("größe und Länge.step");
    std::fs::copy(generated("nested_boxes.step"), &file).unwrap();
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..4).map(|_| scope.spawn(|| open(&kernel, folder, &file).map(|m| m.geometry.len()))).collect();
        runs.into_iter().for_each(|r| assert_eq!(r.join().unwrap(), Ok(3)));
    });
    assert_eq!(cached(folder), 2, "one model and its exact geometry");
}

fn damaged_and_missing(folder: &Path) {
    let kernel = common::kernel();
    let whole = std::fs::read(generated("nested_boxes.step")).unwrap();
    let write = |name: &str, bytes: &[u8]| {
        let file = folder.join(name);
        std::fs::write(&file, bytes).unwrap();
        file
    };
    for file in [write("empty.step", b""), write("text.step", b"hello"), write("cut.step", &whole[..whole.len() / 20]), folder.join("missing.step"), folder.to_path_buf()] {
        let error = open(&kernel, folder, &file).err().unwrap_or_else(|| panic!("{}: accepted", file.display()));
        assert!(!error.contains("crashed"), "{}: {error}", file.display());
    }
}

/// A program saves a new version just after we started. What we show is then not what the key says.
fn changed_while_reading(folder: &Path) {
    let kernel = common::kernel();
    let file = folder.join("changing.step");
    std::fs::copy(generated("nested_boxes.step"), &file).unwrap();
    let before = cached(folder);
    let cache = Cache::new(folder.join("cache"), LIMIT);
    open_with(&kernel, &cache, &file, false, &mut |event| {
        if matches!(event, Event::Structure(_)) {
            std::fs::copy(generated("block.step"), &file).unwrap();
        }
        true
    })
    .unwrap();
    assert_eq!(cached(folder), before, "a model was kept under the key of another one");
}

/// Quick versions first, and in the end exactly what comes without them.
fn preview(folder: &Path) {
    let file = generated("bodies_1000_unique.step");
    if !file.exists() {
        return println!("skipped the preview: {} is not here", file.display());
    }
    let open = |preview: bool, name: &str| {
        let mut stages = vec![Vec::new(); 1000];
        let model = open_with(&common::kernel(), &Cache::new(folder.join(name), LIMIT), &file, preview, &mut |event| {
            if let Event::Body(g) = event {
                stages[g.header.body as usize].push(g.header.stage);
            }
            true
        });
        (model.unwrap(), stages)
    };
    let (with, stages) = open(true, "with");
    assert!(stages.iter().all(|s| *s == [0, 1, 2]), "{:?}", stages[0]);
    let (without, stages) = open(false, "without");
    assert!(stages.iter().all(|s| *s == [2]));
    for (a, b) in with.geometry.iter().flatten().zip(without.geometry.iter().flatten()) {
        assert!(a.block() == b.block(), "body {} depends on how it was opened", a.header.body);
    }
}

/// Opening another file must end the work on this one, also while the kernel is silent.
fn stopped(folder: &Path) {
    let kernel = Kernel::at(std::env::current_exe().unwrap());
    let file = folder.join("goes silent.step");
    let mut waited = 0;
    let began = Instant::now();
    let result = open_with(&kernel, &Cache::new(folder.join("cache"), LIMIT), &file, true, &mut |event| {
        waited += usize::from(matches!(event, Event::Waiting));
        waited < 2
    });
    assert_eq!(result.err().unwrap(), "stopped");
    assert!(began.elapsed() < Duration::from_secs(2), "took {:?}", began.elapsed());
    assert_eq!(children(), Vec::<u32>::new(), "the kernel is still running");
}

fn memory_limit(folder: &Path) {
    let kernel = Kernel { memory: 60 << 20, ..common::kernel() };
    let file = generated("bodies_1000_unique.step");
    if !file.exists() {
        return println!("skipped the memory limit: {} is not here", file.display());
    }
    let error = open(&kernel, folder, &file).err().expect("60 MB cannot be enough");
    assert!(error.contains("memory"), "{error}");
    // Just too little: all of it, or a clear error, or a model that is not kept, as another time there may be more memory.
    let folder = &folder.join("tight");
    for megabytes in [90, 120, 150, 180, 210, 240] {
        let kernel = Kernel { memory: megabytes << 20, ..common::kernel() };
        let before = cached(folder);
        let complete = match open(&kernel, folder, &file) {
            Ok(model) => model.geometry.iter().flatten().all(|g| g.failed_faces() == 0),
            Err(error) => {
                assert!(error.contains("memory"), "{megabytes} MB: {error}");
                false
            }
        };
        assert!(complete || cached(folder) == before, "{megabytes} MB: an incomplete model was kept");
        if complete {
            println!("{megabytes} MB is enough");
            break;
        }
    }
}

fn killed(folder: &Path) {
    let kernel = common::kernel();
    let file = generated("bodies_1000_unique.step");
    if !file.exists() {
        return println!("skipped killing the kernel: {} is not here", file.display());
    }
    let before = cached(folder);
    let mut killed = false;
    let result = open_with(&kernel, &Cache::new(folder.join("cache"), LIMIT), &file, false, &mut |event| {
        if matches!(event, Event::Structure(_)) {
            for id in children() {
                killed |= Command::new("taskkill").args(["/F", "/PID", &id.to_string()]).output().unwrap().status.success();
            }
        }
        true
    });
    assert!(killed, "there was no kernel to kill");
    assert!(result.err().unwrap().contains("crashed"));
    assert_eq!(cached(folder), before, "a half-finished model was kept");
}
