# SkimViewer: design document

This document is the build brief for Claude Code. Read all of it before writing code.

## 1. What we are building

A very fast, very simple STEP and STL viewer for Windows, with three front ends on one engine:

1. **App**: a desktop window. Double-click a `.step` file and see it.
2. **CLI**: `skimview render part.step -o out.png`
3. **MCP server**: an AI sends a tool call and gets an image back.

**Name:** the product is named after the repository's root folder. The product is SkimViewer, the repository is `skimviewer`, the CLI command is `skimview`. Keep the name in one constant and one build variable.

Open source, on GitHub. The owner does not write C++ and will not hand-review it, so prefer designs where the compiler, the tests or process isolation catch mistakes.

### Targets

| Event | Target |
|---|---|
| Window visible after launch | under 100 ms |
| Typical single part, first complete image | under 1 s |
| Large assembly, first visible geometry | under 1 s where parsing allows; the rest streams in |
| Reopen a cached file | under 200 ms |
| CLI render, cached file | under 300 ms |
| MCP render, model already loaded | under 50 ms |
| Orbit, pan, zoom, drag section plane | 60 fps minimum |
| CPU and GPU use when idle | about zero; redraw only on change |

The first four come from the owner's goals. The others are proposed. Measure all of them on a real Windows machine.

### Not in version 1

PMI/tolerances, exploded view, controlling the open app window from MCP, editing, merging several files, STL to STEP conversion, macOS/Linux, auto-update.

## 2. Architecture

```
 skimviewer.exe (Rust, GUI)     skimview.exe (Rust, console: CLI + "mcp")
            \                          /
             \                        /
              skimview-core (Rust library)
              scene, renderer, picking, measuring, section, cache, STL
                          |
              launches, talks over a pipe, reads cache files
                          |
              skimview-kernel.exe (C++20 + OpenCASCADE)
              STEP -> repaired exact geometry -> triangles + tables
```

### Decisions

| Decision | Choice | Reason |
|---|---|---|
| Main language | Rust | The compiler catches the memory and threading bugs the owner cannot review for |
| Geometry kernel | OpenCASCADE (OCCT) 8.0.x, C++ | Broad STEP support and exact geometry. Do not write a STEP reader |
| Kernel boundary | Separate process, not FFI | A kernel crash cannot take down the window; the app starts without loading OCCT DLLs; cached files never start OCCT; LGPL code stays separate |
| Graphics | Direct3D 11 via the `windows` crate | Fast to start, on every Windows machine, WARP software fallback for machines with no GPU |
| UI | `egui` with a D3D11 painter | Light, and quick to build. Redraw on demand only |
| MCP | `rmcp`, the official Rust SDK, over stdio | Images return as base64 PNG content |
| Installer | Inno Setup, per-user, no admin rights | Simple, scriptable |

There are two front-end executables because a Windows GUI program cannot also behave properly as a console program. Check current crate versions and APIs in their docs before using them.

Rejected: Electron and .NET (startup), Qt and VTK (size), Vulkan and D3D12 (complexity with no gain at this scale), Foxtrot (author calls it experimental; it covers a small part of STEP).

## 3. Loading: read this section twice

STEP stores exact surfaces, not triangles. Converting them is nearly all of the wait. Rendering is not the bottleneck.

### Measured results

OCCT 8.0.2 on a slow 2-core 2.1 GHz Linux server. Times are approximate, in ms. "First image" is parse + build + coarse mesh. Use the ratios, not the absolute values.

| File | Repair | Parse | Build | Coarse mesh | First image | Faces lost |
|---|---|---|---|---|---|---|
| 1 body, 1.5 MB, 1,018 faces | full | 85 | 626 | 175 | 900 | 0 |
| | light | 86 | 500 | 180 | 770 | 0 |
| | off | 83 | 37 | 108 | 227 | 566 |
| 1 body, 2.2 MB, 305 faces | full | 90 | 395 | 56 | 540 | 0 |
| | light | 90 | 320 | 60 | 470 | 0 |
| | off | 88 | 22 | 9 | 119 | 295 |
| 61 bodies, 12 MB, 4,123 faces | full | 564 | 3,380 | 590 | 4,540 | 10 |
| | off | 556 | 260 | 357 | 1,175 | 1,951 |
| 211 bodies (91 unique), 14.6 MB, 5,744 faces | full | 743 | 7,900 | 1,090 | 9,750 | 2 |
| | light | 760 | 4,040 | 1,050 | 5,850 | 2 |
| | off | 747 | 300 | 391 | 1,440 | 4,070 |

Reading a flat file of the finished mesh back took under 4 ms every time (up to 8 MB, already in the OS file cache).

### Known hard cases

Same slow server, from the generated set:

| File | Result | Meaning |
|---|---|---|
| `screws_10000`: one 12-face part placed 10,000 times | 22 s, of which 21 s is "build". Turning repair off barely helped | OCCT spends the time on the assembly structure, not geometry. Real assemblies full of fasteners will hit this. Find the cause: colors and names per instance are the first suspects |
| `bodies_1000_unique` | 4.9 s to first image | A fair streaming test |
| `plate_5000_holes`: 5,000 holes in one face | Did not finish in 45 s with light repair. With repair off, it did not finish either and probably ran out of memory (7 GB machine) | Extreme on purpose. The kernel process limits must stop it cleanly. Making it fast is a bonus and must not block other work |

### What this means

1. **Repair cannot be skipped.** Without it, 47% to 97% of faces vanished in the four files above. OCCT's "ShapeFix" step adds the 2D edge curves that meshing depends on.
2. **Repair is most of the wait.** "Light" repair turns off the self-intersection searches. It nearly halved the total on the largest assembly, saved about 15% on single parts, gave no clear gain on the 61-body file, and lost no extra faces.
3. **Simply threading repair per body did not help** in a quick test on 2 cores, and was slower on one file. Do not assume it scales. Test on a real desktop CPU.
4. **Under 1 s looks realistic for parts, not for finishing large assemblies.** Those must stream in.
5. **The cache easily meets the 200 ms reopen target.**

### OCCT trap

`SetShapeProcessFlags()` is silently ignored if called before `ReadFile()`: OCCT repairs anyway and you get misleading timings. Call it after `ReadFile()` and before `Transfer()`. After any change to repair settings, confirm the failed-face count and the timing both moved.

Light repair means setting these to `NotFix` in `DE_ShapeFixParameters`: `FixSelfIntersectionMode`, `FixIntersectingEdgesMode`, `FixNonAdjacentIntersectingEdgesMode`, `FixSelfIntersectingEdgeMode`, `FixIntersectingWiresMode`.

### Load sequence

1. App shows its window immediately. In parallel, hash the file and look in the cache.
2. **Cache hit:** map the file, upload, draw. Do not start the kernel.
3. **Cache miss:** start the kernel process.
   1. Parse, then build with repair off.
   2. Mesh whatever faces work and send them as a preview.
   3. Run light repair body by body, largest first. Each finished body replaces its preview.
   4. If faces still fail, run full repair on that body only.
   5. Re-mesh at fine quality and swap it in.
   6. Write the cache.
4. While incomplete, show a small "Loading 34 of 91 bodies" status. Picking and measuring work only on finished bodies.
   The view stays fully usable throughout: orbit, section and display modes work on whatever has arrived. Never move the camera when a body arrives, unless the user has not touched it yet.
5. If faces still fail, say so: "10 faces could not be displayed". **Never drop geometry silently.**

Mesh each unique body once and draw repeats as instances. Assign body and face IDs only after repair, because repair can change counts.

Start mesh quality at 0.5% of the model diagonal for coarse, and 0.05% for fine.

### Kernel process rules

- Runs in a Windows Job Object with a memory limit, and dies with its parent.
- A crash or timeout shows a readable error and leaves the window usable.
- Treat every input file as untrusted. Validate all sizes and offsets read from the kernel and the cache.

### No network, ever

Everything runs locally. This is a hard requirement, not a preference.

- No telemetry, update checks, crash uploads, online help, web fonts or web views
- MCP uses stdio only. Never add an HTTP or socket transport
- Our processes talk over anonymous pipes. Do not open sockets, not even on localhost
- No networking crates in the shipped dependency tree. Turn off default features that pull them in, and use `cargo deny` to ban them (reqwest, hyper, ureq, curl, native-tls, rustls, tungstenite and similar)
- A test runs load, render, measure, MCP and app start-up, and fails if any of our processes owns a TCP or UDP endpoint
- One exception: files the user opens from a network drive, because Windows treats them as ordinary files

Development needs the network to fetch dependencies and push to GitHub. Commit `Cargo.lock`. After the first fetch, builds and all tests must pass with `--offline`.

## 4. Cache

Location: `%LOCALAPPDATA%\SkimViewer\cache`. Key: hash of file contents + cache format version + kernel version + mesh settings.

One flat, memory-mappable file per model:

- Header with magic, version and section offsets
- Vertices (32-bit, relative to each body's origin), normals, indices
- Edge polylines
- Triangle range per face, so a click maps to a face ID
- **Face table (64-bit):** type, radius, axis, origin, normal, area
- **Edge table (64-bit):** type, length, radius, centre, endpoints
- Body tree, instance transforms, names, colors, metadata

Next to it, store the repaired exact geometry in OCCT's binary format. Freeform measurements on a reopened file can then load that rather than repeating parse and repair.

The cache lives on the local disk only: no network copy and no in-memory cache of past models. Limit it to 2 GB, oldest removed first. Preferences has a "Clear cache" button that shows the current size, because the cache is a second copy of possibly proprietary geometry. Write to a temporary file, then rename. A corrupt cache is deleted and rebuilt.

## 5. User interface

Dark, quiet and minimal. The owner has reference screenshots: if they are in `docs/reference/`, match their layout and behaviour, not their exact artwork.

```
+--------------------------------------------------------------+
| File   Preferences                                           |
+-----------+--------------------------------------------------+
| Metadata  |                         [Views] [Section] [Display]
| (collapse)|                                                  |
|           |                  3D view                         |
| Bodies    |                                                  |
| Properties|                                                  |
|           |         [Pointer][^] [Measure] [in|mm]           |
+-----------+--------------------------------------------------+
```

**File:** Open, Open recent, Export STL, Export PNG, Exit. Drag and drop also opens a file.

**Preferences:** settings for viewing the current file, plus defaults, mouse style and cache.

**Left sidebar (collapsible):**
- Body tree: show, hide, isolate, select
- File: name, size, schema, author, organisation, source system, date, native units
- Part: product names, IDs, descriptions, colors, layers, materials, custom properties
- Selection: area, length, radius
- STL shows only what it has: triangle count, size, envelope, whether it is watertight

**Bottom bar:**
- Pointer, with an up-arrow menu: Select (drag to rotate), Pan (Shift + drag), Zoom to box, Settings
- Measure
- in/mm switch, one click, updates every number on screen

**Keys:** Left and Right open the previous and next model in the same folder. Esc cancels the current tool, then closes the window. The window remembers its size and place. (From the owner's reference, [Papa's Best STL Viewer](https://papas-best.com/stlviewer_en).)

**Views:** Home (`4`), Fit (`F`), clickable cube with faces, edges and corners, "Keep cube" toggle.

**Display** (`Shift+T`): Solid or Transparent; Standard, Part colors or Realistic; show edges; floor grid; up axis Y or Z; units.

### Icons and themes

Decided by the owner on 2026-12-24. Built in Step 6c.

**Icons.** The files are in `assets/skimviewer-icons`, with a README.md to read first. `index.html` and `preview/` are only for browsing: never ship them.

- `windows/skimviewer.ico` is embedded in the app and CLI executables, and used for the window, taskbar, shortcuts, installer and uninstaller
- `step-file.ico` is the DefaultIcon of the ProgID for .step and .stp, `stl-file.ico` of the one for .stl. Refresh the Explorer icon cache after install and uninstall
- The Inno Setup script uses the `installer/` images
- The SVG logo is at the top of the GitHub README, with a `<picture>` tag that switches between the light and dark versions
- Never regenerate the .ico files or scale one size into another. The small sizes are drawn separately on purpose

**Themes.** The app's colors are independent of the logo. Never use the logo's blues or greys as UI colors, or sample colors from the icon files. The logo appears only as the app icon and in the About box.

The colors are defined once, as named tokens, with no hard-coded colors elsewhere:

| Token | Light | Dark |
|---|---|---|
| viewport | #E9EBED | #141517 |
| panel | #F7F8F8 | #1F2123 |
| control | #FFFFFF | #2A2D30 |
| border | #CDD1D5 | #3A3E42 |
| text | #1A1C1E | #ECEDEE |
| text-muted | #5C6166 | #A2A7AD |
| grid | #D3D7DA | #26292C |
| model-edge | #2B2E31 | #0A0B0C |
| accent | #0B7A7C | #3CC8C4 |
| error | #B3261E | #FF8A80 |

- accent is for selection, the active tool, measurements, the section plane and keyboard focus. Nothing else
- Follow the Windows light/dark setting by default and switch live when it changes. Preferences offers System, Light and Dark. The title bar has the theme too
- Themes never change the model's own colors. Parts with no color use a neutral grey that shows clearly on both viewports
- X, Y and Z axes stay red, green and blue, tuned to read on both themes
- CLI and MCP images ignore the app theme. They always use the light viewport unless `--background` says otherwise, so results are repeatable
- Text needs at least 4.5:1 contrast. Selection must also change outline thickness, so it never relies on color alone

## 6. Measuring

All STEP measurements use exact geometry, never triangles.

- Tool on, nothing selected: show the overall envelope
- One item: edge length; circle radius **and** diameter; cylinder radius, diameter and axis; face area
- Two items: minimum distance, angle, axis-to-axis distance, parallel-plane distance
- Points: vertices, edge midpoints, circle centres, any point on an edge or face
- Snap priority: vertex, centre, edge, face

Plane, cylinder, cone, sphere, torus, line and circle cases are calculated in Rust from the cached tables. Respect the trimmed boundaries: the minimum distance between two faces is not the distance between their infinite surfaces. Send freeform and difficult trimmed cases to the kernel and show a brief busy state.

Some exporters write cylinders as splines. Try OCCT's shape recognition and label the result "recognized". STL radii are fits to triangles: label them "fitted". STL has no units, so assume mm, show that assumption and let the user change it.

Store everything in mm at 64-bit. Convert only for display.

## 7. Section view

Store the plane as a **normal and an offset**, never as an X/Y/Z choice. X, Y and Z are shortcuts that set the normal.

- Drag the arrow to move along the normal
- Drag two rings to rotate
- Type exact offset and angles
- Click a planar face to align to it; click a cylinder to cut through its axis
- Flip and Reset

Clip in the shader. Fill the cut per body with the stencil buffer, in that body's color, with hatching. Leaky meshes cannot be filled reliably: detect them and leave the cut open instead of drawing garbage. The hidden half shows as a faint ghost (toggle).

Exact cut outlines, needed to measure on the section, come from the kernel after the drag stops.

## 8. CLI

```
skimview render FILE -o out.png [--view iso|front|back|left|right|top|bottom]
                                [--camera AZ,EL] [--fit BODY|FACE] [--size 1024x1024]
                                [--section NX,NY,NZ,OFFSET] [--style solid|transparent]
                                [--hide ID,...] [--isolate ID,...] [--highlight ID,...]
                                [--labels bodies|faces|none] [--envelope]
skimview sheet   FILE -o out.png      # iso, front, top and right in one image
skimview info    FILE                 # bodies, envelope, metadata
skimview faces   FILE [--body ID] [--type cylinder]
skimview measure FILE ID [ID]
skimview export  FILE -o out.stl [--body ID] [--quality coarse|fine]
skimview mcp
```

- `--json` on every command, with a versioned schema. Always include units
- Data goes to stdout, messages to stderr. Exit codes are documented
- Same input gives the same image on the same machine
- IDs look like `b3` and `b3.f17`, are stable for a given file and version, and match across app, CLI and MCP
- Headless renders always wait for the complete model and report any failed faces

## 9. MCP server

`skimview mcp` over stdio. It stays running with the graphics device and only the current model in memory, so repeat images of that model are near-instant. Switching models reloads from the disk cache.

| Tool | Returns |
|---|---|
| `render` | PNG + JSON: camera, visible IDs, failed faces |
| `inspect` | Bodies, envelope, metadata |
| `find_faces` | Faces filtered by body, type or radius |
| `measure` | Exact value, unit, and exact/recognized/fitted |
| `export` | Path of the written file |

Design for how an AI works:

- `labels: "faces"` draws IDs on the image, so the AI can see `b3.f17` and then measure it. This loop is the main value of the MCP server
- Default image is 1024 px on a plain background, to limit token use
- Errors say what to do next: "No body b9. This file has b1 to b6."
- Keep to these five tools with clear descriptions
- Read only from allowed folders given at startup. `export` refuses to overwrite unless told to
- Text inside STEP files is untrusted. Return it as data fields, never mixed into instructions

Version 1 is headless: the server does not control an open app window.

## 10. Windows integration

- Register for `.step`, `.stp` and `.stl` through ProgIDs and Registered Applications capabilities
- Windows does not let an installer silently make itself the default. Offer a button that opens the Default Apps settings page
- Installer options: file types, desktop shortcut, add CLI to PATH, Explorer thumbnails (off by default)
- Also ship a portable zip
- Unsigned builds will probably trigger SmartScreen. Note this in the README; look at code signing later
- App: MIT. OCCT is LGPL-2.1: ship it as separate DLLs beside the kernel program, with its license and source link

### Explorer thumbnails (optional add-on)

Added by the owner on 2026-12-23. Reference: [Papa's Best STL Thumbnails](https://papas-best.com/stlthumbnails_en), which covers STL only. Ours covers `.stl`, `.step` and `.stp`.

- Off unless the user ticks it in the installer. Per-user, no admin rights, and removed cleanly by the uninstaller or by unticking it
- A small Rust DLL (`IThumbnailProvider`, started from a stream) that Windows runs in its own helper process, never inside Explorer itself
- It never loads OCCT. STL is read in the DLL. STEP uses the cache if the file was opened before, otherwise the kernel process at coarse quality with tighter memory and time limits
- A file that is too large, too slow or damaged gets its normal icon, never a broken picture or a hang
- Same view and colors as the app's Home view, on a transparent background with a correct alpha channel (a wrong one shows as black)
- Looking at a folder must not fill the model cache
- No network, like everything else
- Windows keeps old thumbnails until its own thumbnail cache is cleared. Say so in the README

For development, conda-forge has a prebuilt Windows `occt` 8.0.2 package (`novtk` build). For release, build only the toolkits needed.

## 11. Build order

Finish and check each step before the next. The CLI renderer comes early **on purpose: it lets Claude Code look at its own output.**

**Step 0. Kernel and timing.** STEP in, timings and failed-face count out, on Windows.
Done when: the table in section 3 is repeated on the owner's PC for the speed, generated and correctness sets. Compare light repair, per-body threads, and splitting repair across processes. Keep the fastest that loses no more faces than full repair.

**Step 1. Cache, renderer, CLI `render` and `info`.**
Done when: test models render correctly with instancing, colors and edges, and the cached render is under 300 ms.

**Step 2. MCP server** with `render` and `inspect`.
Done when: Claude Code can request a view and see it.

**Step 3. App window.** Open, orbit, streaming load, views, display, sidebar.
Done when: the window, first-image and reopen targets are met.

**Step 4. Measuring** in app, CLI and MCP.
Done when: known dimensions match to 1e-6 mm for plane, cylinder, circle and trimmed-face cases.

**Step 5. Section view** with free rotation, fill and hatching.

**Step 6. STL input, export, preferences.** 
STL reader rules, from the owner:

- Pure Rust. Never start the kernel process for an STL
- Decide binary or text by checking the file size against the triangle count, never by whether the file starts with "solid"
- Never trust the triangle count before allocating memory
- Show the raw triangles first. Merge vertices, find edges and check for holes in the background
- Work out normals from the triangles, not the stored ones
- Broken meshes still open, with a short note such as "333 open edges". Leave section cuts unfilled where the mesh isn't closed
- STL has no units. Assume mm and say so. If the largest dimension is under 1, suggest meters or inches, but never convert automatically
- Accept the untidy text that real programs write: a missing `endsolid`, comma decimals, a byte order mark, several objects

STL tests, written first:

- Fast suite: tiny files made in code, covering binary, text, uppercase, CRLF, "solid" in a binary header, 0 bytes, header only, cut off mid-triangle, a false count of 4 billion, NaN coordinates and flipped normals. Bad files give a clear error and never crash
- Background suite: every file in `benchmarks/stl` against `expected.json`. Render each one and look at the image
- Stress, background only: build a 9.5-million-triangle file in the temp folder from 10 copies of `nasa_moon_tycho`. Delete it afterward

STL speed targets, release build, not cached by the app:

| File | Target |
|---|---|
| Under 250,000 triangles | first image in under 150 ms |
| `nasa_moon_tycho`, 950,000 triangles | first image in under 300 ms |
| 9.5 million triangles | first image in under 2 s |
| Any of them reopened | under 200 ms. If reading the STL directly beats the cache, skip the cache for STL |

Done when: a table shows time, triangles and defects found against `expected.json`, with the renders. Never loosen a test or target to get a pass.

**Step 6b. Explorer thumbnails**, as described in section 10.
Done when: real thumbnails appear for all three file types, a damaged or huge file falls back to its icon, and nothing is registered when the option is off.

**Step 6c. Icons, light and dark themes**, as described in section 5.

- Fast tests: contrast of every text token against panel and control in both themes, and a check that no color literals exist outside the theme file
- Visual tests: screenshot both themes with the sidebar open, a face selected, a measurement showing and a section active. Use a dark part, a white part and a teal part. Look at every image
- With the installer (Step 7): build, install, then check the title bar, taskbar and file icons in Explorer at 100% and 150% scaling. If Explorer shows an old icon, clear its cache before assuming the files are bad

**Step 7. Installer, file types, README, GitHub release build.** The release stays a draft.

### Working without the owner

Run the steps in order without waiting for approval. Commit after each passing task. After each step, update `docs/STATUS.md`: what works, measured numbers against targets, assumptions made, anything missed. A missed speed target does not stop the work: record it, try at most two more ideas, then move on.

Stop and ask only for: anything needing money, admin rights or a credential; deleting work that is not yours; making the repository or a release public; or a finding that breaks the architecture in section 2.

## 12. Testing and benchmarks

### What test-first means here

- **Known answers:** measuring, section maths, STL parsing, cache read/write, CLI and MCP output. Write the failing test first, using dimensions worked out by hand or set in the generated model.
- **Pictures:** a new render cannot have a correct image in advance. First assert facts that are testable (body colors present, silhouette bounds, cut face filled, image not blank). Then look at the image, and save it as the reference only when it is right.
- **Speed:** each budget is a test. Record the baseline before optimising.

Tests, reference images and budgets may not be loosened to get a pass. If one is wrong, say why and ask.

### Test speed

| Tier | Command | Limit | When |
|---|---|---|---|
| Fast | `just test` | 5 s total, excluding compile | Every change |
| Visual | `just test-visual` | 20 s | After rendering or UI changes |
| Heavy | `just bench`, stress, correctness and damaged-file tests | None | Background only |

- Fast tests use the small generated models and saved cache files. They never start the OCCT kernel, except for one smoke test
- The fast tier checks itself: over 5 s fails, and any single test over 200 ms moves to a slower tier
- **Never sit waiting on a heavy run.** Start it in the background, continue with work that cannot affect it, and read `benchmarks/results/latest.json` when it finishes
- Heavy runs take a lock, so two never overlap. The runner records whether anything was compiling or testing at the same time and marks that result "noisy". Noisy runs can find failures, but cannot settle a speed question

### Benchmark models

The owner has already placed these in `benchmarks/speed`, `benchmarks/generated`, `benchmarks/correctness` and `benchmarks/stl`. Nothing needs downloading. Treat them as read-only.

**`speed/`: real files, ignored by git.** From `tpaviot/pythonocc-demos` at commit `0bbdf10`. No license file was found there, so **never commit them**.

| Model | Why |
|---|---|
| `face_recognition_sample_part.stp`, 0.04 MB | Tiny part: shows fixed start-up cost. 23 faces |
| `as1-oc-214.stp`, 0.4 MB | Instancing. 18 bodies, 5 unique |
| `11752.stp`, 1.5 MB | Typical dense part. 1 body, 1,018 faces |
| `Ventilator.stp`, 2.2 MB | Freeform. 219 of 305 faces are freeform |
| `KR600_R2830-4.stp`, 12 MB | Large bodies. 61 bodies, 4,123 faces; 10 failed to mesh in OCCT 8.0.2 |
| `RC_Buggy_2_front_suspension.stp`, 14.6 MB | Real assembly. 211 bodies, 91 unique, 5,744 faces; 2 failed |

**`generated/`: exact answers in `expected.json`, made by `generate.py`.** Commit the script, `expected.json` and the 12 small models. The three large ones are ignored and can be regenerated.

| Model | Tests |
|---|---|
| `block`, `cylinder`, `cone`, `sphere`, `torus` | Measuring, envelope, area |
| `trimmed_distance` | The planes are 4 mm apart, but the real faces are 5 mm apart |
| `nested_boxes` | Section fill leaves voids empty: 1100, 700 and 400 mm² at the centre |
| `spline_cylinder` | Recognize a 5 mm radius with no true cylinder in the file |
| `inch_block`, `far_from_origin`, `tiny` | Units and precision |
| `nested_assembly_colors` | Tree, names, colors, and a sub-assembly placed twice, once rotated |
| `plate_5000_holes`, 21 MB | 5,006 faces on one body. Known to defeat OCCT: see section 3. Run it only in the background with the memory limit on |
| `screws_10000`, 6 MB | One part placed 10,000 times |
| `bodies_1000_unique`, 24 MB | 1,000 different bodies: streaming |

**`correctness/`: NIST test parts, ignored by git.** STEP files exported from commercial CAD. Search the folder recursively and skip anything that is not STEP. There are no expected values supplied, so check: loads without error, failed-face count is no worse than full repair, metadata and colors are present, and the render looks right. Record face counts and envelopes from the first reviewed run, and fail on later changes. Ignore tolerances (PMI) for now.

**`stl/`: real-world STL files, ignored by git.** Read-only. The licenses differ and are listed in its `SOURCES.md`. Its `expected.json` gives each file's format, triangle count, envelope, connected pieces, open edges, edges shared by more than two triangles, and triangles without area. Vertices count as the same point only if their coordinates match exactly.

| Model | Why |
|---|---|
| `3dbenchy`, `nasa_cubesat_bottom` | Binary files whose header starts with "solid" |
| `prusa_einsy_base_ascii` | Text, 9,142 triangles |
| `prusa_motor_holder`, `voron_filter_housing` | The two spare bytes after each triangle are used, sometimes for color |
| `nasa_nebula_messy`, `nasa_vesta`, `nasa_sls`, `nasa_rover_*` | Holes, several pieces, edges shared by more than two triangles |
| `ur3_shoulder_metres` | Modelled in meters, so it looks 0.1 mm large. 688 triangles have no area |
| `nasa_moon_tycho`, 47.5 MB | 950,000 triangles: speed |
| `voron_empty_file` | 0 bytes: must give a clear error |

Robustness sets and the owner's private files are out of scope for now.

### How to benchmark

- Release build, on the owner's Windows PC, on mains power
- Per model: at least 10 runs. Report median and 95th percentile
- Report separately: new process with no SkimViewer cache, cached reopen, and warm MCP
- Always report failed faces and triangle count next to time. **Faster with missing faces is a failure**
- Append to `docs/perf.md` with commit, CPU, GPU and driver
- Budgets fail the local benchmark on a miss. CI only flags a slowdown over 25%, because shared CI machines are noisy

### Other tests

- Damaged, empty, truncated and huge files must produce an error, never a crash
- Kill the kernel mid-load: the app must survive
- Test spaces and non-English characters in paths, network drives, high-DPI, mixed-DPI monitors, integrated graphics and WARP

## 13. Rules for Claude Code

- Never commit `benchmarks/speed`, `benchmarks/correctness`, `benchmarks/stl`, benchmark results, or any other CAD file the owner supplies
- Keep C++ to the kernel program only, and small
- Minimalism applies to code, not to requirements. The kernel process split, input validation, failed-face reporting and tests in this document are required, not over-engineering
- Measure before optimising, and record results in `docs/perf.md`
- After any visual change, render an image and look at it
- Add no dependency without a one-line reason in the commit message
- If a target cannot be met, say so with numbers. Do not lower it quietly

## 14. Decided by the owner

| Question | Answer |
|---|---|
| AI integration | Images and data come back. It does not control the open window |
| Stacked-layers button | Exploded view. Not yet, but keep per-instance transforms so it can be added |
| Cache | On disk only, with a clear button in Preferences |
| License | MIT |
| First visible milestone | CLI renderer |
| Explorer thumbnails | Yes, as an optional add-on for STL, STEP and STP |

Assumed, tell the owner if either causes trouble: large assemblies stream in body by body, and the oldest supported Windows is Windows 10 22H2, 64-bit.
