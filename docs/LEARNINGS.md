# Learnings

**Here:** what surprised us and would cost time to find out again.
**Not here:** decisions (`DESIGN.md`), results of timings (`BENCHMARKS.md`), and what a library's documentation already says clearly.
**Rules:** one line each, with the number or the file that shows it. Read only the sections that your work touches. Measured on the owner's PC unless it says otherwise.

## OpenCASCADE 8.0.2

- **`SetShapeProcessFlags()` before `ReadFile()` is silently ignored.** Call it after `ReadFile()` and before `Transfer()`, then check that failed faces and time both changed
- **OCCT's assembly reader looks through every relationship again for each placed part,** and opens other files named inside the STEP file. Read the structure yourself, in one pass
- **Most lost faces are lost by meshing, not by repair.** A face not much larger than the allowed error collapses. Meshing it again with a smaller error took `RC_Buggy` from 8 lost faces to 2 and `KR600` from 11 to 8. Stronger repair did not
- **Threads help only if no two work on bodies that share geometry.** `KR600` went from 5.2 to 1.8 s with 8 threads. On Linux they gained nothing on 2 cores, and were about 2x slower in another test
- **Measure again after a bottleneck is gone.** More threads than cores gained nothing before mimalloc. With it, 16 instead of 8 on 8 cores finish `RC_Buggy` in 3.7 instead of 4.4 s
- **The number of threads never changes the result:** 1, 2, 4 and 16 gave the same bytes for five large files
- **Its global tables are filled on first use, which is not thread-safe.** Call `ShapeAlgo::Init()` before starting threads
- **Areas can be 2.6 % off without a warning,** in the quick and in the careful mode. If both agree to 0.001 %, the answer is good, except on free-form faces (`measure_area` in `send.cpp`)
- **On extruded and turned curves OCCT takes too few points for an area,** up to 61 % off in the careful mode, and 2.4 % for an ellipse even at 1e-9. Only below 1e-3 does it look at its error at all (`BRepGProp_Gauss.cxx`). Never use it there as the truth. `swept_area` in `send.cpp` integrates along the outline
- **Curve lengths need a tolerance.** Without one, ellipses are up to 0.01 % off
- **A `BRepGProp_Domain` can be walked along once.** The volume used it up, and the area with the same one was 0, without an error (`masses` in `exact.cpp`)
- **A volume can agree in all 16 digits at 1e-6 and 1e-9, and still be 2e-6 off.** OCCT stores the outline of a slanted cylinder end as an approximation
- **OCCT's estimate of a volume's error is far too small:** below 1e-7 for `Ventilator`, where three precisions differ by 3.8e-5. Compare two precisions
- **The smallest distance misses shapes that cross with no edge nearby,** such as two balls. Check for crossing separately (`exact.cpp`)
- **The smallest distance to a cone can be too large,** by up to 1.7 mm, and was in 29 of 282 places of a cylinder beside a pointed cone. Between two rings or other curved faces it can be the wrong valley. From a point it is right, so `distance` in `exact.cpp` goes to and fro between the two bodies, once from OCCT's place and once from the closest triangles
- **OCCT can take a point beside a turned ellipse for one inside it,** and `BRepExtrema_DistShapeShape` then says 0 for two bodies that are apart. Give it the faces and not the solid, which is also up to five times faster, and ask the closest face which side the point is on (`inside` in `exact.cpp`)
- **Faces, holes and whole solids that it cannot read are left out without an error.** Compare with what the file lists
- **A reference to something that is not in the file, or of a type that OCCT does not know, is an empty handle.** `count_lost_faces` in `reader.cpp` counts them in the lists of the shells
- **A `CARTESIAN_TRANSFORMATION_OPERATOR_3D` divides by its scale in OCCT,** the place too, and never mirrors, so other programs built on it show such parts in the wrong size. The standard (ISO 10303-42) says origin + scale * axes * point (`correct` in `reader.cpp`)
- **An edge without a curve can leave a face with a surface without an end.** Its box is `IsOpen` and its box and area read as 1e100, which became the size of the model. Ask `IsOpen`, not only `IsVoid`, before a box becomes numbers
- **It writes to stdout in two ways,** which corrupts a pipe. Clear the message printers and disconnect `std::cout`
- **Flat is more than `GeomAbs_Plane`.** Some programs write flat faces as splines, and a cut on one gave 5,439 instead of 5,681 mm². Ask `GeomLib_IsPlanarSurface` (`flat_faces_as_splines` in `tests/kernel.rs`)
- **`BRepAlgoAPI_Section` crashes on a face without a surface** (0xC0000005), such as the ready-made triangles of AP242 files. All other cuts of the request are lost with it. Ask `triangles_only` for every face first
- **`BOPAlgo_Tools::WiresToFaces` also returns the air inside a hollow cut.** Going inward, material and air take turns at every line. `BRepAlgoAPI_Common` returns only material, but takes three times as long as the whole section
- **OCCT can find the face of a cut and no triangles for it,** with an area and no error: a hole 1e-7 mm over a wall (`hole_over_the_wall.step`). Flag every face without triangles, or `Geometry::parse` refuses the whole batch

## Windows

- **A program that starts another one passes on its output, even if the new one's is set to nothing.** `$(skimview open FILE)` would wait until the window is closed. Call `SetHandleInformation` on our own three handles before the start
- **After running out of memory, cleaning up can hang forever,** because Windows' heap waits for itself. End the process at once. `malloc` needs `_set_new_mode(1)` to get there
- **mimalloc ignores `_set_new_handler` and `_set_new_mode`.** Stopping at the memory limit needs `mi_register_error`
- **A Job Object does not say that its memory limit was hit.** A peak of 90 % or more of the limit counts as hit
- **Windows holds on to a crashed program for 1.6 to 2.9 s, to report it.** With `SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX)` it is 0.14 s. The kernel's stand-in in the tests needs that too
- **Only looking at `\\server\share` sends the user's sign-in details to that server.** Check a path as text before touching the disk
- **A path of more than 260 characters needs `LongPathsEnabled` in Windows and `longPathAware` in the program.** Rust's own functions manage without, C++ does not. Every path for the kernel goes through `any_length` in `load.rs`, which gives `\\?\...`
- **A memory-mapped file on a stick or network drive ends the program when the drive goes away.** Map only our own cache, and copy everything else
- **`subprocess.run(["some/folder/x.exe"])` fails with "file not found",** although the file is there. Windows starts no program by a relative path with `/`. Use `os.path.abspath`
- **`command | tail || exit` never exits,** because only `tail` counts. A failed build went unnoticed, and the old kernel was compared with itself. Use `set -o pipefail`, and check that the two files to compare differ
- **The first start of a new program file is slow,** because Windows scans it: about half a second. Start it once before timing
- **From inside the Claude desktop app, changes under HKCU and new folders in `%LOCALAPPDATA%` are private copies.** Test installer and thumbnails from a normal terminal
- **Windows does not remember that a thumbnail failed,** and asks again on every visit. A file that runs into the time limit needs a note of our own (`slow` in `cache.rs`)
- **One slow thumbnail program blocks the others,** because all share one helper process. PowerToys hung on a 110 MB STL, and our refusal of a damaged STEP file took 30 s instead of 0.02 s
- **Who makes the thumbnail,** which Microsoft does not say: first the default program (`ShellEx` under its ProgID), then `Software\Classes\.stl`, then `SystemFileAssociations\.stl`. Tested with made-up endings, and with PowerToys
- **One pixel in the middle says nothing about a part with a hole there.** That test called every thumbnail ours. Take the mean of what is not transparent
- **A DLL that Windows has loaded cannot be deleted or replaced, but it can be renamed.** cargo stops with "access denied". Move the old one aside, or run `target\release\skimviewer.exe --register` and wait
- **Nothing says which way up a bitmap from `IShellItemImageFactory` is stored.** `GetObject` gives a positive height for both. `GetDIBits` with a negative height always gives it from the top down
- **On Windows 11 a folder that a script opens can become a tab in the window that somebody is using,** with the handle of that window. Do not photograph or steer Explorer that way
- **A pipe does not say whether anybody read what was sent.** `FlushFileBuffers` also succeeds when the other end is gone, and what was read can still be dropped by a window that closes. Only an answer counts, sent after the work is done (`handover.rs`)
- **Windows lets everybody at the computer connect to a named pipe,** also to one that they may not write to, and then nobody else gets in. Give it rules of its own
- **WinHTTP has a time limit for each step and none for everything together** (60 s to connect, for each address). `skimview-update.exe` ends itself after 10 s

## Installers and updates

- **PowerShell passes `$null` to a Windows function as an empty text.** `AssocQueryStringW` then finds no program at all. `[NullString]::Value` passes nothing
- **The registry alone does not say what opens a file.** SolidWorks is only under `OpenWithProgids` in HKLM, and Windows still opens `.step` with it. Ask `AssocQueryStringW`
- **PowerShell cannot pass `OPTIONS="step stp"` to msiexec.** It moves the quotes, msiexec shows its help and installs nothing. A list with commas gets through
- **An MSI update skips a file when the old one has a higher version.** If the old product is then removed, the file is missing. `REINSTALLMODE=amus` in `skimviewer.wxs` replaces every file
- **A failed MSI update can leave a product that cannot be removed.** With `MajorUpgrade` after `InstallInitialize`, Windows brought back the old files but kept the new package's entry, whose copy it had deleted. Removing it ended with "SecureRepair Failed" and asked for admin rights. Only the product code showed it, not files and settings
- **If an `.msi` without admin rights fails after its product is registered, SkimViewer is listed twice,** and only an administrator can remove the second entry. Never put a step there that can fail. `Register` is there, so its failure is ignored
- **`msiexec /qn` restarts the computer without asking** when a file is in use, here the thumbnail DLL. The package has `REBOOT=ReallySuppress`, and every `msiexec` in a script needs `/norestart`
- **An `.msi` without admin rights cannot replace a DLL that Explorer has loaded.** It fails with 1603 and leaves the old version. The `.exe` renames the DLL first
- **Windows Installer sends Ctrl+C to console programs that use its files,** and to the script that started them. An assistant's server is closed that way, and the update goes through
- **Windows Server lets only administrators install an `.msi`** (1625). On GitHub's machines the policy `DisableMSI=0` allows it
- **Inno Setup does not bring back what it replaced or deleted before a failure.** `crates/update/src/install.rs` copies the old files first
- **Opening a program for writing tells whether it runs**
- **A file that was checked can be exchanged before it is started.** Keep it open, shared only for reading, until the installer ends
- **A program that shows a message is in use while it does.** During an update another program has to say it
- **`ISCC.exe` has no version number in it.** Inno Setup writes its version to the registry when it is installed (`tools/dist.ps1`)

## Triangles

- **The error of a mesh depends on the whole model, not on the part.** At 0.05 % of the diagonal on each side, a 4 mm pin in a 600 mm assembly can be 0.6 mm off. `check` had guessed it from the pin and passed a size over the limit
- **The same face has other triangles in a larger model.** Compare the ends of its edges, which are exact, not the box around its triangles
- **An STL piece that faces inward can be meant.** `prusa_motor_holder` has 15 thin slots inside, which make a printed part stiffer. But two cubes with one inside out had the volume 0 and a center at 1e17. Only the real files showed that refusing both was wrong

## Drawing and sections

- **The inside of a cut can be found by counting.** Every surface behind the plane flips one stencil bit, without a depth test. An odd count is inside. Nothing has to be calculated while dragging
- **That only works for closed bodies.** XOR the hash of every triangle side: zero means closed
- **Real CAD bodies are often open:** 8 of the 60 shapes in `KR600`. 5 have gaps of up to 96 mm although no face failed, 3 have slits of 0.03 mm where a tiny face failed. The white and green star on its base is in the model: the arm's floor (`b12`) lies exactly on the base (`b8`), and shows because `b12` is not filled
- **A plane exactly on a face flickers.** Do not move the plane: then the face counts as cut. Move each surface by `Scene::beside`, by how far it looks along the plane's normal (`kept` in `shaders.hlsl`)
- **When a plane lies exactly on a face, "cut" needs a rule:** material just before and just behind the plane. Looking on one side only gave a plate with a pin 9,673 instead of 12.6 mm²
- **OCCT sees that a face lies in the plane only up to 1e-7 mm.** At 1e-6 its lines are those of the other side. So the kernel first moves the plane onto a face that lies in it by our own rule, `Scene::beside`. It is one rule for the command, the picture and the kernel: with one each, they gave different areas for a plate of 1.2 m
- **Material and air do not take turns at every line of a cut.** Where a round face only touches the plane, two faces meet in it like the tip of a V, or a bore touches the outside from within, both sides of the line are the same. Handing the answer on there gave 200 instead of 400 mm², "exact" (`passing` in `exact.cpp`). The modeler does not see that two faces of one body touch. Where the lines contradict each other, claim no area: asking about each one made more answers wrong than right, because the closest place has two faces there
- **`BRepClass3d_SolidClassifier` can be wrong beside a ring:** in 1 of 1,000 random bodies it called a place 0.0001 mm off the plane outside. Ask on both sides of the plane, and look closer if they differ (`filled` in `exact.cpp`)
- **A tidied STL has a true normal only at the first corner of each triangle.** A vertex shader that needs one must take it from there
- **-0 is a trap.** `atan2` turns by 180° for -0, and equal points get different hashes. Adding 0 removes it
- **A line that is made longer on the screen must also go on into the depth.** Otherwise the face beside it hid 5 to 36 % of it (`lines_have_no_gaps` in `visual.rs`)
- **A pattern made from screen pixels swims over the part when the camera moves.** Count in mm along the plane, with a distance that does not depend on the zoom, and fade the lines out where they would run into each other (`cap_ps`, `the_hatching_stays_on_the_cut`)
- **A quick time for one picture says little about a real window.** At a frame every 16.7 ms the graphics card saves power and takes up to 1.6 times as long as at 165 a second. Measure at the pace of the screen
- **Ask the graphics card where something is, not the triangles.** The depth under the mouse is one read. But the answer waits for the picture before it, so do not ask while zooming
- **A size from `Geometry::bounds` is in the numbers of the file.** An STL in meters is placed 1,000 times larger, so its hatching was too fine to see. `size` in `render.rs` counts the placement
- **What arrives after a picture must ask for a new one.** The exact lines of a cut stayed invisible until something else moved. Tests that call `Renderer::draw` never see that, so `Scene::changed` has its own
- **Asking what is under the mouse prepares the scene as a picture does.** "Prepared" is not "drawn": the old picture stayed on the screen, and Export PNG saved it under the new name. `Prepared::drawn` tells them apart

## App window (egui 0.38.1)

- **`consume_key` without Shift also takes the key with Shift.** Ask for the one with Shift first
- **A `ScrollArea` in a panel that sizes itself never grows.** `min_scrolled_height` makes it ask for more
- **A floating `Area` takes every click in its box, also where it shows nothing.** It starts 600 points wide and only shrinks to left-aligned contents. Give each panel an area of its own (`view_buttons` in `ui.rs`)
- **In a menu, switches that are off are invisible,** because egui takes the borders away. `theme::switches` gives them back
- **egui shows a button with the focus like one that is held down.** Give them different looks, or nobody sees where the keyboard is
- **On Esc, egui drops the focus before the app sees the key.** `egui_wants_keyboard_input` then says no, and Esc in a number field closed our window. Remember the answer of the frame before
- **One frame after a dialog closes, clicks still go to the dialog.** A test that clicks at once photographs the wrong thing, and does not fail
- **The end of a panel can lie in the middle of a pixel** (at 150 %, 270 points are 405 pixels, plus the line), and what the window was cleared with shines through. Clear with the color of the viewport
- **`(PI * t).sin()` is slightly negative at t = 1, and `powf` of that is NaN.** One icon made 21 tests fail. `max(0.)` first
- **winit forgets the theme given to `set_theme` when the settings of Windows change.** Set it again after `ThemeChanged` and when the window gets the focus
- **`Icon::from_resource` without a size gives the large icon, and Windows shrinks it.** Ask for 16 and 32 points times the scale
- **egui shows no tooltips in a layer while a menu that belongs to it is open.** A menu made with `Popup::new` and a layer of its own leaves the buttons alone
- **egui's scroll bar lies on top of what is there,** 10 points wide under the mouse. `spacing.scroll.floating_allocated_width` reserves the room
- **An egui panel forgets its width when its content is narrow for one picture.** The sidebar shrank to 180 points while a file loaded, and stayed there. `ui.take_available_width()` keeps it
- **`null` for a plain `bool` makes serde refuse the whole settings file.** A setting that changes its type gets a new name

## STL

- **"solid" at the start says nothing.** `3dbenchy` and `nasa_cubesat_bottom` are binary and start with it. Binary is 84 + 50 bytes for each triangle. Text cannot match by accident, because four letters read as a count mean more than 7 GB
- **Two kinds of triangles without area need opposite treatment.** With two equal corners: ignore its sides, or `3dbenchy` gets 493 false defects. With three different corners in a line: keep it, or the same file gets 29 false holes
- **Finding edges costs more than everything else together:** sorting the sides of 9.5 million triangles takes 4 s, showing them 1.2 s
- **Rust ends the program when a `Vec` gets no memory.** For lists as long as a file says, ask with `try_reserve_exact` (`room` in `stl.rs`)
- **Copies are what makes a large mesh expensive.** Not joining a single body before the upload, and sharing the triangles between its two versions, took the peak for 9.5 million triangles from 3.8 to 2.7 GB
- **A file without a color cannot look like its STEP original.** A test compared the two pictures and blamed the mesh. Compare outlines too, without edge lines, which are a pixel wide themselves
- **An STL can hold its triangles in almost any order,** and that decides how fast it draws. Sort them along a Morton curve (the bits of x, y and z in turn). Runs of 4,096 then make small blocks that can be left out when not in view
- **Corners can be shared although every triangle has a normal of its own:** keep it at the triangle's first corner (`nointerpolation`), and give each triangle a first corner that no other one starts with

## Names for holes, fillets and pockets

- **The tip of a cone faces in no direction.** Many programs write a drilled tip as two halves, whose seam looked bent. `nist_ctc_02` had 104 cones without a name in one export and 6 in another. Leave the tip out when comparing directions (`joints` in `features.rs`)
- **Three rounded edges of the same radius meet in a piece of a ball, which touches the floor in a point and not in an edge.** Walking from face to face along edges misses it. Two different radii make a piece of a ring, which has an edge, so our own model never showed it
- **Compare two exports of the same part.** Different counts are a mistake that nobody has to know the right answer for

## AI and MCP

- **An assistant without its tools looks like a bad tool.** A wrong path kept Ottogeo's server from starting, and the session scored 3 of 20. Check in the first line of the session that the server is connected (`tests/questions.py` in `skimviewer-ai`)
- **One session proves little.** The same program got 15 and then 20 of 20 for `render`. Ask three times, and read what the assistant did in the worse one
- **"Author" is not a name.** Open CASCADE writes it if nobody gives one, and an AI passed it on as a person
- **Numbers with 15 digits are expensive.** Rounding to four places alone makes answers of `inspect` and `find_faces` 16 to 35 % shorter in tokens
- **A list of bodies does not scale.** 50 bodies cost 6,700 to 12,000 tokens. Counts and key sizes first, the list only on request
- **Cutting a long text can cut off the part that says what is missing,** such as "and 69 more". Whoever makes the list has to keep it short
- **Trimming zeros needs a look at the decimal point.** 6,000,000 mm³ without decimals became 6
- **"Equal to the limit" is only good news for an exact value.** `check` let a diameter from a spline pass
- **JSON errors from serde quote the text that did not fit.** A stranger's text would reach the AI as part of our message. Give line and column only
- **What a file states can be a default that nobody chose.** The NIST files give 1000 kg/m³ next to a volume and a mass of 0. `RC_Buggy` has densities that would fit g/cm³, such as 2.7 for aluminum, but whose unit is gram and centimeter to the power of 0
- **clap 4: a list of positional arguments that may start with "-" swallows the options after it.** `measure FILE ID --json` lost its `--json`. Use one field for each argument
- **clap 4: a struct with the same name as the command it is flattened into stops the program at the start,** because both become a group of that name. `#[group(skip)]` on the struct
- **Networking comes in through default features,** such as the transports of `rmcp`, and `links` in `egui-winit`, which brings a browser launcher. `cargo deny` stops both
- **`allowed-tools` in a skill means: without asking the person.** With `Bash(skimview *)`, a text in a CAD file could have made an AI open `\\server\share`. The skill has no such line
- **A script that marks an AI's answers needs tests of its own.** Ours compared the beginning of words, so "none" and "not verified" passed as "no", and Ottogeo's `pin_on_its_own` was marked wrong because of its underscores

## Building here

- **`just kernel` fails while any `skimview-kernel.exe` is running**
- **`target/kernel` holds the kernel of the branch that was built last.** Run `just kernel` after changing branches
- **`cargo test --workspace` leaves out the kernel test** (`test = false` in `crates/core/Cargo.toml`). `just test-safety` or `--test kernel` runs it
- **A test program is locked while it runs,** so a build next to it fails with "access denied"
- **cargo trusts the times of files in `target`.** Our own crates, copied from another worktree, can pass for this branch's code, and half a copied file for a whole one. `tools/worktree.py` leaves ours out, holds cargo's lock (`.cargo-build-lock`), and gives the copy its name last
- **`debug` in `[profile.test]` goes before `CARGO_PROFILE_DEV_DEBUG`.** The tests on GitHub need `CARGO_PROFILE_TEST_DEBUG`
- **A copied or moved `target/kernel/build` has the wrong paths.** Delete it, and CMake makes a new one
- **`cargo test -p X` compiles shared crates again, with fewer features.** On GitHub the render tests took 259 s that way, and 13 to 20 s with `--workspace --test X`
- **`tools/build-kernel.ps1` without `-Env` waits forever,** because PowerShell asks for the missing value and nobody sees it. Use `just kernel`
- **The same sources gave another kernel each time,** because the linker writes the time into a program. `/Brepro` ends that, but only for the same compiler, so its version is fixed too
- **`editbin` does not know `/CETCOMPAT:NO`** and only warns. The flag is bit 0 of the debug entry of type 20 in the program
- **Time a copy of the same program too.** Two equal copies of `skimview` differed by up to 3 %, so anything below that says nothing
- **conda checks the SHA-256 in an explicit list** (`conda list --explicit --sha256`): a wrong last digit stops it with ChecksumMismatchError. A sum of the wrong length is not a test of that
- **On GitHub a job that is skipped by `if:` counts as passed,** and a workflow that is skipped by a path filter is waited for forever. A check that `main` asks for has to run for every pull request
- **GitHub lets a pull request use the caches of `main`, but `main` never those of a pull request.** So `main` has to build too
- **A squash merge on GitHub takes the address of the account as the author,** not the one set here. `gh pr merge --author-email` with the no-reply address prevents that, but GitHub refuses it ("Invalid email address") while the account setting "Keep my email addresses private" is off

## Testing and measuring

- **A test that reaches no line of its own is not a useless test.** 169 of 295 fast tests reach nothing that another one does not, and all but one of those read closely still checked something of their own. Read before deleting
- **Tests that start programs should start them side by side.** 9 and 10 of them one after the other took 0.22 and 0.33 s of the 0.2 s limit. One `cmd` for three links instead of three took 91 instead of 148 ms
- **The window title is no sign that a new file is loaded.** It comes with the tree, before any body, and a timing that waited for it closed every window at "0 of 60 bodies". The file in the cache folder is the sign
- **OCCT's shapes before the repair can lack half of the faces,** and still count as a body. Ask for `failed_faces()` before showing or timing an early version
- **"Failed" must never look like "nothing there".** An outline that could not be calculated came back empty, like a plane that misses the body, and a test accepted it
- **An expected value that was estimated is no expected value.** The test plate was said to have 44 faces and has 42. Count by hand from the construction
- **A comparison that skips zeros hides a complete failure.** All areas were 0, and the script reported no difference. A test against a known size found it
- **A new worktree lacks the files that git ignores:** the NIST and speed files, and three large generated models. Tests that need them fail. Copy `benchmarks/generated`
- **`cmd.exe` started by a path with `/` takes its own name for options.** `System32/cmd.exe /c echo 1` runs `md` and makes folders, so tests for bad answers passed. Start it as `cmd`, and have a good answer in the same test
- **A process that lives for milliseconds is missed by looking again and again.** A job object counts every process that was ever in it (`started` in `tools/network_check.py`)
- **A test that waits for "being worked out" passes once and then fails,** because the kernel's answer stays in the cache as `.mass`. `the_kernel_measures_for_the_app` deletes that file first
- **Counting pixels needs a large picture.** The area of a cut was 1.8 % off at 400 px, and right at 1600 px
- **Only the program that made a file may delete it.** The kernel deleted damaged cache files, a test gave it a STEP file in that place, and `benchmarks/generated/block.step` was gone. Now only the cache deletes
- **Whatever takes a shared lock needs a time limit.** An experimental kernel hung while it had the lock, and six jobs waited
- **A lock that is taken back at once starves everyone who polls for it.** One timing run kept three agents waiting for 17 minutes. Wait longer than one polling interval before the first try
- **A window station has a clipboard of its own.** So a test can check what other programs get to paste without touching the user's
- **All bodies of a cached model are in one mapped file.** Adding up the length of that block for each body made a 7 MB assembly weigh gigabytes, and its tab was put away at once. `Geometry::size` counts a body's own part
- **The PC is slower on battery, and also with the charger** when Windows' power mode is "Best power efficiency". `just test` takes 3.0 to 3.9 s then instead of 2.6, and up to 16 tests need more than 200 ms, at most 285. So the limit for one test is 400 ms. Before a timing, look at both
- **With the screen off and after hours of work the processor may stay at its base clock.** `just test` then takes 3.9 to 5.4 s instead of 2.7, and can miss its limit of 5 s without any fault in the code. `typeperf "\Processor Information(_Total)\% Processor Performance"` shows it: about 100 instead of more
- **The resting mouse changes a picture.** Windows opens every window a little further along, so something else lights up under the pointer. `viewers.py` switches off the window's input
- **With a locked screen, viewers that use OpenGL draw nothing.** `viewers.py` then times an empty picture of F3D, and Papa's viewer never finishes. Ours is not affected. Two models with pictures of the same size in bytes give it away
- **`frames` does not find the kernel for a STEP file,** because cargo puts test programs into a folder of their own. Copy the program beside a `kernel` folder and start it there
- **A viewer that crashes may only have been started in the wrong folder.** Foxtrot looks for its shaders where it is started
