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
| 6a. Analysis in the CLI and MCP (added by the owner on 2026-12-24) | done |
| 6b. Explorer thumbnails (added by the owner on 2026-12-23) | done |
| 6c. Icons, light and dark themes, menus (added by the owner on 2026-12-24). The icon files are complete now, and `docs/menus-and-shipping.md` proposes the menus | |
| 7. Installer, file types, README, draft release | |
| After 7: comparison with F3D, Foxtrot, Papa's Best STL Viewer and Ottogeo (added by the owner on 2026-12-24) | first numbers for Ottogeo in `docs/benchmarks.md` |

## Resume here

Read `docs/HANDOFF.md` first. It has the next action, the branches and what is half done.

## What works

After Step 6b:

- Seven commands on STEP and STL files, and the same seven as MCP tools with the same answers: `inspect`, `find`, `measure`, `section`, `check`, `render`, `diff`. Every answer has the file's hash, the units, how far to trust each value, and the faces that failed to load
- `inspect`: a summary under 2 KB for every file, with volume, area, center of mass, mass if a density is known, and holes, fillets, chamfers and pockets by rules. One group in full on request
- `find`: faces by type, size, place and feature, and the neighbors of a face with the kind of edge between them
- `check`: pass, fail or not verified, never pass if something that matters failed to load. `section`: outlines, areas and lengths of a cut. `diff`: what changed between two files, per part and face
- `render`: a cache, instancing, colors, edges, transparency, hide, isolate, highlight, labels, a size box, any camera, aiming at a body or face, and four views in one picture
- The app: opens files by dialog, drop or command line, shows bodies while they load, tree, properties, isolate, hide, transparent, views, and leafing through a folder
- Measuring in the app (button or M), with `skimview measure`, and over MCP, with the thickness behind a face. Every number says whether it is exact, recognized from a spline, or fitted to triangles
- `skimview mcp`. In a test with 20 questions for each tool, an AI got all of them right with our server, in all 21 sessions, see `docs/perf.md`
- The section view: any plane, in the app, with `--section` and over MCP. Cuts are filled and hatched for each body, and can be measured in the app
- STL files, binary and text, in the app, the CLI and over MCP, without the kernel. All 12 files in `benchmarks/stl` have the triangles and defects of `expected.json`, and every picture was looked at. Edges and holes are looked for on request
- Thumbnails of STEP and STL files in Explorer, if they are switched on (`just thumbnails on`, later in the installer). A small part takes 0.07 s, `KR600` 1.9 s, and Windows keeps the picture. All 57 pictures of the example files were looked at
- `skimview open FILE` shows a file in the app's window and returns at once, in 0.06 s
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
| A closed piece of an STL that faces inward is a hollow if its box lies in the box of a piece that faces outward, and `inspect` says how many there are. Anywhere else it is inside out, and the file has no volume (audit, 2026-12-24) | Two cubes with one inside out had the volume 0. Refusing every inward piece was tried first and lost the right volume of `prusa_motor_holder`, which has 15 hollow slots. Looking at boxes costs nothing. Its limit: a part that is inside out and lies in the box of another counts as a hollow |
| A cut through an STL has an area only if the STL has a volume (audit, 2026-12-24) | The same question, so the same answer. A cube with one turned triangle gave 60 instead of 100 |
| `diff` compares faces by the ends of their edges, the centers of round edges, area and radii, and no longer by their triangles (audit, 2026-12-24) | The triangles of a round face change with the size of the whole model, and untouched pins counted as changed |
| The name of a feature is always "inferred", and curved faces that no rule fits are listed as "unknown" with the reason (Step 6a) | The brief: never a guess. A boss, a pin or the outside of a pipe is "unknown" too, because the brief names only holes, fillets, chamfers and pockets |
| "Exact" for a volume or an area means right to 1e-5 of its size, and answers show 7 digits (Step 6a) | OCCT stores a slanted outline on a cylinder as an approximation. Both precisions agree there and are 2e-6 off |
| An STL can pass a `check`, but only after somebody has given its unit, and with the note "mesh-based" (Step 6a) | Section 9 of DESIGN.md says so. Its list of tests said "never", which is corrected |
| A `check` of the whole file never passes if a part is missing from it, and says which (Step 6a) | Found in the review: a part in a file of its own was only a warning, and the volume of the rest passed |
| A value that is not exact never passes a `check` for being equal to the limit (Step 6a) | Nobody knows that of an approximation |
| `diff` matches bodies by name, shape and place, and faces by what they look like (Step 6a) | Numbers of faces change with every edit. Its limit: faces are compared in the coordinates of their part |
| The first `inspect` of a file waits for the volumes, up to 4 s (Step 6a) | The plan was to answer "being worked out" after 20 s. No file takes that long, and an answer that is complete saves the AI a second question |
| `measure` gives the thickness behind a face, from up to 50 places (Step 6a). The idea is Ottogeo's, the code is not | Ottogeo is wrong on round walls (1.2 instead of 10 on a cylinder), because it always looks in the direction of the middle |
| No draft angle, no "is this point inside", and no tolerances from the file (Step 6a) | The brief does not ask for the first two, and `measure` gives the angle between a face and any other. Tolerances are on DESIGN.md's list of what is not in version 1 |
| Faces can be passed back the way an answer lists them, such as `b1.f32-f39` (Step 6a) | An assistant would have to write out each one |
| The summary of `inspect` has the color of each part, and "Author" as the name of the author is left out (Step 6a) | Found by the 20 questions. In one of two sessions the AI said that colors are not available, because only the list of bodies had them. "Author" is what Open CASCADE writes if nobody gives a name |
| mimalloc 3.7.3 from conda-forge, with its unsigned `mimalloc-redirect.dll` | The file is the same as the one in Microsoft's own repository (git blob `9c74cb347298`), and Defender finds nothing in it. Without that DLL, mimalloc cannot take the place of Windows' memory management. MIT license, so its text has to come with the release |
| The CLI and MCP cannot name a line of a cut, and have no ghost | Its number is gone as soon as the plane moves. A ghost says nothing that `--style transparent` does not |
| A thumbnail takes the first version of each body that has all of its faces (Step 6b) | The owner: speed before quality here. The version before that lacks half of the faces, and `KR600` lost its arm |
| Thumbnails are drawn without the graphics card (Step 6b) | Starting its driver takes 80 ms, and drawing without it 10 to 40. See `docs/perf.md` |
| No thumbnail for files over 100 MB, after 10 s, or above 1 GB of memory. The kernel runs at low priority (Step 6b) | Somebody only wants to look at a folder |
| A file that took too long is not tried again for an hour (Step 6b) | Windows keeps pictures, but not failures. `plate_5000_holes` cost 10 s on every visit. It was a day, but the PC may only have been busy |
| No `ThumbnailCutoff` is set (Step 6b) | The owner wants the same rule as for images, and they have none either: below 20 pixels Windows shows the icon |
| Our thumbnails replace those of other programs by making SkimViewer the default program for the type (the owner, 2026-12-24, built in Step 7) | Tested with made-up endings: Windows asks the default program first, then whoever is registered for the ending (PowerToys, for `.stl`), then the general place where `just thumbnails on` puts ours. Overwriting the entry of PowerToys would not last, because it corrects its entries at each start |
| The installer copies everything, and the app can switch each option on and off later (the owner, 2026-12-24, built in Step 7) | The app never goes online, so it cannot fetch a missing part. It costs 5.6 MB of 56 |
| Two repositories: `skimviewer` for everything that runs, `skimviewer-ai` for the MCP plugin and the CLI skill (the owner, 2026-12-24) | The installer stays simple and is only about the viewer. Most people will let an assistant set up the rest, and that is commands in a terminal. One repository would have worked as well, but then nobody could correct the skill without a release of the app |
| The MCP server stays inside `skimview`, 119 lines, and `skimviewer-ai` only starts it (the owner, 2026-12-24) | One kernel, one cache, and the same answers as the CLI |
| The command `skimview` is on the PATH unless somebody unticks it (the owner, 2026-12-24) | It does no harm, and without it both plugins fail: in a test where the shell did not find it, the assistant got 1 of 12 answers right |
| MCP and the CLI with the skill are offered as equals, MCP first (2026-12-24) | Four questions, three sessions each, both 12 of 12 right for 2 cents a session. MCP took 6.5 s and the skill 8 to 10. The MCP server reads only allowed folders, the command reads what the shell can |

## Missed or open

- **A face that could only be converted with coarser triangles** can be up to 10 times further off than `check` assumes, but only in the size of a turned body or a distance marked "sampled". Nothing marks such a face yet
- **Thumbnails: not tried** with a real window of Explorer by a program, only through the function that Explorer uses. Neither with files on OneDrive that are not on the PC yet: Windows may download them, as it may for images
- Our own STL thumbnails were only tested through the DLL and not through Windows, because PowerToys comes first on this PC
- `plate_5000_holes` gets no thumbnail, because it needs more than 10 s

- Compared with other programs so far: the quality of Ottogeo's answers, and the tokens of one kind of answer. Everything else comes after Step 7, as the owner decided. `docs/benchmarks.md` has the state
- The first body of a new large file takes 0.8 to 0.95 s, but one run in twenty 1.1 to 1.3 s. Reading and building the shapes takes nearly all of that. The second time, the file is there in 0.2 s
- An MCP picture of 10,000 bodies with face labels takes 60 ms instead of 50. It was 560 ms. Both extra ideas (remember text sizes, look up free places in a grid) are used
- **The 20 questions for each tool are ours**, about small models that we made. They show that an AI finds and understands the answers, not that every real file is read correctly. For that there are the 39 real files and their reviewed values
- Names of features are rules, and have limits. Smooth waves count as fillets, such as the ribs of the hoses of `KR600`. Slots, bosses, threads and bent sheet metal are "unknown". Every kind was looked at in pictures on the speed files and the NIST files
- `section` takes 1.7 s for `RC_Buggy` and 2.9 s for 1,000 different bodies, because the kernel starts and works out exact outlines. The other commands take under 0.15 s on a file that was opened before
- The first `inspect` of a large new file takes up to 7.4 s (`KR600`), about 4 s of it for exact volumes and areas. It is kept with the cached model, so only the first time
- The area of a single face is only good to about 1 % if it is marked "sampled", such as 174.358 instead of 176.715 mm² for the head of a bolt in `as1`. The area of its body is right to 1e-6. Idea, not built: take the areas of single faces from there too. It would cost up to 4 s once for each file
- The volume of `Ventilator` and of `nist_ctc_02_asme1_ap203` is only good to about 1e-4, and is marked "sampled"
- A body that the file hides comes at the very end. Who shows it while the file still loads waits longer for it than before, see `docs/perf.md`
- Small STL files miss their target of 150 ms by 8 to 21 ms, see the table. Most of that time is the graphics driver starting: the CLI needs 136 ms for a picture of a block, 52 ms if Windows draws it without the driver, and 15 ms without a picture. Idea, not tried: draw the first picture without the driver and change over when it is ready. Worth it if another viewer turns out to be faster in the comparison after Step 7
- `plate_5000_holes` does not finish. The time limit stops it cleanly, as DESIGN.md expects
- `KR600` has 60 bodies here and 61 in DESIGN.md, with the same 4,123 faces. The file itself lists 60 solids, so 60 is right
- `KR600` has 8 faces that cannot be displayed, all under 1.6 mm. DESIGN.md expected 10
- Two of the 67 DLLs of the kernel link to Windows' socket library: `TKernel` (it can ask for the computer's name) and `raw` (part of an image library we do not use). Nothing opens a connection, which is tested. The release build will leave out what is not needed
