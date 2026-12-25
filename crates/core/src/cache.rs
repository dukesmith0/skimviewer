//! One flat file per model in the user's local app data, so a file opened before never starts the kernel.
//!
//! Layout: header, (offset, length) per body, structure JSON, summary JSON, body blocks aligned to 8 bytes.

use crate::PART;
use crate::model::{Bytes, Geometry, Model, Structure, Summary};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Raise this when the layout of the file or of a body block changes.
pub const FORMAT: u32 = 2;
pub const LIMIT: u64 = 2 << 30;
const MAGIC: [u8; 8] = *b"SKIMCACH";
pub const EXTENSION: &str = "skim";
/// The repaired exact geometry, in OCCT's binary format, for measurements that need the kernel.
pub const EXACT: &str = "brep";
/// Volumes and centers of mass, once somebody has asked for them.
pub const MASS: &str = "mass";
/// An empty file: this one took too long for a thumbnail.
pub const SLOW: &str = "slow";

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Header {
    magic: [u8; 8],
    format: u32,
    bodies: u32,
    structure: u64,
    summary: u64,
    /// Of everything after this header.
    checksum: [u8; 32],
}

pub struct Cache {
    dir: PathBuf,
    limit: u64,
}

impl Cache {
    pub fn new(dir: PathBuf, limit: u64) -> Self {
        Self { dir, limit }
    }

    /// `%LOCALAPPDATA%\<product>\cache`, or the folder in `SKIMVIEW_CACHE`.
    pub fn user() -> Self {
        let dir = std::env::var_os("SKIMVIEW_CACHE").map(PathBuf::from).unwrap_or_else(|| {
            let local = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
            local.join(crate::PRODUCT).join("cache")
        });
        Self::new(dir, LIMIT)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Changes with the file's contents, this format and the kernel program, which holds the mesh settings.
    pub fn key(contents: impl io::Read, kernel: impl io::Read) -> io::Result<String> {
        let mut hash = blake3::Hasher::new();
        for hash_of_part in [digest(contents)?, digest(kernel)?] {
            hash.update(&hash_of_part);
        }
        hash.update(&FORMAT.to_le_bytes());
        Ok(hash.finalize().to_hex()[..40].to_string())
    }

    pub fn path(&self, key: &str, extension: &str) -> PathBuf {
        self.dir.join(key).with_extension(extension)
    }

    /// A damaged file is deleted, and `None` returned, so that it is built again. Also if the exact shapes are gone.
    pub fn load(&self, key: &str) -> Option<Model> {
        let path = self.path(key, EXTENSION);
        let file = open_unchanging(&path).ok()?;
        match map(&file) {
            Ok(model) => {
                let exact = self.path(key, EXACT);
                // The oldest is removed first.
                for file in [file, OpenOptions::new().write(true).open(&exact).ok()?] {
                    let _ = file.set_modified(SystemTime::now());
                }
                Some(Model { exact: Some(exact), ..model })
            }
            Err(_) => {
                drop(file);
                let _ = fs::remove_file(&path);
                None
            }
        }
    }

    /// Opens one cache file by its path and leaves it alone if it is damaged. Copied into memory, because a mapped
    /// file on a stick or a network drive that goes away would end the program.
    pub fn load_file(path: &Path) -> Result<Model, String> {
        let copy = |mut file: File| crate::model::aligned(file.metadata()?.len() as usize, |to| io::Read::read_exact(&mut file, to));
        read(File::open(path).and_then(copy).map_err(|e| e.to_string())?)
    }

    pub fn store(&self, key: &str, model: &Model) -> io::Result<()> {
        let temporary = self.prepare(key)?;
        let result = write(&temporary, model).and_then(|()| self.publish(&temporary, key, EXTENSION));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        self.trim();
        result
    }

    /// Makes the folder and returns a name to write to.
    pub fn prepare(&self, key: &str) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.dir)?;
        Ok(self.temporary(key))
    }

    /// A name nobody else is writing to, on the same disk so that it can be renamed into place.
    fn temporary(&self, key: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.dir.join(format!("{key}.{}-{n}.tmp", std::process::id()))
    }

    pub fn publish(&self, temporary: &Path, key: &str, extension: &str) -> io::Result<()> {
        let target = self.path(key, extension);
        fs::rename(temporary, &target).or_else(|error| {
            // Another process stored the same model first and has it open. Its file is as good as ours.
            if target.exists() { fs::remove_file(temporary) } else { Err(error) }
        })
    }

    fn files(&self) -> Vec<(SystemTime, u64, PathBuf)> {
        let Ok(entries) = fs::read_dir(&self.dir) else { return Vec::new() };
        entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| [EXTENSION, EXACT, MASS, SLOW, "tmp", PART].iter().any(|known| x == *known)))
            .filter_map(|e| e.metadata().ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), e.path())))
            .collect()
    }

    pub fn size(&self) -> u64 {
        self.files().iter().map(|f| f.1).sum()
    }

    /// Files in use by another window stay. Returns how many bytes are left.
    pub fn clear(&self) -> u64 {
        for (_, _, path) in self.files() {
            let _ = fs::remove_file(path);
        }
        self.size()
    }

    fn trim(&self) {
        // Both files of a model go together, because it cannot be measured without its exact geometry.
        let mut models: HashMap<PathBuf, (SystemTime, Vec<(u64, PathBuf)>)> = HashMap::new();
        let mut total = 0;
        for (modified, size, path) in self.files() {
            total += size;
            let (newest, files) = models.entry(path.with_extension("")).or_insert((modified, Vec::new()));
            *newest = modified.max(*newest);
            files.push((size, path));
        }
        let mut models: Vec<_> = models.into_values().collect();
        models.sort();
        let hour_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
        for (modified, files) in models {
            let abandoned = modified < hour_ago && files.iter().any(|f| f.1.extension().is_some_and(|x| x == "tmp" || x == PART));
            if total > self.limit || abandoned {
                total -= files.iter().filter(|f| fs::remove_file(&f.1).is_ok()).map(|f| f.0).sum::<u64>();
            }
        }
    }
}

pub(crate) fn digest(contents: impl io::Read) -> io::Result<[u8; 32]> {
    let mut hash = blake3::Hasher::new();
    hash.update_reader(contents)?;
    Ok(hash.finalize().into())
}

/// Nobody can write to the file while this handle, or a map made from it, is open.
fn open_unchanging(path: &Path) -> io::Result<File> {
    const SHARE_READ_AND_DELETE: u32 = 1 | 4;
    const READ_AND_SET_TIME: u32 = 0x8000_0000 | 0x100;
    OpenOptions::new().read(true).access_mode(READ_AND_SET_TIME).share_mode(SHARE_READ_AND_DELETE).open(path)
}

fn write(path: &Path, model: &Model) -> io::Result<()> {
    let structure = serde_json::to_vec(&model.structure)?;
    let summary = serde_json::to_vec(&model.summary)?;
    let blocks: Vec<&[u8]> = model.geometry.iter().map(|g| g.as_ref().map_or(&[][..], Geometry::block)).collect();
    let mut at = (size_of::<Header>() + 16 * blocks.len() + structure.len() + summary.len()).next_multiple_of(8);
    let mut body = Vec::new();
    for block in &blocks {
        body.extend((at as u64).to_le_bytes());
        body.extend((block.len() as u64).to_le_bytes());
        at = (at + block.len()).next_multiple_of(8);
    }
    let mut hash = blake3::Hasher::new();
    let mut out = BufWriter::with_capacity(1 << 20, File::create_new(path)?);
    let mut header = Header {
        magic: MAGIC,
        format: FORMAT,
        bodies: blocks.len() as u32,
        structure: structure.len() as u64,
        summary: summary.len() as u64,
        checksum: [0; 32],
    };
    out.write_all(bytemuck::bytes_of(&header))?;
    let mut written = size_of::<Header>();
    for part in [&body[..], &structure, &summary].into_iter().chain(blocks) {
        let pad = if std::ptr::eq(part.as_ptr(), body.as_ptr()) || part == structure || part == summary { 0 } else { written.next_multiple_of(8) - written };
        for bytes in [&[0u8; 8][..pad], part] {
            hash.update(bytes);
            out.write_all(bytes)?;
            written += bytes.len();
        }
    }
    header.checksum = hash.finalize().into();
    let mut file = out.into_inner().map_err(|e| e.into_error())?;
    io::Seek::rewind(&mut file)?;
    file.write_all(bytemuck::bytes_of(&header))
}

fn map(file: &File) -> Result<Model, String> {
    // SAFETY: `open_unchanging` stops anyone changing the file, and Windows refuses to shorten a mapped one.
    let map = unsafe { memmap2::Mmap::map(file) }.map_err(|e| e.to_string())?;
    read(Arc::new(map))
}

fn read(bytes: Bytes) -> Result<Model, String> {
    let head = bytes.get(..size_of::<Header>()).ok_or("too short")?;
    let header: Header = bytemuck::pod_read_unaligned(head);
    if header.magic != MAGIC || header.format != FORMAT {
        return Err("not a cache file of this version".into());
    }
    if *blake3::hash(&bytes[size_of::<Header>()..]).as_bytes() != header.checksum {
        return Err("damaged".into());
    }
    let mut at = size_of::<Header>();
    let mut take = |length: u64| {
        let start = at;
        at = at.checked_add(usize::try_from(length).ok()?)?;
        bytes.get(start..at)
    };
    let table = take(16 * u64::from(header.bodies)).ok_or("too short")?;
    let structure = Structure::parse(take(header.structure).ok_or("too short")?)?;
    let summary = Summary::parse(take(header.summary).ok_or("too short")?)?;
    if structure.bodies.len() != header.bodies as usize {
        return Err("body counts differ".into());
    }
    let geometry = table
        .as_chunks::<16>().0.iter()
        .map(|entry| {
            let [start, length]: [u64; 2] = bytemuck::pod_read_unaligned(entry);
            let end = start.checked_add(length).ok_or("body block is outside the file")?;
            Geometry::parse(bytes.clone(), start as usize..end as usize).map(Some)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let model = Model { structure, summary, geometry, exact: None };
    model.check_complete()?;
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::sample;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("skimview-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn in_memory(bytes: &[u8]) -> Bytes {
        crate::model::aligned(bytes.len(), |to| {
            let _: () = to.copy_from_slice(bytes);
            Ok(())
        }).unwrap()
    }

    fn same(a: &Model, b: &Model) -> bool {
        let blocks = |m: &Model| m.geometry.iter().map(|g| g.as_ref().map(|g| g.block().to_vec())).collect::<Vec<_>>();
        a.structure == b.structure && a.summary == b.summary && blocks(a) == blocks(b)
    }

    #[test]
    fn stores_and_loads() {
        let folder = Folder::new("stores");
        let cache = Cache::new(folder.0.clone(), LIMIT);
        assert!(cache.load("k").is_none());
        cache.store("k", &sample()).unwrap();
        assert!(cache.load("k").is_none(), "without the exact shapes nothing can be measured");
        fs::write(cache.path("k", EXACT), b"exact").unwrap();
        let model = cache.load("k").unwrap();
        assert!(same(&model, &sample()));
        assert_eq!(model.exact, Some(cache.path("k", EXACT)));
        cache.store("k", &sample()).unwrap(); // while the first is still mapped
        assert!(same(&cache.load("k").unwrap(), &sample()));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2, "temporary files were left behind");
    }

    #[test]
    fn damage_is_noticed_and_the_file_removed() {
        let folder = Folder::new("damage");
        let cache = Cache::new(folder.0.clone(), LIMIT);
        cache.store("k", &sample()).unwrap();
        let path = cache.path("k", EXTENSION);
        let good = fs::read(&path).unwrap();
        let mut damaged: Vec<Vec<u8>> = (0..good.len()).step_by(37).map(|i| [&good[..i], &[good[i] ^ 0x41], &good[i + 1..]].concat()).collect();
        damaged.extend((0..good.len()).step_by(101).map(|i| good[..i].to_vec()));
        damaged.push([&good[..], b"x"].concat());
        fs::write(&path, &damaged[0]).unwrap();
        assert!(cache.load("k").is_none());
        assert!(!path.exists(), "a damaged file was kept");
        assert!(read(in_memory(&good)).is_ok());
        for bytes in damaged {
            assert!(read(in_memory(&bytes)).is_err());
        }
    }

    #[test]
    fn hostile_lengths_with_a_valid_checksum_do_not_panic() {
        let folder = Folder::new("hostile");
        let cache = Cache::new(folder.0.clone(), LIMIT);
        cache.store("k", &sample()).unwrap();
        let good = fs::read(cache.path("k", EXTENSION)).unwrap();
        for (at, length) in [(12, 4), (16, 8), (24, 8), (64, 8), (72, 8)] {
            for value in [u64::MAX, u64::MAX - 7, 1 << 40, 1, 0] {
                let mut bytes = good.clone();
                bytes[at..at + length].copy_from_slice(&value.to_le_bytes()[..length]);
                let checksum = *blake3::hash(&bytes[64..]).as_bytes();
                bytes[32..64].copy_from_slice(&checksum);
                let _ = read(in_memory(&bytes));
            }
        }
    }

    #[test]
    fn only_whole_models_are_accepted() {
        let folder = Folder::new("whole");
        let path = folder.0.join("a.skim");
        fs::create_dir_all(&folder.0).unwrap();
        let check = |what: &str, change: &dyn Fn(&mut Model)| {
            let mut model = sample();
            change(&mut model);
            let _ = fs::remove_file(&path);
            write(&path, &model).unwrap();
            assert!(read(in_memory(&fs::read(&path).unwrap())).is_err(), "accepted {what}");
        };
        check("a body without geometry", &|m| m.geometry[1] = None);
        check("bodies in the wrong order", &|m| m.geometry.swap(0, 1));
        check("a coarse body", &|m| {
            let mut bytes = m.geometry[0].as_ref().unwrap().block().to_vec();
            bytes[4] = 1;
            m.geometry[0] = Some(Geometry::parse(in_memory(&bytes), 0..bytes.len()).unwrap());
        });
    }

    #[test]
    fn a_file_opened_by_its_path_is_not_held() {
        let folder = Folder::new("held");
        let cache = Cache::new(folder.0.clone(), LIMIT);
        cache.store("k", &sample()).unwrap();
        let path = cache.path("k", EXTENSION);
        let model = Cache::load_file(&path).unwrap();
        fs::write(&path, b"changed").expect("the file is still mapped"); // it may be on a stick that is pulled out
        assert!(same(&model, &sample()));
    }

    #[test]
    fn a_model_and_its_exact_geometry_stay_together() {
        let folder = Folder::new("together");
        let cache = Cache::new(folder.0.clone(), LIMIT);
        cache.store("k", &sample()).unwrap();
        fs::write(cache.path("k", EXACT), b"exact").unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(1000);
        for extension in [EXTENSION, EXACT] {
            File::options().write(true).open(cache.path("k", extension)).unwrap().set_modified(old).unwrap();
        }
        cache.load("k").unwrap();
        assert!(fs::metadata(cache.path("k", EXACT)).unwrap().modified().unwrap() > old, "the exact geometry goes first");
    }

    /// `crate::save` was stopped before it could give the file its name.
    #[test]
    fn half_a_file_does_not_stay() {
        let folder = Folder::new("half");
        let cache = Cache::new(folder.0.clone(), LIMIT);
        fs::create_dir_all(&folder.0).unwrap();
        let [old, new] = ["a", "b"].map(|name| folder.0.join(format!("{name}.mass.123.part")));
        for file in [&old, &new] {
            fs::write(file, b"half").unwrap();
        }
        let hours_ago = SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
        File::options().write(true).open(&old).unwrap().set_modified(hours_ago).unwrap();
        cache.store("k", &sample()).unwrap();
        assert_eq!((old.exists(), new.exists()), (false, true), "the new one may still be written");
        assert_eq!((cache.clear(), new.exists()), (0, false));
    }

    #[test]
    fn key_changes_with_everything_that_matters() {
        let key = |file: &str, kernel: &str| Cache::key(file.as_bytes(), kernel.as_bytes()).unwrap();
        assert_eq!(key("file", "kernel"), key("file", "kernel"));
        for (file, kernel) in [("filf", "kernel"), ("file", "kernem"), ("filek", "ernel")] {
            assert_ne!(key("file", "kernel"), key(file, kernel));
        }
    }

    #[test]
    fn the_oldest_goes_first() {
        let folder = Folder::new("oldest");
        let roomy = Cache::new(folder.0.clone(), LIMIT);
        for (i, key) in ["a", "b", "c"].into_iter().enumerate() {
            roomy.store(key, &sample()).unwrap();
            fs::write(roomy.path(key, EXACT), b"exact").unwrap();
            let time = SystemTime::now() - std::time::Duration::from_secs(1000 - 100 * i as u64);
            for extension in [EXTENSION, EXACT] {
                File::options().write(true).open(roomy.path(key, extension)).unwrap().set_modified(time).unwrap();
            }
        }
        assert!(roomy.load("a").is_some()); // now the newest
        let one = roomy.size() / 3;
        Cache::new(folder.0.clone(), one * 3).store("d", &sample()).unwrap();
        let left: Vec<bool> = ["a", "b", "c", "d"].map(|k| roomy.path(k, EXTENSION).exists()).into();
        assert_eq!(left, [true, false, true, true]);
        assert_eq!(roomy.clear(), 0);
    }
}
