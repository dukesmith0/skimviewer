# Status

Where the work is, what was decided without asking, and what was missed. `docs/perf.md` has the full timings.

| Step | State |
|---|---|
| 0. Kernel and timing | done |
| 1. Cache, renderer, CLI `render` and `info` (now `inspect`) | done |
| 2. MCP server, labels, contact sheet | done |
| 3. App window | done |
| 4. Measuring | done |
| 5. Section view | done |
| 5b. Speed experiments (added by the owner on 2026-12-24) | done. mimalloc, "hidden bodies last" and a thread for each logical processor are in, the others lost, see `docs/perf.md` |
| 6. STL, export, preferences | done |
| 6a. Analysis in the CLI and MCP (added by the owner on 2026-12-24) | **in progress, paused by the owner on 2026-12-24.** On the branch `step-6a-analysis`, not merged, see below |
| 6b. Explorer thumbnails (added by the owner on 2026-12-23) | |
| 6c. Icons, light and dark themes, menus (added by the owner on 2026-12-24). The icon files are complete now, and `docs/menus-and-shipping.md` proposes the menus | |
| 7. Installer, file types, README, draft release | |
| After 7: comparison with F3D, Foxtrot, Papa's Best STL Viewer and Ottogeo (added by the owner on 2026-12-24) | first numbers for Ottogeo in `docs/benchmarks.md` |

## Resume here

Read `docs/HANDOFF.md` first. It has the next action, the branches and what is half done.

## Step 6a so far

Only on the branch `step-6a-analysis`. `main` still has the commands `info`, `faces` and `sheet`.

| Part | State |
|---|---|
| The CLI and MCP read the same requests and give the same answers, to the byte | built, tested |
| `inspect` as a summary: under 1,800 bytes for the generated models, and for 10,000 bodies with names of 1,000 letters. Not measured on `KR600` and `RC_Buggy` yet | built, tested |
| `render` with any angle, zoom, aiming at a body, face or edge, and a camera that repeats the picture | built. The picture tests have not run since |
| Volume, area, center of mass, and mass from a density | built. Volumes of the generated models are right to 1.4e-7. **Areas from the kernel were all 0**, which a new test found. The fix is written and not tested |
| Neighbors of a face, and names for holes, fillets, chamfers and pockets | a first draft that nothing has compiled |
| `check`, `section`, `diff`, extras of `measure`, the 20 questions | not started |

## What works

On `main`, after Step 6:


- `skimview render`, `sheet` and `info` on STEP files, with a cache, instancing, colors, edges, transparency, hide, isolate, highlight, labels and a size box
- The app: opens files by dialog, drop or command line, shows bodies while they load, tree, properties, isolate, hide, transparent, views, and leafing through a folder
- Measuring in the app (button or M), with `skimview measure` and `skimview faces`, and over MCP. Every number says whether it is exact, recognized from a spline, or fitted to triangles
- `skimview mcp`, with the tools `render`, `inspect`, `find_faces` and `measure`. The real Claude Code, given only this server, described an assembly correctly: bodies, colors, places, size and a face ID
- The section view: any plane, in the app, with `--section` and over MCP. Cuts are filled and hatched for each body, and can be measured in the app
- STL files, binary and text, in the app, the CLI and over MCP, without the kernel. All 12 files in `benchmarks/stl` have the triangles and defects of `expected.json`, and every picture was looked at. Edges and holes are looked for on request
- Export: STL of everything or of one body, from the app and with `skimview export`, and a PNG of the view
- Preferences: how the app starts, mouse buttons, scroll direction, and the cache with its size
- All 33 NIST files and all 6 speed files open and match the reviewed values. Every render was looked at
- A kernel that crashes, hangs, lies, runs out of memory or is killed gives a readable error and leaves nothing in the cache

## Measured against the targets

Release build on the owner's PC, with other programs running. `docs/perf.md` has the details.

| What | Target | Measured (median, slowest) | |
|---|---|---|---|
| Window visible after launch | under 100 ms | 57 to 64 ms, 81 ms. The very first start after a build took 125 ms, while Windows looked through the new program | met |
| Reopen a cached file in the app | under 200 ms | `as1` 166 ms, `KR600` 170 ms, `RC_Buggy` 180 ms, 194 ms | met |
| CLI render of a cached file | under 300 ms | 158 to 250 ms | met |
| Large assembly, first visible geometry | under 1 s where reading allows | The first body leaves the kernel after 0.78 s (`KR600`) and 0.95 s (`RC_Buggy`), a quick version of all of them 0.1 s later. One run in twenty takes 1.1 to 1.3 s. It was 1.07 and 1.35 s before mimalloc | met, except for the slowest runs |
| MCP render, model loaded | under 50 ms | `as1` 15 ms, `KR600` 18 ms, `screws_10000` 42 ms. With face labels 34, 49 and 60 ms | met, except for 10,000 bodies with face labels |
| Dragging a section | 60 pictures a second, 16.7 ms each | 3.3 to 5.2 ms. With 10,000 cut bodies 9.4 to 11.2 ms, slowest one in twenty 20 to 26 ms. Once their exact lines are there, moving the camera takes 23 ms more | met, except with 10,000 bodies |
| First picture of an STL file, from launch: under 250,000 triangles | under 150 ms | 158 to 171 ms, 183 ms | **missed** by 8 to 21 ms |
| The same with 950,000 triangles | under 300 ms | 216 ms, 220 ms | met |
| The same with 9.5 million triangles | under 2 s | 1.15 to 1.23 s, 1.24 s | met |
| Reopen an STL file | under 200 ms | the same as the first time, because it is not cached | met for the three files under 250,000 triangles. **Missed** by 2 ms at 807,000 (`nasa_vesta`), by 16 ms at 950,000, and by a second at 9.5 million |
| Processor use when nothing happens | none | 0.0 % | met |
| Lengths | 1e-6 mm | plane, cylinder, circle and trimmed faces match | met |

## Step 0: what was chosen

**Light repair, on several threads in one kernel process.** One per logical processor since Step 5b, one per core before. If faces still fail, that body gets full repair. No file loses more faces than with full repair.

- Splitting repair across processes was slower than threads on every file
- More threads than cores gained nothing then, because they waited for each other to get memory. With mimalloc they do
- Unlike the quick test in DESIGN.md, threading per body does help here, because this kernel gives each thread bodies that share no geometry, and uses the Windows segment heap

Two findings changed the picture:

- **`screws_10000` went from 22 s to 0.45 s.** OCCT looks through every relationship in the file for each placed part. The kernel now reads the assembly structure itself, once. OCCT still reads all geometry
- **Most lost faces were lost by meshing, not by repair.** A face not much larger than the allowed error collapses to nothing. Those faces are now meshed again with a smaller error

## Decisions made without asking

| Decision | Why |
|---|---|
| Commits use the GitHub no-reply address | Keeps a private address out of a repository that will become public |
| Skills that ask for approval or a choice were answered with the sensible option | The brief said not to wait |
| Only parallel projection, no perspective | Straight views and sizes can be compared. Common in CAD |
| Parts that the file marks as hidden stay hidden, and the CLI says so | It is what the author saw. `--isolate` shows them |
| Parts stored in other files are not opened, only counted and reported | A STEP file from a stranger should not make us open other files |
| Files with ready-made triangles instead of surfaces are shown as they are | They have no exact geometry. Their areas are marked as not exact |
| The kernel may use half of the PC's memory, and may be silent for 5 minutes | One hard body can take minutes |
| A size box shows only the sizes that can be seen in the view | From the front, the depth has no length on screen |
| Labels that do not fit are left out and counted, never drawn over each other | An AI would read the wrong one |
| In the app, Shift+T changes between solid and transparent. Esc first leaves a tool, then closes the window | DESIGN.md names the keys, not the details |
| Nothing lights up under the mouse before a click | It would need a new picture for every mouse move. Can be added |
| Measuring snaps to corners, centers, middles, edges and faces. Shift+click takes any point on a face, shown as "about" | A point on a triangle is not exact, and the number should not look as if it were |
| Only the smallest distance between trimmed shapes comes from the kernel. Everything else is worked out from the tables in the cache | Those answers are there at once |
| A spline within 0.0001 mm of a plane, cylinder, cone, sphere, ring, line or circle is measured as that shape, and marked "recognized" | Many programs write every surface as a spline |
| An area is only called exact if it can be trusted: an outline of lines and circles, or two ways to work it out that agree. If not, it is shown as "about" | They were up to 2.6 % apart on real files. See `docs/perf.md` |
| A face that was not read completely cannot be measured, and neither can its body | The number would look right and be wrong |
| Parts that the file places larger or mirrored are measured as placed | It is what one sees |
| Out of memory, the kernel stops at once instead of cleaning up | Cleaning up can need memory. Windows' heap then waited for itself forever, until the time limit |
| A model whose exact shapes are missing from the cache is read again | It could be shown, but not measured |
| Cache files (`.skim`) can be opened directly | The fast tests use this, so that they never start the kernel |
| The side that a section's normal points to is cut away | `--section 0,0,1,25` removes everything above z = 25 |
| A new section goes through the middle, across the axis that points most toward the viewer. X, Y and Z do the same for one axis | One sees the cut at once, and not its back |
| The angles of a section are "Turn" (around Z) and "Tilt" (up from level) | Two numbers are enough for every direction |
| A body whose surface has holes is cut but not filled, and the app, the CLI and MCP say which ones | Filling it would draw garbage. In `KR600` that is 8 of 60 shapes: 5 have gaps of up to 96 mm although no face failed, and 3 have slits of 0.03 mm where a tiny face failed |
| The exact lines of a cut are asked for when the mouse button is up. They can be clicked and measured only while the cut faces the viewer | From behind, the model hides them |
| MCP gets seven tools: inspect, find, measure, section, check, render and diff. `export` stays in the app and the CLI. `info` becomes `inspect`, and `faces` becomes `find` | The owner's limit is seven, and approved these on 2026-12-24 |
| No faces and no radii on STL files. A mesh is one body with one surface, with its sharp and open edges | The owner, on 2026-12-24: not necessary, and no time should go into it |
| The CLI and MCP never assume a unit for an STL. The app assumes mm and says so | Approved by the owner on 2026-12-24 |
| Edges and holes of an STL are not looked for by default. The option is in Display and in Preferences, `--stl-edges` in the CLI and `stl_edges` over MCP | The owner, on 2026-12-24 |
| `inspect` looks for holes in an STL anyway | Whether it is closed is part of their answer. It takes 0.3 s for a million triangles |
| A cut through an STL is filled if the mesh is closed, also with that option off | The section works that out by itself, much faster |
| On an STL, a click while measuring takes the nearest corner of the mesh, and elsewhere the point under the mouse | There are no faces to measure. Before, a click on the surface gave no distance at all |
| STL files are not cached | Reading and preparing one takes 40 of the 216 ms for 950,000 triangles. A cache file would be larger than the STL (84 instead of 50 bytes for each triangle) and has to be read too |
| A model without enough memory for it gives an error, for STL files | Rust would end the program |
| Export writes mm, or the file's own numbers for an STL whose unit nobody has given. It overwrites neither the opened model nor a file with another ending | A slip of the hand must not cost a model |
| Quality comes before speed: an experiment that loses a face, moves an ID or changes a measured value is dropped, however fast it is | The owner, on 2026-12-24: meet the speed targets, but be wary of what it does to quality |
| Images are 512 px by default in the CLI too, and not only over MCP. MCP allows up to 2048 px, the CLI 8192 as before | Both have to give the same answer to the same request. A person at the command line may want a large picture. Built in Step 6a, `main` still uses 1024 |
| A spline recognized as a cylinder, plane and so on counts as "fitted" in the replies, with its largest deviation. What the app calls "about" is "sampled" | The owner's three marks are exact, sampled and fitted. Recognized shapes are within 0.0001 mm, but not exact |
| `info`, `faces` and `sheet` are gone. They are `inspect`, `find` and `render --view four` (Step 6a) | Nothing has been released, so nobody depends on the old names, and fewer commands are easier to learn |
| The code that answers a request is in the CLI's crate (`desk.rs`, `request.rs`), and the engine only calculates (Step 6a) | The CLI and MCP are one program. The app does not need it |
| An assistant gets at most 100 entries of a list. The command line has no such limit (Step 6a) | Long answers cost an assistant tokens. A script may want everything |
| A volume is worked out twice, with precisions of 1e-6 and 1e-9. If they agree to 1e-5 it is "exact", otherwise "sampled" (Step 6a) | OCCT's own estimate of its error is far too small. On 8 files compared with a precision of 1e-11, the ones that agree were right to 2e-7 |
| A total for the whole file only if every body has a volume. If not, the answer names the bodies and the reason (Step 6a) | A sum without some of the bodies would look right and be wrong |
| A density from the file counts only with a unit of mass per volume (Step 6a) | `RC_Buggy` says "density 1.0" without a unit. The NIST files say 1000 kg/m³, which looks like a default of the CAD program. The answer says that it is stated in the file |
| An STL whose triangles all face inward still has a volume (Step 6a) | The surface is closed, and which way round it was written says nothing about the size |
| The name of a feature is always "inferred", and faces that no rule fits are listed as "unknown" with the reason (Step 6a, in the draft) | The brief: never a guess |
| mimalloc 3.7.3 from conda-forge, with its unsigned `mimalloc-redirect.dll` | The file is the same as the one in Microsoft's own repository (git blob `9c74cb347298`), and Defender finds nothing in it. Without that DLL, mimalloc cannot take the place of Windows' memory management. MIT license, so its text has to come with the release |
| The CLI and MCP cannot name a line of a cut, and have no ghost | Its number is gone as soon as the plane moves. A ghost says nothing that `--style transparent` does not |

## Missed or open

- Compared with other programs so far: the quality of Ottogeo's answers, and the tokens of one kind of answer. Everything else comes after Step 7, as the owner decided. `docs/benchmarks.md` has the state
- **`inspect` is far too long for an AI on real assemblies:** 9,365 tokens for the first 50 bodies of `KR600`, 12,024 for `RC_Buggy`. Step 6a makes it a summary under 2 KB, which is built and not merged
- Sizes over MCP are up to 0.0000002 mm too large, such as 50.0000002 for a ring of 50 mm. That is within the promised 1e-6 mm, but costs tokens and looks odd. Rounded in Step 6a, not merged
- The first body of a new large file takes 0.8 to 0.95 s, but one run in twenty 1.1 to 1.3 s. Reading and building the shapes takes nearly all of that. The second time, the file is there in 0.2 s
- An MCP picture of 10,000 bodies with face labels takes 60 ms instead of 50. It was 560 ms. Both extra ideas (remember text sizes, look up free places in a grid) are used
- The design asks for more than the CLI and MCP on `main` do: seven tools, the file hash and the failed faces in every reply, 512 px images, volume and center of mass. That is Step 6a, see "Step 6a so far"
- The brief asks for a test of 20 questions after each tool. None has run yet, although `inspect` and `render` are built
- The volume of `Ventilator` and of `nist_ctc_02_asme1_ap203` is only good to about 1e-4, and is marked "sampled"
- A body that the file hides comes at the very end. Who shows it while the file still loads waits longer for it than before, see `docs/perf.md`
- Small STL files miss their target of 150 ms by 8 to 21 ms, see the table. Most of that time is the graphics driver starting: the CLI needs 136 ms for a picture of a block, 52 ms if Windows draws it without the driver, and 15 ms without a picture. Idea, not tried: draw the first picture without the driver and change over when it is ready. Worth it if another viewer turns out to be faster in the comparison after Step 7
- `plate_5000_holes` does not finish. The time limit stops it cleanly, as DESIGN.md expects
- `KR600` has 60 bodies here and 61 in DESIGN.md, with the same 4,123 faces. The file itself lists 60 solids, so 60 is right
- `KR600` has 8 faces that cannot be displayed, all under 1.6 mm. DESIGN.md expected 10
- Two of the 67 DLLs of the kernel link to Windows' socket library: `TKernel` (it can ask for the computer's name) and `raw` (part of an image library we do not use). Nothing opens a connection, which is tested. The release build will leave out what is not needed
