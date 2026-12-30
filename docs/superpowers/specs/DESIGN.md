# SkimViewer: design

**Here:** what SkimViewer is, what was decided, and why.
**Not here:** measured numbers and limitations (`docs/BENCHMARKS.md`), traps (`docs/LEARNINGS.md`), state and next steps (`docs/HANDOFF.md`), how to work (`CLAUDE.md`), how to use it (`README.md`).
**Rules:** one line for each decision, with its reason. **(O)** marks what the owner decided, and only the owner changes that. Keep the section numbers: code and other files name them.

## 1. What it is

A very fast, very simple STEP and STL viewer for Windows. One engine, three front ends:

1. **App:** double-click a `.step` file and see it
2. **CLI:** `skimview render part.step -o out.png`
3. **MCP server:** an AI sends a tool call and gets an image or a short, checked answer

All analysis is ordinary geometry code, with no language models and no trained models.

**The two goals (O):**

- **SkimViewer:** a solid, free and open-source app for quick, efficient viewing of 3D object files, with some tools built in. Very production ready and accurate
- **`skimviewer-ai`:** a token-efficient, fast and high-quality way for an AI to understand supported 3D geometry (what the object is), to measure it, and to read the metadata of the files. The comparison, in speed, tokens and quality, is an AI that is just handed a STEP file, without any tool for 3D geometry

Open source under MIT (O). The owner does not review C++, so prefer designs where the compiler, the tests or process isolation catch mistakes.

### Packaging (O)

| Repository | Holds | Installed with |
|---|---|---|
| `skimviewer` | Everything that runs: app, thumbnails, CLI with the MCP server, core, kernel, installer. One version number | One installer, later also winget. Or the portable zip |
| `skimviewer-ai` | Only text: the MCP plugin and the CLI skill as two plugins for Claude Code and Codex, settings for other assistants, and the questions that test them | Commands in a terminal, mostly run by an assistant. So its README is written for one as well |

- **The installer never mentions AI.** The command `skimview` is a ticked checkbox, because it harms nobody who does not use it
- **The MCP plugin and the skill do not need each other,** and people take one. Both need SkimViewer. They are offered as equals, the MCP server first. The MCP server reads only allowed folders, the command whatever the shell can
- **A repository of their own,** so that the skill can be corrected without a release of the app
- **The MCP server is inside `skimview`** until it moves (section 11): one kernel, one cache, the same answers as the CLI
- **No separate repository or installer for core, CLI or MCP server.** Each would need the same large kernel, and two versions on one PC would convert and cache every model twice

**Names:** the product is SkimViewer, the repository `skimviewer`, the command `skimview`. Keep the name in one constant and one build variable.

### Targets (O)

Goals, not limits. They stand beside the results in `docs/BENCHMARKS.md`. Two things are a real failure:

- Another program does the same faster, at least as well
- Our answers get worse to gain speed: less accurate, more tokens, harder for an AI to read

### Not in version 1

PMI and tolerances, exploded view, controlling the open window over MCP, editing, merging files, STL to STEP, macOS and Linux. Section 11 has what may come.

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

| What | Choice | Reason |
|---|---|---|
| Main language | Rust | The compiler catches memory and threading bugs |
| Geometry kernel | OpenCASCADE (OCCT) 8.0.x, C++ | Broad STEP support and exact geometry. Do not write a STEP reader |
| Kernel boundary | A process of its own, not FFI | A crash cannot take down the window, the app and cached files never load OCCT, LGPL code stays separate |
| Graphics | Direct3D 11 via the `windows` crate | Starts fast, on every Windows PC, with WARP where there is no GPU |
| UI | `egui` with a D3D11 painter | Light and quick to build. Redraws only on demand |
| MCP | `rmcp`, the official Rust SDK, over stdio | Images go back as base64 PNG |
| Installer | Inno Setup, per user, no admin rights | Simple, scriptable |
| Two front-end programs | GUI and console | A Windows GUI program cannot also behave as a console program |

**Rejected:** Electron and .NET (startup), Qt and VTK (size), Vulkan and D3D12 (complexity without gain here), Foxtrot (experimental, covers a small part of STEP).

## 3. Loading

STEP stores exact surfaces, not triangles. Converting them is nearly all of the wait. Drawing is not the bottleneck.

- **Never skip repair.** OCCT's "ShapeFix" adds the 2D edge curves that meshing depends on
- **Light repair first, full repair only for a body that still fails.** Repair is most of the wait. Light means `NotFix` in `DE_ShapeFixParameters` for `FixSelfIntersectionMode`, `FixIntersectingEdgesMode`, `FixNonAdjacentIntersectingEdgesMode`, `FixSelfIntersectingEdgeMode` and `FixIntersectingWiresMode`. No file loses more faces than with full repair
- **One kernel process with a thread for each logical processor.** Each thread gets bodies that share no geometry. Several processes would each read the file again
- **The kernel reads the assembly structure itself,** once. OCCT still reads all geometry
- **A face that collapses in meshing is meshed again with a smaller error**
- **mimalloc in the kernel.** meshoptimizer lost and is not built
- **Large assemblies stream in**

### Load sequence

1. Show the window at once. Meanwhile hash the file and look in the cache
2. **In the cache:** map the file, upload, draw. Never start the kernel
3. **Not in the cache:** start the kernel
   1. Parse, and send the assembly tree as soon as it is known. Then build without repair
   2. Mesh the faces that work and send them as a preview
   3. Light repair body by body: visible ones first, the largest first, hidden ones last. Each finished body replaces its preview
   4. Full repair only for bodies that still have failed faces
   5. Mesh at fine quality and swap it in
   6. Write the cache
4. Meanwhile show "Loading 34 of 91 bodies". Orbit, section and display work on what is there, picking and measuring only on finished bodies. The camera never moves when a body arrives, unless the user has not touched it yet
5. If faces still fail, say "10 faces could not be displayed", in the app and in every CLI and MCP reply about such a file or body. **Never drop geometry silently**

- Mesh each unique body once and draw repeats as instances
- Give body and face IDs only after repair, which can change counts
- Mesh error: 0.5 % of the model's diagonal for coarse, 0.05 % for fine

### STL files (O)

- Pure Rust, never the kernel
- Tell binary from text by file size against triangle count, never by "solid" at the start
- Never trust the triangle count before allocating memory
- Show the raw triangles at once. The app then sorts them and shares corners in the background, which only makes turning faster. CLI and thumbnails skip that
- Look for edges and holes only on request, in the background: under Preferences, `--stl-edges` in the CLI, `stl_edges` over MCP. `inspect` always looks for holes, because "closed" is part of its answer
- Normals come from the triangles, not from the file
- Broken meshes still open. A note names open edges, if they were looked for. Triangles that cannot be read are always reported
- STL has no unit. The app assumes mm, says so and lets the user change it. Under 1 in its largest dimension, it suggests meters or inches, but never converts by itself. CLI and MCP say "file units" until the caller names one
- Accept untidy text: no `endsolid`, comma decimals, a byte order mark, several objects

### Kernel process

- Runs in a Windows Job Object with a memory limit, and dies with its parent
- A crash or a time limit gives a readable error and leaves the window usable
- Every file is untrusted. Validate all sizes and offsets from the kernel and the cache

### No network, with one exception (O)

A hard requirement. All programs work offline, except `skimview-update.exe`:

- **Asking for a new version.** Only after somebody switches on "Automatically check for updates" (off at first, then at each start) or clicks "Check for updates". GitHub sees the IP address, but gets no cookies and no sign-in. The app takes three numbers and a few fixed words from the answer. `tools/network_check.py` proves that no other program has network code, and that this one does not start while the checkbox is off
- **Installing it from inside the app.** The prompt offers "Update", "Later" and "Don't ask again", which switches the checkbox off. Only "Update" downloads: the same kind of installer as before and the list of SHA-256, only from the release of this repository. SkimViewer closes, the installer asks nothing, and SkimViewer opens again with the same files. Never back to an older version. If it fails, the old version stays or comes back, with the reason. While it installs, any of our programs that somebody starts ends at once. A portable copy opens the releases page instead
- **Signed updates,** from 0.1.1 on. Whoever can change a release can also change its SHA-256 list. So the list is signed with a key that only the owner has, never on GitHub. `skimview-update.exe` holds two public keys, the second in case the first is lost, and refuses a list that neither signed for the very version it asked for. ECDSA P-256 with Windows' own functions. The first download, in the browser, is not covered
- **It only understands tags such as `v0.2.0`** on a published release that is no prerelease. If the repository or account is renamed, older versions refuse the new address on purpose, and hear of nothing new

For everything else:

- No telemetry, crash uploads, online help, web fonts or web views
- MCP over stdio only, never HTTP or a socket. Our processes talk over anonymous pipes, not even localhost
- No networking crates: turn off default features that bring them, and `cargo deny` bans them (`deny.toml`)
- A test loads, renders, measures, runs MCP and starts the app, and fails if any of our processes owns a TCP or UDP endpoint
- Files on a network drive are read over the network, because Windows treats them as ordinary files

## 4. Cache

In `%LOCALAPPDATA%\SkimViewer\cache`. The key is the hash of the file's contents, the cache format version, the bytes of the kernel program, which contain the version of OCCT, and the mesh settings. The same sources give the same kernel bytes (`/Brepro`), so an update that leaves the kernel alone keeps the cache.

One flat file per model that can be memory-mapped:

- Header with magic, version and section offsets
- Vertices (32-bit, relative to each body's origin), normals, indices, edge polylines
- Triangle range per face, so that a click gives a face ID
- **Face table (64-bit):** type, radius, axis, origin, normal, area
- **Edge table (64-bit):** type, length, radius, centre, endpoints, and how its two faces meet: convex, concave, tangent or unknown
- Body tree, instance transforms, names, colors, metadata

Beside it:

- A small file with volume, area and center of mass of each unique body, once somebody has asked
- The repaired exact geometry in OCCT's binary format, for freeform measuring without parsing and repairing again

Rules:

- Local disk only: no network copy, no past models kept in memory
- At most 2 GB, oldest removed first. "Clear cache" in Preferences shows the size, because the cache is a second copy of possibly proprietary geometry
- Write to a temporary file, then rename. A corrupt cache is deleted and rebuilt

## 5. User interface

Quiet and minimal, light and dark.

```
+--------------------------------------------------------------+
| File   Preferences   Help                                    |
+-----------+--------------------------------------------------+
| Metadata  |                         [Views] [Section] [Display]
| (collapse)|                                                  |
|           |                  3D view                         |
| Bodies    |                                                  |
| Properties|                                                  |
|           |         [Pointer][^] [Measure] [in|mm]           |
+-----------+--------------------------------------------------+
```

### Menus

An icon at the end of the bar hides the sidebar.

| File | |
|---|---|
| Open… `Ctrl+O`, Open recent | One or more files, also by drag and drop. "Clear this list" ends the recent ones |
| Previous tab `Ctrl+←`, Next tab `Ctrl+→`, Close tab `Ctrl+W`. In library mode: Previous file, Next file | For keys that nobody would discover. With Ctrl, so that no file changes by accident |
| Reload `F5` | A note offers it when the file on disk has changed. Camera, section and the unit of an STL stay |
| Export: STL…, this body as STL…, PNG… | One submenu |
| Copy picture `Ctrl+Shift+C` | For mails and chats. Works at any time, also in a field or behind a dialog |
| Show in Explorer, Exit | |

| Preferences | Only what stays the same from file to file |
|---|---|
| Files: Tabs or Library | Tabs |
| Theme: System, Light, Dark | |
| Mouse buttons, scroll direction | |
| Changing the view: Glide or Snap | Glide: 0.35 s, for the cube, Shift + arrows, Home, Fit and "Look straight at the cut" |
| Frames a second, at most: 60 | From 10 to 240 |
| Show them in the view | Off. Those of the last movement, because nothing is drawn while nothing changes |
| Copy picture: Only the model, or With the background | A PNG as large as the 3D view. Only the model: transparent behind it. With the background: also color and floor grid |
| Find edges and holes in STL files | Off. Here and not in Display, because it is about speed |
| Pictures of models in Explorer; `skimview` in every terminal; default program for `.step`, `.stp`, `.stl` | The installer's switches, see section 10 |
| Automatically check for updates; Check for updates | See section 3 |
| Cache: size, clear | |

Preferences repeats nothing from Display. "Always start like this" and "Start with the defaults" are at the end of Display, below what they refer to.

| Help | |
|---|---|
| Mouse and keyboard `F1` | The README's list. A test compares the two |
| Connect an AI assistant… | One sentence to copy: "Set up SkimViewer for me, following github.com/dukesmith0/skimviewer-ai" |
| Check for updates | Works with the switch off too, and says if there is nothing newer or GitHub does not answer |
| Licenses | **Required:** OCCT is LGPL, so people must find the notices |
| About SkimViewer | Logo, version, and the project's address as text to copy, because the app never goes online |

**Left out on purpose:** Save, Undo and Edit (a viewer never changes the file), Print (Copy picture and Export PNG do it).

### The window (O)

**Tabs:** one for every file, below the menu, as in a PDF reader.
- Several files at once open in the window that is there: from the Open window, drag and drop, Explorer, or `skimview open a.step b.stl`. The app started without a file opens another window, to compare two models
- Drag a tab to move it. Its X, the middle mouse button, `Ctrl+W` or Esc closes it. After the last one, Esc closes the window
- Each tab keeps its camera, section, selection, hidden bodies and measurement
- A file that is already open is shown, not opened twice

**Library mode:** a preference for going through a folder. One file at a time, no tabs.
- `Ctrl+← →` goes through the folder in Explorer's order and stops at its ends
- Every file from Explorer gets a window of its own. Of several files at once only the first opens, and a note says so
- Changing to it with several tabs open asks first, then keeps the one that is shown
- It counts at once in that window, and elsewhere from the next start on

**Left sidebar, collapsible:** file, metadata and body tree scroll together. The selection is below them, always in view, up to 45 % of the window. Facts are tables with every other row shaded.
- Tree: show, hide, isolate, select, expand all, collapse all. A double-click zooms in
- With more than 10 bodies, a search field above the tree leaves only the names with that text, whatever the letter case, and what is above and below them. Groups are open meanwhile, and folded as before once the field is empty. Esc empties it before it does anything else
- Long names and values scroll sideways in their place, with Shift + wheel or the bar below. What is cut off with "…" shows in full under the mouse
- A click on a row selects its value, `Ctrl+C` copies it, dragging selects a part
- File: name, size, STEP version (AP203, AP214, AP242), schema, author, organisation, source system, date, native units. If stated: security classification, approval, revision, design date, modeling accuracy. Security and approval also for single parts
- Part: names, IDs, descriptions, colors, layers, materials, custom properties
- Selection: area, length, radius
- STL: triangle count, size, envelope, and whether it is watertight, once its holes were looked for

**Bottom bar:** pointer with a menu (Select, drag to rotate; Pan, Shift + drag; Zoom to box), Measure, and an in/mm switch that updates every number at once.
- All tools are line icons in one style and the text's color: a pointer, a hand, a dashed box, a ruler. The button shows the active tool, and name and key appear under the mouse. Views, Section and Display match: a cube, a cube with a cut, an eye

**Keys:** the README and Help have the list. Buttons, menus and visible rows of the tree can be reached with Tab, with a thick accent line for the focus. The window remembers its size and place. Settings, recent files and place are saved 2 s after the last change, when the window loses the focus, and when it closes. (From the owner's reference, [Papa's Best STL Viewer](https://papas-best.com/stlviewer_en).)

**Views:** Home (`4`), Fit (`F`), a clickable cube with faces, edges and corners, "Keep cube". Shift + arrows go to the cube's next view: from the front, right shows the edge between front and right, and up from there the corner with the top.

**Display** (`Shift+T`): Solid or Transparent; Standard, Part colors or Realistic; edges; floor grid, on by default; up axis Y or Z; units.

Views, Section and Display open a box in the same place below the three buttons. The Section button only opens and closes its box: "Section view" inside turns the cut on and off, so the box can close while the cut stays. After copying a picture, a note at the bottom right says so for 1.5 seconds.

### Icons and themes (O)

**Icons** are in `assets/skimviewer-icons`. Read its README.md first.

- `windows/skimviewer.ico` is in both programs, and used for window, taskbar, shortcuts, installer and uninstaller
- `step-file.ico` is the DefaultIcon of the ProgID for .step and .stp, `stl-file.ico` for .stl. Refresh Explorer's icon cache after install and uninstall
- The Inno Setup script uses the `installer/` images
- The small sizes are drawn separately on purpose

**Themes** are independent of the logo. Its blues and greys are never UI colors. It appears only as the app icon and in the About box. The colors are defined once, as named tokens:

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
- Follow Windows' light or dark setting by default, live. The title bar too
- Themes never change the model's colors. Parts without a color are `#9A9FA4`, a neutral grey that shows on both viewports. The owner has not looked at it yet
- X, Y and Z axes stay red, green and blue, tuned for both themes
- CLI and MCP images always use the light viewport unless `--background` says otherwise, so that results repeat
- Text needs at least 4.5:1 contrast

## 6. Measuring

STEP is measured on exact geometry, never on triangles.

- Nothing selected: the overall envelope
- One item: edge length; circle radius **and** diameter; cylinder radius, diameter and axis; face area
- Two items: minimum distance, angle, axis-to-axis distance, parallel-plane distance
- Points: vertices, edge midpoints, circle centres, any point on an edge or face
- Snap priority: vertex, centre, edge, face

Plane, cylinder, cone, sphere, torus, line and circle are calculated in Rust from the cached tables. Freeform and difficult trimmed cases go to the kernel, with a brief busy state. Respect trimmed boundaries: the distance between two faces is not the one between their infinite surfaces.

An STL has no faces and no radii, and nothing is fitted to its triangles (O). Its size, its area, and distances between its points and edges can be measured.

Store everything in mm at 64-bit. Convert only for display.

## 7. Section view

Store the plane as a **normal and an offset**. X, Y and Z are shortcuts that set the normal.

- Drag the arrow to move along the normal, two rings to rotate around the dot in their middle. The dot stays until the plane is moved
- Arrow and rings are solid, shaded things. Each kind can be switched off, and the mouse pointer says whether it moves or turns (O)
- Type exact offset and angles. Flip and Reset
- Click a planar face to align to it, a cylinder to cut through its axis

Clip in the shader. Fill the cut per body with the stencil buffer, in the body's color, with hatching. The hidden half shows as a faint ghost, which can be switched off.

The exact lines and faces of the cut come from the kernel after the drag stops, and can be selected and measured like the model's own.

## 8. CLI

```
skimview render FILE -o out.png [--view iso|front|back|left|right|top|bottom|four]
                                [--camera AZ,EL] [--fit ID,...] [--zoom N] [--size 512x512]
                                [--section NX,NY,NZ,OFFSET] [--style solid|transparent]
                                [--hide ID,...] [--isolate ID,...] [--highlight ID,...]
                                [--labels bodies|faces|none] [--envelope]
skimview inspect FILE [--expand GROUP] [--density KG/M3]
skimview find    FILE [--body ID] [--type cylinder] [--radius R] [--feature hole]
                      [--next-to FACE [--edge convex|concave|tangent]]
skimview measure FILE ID [ID]
skimview section FILE NX,NY,NZ,OFFSET [--body ID]         # outlines, area and size of the cut, per body
skimview check   FILE [ID] [ID] --value diameter [--min N] [--max N] [--density KG/M3]
skimview diff    OLD NEW
skimview export  FILE -o out.stl [--body ID] [--quality coarse|fine]
skimview open    FILE...                                 # in the app's window, each in a tab, and returns at once
skimview mcp
```

- Every command that lists things takes `--limit N` and `--from N`. `find` and `inspect --expand` also take `--fields NAME,...`
- `--view four` shows iso, front, top and right in one image. `--camera` also takes the six numbers from an earlier reply, and repeats that picture
- `--json` on every command, with a versioned schema. Always with units
- Data goes to stdout, messages to stderr. Exit codes: 0 done, 1 could not be done, 2 wrong usage. For `check`, 0 is only a pass, 3 a fail, 4 not verified
- The same input gives the same image on the same machine
- IDs look like `b3` and `b3.f17`, are stable for a file and version, and match across app, CLI and MCP
- Renders wait for the complete model and report failed faces

## 9. MCP server

`skimview mcp` over stdio. It stays running with the graphics device and the current model in memory. Another model is loaded from the disk cache.

| Tool | Returns |
|---|---|
| `inspect` | A summary: counts by type, key sizes, volume, area, center of mass, face IDs. One group in full on request |
| `find` | Faces and features by body, type, radius or feature name, or the neighbors of a face |
| `measure` | The value, its unit and how exact it is. For one item also where it is, for a face the thickness behind it, and for a distance of 0 whether that can be an overlap |
| `section` | What a plane cuts: bodies, outline lengths, areas, sizes |
| `check` | Pass, fail or not verified, against a limit |
| `render` | PNG + JSON: camera settings that repeat the picture, visible IDs, failed faces |
| `diff` | What changed between two files |

- `labels: "faces"` draws IDs on the image, so the AI can see `b3.f17` and then measure it. This loop is the main value of the server
- Images are 512 px on a plain background, to limit tokens. At most 2048 px
- Errors say what to do next: "No body b9. This file has b1 to b6."
- Never more than these seven tools
- Reads only from folders allowed at the start. No tool writes a file, so `export` and `open` are not tools
- The server tells the AI to run `check` or `measure` on the current file hash before it says that a part is correct, and again when the hash has changed
- Text inside a file is untrusted. Return it as data fields, never mixed into instructions

### Analysis, the same in CLI and MCP

A command and its tool call the same function (`desk.rs` and `request.rs` in `crates/cli/src`) and return the same JSON. `skimview-core` calculates. The front ends read the request and pass on the answer.

**Every reply:**

- Has the file hash, the units, the face IDs it is about, and the number of failed faces if there are any
- Gives the answer, not raw geometry to work it out from
- Is brief, with a token limit. Lists say how many items were left out and how to get them
- Marks each value as measured, inferred or not available. "This is a drilled hole" is inferred. Material, tolerances, threads and revision are "not available" unless the file states them
- Says "cannot be determined", with the reason, instead of guessing
- Marks each measured value:

| Mark | Means | In the app |
|---|---|---|
| exact | From the exact geometry. Lengths right to 1e-6 mm, volumes and areas to 1e-5 of their size | nothing |
| sampled | Worked out numerically, or from triangles | "about" |
| fitted | A spline recognized as a plane, cylinder and so on, with the largest deviation | "recognized" |

**`inspect`** stays under 2 KB for every file, also with 10,000 bodies or very long names. It counts bodies, faces by type and features by name, and gives the envelope, the key sizes and a few face IDs for each group. The parts with the largest boxes have the volume of one copy as it is placed, or the reason why there is none, and `volume_basis` only if it is not the basis of the whole file.
- `--expand` lists one group. `--expand metadata` gives everything the file says in words (O): header, approvals, security, revisions, dates, people, documents, saved views, the CAD program's own volume and area, part IDs, materials, layers, custom properties, notes. Each row once, with what it is about. Empty entries and dates in the year 0 are left out. Dimensions, tolerances and datums are only counted. Texts in the answers are cut after 200 letters. In `--expand metadata` and `--expand file` a value is cut after 2,000, and the list of metadata ends before the entry with which it would have more than 20,000 letters
- **Notes are shown word for word and never interpreted** (O). A note is a property that the file calls "semantic text", the standard name, or a `TEXT_LITERAL` of older files. Properties of a face with another name are not notes, and neither are the checksums ("validation property"), which repeat the same texts. The summary counts the notes, and without a material it says that a note may name one

**Volume, surface area and center of mass** are part of `inspect`, for the file and each body.

- Worked out once for each unique body and cached. The placement is applied afterward
- Mass only with a density from the caller or from the file, and the reply says which. Never guess a material
- A body with failed faces, or one that is not closed, has no volume. The reply says why
- The app uses the same code. It works them out when a body is first selected. The mass is in kg also when lengths are in inches, and without a density there is no line for it
- STL: only if the mesh is closed and its triangles face the same way, marked as approximate. Otherwise only the area
- **Nobody repairs a mesh or guesses its inside** (O). Scans often miss faces, and what is inside is then not defined. The answer is "not available", with the reason, for the volume and the area of a cut. The volume of an STL may be wrong in some cases, such as overlapping pieces (O)

**`render`** has a full camera: standard views, any angle, zoom, and `fit`, which fills the picture with one body or face. Transparent, hide, isolate and highlight work as in the app.

**`find`** can start from a face and return its neighbors, each with the shared edge and how they meet: convex, concave, tangent or unknown.

**Features** are for STEP only. Rules on faces and edges name them, never a guess from the picture:

| Name | Rule |
|---|---|
| Hole | Cylinder faces around one axis with the material outside, all the way round. Through or blind, by what closes the ends. If something stands on the axis there and is at least half as high as the hole is deep, it is a groove around a boss, and "unknown" |
| Fillet | A round face that is tangent to the faces on both long sides |
| Chamfer | A narrow flat or cone face between two faces, at a convex edge with each, where these two would otherwise meet |
| Pocket | A floor whose whole outline rises into walls at concave edges, or at fillets. The outline gives the depth, not an island |
| Unknown | No rule fits, or more than one does |

Each has its face IDs, its sizes and the reason, such as "cylinder, material outside, full turn, both ends open". Equal ones are one entry with all places if there are up to eight, else with three, and `more_at` says how many it leaves out. The name is "inferred", the sizes are marked as in `measure`.

**`section`** gives for every body the outlines (how many, how long together), and the area, size and place of the cut. Lines and circles are exact, anything else is sampled.

**`diff`** compares by geometry, not by IDs, which change. It counts bodies that are the same, changed, added, removed, moved or renamed. For each change it gives the values before and after, the features that came or went, with their places, and the holes and pockets that moved: from where to where, and how far. `other_changed_faces` has the changed faces of none of these, such as those of a boss: moved, changed, removed or added, and where, with their IDs in the same order as their places. It is "none" if there are none, and is missing if a face failed or is made of triangles, because then nobody can say that. `faces_only_outline_changed` counts faces on a surface that was there before, such as the one around a moved hole. Two exports of the same part have no difference (O). An STL file is compared as a surface, because other mesh settings give it other triangles.

**Thickness** in `measure` goes from up to 50 places of a face through the material, square to the face, and gives the least and the most. It comes from the triangles, so it is sampled. A thinner place in between can be missed, and the reply says how many places were looked at.

**Where an item is** in `measure`: for a face the same fields as in `find`, to a thousandth. They come from the endless surface, so a flat face that moves within its own plane can keep its `point`. For a freeform face it is the middle of the box around its triangles, sampled. For an edge its ends, or center and axis of a circle. For a body the center of mass, or without a volume the middle of its box. So two versions with a moved face do not give the same answer.

**A distance of 0** in `measure` has the field `overlap`. For two bodies, or parts of two bodies, it is "touching or overlapping, not known which", or "none, they only touch" if their exact boxes lie beside each other. For a point and a body it is "on the surface or inside, not known which". Faces and edges of one body only meet, so there it is left out.

**`check`** gives the result with the measured value, how exact it is, the limit, the face IDs and the file hash. It is `not verified`, with the reason, and never passes if

- a face that matters failed to load: the face itself, or any face of the body or file that is checked
- the value depends on where a part is, and the file gives no place for some part
- the value cannot be measured, or its error could reach across the limit

**STL** results are marked "mesh-based". Units are "not stated in the file", and a limit in mm gives `not verified` until the caller names the unit (`--units mm`). Whatever needs STEP data returns "unsupported" with the reason.

## 10. Windows integration

### What people download

| File | For |
|---|---|
| `SkimViewer-setup.exe` | Most people. No admin rights |
| `SkimViewer.msi` | Whoever needs an MSI, such as companies with many PCs (O) |
| `SkimViewer-portable.zip` | PCs where nothing may be installed |

### The installer

One page with choices, a progress bar, the end. The README lists the options and their presets. Everything is copied, because the app cannot fetch a missing part later. An option only decides what is registered with Windows. Installing with nothing changed gives a working viewer (O).

- **File types** are ticked if nobody has chosen a program for that type, otherwise not ticked and with the current program's name
- **The last page** offers "Start SkimViewer" (on), and "Choose SkimViewer for .stl in Windows Settings" if a ticked type needs it
- **Not asked:** the license, because MIT needs no agreement, and the folder, `%LOCALAPPDATA%\Programs\SkimViewer`. `/DIR="D:\Tools\SkimViewer"` changes it. The start menu always gets an entry
- **Default program:** ProgIDs and Registered Applications capabilities. Where a program was chosen, Windows lets only the user change it: open `ms-settings:defaultapps?registeredAppUser=SkimViewer` and say what to click. Never get around that
- **The command:** only the user's own PATH, and the uninstaller removes it
- **One piece of code registers and unregisters,** in `skimviewer.exe`, for installer, uninstaller, portable version and Preferences. Inno Setup only copies files and asks
- **Update:** from inside the app (section 3), or the newer installer over the old version. That one first asks to close SkimViewer and connected assistants, and shows what is switched on now
- **Uninstall:** asks whether to delete the cache and the settings too. Preset: no
- **`.exe` and `.msi`** install the same files into the same place with the same choices, and each stops if SkimViewer came from the other. So there are never two entries, or one that removes the other's files. One preset differs: at first the `.msi` ticks no file type, because it only sees the registry and would have taken `.step` from SolidWorks on the owner's PC
- **For many PCs:** the README has the commands. What is not named is off. Without a list, the presets count
- **Portable:** the same switches under Preferences. They only show what points to this very folder. After it was moved they are off, and one click registers the new place
- **Licenses:** OCCT is LGPL-2.1, as separate DLLs beside the kernel program. `THIRD_PARTY_NOTICES.txt` has every license and says where the source is

### How a version is made (O)

**`main` is the latest working code, the tags record what shipped.** A release branch, such as `release/0.1`, starts at its tag, and only to patch an old version.

0. Look for newer versions of OCCT, mimalloc and the build tools, which Dependabot does not watch. `justfile` says how to make a new `tools/conda.lock`, and `tools/build-kernel.ps1` has OCCT's version and SHA-256. A newer OCCT needs all checks before a merge, and `benchmarks/same.py` against the old kernel
1. A feature branch is one change that works on its own, and lives for days. A pull request brings it to `main` once GitHub has built and tested it, and the branch is deleted
2. A tag such as `v0.1.1` on `main` builds the installers from nothing but the sources: no cache, nothing from the Python index, every tool with a fixed version. Other jobs, which cannot change them, test them: all files of NIST, the plugins of `skimviewer-ai`, installing, updating from the published version, removing
3. The result is a draft with GitHub's proof of where it was built (`gh attestation verify FILE --repo dukesmith0/skimviewer`). Its notes are written for people, and the owner reads them first
4. The owner publishes it with `just publish 0.1.1 KEY`. That checks that the draft comes from the commit that the tag has on the owner's PC, signs it, and checks the signature as the program will. Nothing else publishes. A published release cannot be changed
5. The follow-up pull request: the job `install` in `build.yml` gets the new version and its two SHA-256, so that it updates from what people have. `Cargo.toml` gets the next version. `docs/HANDOFF.md` says what is next

### Explorer thumbnails

For `.stl`, `.step` and `.stp` (O). Reference: [Papa's Best STL Thumbnails](https://papas-best.com/stlthumbnails_en), which covers STL only.

- Off unless ticked in the installer. Then ours count before another program's, and unticking brings those back. Per user, no admin rights, removed cleanly
- A small Rust DLL (`IThumbnailProvider`, started from a stream) that Windows runs in its helper process, never inside Explorer
- It never loads OCCT. STL is read in the DLL. STEP comes from the cache, or from the kernel process at coarse quality with tighter limits
- A file that is too large, too slow or damaged gets its normal icon, never a broken picture or a hang
- The app's Home view and colors, on a transparent background with a correct alpha channel (a wrong one shows as black)
- Looking at a folder never fills the model cache
- Speed before quality (O): a thumbnail only shows roughly what the part is

## 11. What may come

Nothing here is started before the owner says so. The order is not fixed (O).

- **Damaged files** (O): feed damaged STEP files to the kernel by the million, take away its rights to files and network, and check by changing the code whether the tests notice. In a first look, 45 of 700, 88 of 500, 35 of 500 and 60 of 377 damaged variants of small files crashed the kernel, which the app survived and reported
- **Signing and winget** (O): Windows warns everybody who installs. SignPath Foundation signs open source programs for free, and its certificate names SignPath as the publisher. The owner has to apply
- **Measure again** (O), because the published timings most likely come from a slow power mode ("How it is measured" in `BENCHMARKS.md`). First `viewers.py` and `bench.py` ask Windows for the mode (`PowerGetEffectiveOverlayScheme` in `powrprof.dll`) and write it into the result, in 10 to 20 lines. Then `viewers.py` with its five files, with nobody at the PC, `just bench`, `stl_time.py`, `answers.py` and the timings inside the app
- **The MCP server moves to `skimviewer-ai`** (O). Installing SkimViewer then gives the viewer, with the CLI as an option, and everything for AI comes from the other repository
  - **How (O):** a thin connector there holds the protocol, the tools' texts and the instructions. The engine, the open model and the folder guard stay in `skimview`, behind a neutral mode such as `skimview serve --allow FOLDER`, which speaks lines of JSON and says nothing about AI. The descriptions of the fields come from `request.rs`, so that they cannot drift apart
  - **Cost,** measured with a relay in PowerShell: the start takes 229 ms instead of 10, each question 0.5 to 1 ms more, and the answers are equal
  - **Not chosen:** a program of its own, because it is a second download of about 6 MB that has to match the installed kernel, or every model is converted and kept twice. Starting `skimview` for each question, because that takes 13 to 23 ms instead of 0.6 to 3, a picture 101 ms instead of 4.6, and every command would need the folder guard
  - **Still open:** a PowerShell script, which some companies forbid, or a small program, which needs builds and releases
  - `skimview mcp` stays until no plugin uses it any more
- **More speed:** draw the first picture of a small STL without the graphics driver, and change over when it is ready. Take the area of single faces from the exact calculation for bodies, which would cost up to 4 s once for each file
- **Linux and macOS.** Tied to Windows are: all drawing (Direct3D 11), parts of the window, how the kernel process is started and limited, the pipe between two starts, thumbnails, file types and the installer
- **`.obj` and `.3mf` files** (O). They fit the goal of viewing 3D object files
- **PMI** (O): tolerances and datums, first in CLI and MCP, then in the app, with notes. For fits of two parts, stack-ups, what applies to one feature, and to understand a part without its drawing (O). **Only tried so far, on 2026-12-29** (reports, scripts and files: `benchmarks/results/pmi`):
  - **Way:** read the PMI from the text of the file in Rust, and let the kernel say which face an entity is. In the 16 NIST files that have PMI as data it finds all 215 sizes and 362 tolerances, and in NIST's box assembly, from another exporter, all 34 and 11. In the 16, OCCT's entities lose 2 and 5, XCAF (`STEPCAFControl_Reader`, which Ottogeo uses) 19 and 34, both without a word. Estimated at 500 to 650 lines of Rust and 30 of C++. In Python, 88 ms on top of 375 for 6 MB. It would be a second reader for STEP, so the owner decides first (section 2)
  - **Order:** one feature, the whole part, a fit, a stack-up. SkimViewer works out fits and adds up chains, but the caller names the faces, the screw and the chain, because no file says what touches what
  - **Holes are grouped by tolerance too,** and each group has its own places. By size alone, FTC 07 has one group of 8 where the drawing has two of 4
  - **An answer says** how many of the file's tolerances were read, how many have no face, and "not known" for a size without a tolerance or a class without a table (ISO 286). Also if tolerances are only drawn: AP203 has their kind, but no value. Without any, it never says that none are required
  - **Files are wrong, from both exporters.** FTC 09 gives its geometric tolerances in mm where the drawing says inches, which turns "can collide" into "fits". The box gives 144.4 mm as 144.4 inch. So every value is compared with its faces, and keeps a unit of its own, also apart from its tolerance. More than one unit of length is only a hint. A wrong unit on a value without a face stays unnoticed
  - **Threads can be missing from the data:** the box draws M4x0.7 and stores a diameter of 3.3 mm
  - **A chain with a link without a tolerance is incomplete,** also if the tolerance is a profile or a position. Leaving that out gave 5.85 to 6.15 instead of 5.35 to 6.65 mm
  - **Not known:** how many real files have PMI that can be read. None of the six in `benchmarks/speed` has any, and all evidence is from NIST

**Change metadata** in app, CLI and MCP. It can never change the shape:

- **Exchange only the words.** Every other byte stays. Accents are written as STEP wants them (`\X\E1`, `\X2\...\X0\`), and an apostrophe is doubled
- **Safe:** write a new file beside the old one, read it back, compare, then swap both in one go. Refuse if the file has changed meanwhile, is read-only or has a digital signature. The cache is kept under the new hash
- **What:** name, description, author and organization of the file; name, ID, description, material and existing properties of a part; the line of text at the start of an STL. Never the units, which would change the size
- **Where:** "Edit metadata" under Preferences, off at first. `skimview edit FILE --set author="Jane Doe" --set b3.material="Steel" [-o COPY] [--dry-run]`
- **For the owner to decide,** with a suggestion each: an eighth MCP tool `edit`, only after `skimview mcp --allow-edit`. Change the file itself, a copy on request. New properties later, because they add entries

**Choose the accent color** by hex, RGB or a picker, in the row of System, Light and Dark:

- It has to be readable in both themes: 4.5:1 for text, 3:1 for lines. No single color does that on black and white, so it is made lighter or darker by as much as it takes, and the picker says so
- Gray, or the color of the part, gets a warning. Pictures of CLI and MCP, thumbnails and the orange of "Contrast" stay as they are

## 12. Testing

- **Known answers first:** for measuring, section maths, STL parsing, cache, CLI and MCP output, write the failing test first, with dimensions worked out by hand or set in the generated model
- **Pictures:** first assert what can be tested (body colors present, silhouette bounds, cut face filled, image not blank). It becomes the reference once the owner has accepted it
- **Speed:** each budget is a test. Record the baseline before optimising

Four tiers: fast, visual, safety and heavy. `CLAUDE.md` has the commands and limits.

- Fast tests use the small generated models and saved cache files. Except for one smoke test they never start the kernel. The tier fails when it is over its own limits, and a test that is too slow moves to a slower tier
- Heavy runs take a lock. The runner marks a result "noisy" if anything else was compiling or testing. Noisy runs can find failures, but cannot settle a speed question

### Benchmark models

In `benchmarks/`. The owner supplied them.

**`speed/`:** real files from `tpaviot/pythonocc-demos` at commit `0bbdf10`. Not in git, because no license file was found.

| Model | Why |
|---|---|
| `face_recognition_sample_part.stp`, 0.04 MB | Tiny part: fixed start-up cost. 23 faces |
| `as1-oc-214.stp`, 0.4 MB | Instancing. 18 bodies, 5 unique |
| `11752.stp`, 1.5 MB | Typical dense part. 1 body, 1,018 faces |
| `Ventilator.stp`, 2.2 MB | 219 of 305 faces are freeform |
| `KR600_R2830-4.stp`, 12 MB | Large bodies. 60 bodies, 4,123 faces |
| `RC_Buggy_2_front_suspension.stp`, 14.6 MB | Real assembly. 211 bodies, 91 unique, 5,744 faces |

**`generated/`:** exact answers in `expected.json`, made by `generate.py`. In git are the script, `expected.json` and the 22 small models, not the three large ones.

| Model | Tests |
|---|---|
| `block`, `cylinder`, `cone`, `sphere`, `torus` | Measuring, envelope, area |
| `trimmed_distance` | The planes are 4 mm apart, the real faces 5 mm |
| `nested_boxes` | Section fill leaves voids empty: 1100, 700 and 400 mm² at the centre |
| `spline_cylinder` | Recognize a 5 mm radius with no true cylinder in the file |
| `inch_block`, `far_from_origin`, `tiny` | Units and precision |
| `nested_assembly_colors` | Tree, names, colors, and a sub-assembly placed twice, once rotated |
| `features` | A through, a blind and a stepped hole, a fillet, a chamfer, a pocket, a boss that must not become a hole, and a shape that must stay "unknown" |
| `halves` | A drilled hole in two halves and a pocket that is round everywhere, as CAD programs export them |
| `dimple` and `dome`, `twist_left` and `twist_right` | Two versions whose faces have the same areas and the same ends of their edges |
| `grooves` | Round grooves that must not become holes, a blind hole with pins around its middle, a pocket with islands, one cut into a step, and a stepped hole with rounded edges |
| `floors` | Blind holes with a mark, a ring or a groove in the floor, which stay holes, and grooves around a boss with a step, a long chamfer or half the depth |
| `plate_5000_holes`, 21 MB | 5,006 faces on one body. Defeats OCCT. Only in the background, with the memory limit on |
| `screws_10000`, 6 MB | One part placed 10,000 times |
| `bodies_1000_unique`, 24 MB | 1,000 different bodies: streaming |

**`correctness/`:** NIST's test parts, exported from commercial CAD, not in git. Search recursively and skip what is not STEP. NIST gives no expected values, so face counts and envelopes were recorded from the first reviewed run (`reviewed.json`), and a later change fails. Also: loads without error, no more failed faces than with full repair, metadata and colors present. Tolerances are ignored for now.

**`stl/`:** real STL files, not in git. Licenses are in its `SOURCES.md`. Its `expected.json` has each file's format, triangle count, envelope, connected pieces, open edges, edges shared by more than two triangles, and triangles without area. Vertices are the same point only if their coordinates match exactly.

| Model | Why |
|---|---|
| `3dbenchy`, `nasa_cubesat_bottom` | Binary files whose header starts with "solid" |
| `prusa_einsy_base_ascii` | Text, 9,142 triangles |
| `prusa_motor_holder`, `voron_filter_housing` | The two spare bytes after each triangle are used, sometimes for color |
| `nasa_nebula_messy`, `nasa_vesta`, `nasa_sls`, `nasa_rover_*` | Holes, several pieces, edges shared by more than two triangles |
| `ur3_shoulder_metres` | Modelled in meters, so it looks 0.1 mm large. 688 triangles have no area |
| `nasa_moon_tycho`, 47.5 MB | 950,000 triangles: speed |
| `voron_empty_file` | 0 bytes: must give a clear error |

### What the tests cover

- CLI and MCP return the same JSON for the same request, for every tool
- `inspect` keeps its limit for every small model, and for one made in memory with 10,000 bodies and names of 1,000 letters. What it leaves out adds up to the total
- Neighbors: a block has only convex edges, a pocket floor only concave ones, a fillet tangent ones
- `check` never passes with a failed face in the body, a value that is only fitted and close to the limit, or an STL without a unit
- Features on the speed and correctness files, with counts that were reviewed once
- Damaged, empty, truncated and huge files give an error, never a crash. The app survives a kernel that is killed while loading
- Spaces and non-English characters in paths, network drives, high-DPI, mixed-DPI monitors, integrated graphics and WARP

**Is a tool worth having?** It stays only if an AI answers more accurately with it than with one 512 px image, or as accurately with fewer tokens.

## 13. Smaller decisions

What is not said above.

### Files and loading

| Decision | Why |
|---|---|
| Windows 10 22H2, 64-bit, is the oldest (O) | Assumed. Tested only on Windows 11 so far |
| Per-instance transforms are kept | So that an exploded view can be added (O) |
| Parts that the file hides stay hidden, and the CLI says so | It is what the author saw. `--isolate` shows them |
| What is on a hidden and on a visible layer shows | OCCT's viewer does the same, and a part that is hidden by mistake is worse than one that shows |
| Parts stored in other files are not opened, only counted and reported | A stranger's file should not make us open other files |
| Files with ready-made triangles are shown as they are | They have no exact geometry. Their sizes are "sampled", with the note "mesh-based" in `check` |
| The kernel may use half of the PC's memory, and be silent for 5 minutes | One hard body can take minutes |
| Out of memory, the kernel stops at once instead of cleaning up | Cleaning up can need memory |
| A model whose exact shapes are missing from the cache is read again | It could be shown, but not measured |
| Cache files (`.skim`) can be opened directly | So the fast tests never start the kernel |
| STL files are not cached | Reading one takes little of the time, and a cache file would be larger than the STL (84 instead of 50 bytes for each triangle) |
| An STL that needs more memory than there is gives an error | Rust would end the program |
| OCCT is built from its source, only the part that the kernel uses | conda-forge's package needs FreeImage 3.18.0, with known holes that nobody closes ([Debian's list](https://security-tracker.debian.org/tracker/source-package/freeimage)), and 23 more DLLs that reading STEP does not need. Same results on 56 files, down to the sign of four zeros |
| App, `skimview`, updater and thumbnails have Control Flow Guard, the kernel does not. Nothing has the shadow stack (CET). `tools/dist_check.py` looks | Both make it harder for a damaged file to take over a program, and both slow the kernel down. It is a process of its own, and loses its rights later (section 11). Elsewhere the first costs nothing, the second a little |
| mimalloc 3.7.3 from conda-forge, with its unsigned `mimalloc-redirect.dll` | The file is the same as in Microsoft's repository (git blob `9c74cb347298`), and Defender finds nothing. Without it, mimalloc cannot replace Windows' memory management |

### App and pictures

| Decision | Why |
|---|---|
| One file is read at a time: the one on the screen, then the others, as long as the tabs together have less than 256 MB of geometry | The next file is ready, and 100 large files do not fill the memory |
| Tabs in the background keep up to 512 MB of geometry. Beyond that, those not looked at for longest are read again on return. Their place on the graphics card is given back at once | A file from the cache is there at once. Camera, section and hidden bodies stay anyway |
| A second start hands its files to the open window through a named pipe | No network, and only the same person on this computer can use it |
| It ends only when that window has opened them. While the window is busy it waits, without a limit, and if the window closes it opens one itself | A file is never lost |
| Only parallel projection | Straight views and sizes can be compared. Common in CAD |
| A size box shows only sizes that can be seen in the view | From the front, the depth has no length |
| Labels that do not fit are left out and counted | An AI would read the wrong one |
| Esc first leaves a tool, then closes the tab | The keys were given, not the details |
| Dragging turns the model around the point under the mouse. In a gap, around a point as deep as the nearest part, up to a quarter of the view away. Elsewhere around the middle | Turning around the middle from a gap felt wrong (O) |
| What has been loaded is shown without waiting for the frame limit | The limit is there because a mouse can ask a thousand times a second |
| What a click would take lights up: tinted faces, thick edges, a ring around a point while measuring. On an STL only the ring. Where finding it takes 10 ms or more, it waits until the mouse rests | The owner measured faces instead of edges by accident. An STL is one body, which would always be lit |
| While zooming, nothing lights up | Asking the graphics card what is under the mouse waits for the last picture |
| A second click on a selected face or edge selects its body (O), a third the face again | Otherwise one could not get back to the face |
| `Ctrl+C` never copies the picture | One key, one meaning |
| A copied picture shows neither the selection nor what is under the mouse (O). An exported one shows the selection | "Just copies the part image, nothing else" |
| "Collapse all" keeps a single assembly at the top open | Only its name would be left |
| Views, Display and the section's window are never open together. The last comes back when the menu closes | One covered the other |
| From straight above or below, Shift + left and right turn the picture by a quarter | There is no other view beside it |
| In the app, a selected face or body is only tinted, a little darker than what is under the mouse (O) | For people who cannot tell the colors apart, the tree and the table say what is selected |
| In pictures of CLI and MCP, what is highlighted gets thicker lines around it, at most 500 | Whoever gets only the picture must not depend on color. The graphics card looks for each line |
| Whether the file has changed is looked up when the window gets the focus or the mouse comes in, on another thread | Whoever saved elsewhere has to come back first. Nothing runs while idle, and a slow network drive stops nothing |
| Everything is saved soon after a change, not only at the end. Of what another window has saved, only what was changed here is replaced | Windows can shut down without the app hearing of it (winit 0.30) |
| Reference pictures of the tests keep a white background | They were compared with other programs' pictures |
| Ctrl+Plus, Ctrl+Minus and Ctrl+0 change the size of text and buttons. It is not remembered | egui brings it along, and it helps whoever finds 13 point text too small |
| No support for screen readers (O) | It would take another library (`accesskit_winit`). Names and roles are there already |
| Images are 512 px by default in the CLI too, up to 8192 | The same request gives the same answer as over MCP. A person may want a large picture |

### Measuring

| Decision | Why |
|---|---|
| The size of one measured item is also written on the model: an edge's length, both sides of a rectangular face, Ø of a round one, R of an arc. The lines keep their place on the model and do not turn with the camera (O) | Cones, rings and other outlines have no size that one line could show |
| A face is a rectangle if straight edges go all the way around it. Holes do not matter, round corners do | The numbers would be wrong by the corners |
| Two halves of a hole count as one, and get Ø | Many programs write a hole as two half cylinders |
| Shift+click takes any point on a face, shown as "about" | A point on a triangle is not exact |
| Only the smallest distance between trimmed shapes comes from the kernel | Everything else is there at once from the tables |
| A spline within 0.0001 mm of a plane, cylinder, cone, sphere, ring, line or circle is measured as that shape | Many programs write every surface as a spline |
| An area is exact only with an outline of lines and circles, or if two ways to work it out agree | The quick way can be off without a warning |
| A face that was not read completely cannot be measured, and neither can its body | The number would look right and be wrong |
| Parts placed larger or mirrored are measured as placed | It is what one sees |
| On an STL, a click takes the nearest corner of the mesh, or else the point under the mouse | There are no faces |
| A volume is worked out twice, with 1e-6 and 1e-9. If they agree to 1e-5 it is "exact", otherwise "sampled". More than 1 % apart, there is no answer. Answers show 7 digits | OCCT's own estimate of its error is far too small |
| The file has a total only if every body has a volume. If not, the answer names the bodies and the reason | A sum without some bodies would look right and be wrong |
| A density from the file counts only with a unit of mass per volume, and the answer says that the file states it | Anything else would be an assumption (O) |
| An STL whose triangles all face inward still has a volume | The surface is closed. Its direction says nothing about the size |
| A closed STL piece that faces inward is a hollow if its box lies in the box of a piece that faces outward, and `inspect` counts them. Elsewhere it is inside out, and the file has no volume | Looking at boxes costs nothing. Its limit: an inside-out part in the box of another counts as a hollow |
| `measure` gives the thickness behind a face. The idea is Ottogeo's, the code is not | Ottogeo always looks toward the middle, and is wrong on round walls (1.2 instead of 10 on a cylinder) |
| No draft angle and no "is this point inside" | Nobody asked for them, and `measure` gives the angle between any two faces |

### Sections

| Decision | Why |
|---|---|
| "Only the cut" shows the cut faces and their lines, from both sides. "Contrast" gives them one orange that nothing else has (O) | What is not drawn cannot be clicked either |
| The side that the normal points to is cut away | `--section 0,0,1,25` removes everything above z = 25 |
| A new section goes through the middle, across the axis that points most toward the viewer. X, Y and Z do the same for one axis | One sees the cut at once, not its back |
| The hatching belongs to the part: its distance in mm comes from the size of the model, or of a small body. It fades out where lines would run into each other (O) | It used to swim over the part when the camera moved |
| The graphics card draws the exact lines of a cut. The panels only draw those selected or under the mouse | With hundreds of bodies, the processor took longer than the card for the whole model |
| The ghost is mixed into the picture in any order | One surface hides 3 to 11 %, so nobody sees the order. Sorting took three times as long |
| The plane shows as a faint sheet, a little larger than the model. "Look straight at the cut" turns the camera to it (O) | The handles alone did not show where the plane is |
| The angles are "Turn" (around Z) and "Tilt" (up from level) | Two numbers are enough for every direction |
| A body whose surface has holes is cut but not filled, and app, CLI and MCP say which | Filling it would draw garbage |
| The lines and faces of a cut can be clicked only while the cut faces the viewer | From behind, the model hides them |
| Arrow and rings are always in front of the model, and equally large on the screen (O) | As in Unity. Inside the model nobody could grab them |
| Every separate area of a cut is a face of its own, `b3.s1`, made from the cut's lines (O) | OCCT's own way took three times as long as finding the lines |
| Only material on both sides of the plane is cut (O). A face that lies in the plane is neither hatched nor counted | That is how a drawing shows a section. "Align to a face" therefore hatches nothing on that face |
| A face lies in the plane if it is nearer than 2.5e-7 of half the model's size, and never less than 1e-7 mm | Positions have 32 bits. Turned models were at most 1.2e-7 off on the graphics card. A face that is truly beside the plane must not count |
| Without faces from the kernel, a click on a cut selects the body | In an STL, while the lines are on their way, and where they do not close |
| The edges of an STL are numbered by place, not by the order in the file | The app sorts the triangles and the CLI does not. `b1.e5` has to be the same in both |
| A cut through an STL is filled if the mesh is closed, also when nobody asked for edges and holes | The section works that out by itself, much faster |
| A cut through an STL has an area only if the STL has a volume | The same question. A cube with one turned triangle gave 60 instead of 100 |
| CLI and MCP cannot name a line or face of a cut, and have no ghost | Its number is gone when the plane moves, and a ghost says no more than `--style transparent` |

### CLI and MCP

| Decision | Why |
|---|---|
| Export writes mm, or the file's own numbers for an STL without a unit. It overwrites neither the opened model nor a file with another ending | A slip of the hand must not cost a model |
| Export writes the bodies that one sees, and says which or how many hidden ones are missing. Who names a hidden body gets it. A section does not cut the export | A hidden construction part would end up in a 3D print without a word |
| An assistant gets at most 100 entries of a list. The command line has no such limit. For both, a list of metadata ends before 20,000 letters and says where to go on | Long answers cost tokens. A script may want everything, but a note can be as long as a book |
| What holds for every tool, such as IDs, units and how lists go on, is said once, in the server's instructions. A tool's text does not point to another tool's, except that `section` names `render` for a picture of the cut. `help =` in `request.rs` says it again for the command line. What an assistant cannot use is taken out of the schema (`lean` in `mcp.rs`), and a test limits the size of the list | It costs tokens in every session. Some assistants load single tools, but always the instructions |
| The server's instructions begin with the file types and what can be asked | An assistant has to see at once that a question is one for these tools |
| The server's instructions name the tools for each kind of question, and no tool to start with | Tools that do not need each other can then be asked at once |
| `fields` leaves only the named fields in the entries of `find` and `inspect --expand`. What says how good an entry is (`basis`, `failed_faces`, `problem`), for how many equal ones it stands (`count`), that the file hides it, or that something is missing stays. A `basis` that all listed entries share is said once, as that of the list. An unknown name is an error with the known ones, and a known one that an entry lacks is not | ID and radius of 20 cylinders of `as1` take 655 letters instead of 2,990, but shorter must not look better than it is |
| `diff` matches bodies by name, shape and place, and faces by the ends of their edges, the centers of round edges, area and radii | Face numbers change with every edit, and triangles with the size of the whole model |
| Then the volume, the side of a round face that the material is on, the middle of a curved face and that of its edges must be the same too, within what other triangles can change | A dimple and a dome have all the rest in common |
| A feature whose faces are all the same is the same. Others of the same kind and size are first matched where they still are, then where only their size changed, and the rest so that the squares of all ways add up to the least. If most of a kind got another size where they were, the others did too, and moved | A row that shifts finds itself, however far it goes. Equal holes cannot be told apart: if a row shifts by exactly its own pitch, `diff` says that one hole went from one end to the other, which describes the same part |
| `distance` is measured square to the axis, and within the part. `from` and `to` are places in the two files, as `find` gives them. `turned` is a hole that points another way, or is drilled from the other side | A hole does not move when somebody mills the face that it opens in, nor when the assembly puts the part elsewhere. That is `moved_by` |
| Fillets, chamfers and "unknown" are never called moved features, only counted | The middle of a rounded edge moves when the block gets longer, and nobody moved it. If its surface is elsewhere, its face is in `other_changed_faces` |
| `diff` names the changed faces that no listed feature explains, and has no lists of face numbers for each file any more | For a moved hole or boss both lists had the same text, and assistants took that for other numbering |
| A flat face counts as moved only with the same area, and a spline face only as "changed" where it was, never as the same surface | Whether two spline faces lie on one surface is not known |
| Two STL files are the same if every corner and the middle of every triangle of one lies on the other, facing the same way. On a curve, where triangles meet at less than 30°, it may lie up to three times as far away as an arc of that bend would. On a flat face, and everywhere if both have the same number of triangles, 1/100,000 of the largest coordinate. The volumes may differ by what the triangles of curves can cut off. If the triangles differ, `note` says how far apart the surfaces are | Two exports of one part have no difference (O), also with other mesh settings or six digits. The same settings give the same number of triangles, so an edit is all that can have moved them |
| Curved faces that no rule fits are listed as "unknown" with the reason, also a boss, a pin or the outside of a pipe | Never a guess |
| A `check` of the whole file never passes if a part is missing from it, and says which | The volume of the rest once passed |
| A value that is not exact never passes a `check` for being equal to the limit | Nobody knows that of an approximation |
| The first `inspect` of a file waits for the volumes | A complete answer saves the AI a second question |
| Faces can be passed back as an answer lists them, such as `b1.f32-f39` | An assistant would have to write out each one |
| `inspect` has the color of each part, and leaves out "Author" as the name of the author | An AI said that colors are not available, because only the list of bodies had them |

### Thumbnails

| Decision | Why |
|---|---|
| A thumbnail takes the first version of each body that has all of its faces (O) | The version before that lacks half of the faces, and `KR600` lost its arm |
| Drawn without the graphics card | Starting its driver takes longer than it saves |
| None for files over 100 MB, after 10 s, or above 1 GB of memory. The kernel runs at low priority | Somebody only wants to look at a folder |
| A file that took too long is not tried again for an hour | Windows keeps pictures, but not failures. Not longer, because the PC may only have been busy |
| No `ThumbnailCutoff` (O) | As for images: below 20 pixels Windows shows the icon |
| Ours replace another program's by making SkimViewer the default program for the type (O) | Windows asks that one first. Overwriting PowerToys' entry would not last, because it corrects its entries at each start |
