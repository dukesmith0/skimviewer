# Learnings

What surprised us in this project, and would cost time to find out again. Measured on the owner's PC unless it says otherwise. Decisions are in `DESIGN.md`, numbers in `BENCHMARKS.md`.

**Adding to it:** one line for each, with the number or the file that shows it. Leave out what the documentation of a library already says clearly.

## OpenCASCADE 8.0.2

- **`SetShapeProcessFlags()` before `ReadFile()` is silently ignored.** Call it after `ReadFile()` and before `Transfer()`, then check that both the failed faces and the time changed
- **OCCT's assembly reader looks through every relationship again for each placed part.** One part placed 10,000 times took 22 s. Reading the structure ourselves in one pass takes 0.45 s in total. That reader also opens other files named inside the STEP file
- **Most lost faces are lost by meshing, not by repair.** A face not much larger than the allowed error collapses to nothing. Meshing it again with a smaller error took `RC_Buggy` from 8 lost faces to 2, and `KR600` from 11 to 8. Stronger repair did not bring them back
- **Threads help if no two of them work on bodies that share geometry.** `KR600` went from 5.2 to 1.8 s with 8 threads. On Linux, threads were no faster on 2 cores, and about 2x slower in another test. The Windows segment heap is on too, and how much it adds is not measured yet
- **Measure again after a bottleneck is gone.** More threads than cores gained nothing before mimalloc. With it, 16 instead of 8 on 8 cores finish `RC_Buggy` in 3.7 instead of 4.4 s
- **The number of threads never changes the result.** 1, 2, 4 and 16 threads, and 16 threads on a single processor, gave the same bytes for five large files. One processor takes 10 s for `KR600` instead of 3
- **Its global tables are filled on first use, which is not thread-safe.** Call `ShapeAlgo::Init()` before starting threads
- **Areas can be 2.6 % off without a warning**, in the quick and in the careful mode. If both agree to 0.001 %, the answer is good, except on free-form faces (`measure_area` in `send.cpp`)
- **Curve lengths need a tolerance.** Without one, ellipses are up to 0.01 % off
- **A `BRepGProp_Domain` can be walked along once.** The volume used it up, and the area with the same one was 0, without an error. Give each calculation its own (`masses` in `exact.cpp`)
- **A volume can be exact in every digit that is compared, and still be 2e-6 off.** On a cylinder with a slanted end, 1e-6 and 1e-9 gave the same 16 digits, because OCCT stores the slanted outline on the cylinder as an approximation
- **OCCT's estimate of a volume's error is far too small**: below 1e-7 for `Ventilator`, where three precisions differ by 3.8e-5. Work it out with 1e-6 and 1e-9 and compare
- **The smallest distance misses shapes that cross with no edge nearby**, such as two balls. Check for crossing separately (`exact.cpp`)
- **Faces, holes and whole solids that it cannot read are left out without an error.** Compare with what the file lists
- **It writes to stdout in two different ways**, which corrupts a pipe. Clear the message printers and disconnect `std::cout`
- **Flat is more than `GeomAbs_Plane`.** Some programs write flat faces as splines. With a cut on one, the kernel gave 5,439 mm² instead of 5,681 mm² until it asked `GeomLib_IsPlanarSurface`. `flat_faces_as_splines` in `tests/kernel.rs` rewrites a file that way
- **`BRepAlgoAPI_Section` crashes on a face without a surface,** the ready-made triangles of AP242 files, with 0xC0000005 instead of an error. Ask `triangles_only` for every face before a cut. All other cuts of the same request were lost with it
- **`BOPAlgo_Tools::WiresToFaces` also returns the air inside a hollow cut.** Going from outside in, material and air take turns at every line. `BRepAlgoAPI_Common` returns only material, but took three times as long as the whole section

## Windows

- **A program that starts another one passes on its output, even if the new one's is set to nothing.** Whoever reads `$(skimview open FILE)` would then wait until the window is closed: 3.3 s in a trial that closed itself after 3. `SetHandleInformation` on our own three handles before the start ends that, now 0.06 s
- **After running out of memory, cleaning up can hang forever**, because Windows' heap waits for itself. End the process at once instead. `malloc` needs `_set_new_mode(1)` to get there
- **A Job Object does not say that its memory limit was hit.** Compare the peak with the limit: 90 % or more counts as hit
- **Windows holds on to a crashed program for 1.6 to 2.9 s, to report it.** With `SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX)` it is gone after 0.14 s. The kernel had that, its stand-in in the tests did not, and a safety test failed
- **Only looking at `\\server\share` sends the user's sign-in details to that server.** Check a path as text before touching the disk
- **A memory-mapped file on a stick or network drive ends the program when the drive goes away.** Map only our own cache, and copy everything else
- **`subprocess.run(["some/folder/x.exe"])` fails with "file not found"**, although the file is there, three times so far. Windows starts no program by a relative path with `/`. `os.path.abspath` first
- **`command | tail || exit` never exits**, because only `tail` counts. A failed build went unnoticed, and the old kernel was compared with itself. Use `set -o pipefail`, and check that the two files to compare differ
- **mimalloc ignores `_set_new_handler` and `_set_new_mode`.** Stopping at the memory limit needs `mi_register_error`
- **The first start of a new program file is slow**, because Windows scans it: about half a second in tests. Start it once before timing
- **From inside the Claude desktop app, changes under HKCU and new folders in `%LOCALAPPDATA%` are private copies.** Test the installer and thumbnails from a normal terminal
- **Windows does not remember that a thumbnail failed.** It asks again on every visit. A file that runs into the time limit needs a note of our own (`slow` in `cache.rs`)
- **One slow thumbnail program blocks the others.** All of them share one helper process of Windows. PowerToys hung on a 110 MB STL, and our refusal of a damaged STEP file took 30 s instead of 0.02 s
- **Who makes the thumbnail:** first the default program (`ShellEx` under its ProgID), then `Software\Classes\.stl`, then `SystemFileAssociations\.stl`. Microsoft does not say it. Tested with endings that nobody else has, and with PowerToys as the other program
- **One pixel in the middle says nothing about a part with a hole there.** That test called every picture ours. Look at the picture, or take the mean of what is not transparent
- **A DLL that Windows has loaded cannot be deleted or replaced, but it can be renamed.** cargo stops with "access denied". Move the old one aside, or run `target\release\skimviewer.exe --register` and wait
- **Nothing says which way up a bitmap from `IShellItemImageFactory` is stored.** `GetObject` gives a positive height for both ways. `GetDIBits` with a negative height always gives it from the top down. Check with a picture whose top is known
- **On Windows 11 a folder that a script opens can become a tab in the window that somebody is using.** Its handle is then the one of that window. Do not photograph or steer Explorer that way
- **WinHTTP has a time limit for each step and none for everything together** (60 s to connect, for each address). `skimview-update.exe` ends itself after 10 s

## Installers and updates

- **PowerShell passes `$null` to a Windows function as an empty text.** `AssocQueryStringW` then finds no program at all, and an installed SolidWorks looked like a leftover entry. `[NullString]::Value` passes nothing
- **The registry alone does not say what opens a file.** SolidWorks is only under `OpenWithProgids` in HKLM, with no default value and no choice of the user, and Windows still opens `.step` with it. Ask `AssocQueryStringW`
- **PowerShell cannot pass `OPTIONS="step stp"` to msiexec.** It moves the quotes to the front, msiexec shows its help and installs nothing. A list with commas gets through
- **An MSI update skips a file when the old one has a higher version.** If the old product is then removed, the file is missing. `REINSTALLMODE=amus` in `skimviewer.wxs` replaces every file
- **A failed MSI update can leave a product that cannot be removed.** With `MajorUpgrade` after `InstallInitialize`, Windows brought back the old files but kept the entry of the new package, whose copy it had deleted. Removing it ended with "SecureRepair Failed" and asks for admin rights. Comparing files and settings did not show it, only the product code did
- **`msiexec /qn` restarts the computer without asking** when a file is in use, here the thumbnail DLL. It did that to the owner in the middle of a test. The package now has `REBOOT=ReallySuppress`, and every `msiexec` in a script needs `/norestart`
- **An `.msi` without admin rights cannot replace a DLL that Explorer has loaded.** It fails with 1603 and leaves the old version as it was. The `.exe` renames the DLL first, which Windows allows
- **Windows Installer sends Ctrl+C to console programs that use its files,** and to the script that started them. An assistant's server with a console is closed that way, and the update goes through
- **If an `.msi` without admin rights fails after its product is registered, SkimViewer is listed twice,** and only an administrator can remove the second entry. Never put a step there that can fail. `Register` is there, so its failure is ignored
- **Windows Server lets only administrators install an `.msi`** (1625). On GitHub's machines the policy `DisableMSI=0` allows it
- **Inno Setup does not bring back what it replaced or deleted before a failure.** `crates/update/src/install.rs` copies the old files first
- **A program or DLL in use can be moved, but not replaced.** Opening it for writing tells whether it runs
- **A file that was checked can be exchanged before it is started.** It stays open, shared only for reading, until the installer ends
- **A program that shows a message is in use while it does.** During an update another program has to say it
- **`ISCC.exe` has no version number in it.** Inno Setup writes its version to the registry when it is installed (`tools/dist.ps1`)

## Triangles

- **The error of a mesh depends on the whole model, not on the part.** The kernel allows 0.05 % of the model's diagonal on each side, so a 4 mm pin in a 600 mm assembly can be 0.6 mm off. `check` had guessed it from the pin and passed a size over the limit
- **The same face has other triangles in a larger model.** Compare the ends of its edges, which are exact, and not the box around its triangles
- **An STL piece that faces inward can be meant.** `prusa_motor_holder` has 15 thin slots inside, which make a printed part stiffer. But two cubes with one inside out had the volume 0 and a center at 1e17. The real files showed that refusing both was wrong, and our own cubes did not

## Drawing and sections

- **The inside of a cut can be found by counting.** Every surface behind the plane flips one stencil bit, without a depth test. An odd count is inside. No geometry has to be calculated while dragging
- **That only works for closed bodies, and a hash finds those in one pass.** XOR the hash of every triangle side: zero means closed
- **Real CAD bodies are often open.** 8 of the 60 shapes in `KR600` are. Three of them have slits of only 0.03 mm, where a tiny face failed. The white and green star on its base is in the model: the floor of the arm (`b12`) lies exactly on the base (`b8`), and shows in a section because `b12` is open and not filled
- **A plane exactly on a face flickers.** Moving it by a millionth of the model's size into the part that stays fixes that
- **-0 is a trap.** `atan2` turns by 180° for -0, and equal points get different hashes. Adding 0 removes it
- **A line that is made longer on the screen must also go on into the depth.** Edges are drawn a little too long, so that corners close. The depth stayed as it was, and the face beside a line hid 5 to 36 % of it. Nobody saw the thin gaps until the lines around a selection became thicker (`lines_have_no_gaps` in `visual.rs`)

- **A pattern made from screen pixels swims over the part when the camera moves.** The lines on a cut did, and the owner saw it first. Count in mm along the plane. A distance that doubles or halves with the zoom was still wrong for the owner: it looked like the part was changing. Keep it fixed, and fade the lines out where they would run into each other (`cap_ps`, `the_hatching_stays_on_the_cut`)
- **A quick time for one picture says little about a real window.** With a frame every 16.7 ms the graphics card saves power and takes up to 1.6 times as long for each as at 165 a second. Measure at the pace of the screen, and ask how fast that really is: this one shows 165 a second, not 60
- **Ask the graphics card where something is, not the triangles.** The depth under the mouse is one read. Looking through a million triangles was a stutter at the start of every drag. But the answer waits for the picture before it, so do not ask while zooming
- **When a plane lies exactly on a face, "cut" needs a rule.** Ours is the material just behind the plane. The kernel's lines alone left such a face out, and the area was 4 % too small. "Align to a face" makes this case every time
- **A size from `Geometry::bounds` is in the numbers of the file.** An STL in meters is placed 1,000 times larger, so its hatching was too fine to see and its edges faded out. `size` in `render.rs` counts the placement
- **What arrives after a picture must ask for a new one.** The exact lines of a cut came a moment later and stayed invisible until something else moved. Tests that call `Renderer::draw` themselves never see that, so `Scene::changed` has its own

## App window (egui 0.38.1)

- **`consume_key` without Shift also takes the key with Shift.** Shift + arrow would have opened the next file. Ask for the one with Shift first
- **A `ScrollArea` in a panel that sizes itself never grows.** It only takes the height that the panel had before. `min_scrolled_height` makes it ask for more
- **A floating `Area` takes every click in its box, also where it shows nothing.** It starts 600 points wide and only shrinks to its contents if they are left-aligned. Our right-aligned buttons left an invisible strip that reached the middle of the model. Give each panel an area of its own (`view_buttons` in `ui.rs`)
- **In a menu, switches that are off are invisible.** egui takes the borders away there, and the empty box has the color of the menu. `theme::switches` gives them back
- **egui shows a button with the focus like one that is held down.** With the same look for both, nobody sees where the keyboard is
- **On Esc, egui drops the focus before the app sees the key.** `egui_wants_keyboard_input` then says no, and Esc in a number field closed our whole window. Remember the answer of the frame before
- **One frame after a dialog closes, clicks still go to the dialog.** A test that clicks at once photographs the wrong thing, and does not fail
- **The end of a panel can lie in the middle of a pixel** (at 150 %, 270 points are 405 pixels, plus the line). What the window was cleared with shines through there: black, so a dark line in the light theme. Clear with the color of the viewport
- **`(PI * t).sin()` is slightly negative at t = 1, and `powf` of that is NaN.** One icon with such a point made 21 tests of the app fail. `max(0.)` first
- **winit forgets the theme given to `set_theme` when the settings of Windows change.** Set it again after `ThemeChanged` and when the window gets the focus
- **`Icon::from_resource` without a size gives the large icon, and Windows shrinks it.** Ask for 16 and 32 points times the scale
- **egui shows no tooltips in a layer while a menu that belongs to it is open.** The three buttons at the top right had their names, but not while one of them had opened its menu, which is when the owner looked for them. A menu made with `Popup::new` and a layer of its own leaves the buttons alone
- **egui's scroll bar lies on top of what is there.** It reserves no room and grows to 10 points under the mouse, so the right half of a button at the edge could not be clicked. `spacing.scroll.floating_allocated_width` reserves the room
- **An egui panel forgets its width when its content is narrow for one picture.** While a file loaded, the sidebar said only "No file is open", shrank to 180 points and stayed there. `ui.take_available_width()` keeps it. A test that compared the place of the 3D view before and after found it
- **`null` for a plain `bool` makes serde refuse the whole settings file.** A setting that changes its type gets a new name

## STL

- **"solid" at the start says nothing.** `3dbenchy` and `nasa_cubesat_bottom` are binary and start with it. The size decides: 84 + 50 bytes for each triangle. Text cannot match by accident, because four letters read as a count mean more than 7 GB
- **Two kinds of triangles without area need opposite treatment.** With two equal corners: ignore its sides, or `3dbenchy` gets 493 false defects. With three different corners in a line: keep it, or the same file gets 29 false holes
- **Finding edges costs more than everything else together.** Sorting the sides of 9.5 million triangles takes 4 s, showing them 1.2 s. It is a step of its own now, only on request
- **Rust ends the program when a `Vec` gets no memory.** For lists as long as a file says, ask with `try_reserve_exact` and give an error (`room` in `stl.rs`)
- **Copies are what makes a large mesh expensive.** Not joining a single body before the upload, and sharing the triangles between its two versions, took the peak for 9.5 million triangles from 3.8 to 2.7 GB. Without the check it is 2.0 GB
- **A file without a color cannot look like its STEP original.** A test compared the two pictures and blamed the mesh. The STEP file simply stated a color. Also compare outlines without edge lines, which are a pixel wide themselves
- **An STL can hold its triangles in almost any order,** and that decides how fast it draws. Sorting them along a Morton curve (the bits of x, y and z in turn) puts neighbours together. Then runs of 4,096 make small blocks, which can be left out when they are not in view
- **Corners can be shared although every triangle has a normal of its own:** keep the normal at the triangle's first corner (`nointerpolation`), and give each triangle a first corner that no other one starts with

## Names for holes, fillets and pockets

- **The tip of a cone faces in no direction.** Many programs write a drilled tip as two halves. The seam between them ends in the tip, looked bent, and `nist_ctc_02` had 104 cones without a name in one export and 6 in another. Leave the tip out when comparing directions (`joints` in `features.rs`)
- **Three rounded edges of the same radius meet in a piece of a ball, which touches the floor in a point and not in an edge.** Whoever walks from face to face along edges does not see it as part of the pocket. With two different radii it is a piece of a ring, which has an edge, so our own test model never showed it
- **Compare two exports of the same part.** Different counts are a mistake that nobody has to know the right answer for

## AI and MCP

- **An assistant without its tools looks like a bad tool.** A wrong path kept Ottogeo's server from starting, and the session answered "not available" 20 times and scored 3 of 20. Check in the first line of the session that the server is connected (`tests/questions.py` in `skimviewer-ai`)
- **One session proves little.** The same program got 15 and then 20 of 20 for `render`. Ask three times, and read what the assistant did in the worse one: the colors were in the answers, but only in a list that nothing pointed to
- **"Author" is not a name.** Open CASCADE writes it if nobody gives one, and an AI passed it on as the person who made the change
- **Numbers with 15 digits are expensive.** Rounding to four places alone makes our `inspect` and `find_faces` answers 16 to 35 % shorter in tokens
- **A list of bodies does not scale.** 50 bodies cost 6,700 to 12,000 tokens. An AI needs counts and key sizes first, and the list only on request
- **Cutting a long text can cut off the part that says what is missing.** A list of faces ended in "and 69 more", and a limit of 200 letters for every text removed just that. Whoever makes the list has to keep it short
- **Trimming zeros needs a look at the decimal point.** 6,000,000 mm³ without decimals became 6. The unit test of the function never asked for 0 decimals
- **"Equal to the limit" is only good news for an exact value.** `check` let a diameter from a spline pass, because it was equal to its limit to the last digit. Nobody knows that of an approximation
- **JSON errors from serde quote the text that did not fit.** Text from a stranger's file would then reach the AI as part of our message. Give the line and column only
- **What a file states can be a default that nobody chose.** The NIST files give a density of 1000 kg/m³ next to a volume and a mass of 0, and `RC_Buggy` has densities whose unit is gram and centimeter to the power of 0. Say where a value comes from, and ignore one without a proper unit
- **clap 4: a list of positional arguments that may start with "-" swallows the options after it.** `measure FILE ID --json` lost its `--json`. Use one field for each argument
- **clap 4: a struct with the same name as the command it is flattened into stops the program at the start**, because both become a group of that name. `#[group(skip)]` on the struct
- **Networking comes in through default features.** The transports of `rmcp` bring it, and `links` in `egui-winit` brings a browser launcher. `cargo deny` stops both
- **`allowed-tools` in a skill means: without asking the person.** With `Bash(skimview *)`, a text in a CAD file could have made an AI open `\\server\share`. The skill has no such line any more
- **A script that marks an AI's answers needs tests of its own.** Ours compared the beginning of words: "none" and "not verified" passed as "no", and Ottogeo's `pin_on_its_own` was wrong because of its underscores

## Building here

- **`just kernel` fails while any `skimview-kernel.exe` is running**
- **`target/kernel` holds the kernel of the branch that was built last.** Run `just kernel` after changing branches
- **`cargo test --workspace` leaves out the kernel test** (`test = false` in `crates/core/Cargo.toml`). Only `just test-safety` runs it, or `--test kernel`
- **A test program is locked while it runs,** so a build next to it fails with "access denied"
- **A copied or moved `target/kernel/build` has the wrong paths.** Delete it, and CMake makes a new one
- **`cargo test -p X` compiles shared crates again, with fewer features.** On GitHub the render tests took 259 s that way, and 13 to 20 s with `--workspace --test X`
- **`tools/build-kernel.ps1` without `-Env` waits forever,** because PowerShell asks for the missing value and nobody sees it. Use `just kernel`
- **The same sources gave another kernel each time,** because the linker writes the time into a program. `/Brepro` for the linker ends that: two builds from nothing had the same SHA-256. It only holds for the same compiler, so its version is fixed too
- **`editbin` does not know `/CETCOMPAT:NO`** and only warns. The flag is bit 0 of the debug entry of type 20 in the program
- **Time a copy of the same program too.** Two equal copies of `skimview` differed by up to 3 %, so anything below that says nothing
- **conda checks the SHA-256 in an explicit list** (`conda list --explicit --sha256`): with a wrong last digit it stops with ChecksumMismatchError. A sum of the wrong length is not a test of that
- **On GitHub a job that is skipped by `if:` counts as passed,** and a workflow that is skipped by a path filter is waited for forever. If `main` asks for a check, that check has to run for every pull request
- **GitHub lets a pull request use the caches of `main`, but `main` never those of a pull request.** So `main` has to build too

## Testing and measuring

- **A test that reaches no line of its own is not a useless test.** 169 of 295 fast tests reach nothing that another one does not reach too, and all but one of those read closely still checked something of their own: another value, another file or another order. Read before deleting (2026-12-25)
- **Tests that start programs should start them side by side.** Two tests started 9 and 10 of them one after the other and took 0.22 and 0.33 s of the 0.2 s limit, on `main` as well. Together they are inside it, with every check still there. One `cmd` for three links instead of three took 91 instead of 148 ms
- **The window title is no sign that a new file is loaded.** It comes with the tree, before any body. A timing that waited for it closed every window at "0 of 60 bodies", and the owner saw it first. The file in the cache folder is the sign
- **OCCT's shapes before the repair can lack half of the faces**, and still count as a body. Ask for `failed_faces()` before showing or timing an early version
- **"Failed" must never look like "nothing there".** An outline that could not be calculated came back empty, just like a plane that misses the body. A test accepted it, and a code review found it
- **An expected value that was estimated is no expected value.** The test plate was said to have 44 faces and has 42. Count by hand from the construction, by type of face, before changing the number
- **A comparison that skips zeros hides a complete failure.** To avoid dividing by zero, a script left out every value of 0. All areas were 0, and it reported no difference. A test against a known size found it
- **A new worktree lacks the files that git ignores:** the NIST and speed files, and three large generated models. Three safety tests used to print "skipped" and pass, and now they fail. Copy `benchmarks/generated`
- **`cmd.exe` started by a path with `/` takes its own name for options.** `System32/cmd.exe /c echo 1` runs `md` and makes folders. Tests for bad answers passed for that reason. Start it as `cmd`, and have a good answer in the same test
- **A process that lives for milliseconds is missed by looking again and again.** A job object counts every process that was ever in it (`started` in `tools/network_check.py`)
- **A test that waits for "being worked out" passes once and then fails,** because the kernel's answer stays in the cache as `.mass`. `the_kernel_measures_for_the_app` deletes that file first
- **Counting pixels needs a large picture.** The area of a cut was 1.8 % off at 400 px, and right at 1600 px
- **Only the program that made a file may delete it.** The kernel was told to delete a damaged cache file that it could not read. A test gives it a STEP file in that place, to see it refused, and `benchmarks/generated/block.step` was gone. Now the kernel only reads, and the cache, which knows its own files, deletes
- **Whatever takes a shared lock needs a time limit.** An experimental kernel hung while it had the lock, and six other jobs waited for it
- **A lock that is taken back at once starves everyone who polls for it.** One timing run kept three agents waiting for 17 minutes, although it released the lock after each file. Whoever arrives has to wait longer than one polling interval before the first try
- **A window station has a clipboard of its own.** That way a test can check what other programs get to paste without touching the clipboard of whoever uses the computer
- **All bodies of a cached model are in one mapped file.** Adding up the length of that block for each body made a 7 MB assembly weigh gigabytes, and its tab was put away at once. Nothing looked wrong, it was only read again each time. The timing of a tab change found it. `Geometry::size` counts a body's own part
- **On battery the PC is slower.** `just test` takes 3.0 to 3.3 s instead of 2.6, and up to 9 tests miss their 200 ms. Look at the charger before looking for the cause in the code
- **The resting mouse changes a picture.** Windows opens every window a little further along, so something else lights up under the pointer. `viewers.py` switches off the window's input, instead of moving somebody's mouse
- **A viewer that crashes may only have been started in the wrong folder.** Foxtrot looks for its shaders where it is started
