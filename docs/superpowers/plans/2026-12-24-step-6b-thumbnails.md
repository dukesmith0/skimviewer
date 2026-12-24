# Step 6b: Explorer thumbnails

**Goal:** Explorer shows STEP and STL files as small pictures, if the user asks for it in the installer.

**Architecture:** a new crate `crates/thumbnail` builds `skimview_thumbnail.dll` with one COM class, `IThumbnailProvider` with `IInitializeWithStream`. Windows starts it in its own helper process. The DLL reads the bytes, makes a `Model` through `skimview-core`, and draws it like the app's Home view.

**Spec:** DESIGN.md section 10. Needs Step 6 (STL reader).

## Built differently

Measured or decided while building. `docs/STATUS.md` has the reasons, `docs/perf.md` the numbers.

- STEP: `--preview --coarse 0.01`, stopped at the first version with all faces, instead of the whole file at `--fine 0.005`
- STL: never with edges, and up to 100 MB instead of 500
- Drawn without the graphics card, and a file that was too slow is left alone for a day
- The kernel is in the folder `kernel` beside the DLL, or one level up during development, as for the programs

## Decisions

- **One class for all three endings.** A stream has no name, so the first bytes decide: `ISO-10303-21` means STEP, anything else goes to the STL reader
- **Transparent background:** drawn twice, on black and on white. How far a pixel differs gives its alpha, and the picture on black is what Windows wants, color already multiplied by alpha. The renderer stays as it is
- **STEP:** looked up in the cache by its contents, only reading. Otherwise the bytes go to a temporary file, and the kernel makes a coarse version (`--fine 0.005`) with 1 GB, 10 s in all, and no cache. The temporary file is deleted in every case
- **STL:** up to 50 MB with edges, up to 500 MB without. Larger ones keep their icon
- **Every failure is an error code**, also a panic. Windows then shows the normal icon
- **Registered by the installer**, not by the DLL: `CLSID\{...}\InprocServer32` and `SystemFileAssociations\.stl\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}`, the same for `.step` and `.stp`, all under HKCU. That place does not overwrite what another program set for its own file type
- The kernel is found beside the DLL, because the running program is Windows' own

## Tasks

1. `load.rs`: a way to open bytes with a kernel, limits and quality of the caller's choice, that never writes to the cache. Tests: known STEP and STL bytes, time limit, garbage, and an unchanged cache folder
2. `thumbnail.rs` in core: `picture(bytes, size) -> Result<Image, String>`. Tests: corners fully transparent, middle fully opaque, no pixel brighter than its alpha, edges half transparent, same view as Home
3. The crate: `DllGetClassObject`, `DllCanUnloadNow`, class factory, stream reading with a size limit, bitmap. Tests: use it through its COM interfaces with a memory stream, without registering anything
4. `justfile`: `just thumbnails on|off` registers the DLL of this folder for trying out
5. `tools/network_check.py` also checks the DLL
6. Look at real thumbnails of all three endings in Explorer, from a normal terminal: registry changes made inside the Claude app are private copies

## Review focus

- Alpha: a wrong one shows as black
- Two hundred files in one folder: Windows asks for several at once
- Files on OneDrive that are not on this PC yet: reading them would download them
