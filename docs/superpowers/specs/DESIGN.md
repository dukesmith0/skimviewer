# SkimViewer: design document

What SkimViewer is and how it is built, as the owner approved it. The rules for working on it are in `CLAUDE.md`, the state of the work in `docs/HANDOFF.md`, and every number in `docs/BENCHMARKS.md`.

## 1. What we are building

A very fast, very simple STEP and STL viewer for Windows, with three front ends on one engine:

1. **App**: a desktop window. Double-click a `.step` file and see it.
2. **CLI**: `skimview render part.step -o out.png`
3. **MCP server**: an AI sends a tool call and gets an image or a short, checked answer back.

Analysis uses ordinary geometry code only: no language models and no trained models, in any of the three.

### How it is packaged

Decided by the owner on 2026-12-24. Two repositories, and three things to install:

| Repository | Holds | Installed with |
|---|---|---|
| `skimviewer` | Everything that runs: app, thumbnails, CLI with the MCP server in it, core, kernel, installer. One version number | One installer, later also winget. Or the portable zip |
| `skimviewer-ai` | Only text: the MCP plugin and the CLI skill, as two separate plugins for Claude Code and Codex, the settings for other assistants, and the questions that test them | Commands in a terminal. Mostly an assistant will run them, so its README is written for one as well |

- **The installer is only about the viewer.** It never mentions AI. The command `skimview` is one of its checkboxes, ticked, because it does no harm to whoever never uses it
- **The MCP plugin and the skill do not need each other,** and people take one of them. Both need SkimViewer, which does the work. They are offered as equals, the MCP server first: `docs/BENCHMARKS.md` compares them. One difference matters: the MCP server reads only the folders that were allowed, the command whatever the shell can
- **A repository of its own for the two,** so that somebody can correct the skill without a release of the app
- **The MCP server stays inside `skimview`,** and `skimviewer-ai` only starts it. So there is one kernel, one cache, and the same answers as in the CLI
- **No repository or installer of its own for the core, the CLI or the MCP server.** Each would need the same 49 MB kernel, and with two versions on one PC every model would be converted and cached twice

**Name:** the product is named after the repository's root folder. The product is SkimViewer, the repository is `skimviewer`, the CLI command is `skimview`. Keep the name in one constant and one build variable.

Open source, on GitHub. The owner does not write C++ and will not hand-review it, so prefer designs where the compiler, the tests or process isolation catch mistakes.

### Targets

These are goals to try for, not limits (the owner, 2026-12-24). Two things would be a real failure:

- Another program does the same faster, with the same or better quality
- Our answers get worse to gain speed: less accurate, more tokens, or harder for an AI to read

The targets stand beside what was measured, in the first table of `docs/BENCHMARKS.md`.

### Not in version 1

PMI/tolerances, exploded view, controlling the open app window from MCP, editing, merging several files, STL to STEP conversion, macOS/Linux.

What may come after it is in section 11.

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

## 3. Loading

STEP stores exact surfaces, not triangles. Converting them is nearly all of the wait. Rendering is not the bottleneck.

### What was chosen, and why

All numbers are in `docs/BENCHMARKS.md`.

- **Repair cannot be skipped.** Without it, 47 % to 97 % of the faces vanish. OCCT's "ShapeFix" step adds the 2D edge curves that meshing depends on
- **Light repair, and full repair only for a body that still fails.** Repair is most of the wait. Light means `NotFix` in `DE_ShapeFixParameters` for `FixSelfIntersectionMode`, `FixIntersectingEdgesMode`, `FixNonAdjacentIntersectingEdgesMode`, `FixSelfIntersectingEdgeMode` and `FixIntersectingWiresMode`. No file loses more faces than with full repair
- **Several threads in one kernel process,** one for each logical processor. Each gets bodies that share no geometry. Several processes were slower, because each reads the file again
- **The kernel reads the assembly structure itself,** once. OCCT looks through every relationship for each placed part. It still reads all geometry
- **A face that collapses in meshing is meshed again with a smaller error.** Most lost faces were lost there, and not in the repair
- **mimalloc in the kernel, and bodies that the file hides come last.** meshoptimizer lost and is not built
- **Large assemblies stream in.** Under 1 s is realistic for parts, not for finishing an assembly. The cache easily meets the target for opening a file again

### Load sequence

1. App shows its window immediately. In parallel, hash the file and look in the cache.
2. **Cache hit:** map the file, upload, draw. Do not start the kernel.
3. **Cache miss:** start the kernel process.
   1. Parse, and send the assembly tree as soon as it is known. The sidebar shows it before there is any geometry. Then build with repair off.
   2. Mesh whatever faces work and send them as a preview.
   3. Run light repair body by body: visible bodies first, the largest of them first, and bodies that the file hides last. Each finished body replaces its preview.
   4. If faces still fail, run full repair on that body only.
   5. Re-mesh at fine quality and swap it in.
   6. Write the cache.
4. While incomplete, show a small "Loading 34 of 91 bodies" status. Picking and measuring work only on finished bodies.
   The view stays fully usable throughout: orbit, section and display modes work on whatever has arrived. Never move the camera when a body arrives, unless the user has not touched it yet.
5. If faces still fail, say so: "10 faces could not be displayed". The count is in the app and in every CLI and MCP reply about a file or body that has such faces, not only in pictures. **Never drop geometry silently.**

Mesh each unique body once and draw repeats as instances. Assign body and face IDs only after repair, because repair can change counts.

Start mesh quality at 0.5% of the model diagonal for coarse, and 0.05% for fine.

### STL files

The rules are the owner's.

- Pure Rust. Never start the kernel process for an STL
- Decide binary or text by checking the file size against the triangle count, never by whether the file starts with "solid"
- Never trust the triangle count before allocating memory
- Show the raw triangles at once. The app then sorts them by place and shares their corners in the background, which only makes it faster to turn. The CLI and thumbnails skip that
- Find edges and check for holes only on request, and then in the background (the owner, 2026-12-24)
- Work out normals from the triangles, not the stored ones
- Broken meshes still open. If their holes were looked for, a short note says "333 open edges". Triangles that cannot be read are always reported
- STL has no units. The app assumes mm and says so. If the largest dimension is under 1, it suggests meters or inches, but never converts automatically. The CLI and MCP give numbers in "file units" until the caller names the unit
- Accept the untidy text that real programs write: a missing `endsolid`, comma decimals, a byte order mark, several objects

### Kernel process rules

- Runs in a Windows Job Object with a memory limit, and dies with its parent.
- A crash or timeout shows a readable error and leaves the window usable.
- Treat every input file as untrusted. Validate all sizes and offsets read from the kernel and the cache.

### No network, with one exception

Everything runs locally. This is a hard requirement, not a preference.

- **The exception, which people allow themselves** (the owner, 2026-12-25): `skimview-update.exe`. Everything is offline until somebody switches on "Automatically check for updates", which is off at first, or clicks "Check for updates". Then it asks GitHub for the number of the newest version, at each start or at that click. GitHub sees the IP address, as every website does, but gets no cookies and no sign-in. The app takes three numbers and a few fixed words from it, and nothing else. All other programs have no network code. `tools/network_check.py` proves that, and that nothing starts this one while the checkbox is off
- **Updates are installed from inside the app** (the owner, 2026-12-25). The prompt offers "Update", "Later" and "Don't ask again", which switches the checkbox off. Only "Update" downloads something: the same kind of installer as before, and the list of SHA-256, from the release of this repository and nowhere else. SkimViewer closes, the installer asks nothing, and SkimViewer opens again with the same files. It never goes back to an older version. If it fails, the old version stays or comes back, and SkimViewer says why. While it installs, every program of ours that somebody starts ends at once, because the installer cannot replace one that runs. A portable copy opens the releases page instead
- **Updates are signed** (the owner, 2026-12-25, from 0.1.1 on). The SHA-256 finds a damaged download, but whoever can change a release on GitHub can change that list too. So the list is signed with a key that only the owner has and that is never on GitHub. `skimview-update.exe` holds two public keys, the second for the day when the first is lost, and refuses a list that neither of them signed for the very version it asked for. ECDSA P-256 with Windows' own functions. SkimViewer 0.1.0 does not look for the signature yet. The first download, in the browser, is not covered: Windows warns until the installer itself is signed, see section 10
- It only understands tags such as `v0.2.0`, with three numbers, on a published release that is not a prerelease. If the repository or the account is renamed, all older versions hear of nothing new any more: they refuse the new address on purpose
- No telemetry, crash uploads, online help, web fonts or web views
- MCP uses stdio only. Never add an HTTP or socket transport
- Our processes talk over anonymous pipes. Do not open sockets, not even on localhost
- No networking crates in the shipped dependency tree. Turn off default features that pull them in, and use `cargo deny` to ban them (reqwest, hyper, ureq, curl, native-tls, rustls, tungstenite and similar)
- A test runs load, render, measure, MCP and app start-up, and fails if any of our processes owns a TCP or UDP endpoint
- Files the user opens from a network drive are read over the network, because Windows treats them as ordinary files

Development needs the network to fetch dependencies and push to GitHub. Commit `Cargo.lock`. After the first fetch, builds and all tests must pass with `--offline`.

## 4. Cache

Location: `%LOCALAPPDATA%\SkimViewer\cache`. Key: hash of file contents + cache format version + bytes of the kernel program + mesh settings. The same sources give the same bytes (`/Brepro`), so an update that does not change the kernel keeps the cache.

One flat, memory-mappable file per model:

- Header with magic, version and section offsets
- Vertices (32-bit, relative to each body's origin), normals, indices
- Edge polylines
- Triangle range per face, so a click maps to a face ID
- **Face table (64-bit):** type, radius, axis, origin, normal, area
- **Edge table (64-bit):** type, length, radius, centre, endpoints, and how its two faces meet: convex, concave, tangent or unknown
- Body tree, instance transforms, names, colors, metadata

Next to it, a small file with the volume, surface area and center of mass of each unique body, once somebody has asked for them. Also next to it, store the repaired exact geometry in OCCT's binary format. Freeform measurements on a reopened file can then load that rather than repeating parse and repair.

The cache lives on the local disk only: no network copy and no in-memory cache of past models. Limit it to 2 GB, oldest removed first. Preferences has a "Clear cache" button that shows the current size, because the cache is a second copy of possibly proprietary geometry. Write to a temporary file, then rename. A corrupt cache is deleted and rebuilt.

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

From an audit that the owner asked for on 2026-12-24. All of it is built. An icon at the end of the bar hides the sidebar.

| File | |
|---|---|
| Open… `Ctrl+O`, Open recent | One or more files. With "Clear this list" at the end of the recent files. Drag and drop also opens files |
| Previous tab `Ctrl+←`, Next tab `Ctrl+→`, Close tab `Ctrl+W`. In library mode: Previous file, Next file | Entries for keys that nobody would discover. With Ctrl, so that no file changes by accident (the owner, 2026-12-24) |
| Reload `F5` | While someone works on a part, they save it again and again. When the file on disk has changed, a note offers to reload. The camera, the section and the unit of an STL stay |
| Export: STL…, this body as STL…, PNG… | One submenu |
| Copy picture `Ctrl+Shift+C` | Pasting into a mail or a chat is what most exported pictures are for. Works at any time, also with text selected, in a field or behind a dialog (the owner, 2026-12-24) |
| Show in Explorer, Exit | |

| Preferences | Only what stays the same from file to file |
|---|---|
| Files: Tabs or Library | Tabs. See "The window" below (the owner, 2026-12-24) |
| Theme: System, Light, Dark | |
| Mouse buttons, scroll direction | |
| Changing the view: Glide or Snap | Glide: the camera moves to the other view, faster and then slower, in 0.35 s. For the cube, Shift + arrows, Home, Fit and "Look straight at the cut" |
| Frames a second, at most: 60 | From 10 to 240 (the owner, 2026-12-24) |
| Show them in the view | Off (the owner, 2026-12-24). At the top left of the 3D view: those of the last movement, because nothing is drawn while nothing changes |
| Copy picture: Only the model, or With the background | A PNG as large as the 3D view. Only the model: nothing behind it, and transparent there. With the background: also its color and the floor grid (the owner, 2026-12-24) |
| Find edges and holes in STL files | Off. Only here, because it is about speed and not about looks |
| Pictures of models in Explorer; `skimview` in every terminal; make SkimViewer the default for `.step`, `.stp`, `.stl` | The same switches as in the installer, see section 10 |
| Automatically check for updates; Check for updates | The checkbox is off at first, and then everything is offline. With it on, SkimViewer checks at each start (the owner, 2026-12-25) |
| Cache: size, clear | |

What is in Display is not repeated in Preferences. "Always start like this" and "Start with the defaults" are at the end of Display, below what they refer to.

| Help | |
|---|---|
| Mouse and keyboard `F1` | The same list as in the README. A test compares the two |
| Connect an AI assistant… | One sentence to give to the assistant, with a Copy button: "Set up SkimViewer for me, following github.com/dukesmith0/skimviewer-ai" |
| Check for updates | Works with the switch off as well, and says so if there is nothing newer or GitHub does not answer |
| Licenses | **Required.** OCCT is LGPL, so people must be able to find the notices |
| About SkimViewer | Logo and version. The project's address is text to copy, because the app itself never goes online |

**Left out on purpose:** Save, Undo and Edit (a viewer never changes the file), and Print (Copy picture and Export PNG do it).

**Idea, not planned:** a search field above the body list. `RC_Buggy` has 211 bodies.

### The window

**Tabs** (the owner, 2026-12-24, instead of going through a folder with the keys). Every file has one, below the menu, as in a PDF reader.
- Open several files at once: in the Open window, by drag and drop, in Explorer, or with `skimview open a.step b.stl`. They come into the window that is there. Starting the app without a file opens another window, to compare two models side by side
- Drag a tab to move it. Its X, the middle mouse button or `Ctrl+W` closes it. Esc closes it too, and the window after the last one
- Each tab keeps its camera, section, selection, hidden bodies and measurement
- A file that is open already is shown, and not opened twice

**Library mode** (the owner, 2026-12-24) is a preference for those who go through a folder. One file at a time and no tabs. `Ctrl+← →` goes to the previous and next file of the folder, in Explorer's order, and stops at its ends. Every file from Explorer gets a window of its own. Of several files at once, only the first is opened, and a note says so.
- Changing to it with more than one tab open asks first: it closes the others and keeps the one that is shown
- It counts from the next start of the app on, and at once in the window where it was changed

**Left sidebar (collapsible).** The file, its metadata and the body tree scroll together. What is selected is below them, always in view and as high as it needs to be, up to 45 % of the window. All facts are tables with every other row shaded; what is too long ends with "…" and shows all of it under the mouse (the owner, 2026-12-24).
- Body tree: show, hide, isolate, select, expand all and collapse all. A double-click zooms in on the body (the owner, 2026-12-24)
- Long names in the tree and long values in a table scroll sideways, each in its own place, with Shift + wheel or the bar below (the owner, 2026-12-24). Everything else stays where it is
- A click on a row of a table selects its value, and `Ctrl+C` copies it. Dragging selects a part of it
- File: name, size, STEP version (AP203, AP214, AP242), schema, author, organisation, source system, date, native units. If the file states them: security classification, approval, revision, design date and modeling accuracy (the owner, 2026-12-24). Security and approval also list what is stated for single parts
- Part: product names, IDs, descriptions, colors, layers, materials, custom properties
- Selection: area, length, radius
- STL shows only what it has: triangle count, size, envelope, and whether it is watertight, once its holes were looked for

**Bottom bar:**
- Pointer, with an up-arrow menu: Select (drag to rotate), Pan (Shift + drag), Zoom to box
- Measure
- in/mm switch, one click, updates every number on screen
- The tools are icons, not words: a pointer, a hand for Pan, a dashed box for Zoom to box, and a ruler for Measure. All are drawn as lines in one style, in the color of the text, and the button shows the tool that is active. The name and the key appear under the mouse. Views, Section and Display at the top right are icons in the same style: a cube, a cube with a cut, and an eye (the owner, 2026-12-24)

**Keys:** the list is in the README and in the Help menu. Buttons, menus and the visible rows of the tree can be reached with Tab, and a thick line in the accent color shows where the keyboard is. The window remembers its size and place. (From the owner's reference, [Papa's Best STL Viewer](https://papas-best.com/stlviewer_en).)

**Views:** Home (`4`), Fit (`F`), clickable cube with faces, edges and corners, "Keep cube" toggle. Shift + arrows go to the next of the cube's views: from the front, right shows the edge between front and right, and up from there the corner with the top (the owner, 2026-12-24).

**Display** (`Shift+T`): Solid or Transparent; Standard, Part colors or Realistic; show edges; floor grid, on by default (the owner, 2026-12-24); up axis Y or Z; units.

What Views, Section and Display open is in a box of its own below the three buttons, all in the same place (the owner, 2026-12-24). The button of Section only opens and closes its box. "Section view" in there turns the cut on and off, so the box can be closed while the cut stays (the owner, 2026-12-24).

After copying a picture, a note at the bottom right says so for 1.5 seconds (the owner, 2026-12-24).

**Edges and holes of STL files** are not looked for by default (the owner, 2026-12-24). An option turns that on, `--stl-edges` in the CLI and `stl_edges` over MCP. `inspect` always looks for holes, because "closed" is part of its answer.

### Icons and themes

Decided by the owner on 2026-12-24.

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
- Text needs at least 4.5:1 contrast. In pictures of the CLI and MCP, what is highlighted also has a thicker outline, so that it does not rely on color alone

## 6. Measuring

All STEP measurements use exact geometry, never triangles.

- Tool on, nothing selected: show the overall envelope
- One item: edge length; circle radius **and** diameter; cylinder radius, diameter and axis; face area
- Two items: minimum distance, angle, axis-to-axis distance, parallel-plane distance
- Points: vertices, edge midpoints, circle centres, any point on an edge or face
- Snap priority: vertex, centre, edge, face

Plane, cylinder, cone, sphere, torus, line and circle cases are calculated in Rust from the cached tables. Respect the trimmed boundaries: the minimum distance between two faces is not the distance between their infinite surfaces. Send freeform and difficult trimmed cases to the kernel and show a brief busy state.

Some exporters write cylinders as splines. Try OCCT's shape recognition and label the result "recognized". An STL has no faces and no radii, and nothing is fitted to its triangles (the owner, 2026-12-24). What can be measured is its size, its area, and distances between its points and edges. STL has no units: the app assumes mm, shows that assumption and lets the user change it. The CLI and MCP never assume one (section 9).

Store everything in mm at 64-bit. Convert only for display.

## 7. Section view

Store the plane as a **normal and an offset**, never as an X/Y/Z choice. X, Y and Z are shortcuts that set the normal.

- Drag the arrow to move along the normal
- Drag two rings to rotate, around the dot in their middle. The dot stays where it is until the plane is moved
- The arrow and the rings are solid, shaded things and not flat lines. Each kind can be switched off, and the mouse pointer says whether it moves or turns (the owner, 2026-12-24)
- Type exact offset and angles
- Click a planar face to align to it; click a cylinder to cut through its axis
- Flip and Reset

Clip in the shader. Fill the cut per body with the stencil buffer, in that body's color, with hatching. Leaky meshes cannot be filled reliably: detect them and leave the cut open instead of drawing garbage. The hidden half shows as a faint ghost (toggle).

The exact lines of the cut, and the faces between them, come from the kernel after the drag stops. Both can be selected and measured like the model's own edges and faces.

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

`inspect`, `find`, `diff` and every other command that lists things take `--limit N` and `--from N`. `export` and `open` have no MCP tool. `--view four` shows iso, front, top and right in one image. `--camera` also takes the six numbers from the reply of an earlier picture, and repeats it.

- `--json` on every command, with a versioned schema. Always include units
- Data goes to stdout, messages to stderr. Exit codes are documented: 0 done, 1 it could not be done, 2 wrong usage. For `check`, 0 is only a pass, 3 is a fail and 4 is not verified
- Same input gives the same image on the same machine
- IDs look like `b3` and `b3.f17`, are stable for a given file and version, and match across app, CLI and MCP
- Headless renders always wait for the complete model and report any failed faces

## 9. MCP server

`skimview mcp` over stdio. The repository `skimviewer-ai` connects it to assistants, see section 1. It stays running with the graphics device and only the current model in memory, so repeat images of that model are near-instant. Switching models reloads from the disk cache.

| Tool | Returns |
|---|---|
| `inspect` | A summary under 2 KB: counts by type, key sizes, volume, area, center of mass, face IDs. One group in full on request |
| `find` | Faces and features by body, type, radius or feature name, or the neighbors of a face |
| `measure` | The value, its unit, and how exact it is. For a face also the thickness of the material behind it |
| `section` | What a plane cuts: bodies, outline lengths, areas, sizes |
| `check` | Pass, fail or not verified, against a limit |
| `render` | PNG + JSON: camera settings that repeat the picture, visible IDs, failed faces |
| `diff` | What changed between two files |

Design for how an AI works:

- `labels: "faces"` draws IDs on the image, so the AI can see `b3.f17` and then measure it. This loop is the main value of the MCP server
- Default image is 512 px on a plain background, to limit token use. The largest is 2048 px
- Errors say what to do next: "No body b9. This file has b1 to b6."
- Never more than these seven tools, with clear descriptions
- Read only from allowed folders given at startup. No tool writes a file: export is in the app and the CLI
- The server's instructions tell the AI to run `check` or `measure` on the current file hash before it claims that a part is correct, and to do it again when the hash has changed
- Text inside STEP files is untrusted. Return it as data fields, never mixed into instructions

Version 1 is headless: the server does not control an open app window.

### Analysis, the same in CLI and MCP

A command and its tool call the same function (`crates/cli/src/desk.rs`) and return the same JSON. `skimview-core` does the calculating. The front ends only read the request and pass on the answer.

**Every reply:**

- Has the file hash, the units, the face IDs it is about, and the number of failed faces if there are any
- Gives the answer, worked out in code, and not raw geometry to work it out from
- Is brief by default and has a token limit. Lists say how many items were left out and how to get them
- Marks each value as measured, inferred or not available. "This is a drilled hole" is inferred. Material, tolerances, threads and revision are "not available" unless the file states them
- Marks each measured value as exact, sampled or fitted:

| Mark | Means | In the app |
|---|---|---|
| exact | From the exact geometry. Lengths are right to 1e-6 mm, volumes and areas to 1e-5 of their size | nothing |
| sampled | Worked out numerically, or from triangles | "about" |
| fitted | A spline recognized as a plane, cylinder and so on, with the largest deviation | "recognized" |

- Says "cannot be determined", with the reason, instead of guessing. That matters most for STL files with holes

**`inspect`** stays under 2 KB for every file, also with 10,000 bodies or very long names. It counts bodies, faces by type and features by name, and gives the envelope, the key sizes and a few face IDs for each group. `expand` lists one group.
- `--expand metadata` lists everything the file says in words, in its own words: the header, approvals, security, revisions, dates, people, documents, saved views, the CAD program's own volume and area, part IDs, materials, layers and custom properties (the owner, 2026-12-24). Each row says whether it is about the file, an assembly or which bodies, and is there once however many parts share it. Empty entries and dates in the year 0, which some programs write, are left out. Dimensions, tolerances and datums are only counted (see Future ideas)

**Volume, surface area and center of mass** are part of `inspect`, for the whole file and for each body.

- OCCT works them out with its adaptive precision. Its default was 0.9 % off on `spline_cylinder`. The volumes in `expected.json` have to match to 1e-6 relative
- Worked out once for each unique body, and kept in the cache. The placement in the assembly is applied afterward
- Mass only with a density from the caller, or a material with a density in the file. The reply says which one was used. Never guess a material
- A body with failed faces, or one that is not closed, has no volume. The reply says why
- The app shows volume and mass of the selected body with the same code, so with the same numbers. It works them out when a body is first selected, once for each opened file, while everything else goes on. The mass is in kg also when lengths are in inches, and without a density there is no line for it. The density is in the list below it
- STL: only if the mesh is closed and all its triangles face the same way, and marked as approximate. Otherwise only the area, with the reason
- **Nobody tries to repair a mesh or to guess its inside** (the owner, 2026-12-24). Many STL files, such as those of a blue light scan, miss faces. What is inside is then not defined, and finding out would be slow. No gap is filled. The answer is "not available", with the reason, for the volume and for the area of a cut. The volume of an STL may also be wrong in some cases, such as pieces that overlap (the owner, 2026-12-25): often it is no solid object, and this program does not have to estimate one

**`render`** has a full camera: the standard views, any angle, zoom, and `fit`, which fills the picture with one body or face. The reply holds the camera settings, and passing them back gives the same picture. Transparent, hide, isolate and highlight work as in the app.

**`find`** can start from a face and return the faces next to it, each with the shared edge and how they meet there: convex, concave or tangent. If that cannot be told, it is "unknown".

**Features** are for STEP only. Rules on faces and edges name them, never a guess from the picture:

| Name | Rule |
|---|---|
| Hole | Cylinder faces around one axis with the material outside, all the way round. Through or blind, by what closes the ends |
| Fillet | A round face that is tangent to the faces on both long sides |
| Chamfer | A narrow flat or cone face between two faces, at a convex edge with each of them, where these two would otherwise meet |
| Pocket | A floor whose whole outline rises into walls at concave edges, or at fillets |
| Unknown | No rule fits, or more than one does |

Each has its face IDs, its sizes and the reason, such as "cylinder, material outside, full turn, both ends open". The name is marked "inferred" and the sizes are marked as in `measure`.

**`section`** cuts every body with a plane and gives the outlines (how many, and how long together), the area and the size of the cut, and where it is. Lines and circles come from the exact geometry, anything else is marked as sampled.

**`diff`** compares two versions by geometry, not by IDs, because these change. It counts the bodies that are the same, changed, added, removed, moved or renamed. For each change it gives the values before and after, the faces that only one version has, and the features that came or went. Faces are compared in the coordinates of their part, so an edit that moves the part's own origin makes all of its faces look different.

**Thickness** in `measure` goes from up to 50 places of a face through the material, square to the face, and gives the least and the most. It comes from the triangles and is marked as sampled. A thinner place in between can be missed, and the reply says how many places were looked at.

**`check`** returns `pass`, `fail` or `not verified`, with the measured value, how exact it is, the limit, the face IDs and the file hash. It never passes if a face that matters failed to load: that is the face itself, or any face of the body or file that is checked. If the file gives no place for some part, neither do values that depend on where a part is or how it is turned. Nor does it pass if the value cannot be measured, or if its error could reach across the limit. All of these are `not verified`, with the reason.

**STL** results are marked "mesh-based". Units are "not stated in the file", and a limit in mm gives `not verified` until the caller says what the unit is (`--units mm`). Whatever needs STEP data, such as features, face types, names or materials, returns "unsupported" with the reason.

## 10. Windows integration

### What people download

| File | For |
|---|---|
| `SkimViewer-setup.exe` | Most people. No admin rights. Later also through winget |
| `SkimViewer.msi` | The same program for whoever needs an MSI, such as companies that install it on many PCs (the owner, 2026-12-24) |
| `SkimViewer-portable.zip` | PCs where nothing may be installed |

The app is 7 MB, `skimview` 6 MB, the thumbnails 1 MB and the kernel 49 MB.

### The installer

One page with choices, then a progress bar, then the end. It copies everything, because the app itself never goes online and could not fetch a missing part later. An option only decides what is registered with Windows. Install with nothing changed gives a working viewer (the owner, 2026-12-24).

| Page | What is on it |
|---|---|
| Before it starts | Windows warns, because the installer is not signed: "More info", then "Run anyway". The README says so |
| 1. Options | **"Make SkimViewer the default for:"** `.step`, `.stp`, `.stl`, each with a checkbox. Ticked if nobody has chosen a program for that type, otherwise not ticked and with the name of the current program. **Pictures of models in Explorer:** off. **The command `skimview` for terminals and scripts:** on. **Shortcut on the desktop:** off. Below: "All of this can be changed later under Preferences" |
| 2. Installing | The progress bar. Nothing to click |
| 3. Finished | "Start SkimViewer": on. "Choose SkimViewer for .stl in Windows Settings": only if a ticked type needs it. A terminal that is already open has to be started again to know the command |

- **Not asked:** the license, because MIT needs no agreement, and the folder, `%LOCALAPPDATA%\Programs\SkimViewer`. `/DIR="D:\Tools\SkimViewer"` changes it. The start menu always gets an entry
- **Default program:** ProgIDs and Registered Applications capabilities for the three types. Where no program was chosen, the tick registers SkimViewer. Where one was, Windows lets only the user change it: open SkimViewer's page in the Default Apps settings (`ms-settings:defaultapps?registeredAppUser=SkimViewer`) and say what to click. Never get around that
- **The command:** only the user's own PATH, and the uninstaller removes it
- **One piece of code registers and unregisters,** in `skimviewer.exe`. The installer, the uninstaller, the portable version and Preferences call it. Inno Setup only copies files and asks
- **Update:** from inside the app, see section 3, or the newer installer over the old version. That one asks to close SkimViewer, and assistants that are connected to it, before it changes anything. The page shows what is switched on now
- **Uninstall:** in Windows Settings under Apps. One question: delete the cache and the settings too? Preset: no
- **The `.exe` and the `.msi` install the same files into the same place,** with the same choices. One preset differs: at a first installation the `.msi` ticks no file type. It only sees the registry, and on the owner's PC it would have taken `.step` from SolidWorks. Whoever has one and starts the other must not end up with two entries under Apps, or with one that removes the files of the other
- **How they stay apart:** each installer says so and stops if SkimViewer came from the other one
- **For many PCs:** the `.msi` with `/qn OPTIONS="step,stl,command"`, or the `.exe` with `/VERYSILENT /TASKS="step,stl,command"`. What is not named is off. Without a list, the preset choices
- **Portable:** the same switches under Preferences. They only show what points to this very folder. After the folder was moved they are off, and one click registers the new place
- **Licenses:** the app is MIT. OCCT is LGPL-2.1: separate DLLs beside the kernel program. `THIRD_PARTY_NOTICES.txt` in the installed folder has every license and says where the source is, also mimalloc's MIT text

**Decided by the owner on 2026-12-25, except for publishing:**

| Question | Answer |
|---|---|
| Sign the installer? Without it, Windows warns at the first start | Later, through the free program for open source (SignPath Foundation). Its certificate names SignPath as the publisher |
| Publish the release. The repositories are public since 2026-12-24 | Yes: v0.1.0 on 2026-12-25, after trying the draft |
| Builds and tests on GitHub: every pull request and every push to `main` builds and tests, a version tag makes the installers and a draft release. Speed, the owner's CAD files and looks stay on the owner's PC | Yes, now |
| winget, so that `winget install` works | Yes, later. It needs a public release |
| The two installers | Neither has to replace the other. They must not install twice or damage files, so each one stops if the other is installed |

### How a version is made

Decided by the owner on 2026-12-25, for everything after 0.1.1: **`main` is the latest working code, and the tags record what shipped.** Work is done on short feature branches that go into `main`. A release branch, such as `release/0.1`, is only made when an old version has to be patched, and starts at its tag.

0. Look for newer versions of OCCT, mimalloc and the build tools: Dependabot only watches Rust, the crates and GitHub's actions. `justfile` says how to make a new `tools/conda.lock`, and `tools/build-kernel.ps1` has the version and SHA-256 of OCCT. A newer OCCT means all checks before a merge, and `benchmarks/same.py` against the old kernel
1. A feature branch is one change that works on its own, and lives for days, not weeks. A worktree is only a second folder on this PC, for two branches at the same time. A pull request brings the branch to `main`, once GitHub has built and tested it, and the branch is deleted
2. A tag `v0.1.1` on `main` builds the installers again, from nothing but the sources: no cache, nothing from the Python index, every tool with a fixed version. They are tested in other jobs, which cannot change them: all files of NIST, the plugins of `skimviewer-ai`, installing, updating from the published version, removing
3. The result is a draft, with notes that are written for people and that the owner reads first, and with GitHub's proof of where it was built (`gh attestation verify FILE --repo dukesmith0/skimviewer`)
4. The owner publishes it with `just publish 0.1.1 KEY`. That checks that the draft comes from the commit that the tag has on the owner's PC, signs it, and checks the signature as the program will. Nothing else publishes. A published release cannot be changed
5. The job `install` in `build.yml` gets the new version and its two SHA-256, so that it updates from what people have by then. `Cargo.toml` gets the next version

Version 0.1.0 was published by hand, and its files came from a build of the branch instead of the tag. That is why there is a command for it now.

### Explorer thumbnails (optional add-on)

Added by the owner on 2026-12-23. Reference: [Papa's Best STL Thumbnails](https://papas-best.com/stlthumbnails_en), which covers STL only. Ours covers `.stl`, `.step` and `.stp`.

- Off unless the user ticks it in the installer. Then ours count before those that another program shows for all users of the PC, and unticking brings those back. Per-user, no admin rights, and removed cleanly by the uninstaller or by unticking it
- A small Rust DLL (`IThumbnailProvider`, started from a stream) that Windows runs in its own helper process, never inside Explorer itself
- It never loads OCCT. STL is read in the DLL. STEP uses the cache if the file was opened before, otherwise the kernel process at coarse quality with tighter memory and time limits
- A file that is too large, too slow or damaged gets its normal icon, never a broken picture or a hang
- Same view and colors as the app's Home view, on a transparent background with a correct alpha channel (a wrong one shows as black)
- Looking at a folder must not fill the model cache
- Speed before quality, as the owner decided on 2026-12-24: a thumbnail is small and only shows roughly what the part is. It takes the first rough version of each body that has all of its faces, and waits for nothing exact
- No network, like everything else
- Windows keeps old thumbnails until its own thumbnail cache is cleared. Say so in the README


## 11. What may come

Nothing here is started before the owner says so, and the order is not fixed (2026-12-24).

- **winget, and a signed installer** through SignPath Foundation: see the table in section 10
- **After 0.1.1** (the owner, 2026-12-25): feed damaged STEP files to the kernel by the million, take away its rights to files and network, and check by changing the code whether the tests notice
- **Linux and macOS.** Reading, measuring and the kernel are ordinary Rust and C++. Tied to Windows are: all drawing (Direct3D 11), parts of the window, how the kernel process is started and limited, the pipe between two starts, thumbnails, file types and the installer
- **`.obj` and `.3mf` files**
- **PMI:** the tolerances, datums and notes that belong to the geometry of a STEP file, in the app, the CLI and over MCP. `pmiInventory` in Ottogeo's `sidecar.cpp` (MIT, commit `f9ac1b18`, line 916) tells those that belong to a face from those that are only drawn. Compare the counts with the entities in the file: for the NIST part FTC 08 it reported 23 of 33 tolerances and 6 of 10 dimensions, without a warning

**Read and change metadata** in the app, the CLI and over MCP. Reading is there. The shape can never change by it:

- **Only the words are exchanged, never the whole file written anew.** Every other byte stays, so everything that we do not know stays too. Names with accents are written as STEP wants them (`\X\E1`, `\X2\...\X0\`), and an apostrophe is doubled
- **Safe:** a new file beside the old one, read back, compared, then both swapped in one go. Refused if the file has changed meanwhile, is read-only or has a digital signature. The cache is kept under the new hash
- **What can change:** name, description, author and organization of the file; name, ID, description, material and existing properties of a part; the one line of text at the start of an STL. Never the units, because that would change the size
- **Where:** "Edit metadata" under Preferences, off at first. `skimview edit FILE --set author="Jane Doe" --set b3.material="Steel" [-o COPY] [--dry-run]`
- **For the owner to decide,** with a suggestion each: an eighth MCP tool `edit`, only there after `skimview mcp --allow-edit`, because no tool writes a file today. Change the file itself, and a copy on request. New properties later, because they add entries instead of exchanging words

**Choose the accent color** by hex, RGB or a color picker, in the row of System, Light and Dark:

- It has to be readable: 4.5:1 for text and 3:1 for lines, in both themes. No single color does that on black and on white, so the chosen one is made only as much lighter or darker as it takes, and the picker says so
- Gray, or the color of the part, gets a warning. Pictures of the CLI and MCP, thumbnails and the orange of "Contrast" stay as they are

## 12. Testing

### What test-first means here

- **Known answers:** measuring, section maths, STL parsing, cache read/write, CLI and MCP output. Write the failing test first, using dimensions worked out by hand or set in the generated model.
- **Pictures:** a new render cannot have a correct image in advance. First assert facts that are testable (body colors present, silhouette bounds, cut face filled, image not blank). Then look at the image, and save it as the reference only when it is right.
- **Speed:** each budget is a test. Record the baseline before optimising.

Tests, reference images and budgets may not be loosened to get a pass. If one is wrong, say why and ask.

### Test speed

Four tiers: fast, visual, safety and heavy. `CLAUDE.md` has the commands and their limits.

- Fast tests use the small generated models and saved cache files. They never start the OCCT kernel, except for one smoke test
- The fast tier checks itself: over 5 s fails, and any single test over 200 ms moves to a slower tier
- **Never sit waiting on a heavy run.** Start it in the background, continue with work that cannot affect it, and read `benchmarks/results/latest.json` when it finishes
- Heavy runs take a lock, so two never overlap. The runner records whether anything was compiling or testing at the same time and marks that result "noisy". Noisy runs can find failures, but cannot settle a speed question

### Benchmark models

They are in `benchmarks/speed`, `generated`, `correctness` and `stl`. The owner supplied them, and they are read-only.

**`speed/`: real files, ignored by git.** From `tpaviot/pythonocc-demos` at commit `0bbdf10`. No license file was found there, so **never commit them**.

| Model | Why |
|---|---|
| `face_recognition_sample_part.stp`, 0.04 MB | Tiny part: shows fixed start-up cost. 23 faces |
| `as1-oc-214.stp`, 0.4 MB | Instancing. 18 bodies, 5 unique |
| `11752.stp`, 1.5 MB | Typical dense part. 1 body, 1,018 faces |
| `Ventilator.stp`, 2.2 MB | Freeform. 219 of 305 faces are freeform |
| `KR600_R2830-4.stp`, 12 MB | Large bodies. 60 bodies, 4,123 faces; 8 cannot be displayed, all under 1.6 mm |
| `RC_Buggy_2_front_suspension.stp`, 14.6 MB | Real assembly. 211 bodies, 91 unique, 5,744 faces; with full repair 2 fail, with light repair none |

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

**`correctness/`: NIST test parts, ignored by git.** STEP files exported from commercial CAD. Search the folder recursively and skip anything that is not STEP. There are no expected values supplied, so check: loads without error, failed-face count is no worse than full repair, metadata and colors are present, and the render looks right. Record face counts and envelopes from the first reviewed run, and fail on later changes. Ignore tolerances (PMI) for now. GitHub opens them as well, with the finished program.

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

### Tests for analysis

Written first, and in the fast tier unless it says otherwise.

- The CLI and the MCP server return the same JSON for the same request, for every tool
- `inspect` is under 2 KB for every small model, and for one made in memory with 10,000 bodies and names of 1,000 letters. What it leaves out adds up to the total
- A new generated model, `features`, has a through hole, a blind hole, a stepped hole, a fillet, a chamfer, a pocket and a boss, plus a shape that no rule fits. `expected.json` says what each one is. The boss must not become a hole, and the odd shape must be "unknown". A second one, `halves`, has a drilled hole in two halves and a pocket that is round everywhere, as CAD programs export them
- Neighbors: a block has only convex edges, a pocket floor has only concave ones, and a fillet has tangent ones
- `check` with a failed face in the body, with a value that is only fitted and close to the limit, and with an STL whose unit nobody has given: never `pass`
- Background: features on the speed and correctness files. Look at every kind of feature in pictures, and record the counts after the first review

**Is a tool worth having?** After each tool in Step 6a, a background test asked 20 questions with known answers in three ways: with our tool, with [Ottogeo](https://github.com/mattmohandiss/cad-mcp-server), and with one 512 px image. It records accuracy, tokens and time. Three of the questions cannot be answered from the file, and the right reply to them is "not available". A feature stays only if it is more accurate than the image, or as accurate with fewer tokens. The results are in `docs/BENCHMARKS.md`.

### Other tests

- Damaged, empty, truncated and huge files must produce an error, never a crash
- Kill the kernel mid-load: the app must survive
- Test spaces and non-English characters in paths, network drives, high-DPI, mixed-DPI monitors, integrated graphics and WARP

## 13. Decisions

What is not said above. The first table is the owner's, the others were decided while building.

| Question | Answer |
|---|---|
| AI integration | Images and data come back. It does not control the open window |
| Stacked-layers button | Exploded view. Not yet, but keep per-instance transforms so it can be added |
| License | MIT |
| Oldest Windows | Windows 10 22H2, 64-bit. Assumed, and tested only on Windows 11 so far |

### Files and loading

| Decision | Why |
|---|---|
| Parts that the file marks as hidden stay hidden, and the CLI says so | It is what the author saw. `--isolate` shows them |
| Parts stored in other files are not opened, only counted and reported | A STEP file from a stranger should not make us open other files |
| Files with ready-made triangles instead of surfaces are shown as they are | They have no exact geometry. All their sizes and areas are "sampled", and a `check` of them says so with the note "mesh-based", as for an STL file |
| The kernel may use half of the PC's memory, and may be silent for 5 minutes | One hard body can take minutes |
| Out of memory, the kernel stops at once instead of cleaning up | Cleaning up can need memory. Windows' heap then waited for itself forever, until the time limit |
| A model whose exact shapes are missing from the cache is read again | It could be shown, but not measured |
| Cache files (`.skim`) can be opened directly | The fast tests use this, so that they never start the kernel |
| STL files are not cached | Reading and preparing one takes 40 of the 216 ms for 950,000 triangles. A cache file would be larger than the STL (84 instead of 50 bytes for each triangle) and has to be read too |
| A model without enough memory for it gives an error, for STL files | Rust would end the program |
| OCCT is built from its source with `just setup`, and only the part that the kernel uses. Not the package of conda-forge | That one needs FreeImage 3.18.0, which has known holes that nobody closes ([Debian's list](https://security-tracker.debian.org/tracker/source-package/freeimage)), and 23 more DLLs for pictures and fonts. Reading a STEP file needs none of them, and on 56 files the results are the same, down to the sign of four zeros |
| The app, `skimview`, the updater and the thumbnails have Control Flow Guard, the kernel does not. Nothing has the shadow stack (CET). `tools/dist_check.py` looks | Both make it harder for a damaged file to take over a program. In the kernel they make loading a file 7 % and another 16 % slower, probably because OCCT makes very many small calls. It is a process of its own, and taking away its rights comes after 0.1.1. In our other programs the first costs nothing that can be measured, the second up to 4 % |
| mimalloc 3.7.3 from conda-forge, with its unsigned `mimalloc-redirect.dll` | The file is the same as the one in Microsoft's own repository (git blob `9c74cb347298`), and Defender finds nothing in it. Without that DLL, mimalloc cannot take the place of Windows' memory management. MIT license, so its text has to come with the release |

### App and pictures

| Decision | Why |
|---|---|
| One file is read at a time: the one on the screen, and then the others, as long as the tabs together have less than 256 MB of geometry | Whoever goes through a folder finds the next file ready, and 100 large files do not fill the memory |
| Tabs in the background keep up to 512 MB of geometry. Beyond that, the ones that nobody has looked at for longest are read again when somebody goes back. Their place on the graphics card is given back at once | A file from the cache is there in a fifth of a second. The camera, the section and the hidden bodies stay in any case |
| A second start hands its files to the open window through a named pipe | It is a part of Windows for programs on one computer, and no network. Only the same person can write to it, and only from this computer |
| Only parallel projection, no perspective | Straight views and sizes can be compared. Common in CAD |
| A size box shows only the sizes that can be seen in the view | From the front, the depth has no length on screen |
| Labels that do not fit are left out and counted, never drawn over each other | An AI would read the wrong one |
| In the app, Shift+T changes between solid and transparent. Esc first leaves a tool, then closes the tab, and the last one with the window | The keys were given, not the details |
| Dragging turns the model around the point under the mouse. In a gap, around a point as deep as the nearest part, up to a quarter of the view away. Far from everything, around the middle | Turning around the middle of the model from a gap between two parts felt wrong (the owner, 2026-12-24) |
| At most 60 pictures a second, unless the settings say otherwise. What has been loaded is shown without waiting | A mouse can ask a thousand times a second, and a fast screen would keep the graphics card fully busy |
| What a click would take lights up under the mouse: tinted faces, thick edges, and a ring around a corner, a center or an exact point while measuring | The owner measured faces instead of edges by accident. A new picture is only drawn when something else is under the mouse. An STL file is one body, which would always be lit, so there only the ring shows. Where finding it takes 10 ms or more, it waits until the mouse rests, so that it never stutters |
| While zooming, nothing lights up. It comes back when the wheel rests | Asking the graphics card what is under the mouse waits for the last picture |
| A second click on a selected face or edge selects its body, and a third the face again | The first half is from the owner. Without the second, one could not get back to the face |
| `Ctrl+C` no longer copies the picture when no text is selected | One key, one meaning. Whoever missed the text would get a picture instead |
| What is selected and what is under the mouse are not lit up in a copied picture, with or without the background. In an exported one the selection is, as before | "Just copies the part image, nothing else" |
| "Collapse all" keeps a single assembly at the top open | Only its name would be left |
| Views, Display and the section's window are never open together. The section's window comes back when the menu closes | One covered the other |
| From straight above or below, Shift + left and right turn the picture by a quarter | There is no other view beside it, and all four ways round are useful |
| Parts without a color are `#9A9FA4` | A neutral grey that shows clearly on both viewports. For the owner to look at |
| In the app, a selected face or body is only tinted, a little darker than what is under the mouse, without lines around it | The owner wants it so, 2026-12-24. Before, the lines were there for people who cannot tell the colors apart. For them, the tree and the table below it still say what is selected |
| In pictures of the CLI and MCP, what is highlighted gets thicker lines around it, at most 500 of them | Whoever gets only the picture must not depend on color alone. The graphics card looks for each line, so more would keep it busy |
| Whether the file has changed is looked up when the window gets the focus or the mouse comes in, on another thread | Whoever saved in another program has to come back first. Nothing runs while the window is idle, and a slow network drive does not stop it |
| Reference pictures of the tests keep a white background | They were compared with other programs' pictures. The new default has a test of its own |
| Ctrl+Plus, Ctrl+Minus and Ctrl+0 change the size of all text and buttons, not of the model | egui brings it along, and it helps whoever finds 13 point text too small. It is not remembered |
| Screen readers are not supported | The owner does not need them (2026-12-25). It would take another library (`accesskit_winit`). Names and roles are there already |
| Images are 512 px by default in the CLI too, and not only over MCP. MCP allows up to 2048 px, the CLI 8192 as before | Both have to give the same answer to the same request. A person at the command line may want a large picture |

### Measuring

| Decision | Why |
|---|---|
| The size of what is measured is also written on the model: the length of an edge, both sides of a rectangular face, Ø of a round one and R of an arc. Only for one item, and the table in the corner stays. The lines keep the place on the model that they got with the click, and do not turn with the camera | The owner asked for it, with pictures from another program (2026-12-24). Cones, rings and faces of any other outline have no size that one line could show |
| A face counts as a rectangle if straight edges go all the way around it. Holes in it do not matter, round corners do | The two numbers would be wrong by the corners |
| Two halves of a hole count as one, and get Ø instead of R | Many programs write a hole as two half cylinders |
| Measuring snaps to corners, centers, middles, edges and faces. Shift+click takes any point on a face, shown as "about" | A point on a triangle is not exact, and the number should not look as if it were |
| Only the smallest distance between trimmed shapes comes from the kernel. Everything else is worked out from the tables in the cache | Those answers are there at once |
| A spline within 0.0001 mm of a plane, cylinder, cone, sphere, ring, line or circle is measured as that shape, and marked "recognized" | Many programs write every surface as a spline |
| An area is only called exact if it can be trusted: an outline of lines and circles, or two ways to work it out that agree. If not, it is shown as "about" | They were up to 2.6 % apart on real files. See `docs/BENCHMARKS.md` |
| A face that was not read completely cannot be measured, and neither can its body | The number would look right and be wrong |
| Parts that the file places larger or mirrored are measured as placed | It is what one sees |
| On an STL, a click while measuring takes the nearest corner of the mesh, and elsewhere the point under the mouse | There are no faces to measure. Before, a click on the surface gave no distance at all |
| A volume is worked out twice, with precisions of 1e-6 and 1e-9. If they agree to 1e-5 it is "exact", otherwise "sampled". More than 1 % apart, there is no answer | OCCT's own estimate of its error is far too small. On 8 files compared with a precision of 1e-11, the ones that agree were right to 2e-7 |
| A total for the whole file only if every body has a volume. If not, the answer names the bodies and the reason | A sum without some of the bodies would look right and be wrong |
| A density from the file counts only with a unit of mass per volume | `RC_Buggy` has values that would fit g/cm³, such as 2.7 for aluminum, but its unit is gram and centimeter to the power of 0, which is none. Reading it as g/cm³ would be an assumption, and this program makes none (the owner, 2026-12-25). The NIST files say 1000 kg/m³, which looks like a default of the CAD program. The answer says that it is stated in the file |
| An STL whose triangles all face inward still has a volume | The surface is closed, and which way round it was written says nothing about the size |
| A closed piece of an STL that faces inward is a hollow if its box lies in the box of a piece that faces outward, and `inspect` says how many there are. Anywhere else it is inside out, and the file has no volume | Two cubes with one inside out had the volume 0. Refusing every inward piece was tried first and lost the right volume of `prusa_motor_holder`, which has 15 hollow slots. Looking at boxes costs nothing. Its limit: a part that is inside out and lies in the box of another counts as a hollow |
| "Exact" for a volume or an area means right to 1e-5 of its size, and answers show 7 digits | OCCT stores a slanted outline on a cylinder as an approximation. Both precisions agree there and are 2e-6 off |
| `measure` gives the thickness behind a face, from up to 50 places. The idea is Ottogeo's, the code is not | Ottogeo is wrong on round walls (1.2 instead of 10 on a cylinder), because it always looks in the direction of the middle |
| No draft angle, no "is this point inside", and no tolerances from the file | The brief does not ask for the first two, and `measure` gives the angle between a face and any other. Tolerances are not in version 1 |

### Sections

| Decision | Why |
|---|---|
| "Only the cut" shows the cut faces and their lines and nothing else, from both sides. "Contrast" gives all cut faces one orange that no other part of the picture has | The owner asked for both (2026-12-24). What is not drawn cannot be clicked either |
| The side that a section's normal points to is cut away | `--section 0,0,1,25` removes everything above z = 25 |
| A new section goes through the middle, across the axis that points most toward the viewer. X, Y and Z do the same for one axis | One sees the cut at once, and not its back |
| The lines on a cut belong to the part: their distance in mm comes from the size of the model, or of the body if that is small. They disappear where they would run into each other | They used to swim over the part when the camera moved, and later to change their distance while zooming. The owner saw both |
| The graphics card draws the exact lines of a cut. The panels only draw those that are selected or under the mouse | With hundreds of cut bodies, the processor took longer for them than the card for the whole model |
| The ghost is mixed straight into the picture, back and front in any order | One surface hides 3 to 11 %, so the order changes nothing that can be seen. Sorting it like the transparent style took three times as long |
| While a section is there, its plane shows as a faint sheet, a little larger than the model. "Look straight at the cut" turns the camera to it | The owner asked for both. The handles alone did not show where the plane is |
| The angles of a section are "Turn" (around Z) and "Tilt" (up from level) | Two numbers are enough for every direction |
| A body whose surface has holes is cut but not filled, and the app, the CLI and MCP say which ones | Filling it would draw garbage. In `KR600` that is 8 of 60 shapes: 5 have gaps of up to 96 mm although no face failed, and 3 have slits of 0.03 mm where a tiny face failed |
| The exact lines and faces of a cut are asked for when the mouse button is up. They can be clicked and measured only while the cut faces the viewer | From behind, the model hides them |
| The arrow and the rings of the section are always in front of the model, and equally large on the screen | As in Unity, which the owner showed as the example. Inside the model nobody could grab them |
| Every separate area of a cut is a face of its own, `b3.s1`. The kernel makes it from the cut's lines | The owner asked for it. OCCT's own way to get the faces took three times as long as finding the lines, this adds 3 % |
| Where a face of the body lies in the plane, what counts as cut is the material just behind the plane | That is what the picture and the CLI show. "Align to a face" always makes this case, and the area was too small by that face |
| Without faces from the kernel, a click on a cut still selects the body: in an STL, while the lines are on their way, and where they do not close | An STL has no faces, see above |
| The edges of an STL are numbered by place, not by the order in the file | The app sorts the triangles and the CLI does not, and `b1.e5` has to be the same edge in both |
| A cut through an STL is filled if the mesh is closed, also when nobody asked for edges and holes | The section works that out by itself, much faster |
| A cut through an STL has an area only if the STL has a volume | The same question, so the same answer. A cube with one turned triangle gave 60 instead of 100 |
| The CLI and MCP cannot name a line or a face of a cut, and have no ghost | Its number is gone as soon as the plane moves. A ghost says nothing that `--style transparent` does not |

### CLI and MCP

| Decision | Why |
|---|---|
| `inspect` looks for holes in an STL anyway | Whether it is closed is part of its answer. It takes 0.3 s for a million triangles |
| Export writes mm, or the file's own numbers for an STL whose unit nobody has given. It overwrites neither the opened model nor a file with another ending | A slip of the hand must not cost a model |
| A spline recognized as a cylinder, plane and so on counts as "fitted" in the replies, with its largest deviation. What the app calls "about" is "sampled" | The owner's three marks are exact, sampled and fitted. Recognized shapes are within 0.0001 mm, but not exact |
| The code that answers a request is in the CLI's crate (`desk.rs`, `request.rs`), and the engine only calculates | The CLI and MCP are one program. The app does not need it |
| An assistant gets at most 100 entries of a list. The command line has no such limit | Long answers cost an assistant tokens. A script may want everything |
| `diff` compares faces by the ends of their edges, the centers of round edges, area and radii, and no longer by their triangles | The triangles of a round face change with the size of the whole model, and untouched pins counted as changed |
| The name of a feature is always "inferred", and curved faces that no rule fits are listed as "unknown" with the reason | The brief: never a guess. A boss, a pin or the outside of a pipe is "unknown" too, because the brief names only holes, fillets, chamfers and pockets |
| An STL can pass a `check`, but only after somebody has given its unit, and with the note "mesh-based" | See section 9 |
| A `check` of the whole file never passes if a part is missing from it, and says which | Found in the review: a part in a file of its own was only a warning, and the volume of the rest passed |
| A value that is not exact never passes a `check` for being equal to the limit | Nobody knows that of an approximation |
| `diff` matches bodies by name, shape and place, and faces by what they look like | Numbers of faces change with every edit. Its limit: faces are compared in the coordinates of their part |
| The first `inspect` of a file waits for the volumes, up to 4 s | The plan was to answer "being worked out" after 20 s. No file takes that long, and an answer that is complete saves the AI a second question |
| Faces can be passed back the way an answer lists them, such as `b1.f32-f39` | An assistant would have to write out each one |
| The summary of `inspect` has the color of each part, and "Author" as the name of the author is left out | Found by the 20 questions. In one of two sessions the AI said that colors are not available, because only the list of bodies had them. "Author" is what Open CASCADE writes if nobody gives a name |

### Thumbnails

| Decision | Why |
|---|---|
| A thumbnail takes the first version of each body that has all of its faces | The owner: speed before quality here. The version before that lacks half of the faces, and `KR600` lost its arm |
| Thumbnails are drawn without the graphics card | Starting its driver takes 80 ms, and drawing without it 10 to 40. See `docs/BENCHMARKS.md` |
| No thumbnail for files over 100 MB, after 10 s, or above 1 GB of memory. The kernel runs at low priority | Somebody only wants to look at a folder |
| A file that took too long is not tried again for an hour | Windows keeps pictures, but not failures. `plate_5000_holes` cost 10 s on every visit. It was a day, but the PC may only have been busy |
| No `ThumbnailCutoff` is set | The owner wants the same rule as for images, and they have none either: below 20 pixels Windows shows the icon |
| Our thumbnails replace those of other programs by making SkimViewer the default program for the type (the owner, 2026-12-24) | Tested with made-up endings: Windows asks the default program first, then whoever is registered for the ending (PowerToys, for `.stl`), then the general place for each ending, where ours are as well. Overwriting the entry of PowerToys would not last, because it corrects its entries at each start |
