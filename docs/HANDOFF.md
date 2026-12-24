# Handoff

Written on 2026-12-24 for a session with no other context. Read in this order: `CLAUDE.md` (rules), this file, `DESIGN.md` (the approved spec), `docs/STATUS.md` (what works, decisions, measured numbers), `docs/perf.md` (timings).

## Where the work is

| | |
|---|---|
| Folder | `C:\Users\craigs\source\projects\skimviewer` |
| Branch to open | `step-5-section` |
| `main` | Steps 0 to 4, complete, all checks passed. Pushed |
| `step-5-section` | `main` plus the Step 5 drafts. Pushed |
| Worktrees, stashes | none |
| GitHub | https://github.com/dukesmith0/skimviewer, private. Only the owner makes it public |
| Running in the background | nothing |

**Current step: 5, the section view.** Steps 6 (STL, export, preferences), 6b (Explorer thumbnails), 6c (icons and themes) and 7 (installer, README, draft release) have not been started.

## The brief, in short

The owner approved `DESIGN.md` and asked for all of it, Step 0 to Step 7, in order, without stopping for approval. Steps that ask for a choice take the sensible option and log it in `docs/STATUS.md`.

- **After each step:** full tests, code review, Ponytail review, merge to `main`, push, update `docs/STATUS.md` with measured numbers against the targets, then start the next step
- **Stop and ask only for** what DESIGN.md lists under "Working without the owner": money, admin rights or a credential; deleting work that is not yours; making the repository or a release public; a finding that breaks the architecture in section 2
- **A missed speed target does not stop the work:** record it, try at most two more ideas, move on
- **At the end, show the owner:** the results table, sample renders, what missed its target, how to install it, and a table of time, triangles and defects for the STL files against `expected.json`

## Step 5: what is done, half done and next

Plan with the decisions and interfaces: `docs/superpowers/plans/2026-12-24-step-5-section.md`. Its interface block is older than the code: the type is `skimview_core::section::Section`, and the outlines come from `load::outlines`.

| Part | State |
|---|---|
| `crates/core/src/section.rs`: the plane, "is this body closed", grouping of bodies, with unit tests | written |
| Shaders and `render.rs`: clipping, filled and hatched cuts, ghost, picking on a cut | written |
| `--section NX,NY,NZ,OFFSET` in the CLI, `section` in MCP `render`, facts about the cut in the JSON | written |
| Kernel command `section EXACT CUT...`, `load::outlines`, `Id::Cut` (`b3.c5`), measuring on `scene.outline` | written |
| Tests for all of the above, apart from the unit tests in `section.rs` | **missing** |
| The app: button, panel, handles, aligning, outlines | **not started**, design below |

Checked once on 2026-12-24: the kernel and all of the Rust code compile, clippy is clean, the fast tier passes, and all 22 reference pictures are unchanged. `nested_boxes` cut at `0,0,1,0` is filled and hatched correctly in all three colors. `KR600` cut at `0,-1,0,0` works too, with two open questions:

- 5 of its 22 cut bodies stay open: b2, b4, b12, b17 and b19. One is a large green casting. Find out whether these are the bodies with the 8 failed faces. If a face under 1.6 mm keeps a whole casting open, or if `closed` is wrong about a good body, that needs a better answer
- A white and green star shows on top of the base. It looks like two faces in the same plane. Not checked whether it is there without a section

**Never run:** the kernel command `section`, `load::outlines`, measuring on an outline, the ghost, and MCP with a section. No review has been done.

**Exact next action:** on `step-5-section`, run `just build`, then `target/release/skimview.exe render benchmarks/generated/nested_boxes.step -o target/visual/cut.png --section 0,0,1,0` and look at it. Then write the tests of task 1 in the plan (areas of the cut through `nested_boxes`: 1100, 700 and 400 mm², an open shell stays open, a plane beside the model changes nothing, mirrored copies, overlapping bodies), look at the pictures, and go on with tasks 2 to 4.

**Design for the app** (thought through, not written):

- `App.section: Option<Section>`, passed on in `view()`, cleared in `show()`. The button `Section` sits beside `Views` and `Display`. A new section goes through the middle of the model, with the X, Y or Z direction that points most toward the viewer
- Panel: offset, two angles of the normal, X, Y, Z, Flip, Reset, Ghost, and "Align to a face". Changing an angle turns the plane around the model's middle, projected onto the plane
- Align is a new `Tool`: the next click on a flat face gives `Section::at(outward normal, a point of the face)`, on a cylinder a plane through its axis that faces the viewer. `measure::describe` shows how to get the outward normal. Then back to `Select`
- Handles are drawn with the egui painter at a fixed size on screen: one arrow along the normal, and two rings around `Section::axes()`. They are checked before the other tools when a drag starts. Movement is the mouse path projected onto the arrow, or onto the ring's tangent where it was grabbed. If the arrow points at the viewer, use up and down instead
- Outlines: when the mouse button is up and the plane or the visible bodies have changed, a thread calls `load::exact`, then `load::outlines` for the bodies in `Scene::cuts()`. Same body and same plane in the body's own coordinates are asked once. The answers go into `scene.outline`. Moving the plane clears them, and drops every `Id::Cut` from the selection and the measurement
- Draw and pick outlines only if the cut faces the viewer, because then nothing can be in front of it. Pick them in 2D, before asking the renderer
- `Id::Cut` is never read from text, so the CLI and MCP cannot name one. They also have no ghost

**Check before calling Step 5 done:** a plane exactly on a face; looking along the plane; a cut while the file is loading; opening another file with a section on; far from the origin and 0.1 mm parts; the time for a picture with 10,000 cut bodies; outlines of a mirrored part. Pictures without a section must stay the same to the byte.

## Decisions from the chat that are not in DESIGN.md or CLAUDE.md

- **Run every test, build check and timing in the background**, also the fast ones. The owner asked for this. Never run anything else during a timing
- **Commits:** no Co-Authored-By line and no AI as author or contributor (the owner's global CLAUDE.md). One commit per milestone. The author address is the GitHub no-reply one, already set in this repository
- **Ponytail level is `lite`:** build what was asked, name the smaller option in one line. Final answers end with one or two lines on what was skipped or not checked, and any risk
- Superpowers for the workflow, but skip brainstorming. A plan per step goes into `docs/superpowers/plans`
- Subagents and worktrees are allowed for work that shares no files, and for the code reviews
- The release on GitHub stays a draft
- Look up a library in Context7 or in its unpacked sources before writing code against it
- STL benchmarks, Explorer thumbnails, icons and themes came later in the chat. All three are written into DESIGN.md (sections 5, 10, 12 and Steps 6, 6b, 6c). The owner marked icons and themes as "for later", so they come after 6b
- From the reference page for the thumbnails (Papa's Best STL Viewer): Left and Right for the next file, Esc to close, and remembering the window's place are built

All decisions about the product itself are in the table in `docs/STATUS.md`.

## Needed from the owner

**The icon set is incomplete.** `assets/skimviewer-icons` only holds `preview/`, twice (the second copy is in a nested `skimviewer-icons` folder). The `.ico` files, `installer/`, `svg/` and README.md are missing, and no other copy was found in the user's Downloads, Desktop, Documents or `source` folders. `preview/` must never be shipped. Step 6c can build the themes without them, but not the icons. Do not draw or rescale replacements.

## Known misses and open points

- First body of a new large file: 1.05 s (`KR600`) and 1.28 s (`RC_Buggy`), target 1 s. The numbers came from a throwaway script that read the kernel's output and noted when the first body record arrived
- MCP picture of 10,000 bodies with face labels: 60 ms median, target 50 ms. Both extra ideas are used
- `plate_5000_holes` never finishes. The time limit stops it, as DESIGN.md expects
- Screen readers get nothing from the app. egui's accesskit support was left out
- Inno Setup is not installed yet. Step 7 needs it (`winget install JRSoftware.InnoSetup`, per user)

## Commands

Tools are not on the PATH of a new shell. In Git Bash:

```bash
export PATH="$HOME/miniforge3/envs/skimviewer/Library/bin:$HOME/miniforge3/envs/skimviewer/bin:$HOME/.cargo/bin:$PATH"
```

| Command | Does | Takes |
|---|---|---|
| `just build` | Kernel and release build | 10 s to minutes |
| `just kernel` | Only the C++ kernel, into `target/kernel` | 10 to 20 s |
| `just fixtures` | Builds, then saves the small models for the fast tests. After any change to the kernel or the cache format | 30 s |
| `just test` | Fast tier, 5 s together and 200 ms each | about 1 s |
| `just test-visual` | Pictures, then look at them in `target/visual` | 2 s |
| `just accept` | Saves the pictures as references. Only after looking at every one | 2 s |
| `just test-safety` | Real kernel: crashes, hangs, memory limits, damaged files, no network, licences | 1 to 2 minutes |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | Lint. Must be clean | 10 s |
| `python benchmarks/correctness_check.py` | All 39 NIST and speed files against reviewed values. Needs the release build | 1 minute |
| `just bench --sets speed,generated --variant "..."` | Load timings into `benchmarks/results/latest.json`. `python benchmarks/bench.py show FILE` prints them | minutes |
| `python benchmarks/app.py time FILE...` | Start and reopen times of the app, processor use when idle | 20 s for each file |
| `python benchmarks/mcp_time.py FILE...` | MCP render times | 10 s for each file |

**Before a merge:** `just fixtures`, clippy, `python benchmarks/correctness_check.py`, `just test-safety`, `just test-visual`, and `just test` last and alone, because its 200 ms limit fails when the PC is busy.

`benchmarks/speed`, `correctness`, `stl` and `results` are only on this PC, ignored by git, and read-only except for `results`.

## Traps

- `just kernel` fails while any `skimview-kernel.exe` is running
- `target/kernel` holds the kernel of the branch that was built last. Run `just kernel` after changing branches
- A test program is locked while it runs, so a build next to it fails with "access denied"
- OCCT's area of a face can be 2 % off without saying so. See `measure_area` in `kernel/src/send.cpp` and `docs/perf.md` before touching it
- `SKIMVIEW_CACHE` moves the cache, `SKIMVIEW_SOFTWARE=1` draws without the graphics card. The tests use both
- Registry changes under HKCU, and new folders in `%LOCALAPPDATA%`, are private copies when made from inside the Claude desktop app. Test the thumbnails and the installer from a normal terminal

## Ottogeo

No Ottogeo work was started. The name first came up in the request for this handoff, and nothing in this repository belongs to it.
