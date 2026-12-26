//! Explorer's small pictures of STEP and STL files. Windows runs this in a helper process, never in Explorer itself.
//! The installer registers it, and only if the user asks for it.

// Nobody links to this DLL, so what its import library would say does not matter.
#![allow(linker_messages)]

use skimview_core::cache::Cache;
use skimview_core::load::Kernel;
use skimview_core::render::Image;
use skimview_core::thumbnail::picture;
use skimview_core::update::{folder, under_way};
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_POINTER, E_UNEXPECTED, HMODULE, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl, IStream, STATFLAG_NONAME, STATSTG};
use windows::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
use windows::Win32::UI::Shell::{IThumbnailProvider, IThumbnailProvider_Impl, WTS_ALPHATYPE, WTSAT_ARGB};
use windows::core::{BOOL, Error, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement};

/// Must be the one in installer/skimviewer.iss. Never change it.
pub const ID: GUID = GUID::from_u128(0x56E19C19_E431_45F8_A846_761EAC2D0D19);
/// Larger files keep their icon.
const LARGEST: u64 = 100 << 20;

/// Objects that somebody still holds. Windows may not unload the DLL before they are gone.
static ALIVE: AtomicUsize = AtomicUsize::new(0);

struct Alive;

impl Alive {
    fn new() -> Self {
        ALIVE.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        ALIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

#[implement(IInitializeWithStream, IThumbnailProvider)]
struct Provider {
    file: Mutex<Vec<u8>>,
    _alive: Alive,
}

impl IInitializeWithStream_Impl for Provider_Impl {
    fn Initialize(&self, stream: Ref<IStream>, _: u32) -> Result<()> {
        guarded(|| {
            *self.file.lock().map_err(|_| Error::from(E_UNEXPECTED))? = read(stream.ok()?)?;
            Ok(())
        })
    }
}

impl IThumbnailProvider_Impl for Provider_Impl {
    fn GetThumbnail(&self, size: u32, bitmap: *mut HBITMAP, alpha: *mut WTS_ALPHATYPE) -> Result<()> {
        if bitmap.is_null() || alpha.is_null() {
            return Err(E_POINTER.into());
        }
        guarded(|| {
            let bytes = std::mem::take(&mut *self.file.lock().map_err(|_| Error::from(E_UNEXPECTED))?);
            let fail = |text: String| Error::new(E_FAIL, text);
            // With less memory than usual, because Windows may ask for several files at once.
            let kernel = || match under_way(&folder()) {
                true => Err("SkimViewer is being updated".into()), // the installer cannot replace a kernel that runs
                false => Kernel::near(&this_dll().map_err(|e| e.message())?).map(|kernel| Kernel { memory: 1 << 30, in_background: true, ..kernel }),
            };
            let made = to_bitmap(&picture(&kernel, &Cache::user(), &bytes, size.clamp(16, 1024)).map_err(fail)?)?;
            // SAFETY: checked for null above, and Windows passes room for one of each.
            unsafe {
                *bitmap = made;
                *alpha = WTSAT_ARGB;
            }
            Ok(())
        })
    }
}

/// A panic must not leave the DLL.
fn guarded<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

fn read(stream: &IStream) -> Result<Vec<u8>> {
    let mut facts = STATSTG::default();
    // SAFETY: `facts` is a valid structure. Without a name there is nothing in it to free.
    unsafe { stream.Stat(&mut facts, STATFLAG_NONAME)? };
    if facts.cbSize > LARGEST {
        return Err(Error::new(E_FAIL, "the file is too large for a thumbnail"));
    }
    let mut bytes = vec![0; facts.cbSize as usize];
    let mut at = 0;
    while at < bytes.len() {
        let part = &mut bytes[at..][..(facts.cbSize as usize - at).min(1 << 20)];
        let mut got = 0;
        // SAFETY: `part` has room for as many bytes as asked for.
        unsafe { stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut got)).ok()? };
        if got == 0 {
            return Err(Error::new(E_FAIL, "the file ends too early"));
        }
        at += got as usize;
    }
    Ok(bytes)
}

fn to_bitmap(image: &Image) -> Result<HBITMAP> {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: image.width as i32,
        biHeight: -(image.height as i32), // from the top down
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let mut pixels: *mut c_void = std::ptr::null_mut();
    // SAFETY: the header describes the bitmap, whose memory Windows makes. It has four bytes a pixel and no gaps.
    unsafe {
        let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut pixels, None, 0)?;
        let out = std::slice::from_raw_parts_mut(pixels.cast::<[u8; 4]>(), image.rgba.len() / 4);
        out.iter_mut().zip(image.rgba.as_chunks::<4>().0).for_each(|(to, &[r, g, b, a])| *to = [b, g, r, a]);
        Ok(bitmap)
    }
}

/// The kernel is near it. The running program is Windows' own, and says nothing about where that is.
fn this_dll() -> Result<PathBuf> {
    let mut module = HMODULE::default();
    let mut name = [0; 1024];
    // SAFETY: the address is one inside this DLL, and stays loaded while this runs.
    let length = unsafe {
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(this_dll as *const () as *const u16), &mut module)?;
        GetModuleFileNameW(Some(module), &mut name)
    } as usize;
    Ok(OsString::from_wide(&name[..length]).into())
}

#[implement(IClassFactory)]
struct Factory(Alive);

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, wanted: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let provider: IUnknown = Provider { file: Mutex::default(), _alive: Alive::new() }.into();
        // SAFETY: Windows passes a valid ID and room for a pointer. `query` checks both for null.
        unsafe { provider.query(wanted, out).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() { ALIVE.fetch_add(1, Ordering::SeqCst) } else { ALIVE.fetch_sub(1, Ordering::SeqCst) };
        Ok(())
    }
}

/// # Safety
/// Windows calls it with a valid class, a valid interface and room for a pointer.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(class: *const GUID, wanted: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if class.is_null() || wanted.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: not null, and valid according to the contract.
    unsafe {
        *out = std::ptr::null_mut();
        if *class != ID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        IUnknown::from(IClassFactory::from(Factory(Alive::new()))).query(wanted, out)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if ALIVE.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE }
}
