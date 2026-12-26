//! Uses the DLL's class the way Windows does, without registering anything.

use skimview_core::update::{COPY, folder};
use skimview_thumbnail::{DllCanUnloadNow, DllGetClassObject, ID};
use std::ffi::c_void;
use std::path::Path;
use std::process::{Command, Stdio};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HBITMAP};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::{IThumbnailProvider, SHCreateMemStream, WTS_ALPHATYPE, WTSAT_ARGB};
use windows::core::{GUID, Interface, Result};

fn factory() -> IClassFactory {
    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: valid IDs, and room for a pointer, which then holds a factory.
    unsafe {
        DllGetClassObject(&ID, &IClassFactory::IID, &mut out).ok().unwrap();
        IClassFactory::from_raw(out)
    }
}

/// Width, height and pixels as blue, green, red and alpha.
fn thumbnail(file: &[u8], size: u32) -> Result<(i32, i32, Vec<[u8; 4]>)> {
    // SAFETY: the calls Windows makes, in its order. The bitmap is read while it exists, with the size it says it has.
    unsafe {
        let provider: IInitializeWithStream = factory().CreateInstance(None)?;
        provider.Initialize(&SHCreateMemStream(Some(file)).unwrap(), 0)?;
        let (mut bitmap, mut alpha) = (HBITMAP::default(), WTS_ALPHATYPE::default());
        provider.cast::<IThumbnailProvider>()?.GetThumbnail(size, &mut bitmap, &mut alpha)?;
        assert_eq!(alpha, WTSAT_ARGB);
        let mut facts = BITMAP::default();
        assert!(GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut facts).cast())) > 0);
        let pixels = std::slice::from_raw_parts(facts.bmBits.cast::<[u8; 4]>(), (facts.bmWidth * facts.bmHeight) as usize).to_vec();
        assert!(DeleteObject(bitmap.into()).as_bool());
        Ok((facts.bmWidth, facts.bmHeight, pixels))
    }
}

/// A cube as a binary STL file.
fn cube() -> Vec<u8> {
    let corner = |i: usize| [i & 1, i >> 1 & 1, i >> 2].map(|v| v as f32 * 10.);
    let sides = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let triangles: Vec<_> = sides.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
    let mut out = vec![0; 80];
    out.extend((triangles.len() as u32).to_le_bytes());
    for triangle in triangles {
        out.extend([0; 12]);
        triangle.iter().flat_map(|&i| corner(i)).for_each(|v| out.extend(v.to_le_bytes()));
        out.extend([0; 2]);
    }
    out
}

/// The installer cannot replace a kernel that runs, so none is started while a new version is being installed.
fn during_an_update() {
    let step = b"ISO-10303-21;\nHEADER;";
    let why = || thumbnail(step, 96).unwrap_err().message();
    assert!(!why().contains("updated"), "{}", why());
    std::fs::create_dir_all(folder()).unwrap();
    let copy = folder().join(COPY);
    std::fs::copy(Path::new(&std::env::var_os("WINDIR").unwrap()).join("System32/cmd.exe"), &copy).unwrap();
    let mut copy = Command::new(copy).arg("/d").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap(); // until nobody can write to it any more
    assert!(why().contains("updated"), "{}", why());
    assert!(thumbnail(&cube(), 96).is_ok(), "an STL file needs no kernel");
    drop(copy.stdin.take());
    copy.wait().unwrap();
}

/// One test, because the count of living objects and the folder of the user are shared.
#[test]
fn windows_gets_a_picture_or_an_error() {
    let own = std::env::temp_dir().join(format!("skimview thumbnail test {}", std::process::id()));
    // SAFETY: this is the only thread that looks at it.
    unsafe { std::env::set_var("SKIMVIEW_CACHE", own.join("cache")) };
    during_an_update();
    std::fs::remove_dir_all(&own).unwrap();

    let (width, height, pixels) = thumbnail(&cube(), 96).unwrap();
    assert_eq!((width, height), (96, 96));
    let at = |x: usize, y: usize| pixels[y * 96 + x];
    assert_eq!([at(0, 0), at(95, 0), at(0, 95), at(95, 95)], [[0; 4]; 4], "a wrong alpha shows as black corners");
    assert_eq!(at(48, 40)[3], 255);
    assert!(at(48, 40)[..3].iter().all(|c| *c > 60), "{:?}", at(48, 40));
    assert!(pixels.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])), "colors have to be multiplied by the alpha");
    assert!(pixels.iter().any(|p| (1..255).contains(&p[3])), "smooth edges");

    for bad in [&b""[..], b"solid", b"not a model at all", b"ISO-10303-21;\nHEADER;"] {
        assert!(thumbnail(bad, 96).is_err());
    }

    let mut out: *mut c_void = std::ptr::null_mut();
    // SAFETY: valid pointers.
    assert_eq!(unsafe { DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut out) }, CLASS_E_CLASSNOTAVAILABLE);
    let held = factory();
    assert_eq!(DllCanUnloadNow(), S_FALSE);
    drop(held);
    assert_eq!(DllCanUnloadNow(), S_OK, "everything was given back");
}
