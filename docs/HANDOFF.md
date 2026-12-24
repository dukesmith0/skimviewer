# Handoff

Written on 2026-12-24 for a session with no other context. Read in this order: `CLAUDE.md` (rules), this file, `DESIGN.md` (the approved spec), `docs/STATUS.md` (what works, decisions, measured numbers), `docs/perf.md` (timings), `docs/learnings.md` (traps, before touching OCCT, Windows or STL code).

## Where the work is

| | |
|---|---|
| Folder | `C:\Users\craigs\source\projects\skimviewer` |
| Branch to open | `step-6a-analysis`, in the worktree `.claude/worktrees/step-6` |
| `main` | Steps 0 to 6, complete, all checks passed. Pushed |
| Not committed yet | Whatever `git status` shows in that worktree, from Step 6a |
| Prepared, not committed | `.claude/worktrees/later`, branch `steps-6b-6c-7`: plans for 6a, 6b, 6c and 7, and first code for the thumbnails, the theme colors, the installer, the license list and the README. None of it is built yet, because it needs Step 6 |
| GitHub | https://github.com/dukesmith0/skimviewer, private. Only the owner makes it public |
| Running in the background | Nothing. The research agents are done, see "Experiments" below |

**Current step: 6a, analysis in the CLI and MCP.** Then 6b (Explorer thumbnails), 6c (icons, themes and menus) and 7 (installer, README, draft release). **Last of all, the comparison with other programs** for `docs/benchmarks.md`: F3D, Foxtrot, Papa's Best STL Viewer and Ottogeo. The owner decided on 2026-12-24 that our own work comes first.

## The brief, in short

The owner approved `DESIGN.md`, and on 2026-12-24 its changes for speed and analysis. They asked for all of it, Step 0 to Step 7, in order, without stopping for approval. Steps that ask for a choice take the sensible option and log it in `docs/STATUS.md`.

- **After each step:** full tests, code review, Ponytail review, merge to `main`, push, update `docs/STATUS.md` with measured numbers against the targets, and all other information files as listed in `CLAUDE.md`, then start the next step
- **Stop and ask only for** what DESIGN.md lists under "Working without the owner": money, admin rights or a credential; deleting work that is not yours; making the repository or a release public; a finding that breaks the architecture in section 2
- **A missed speed target does not stop the work:** record it, try at most two more ideas, move on
- **At the end, show the owner:** the results table, sample renders, what missed its target, how to install it, and a table of time, triangles and defects for the STL files against `expected.json`

## Next action

Step 6a, by its plan `2026-12-24-step-6a-analysis.md`, which is in the worktree `later` under `docs/superpowers/plans` until it is copied. First the shared requests for the CLI and MCP, then `inspect` under 2 KB, then the other tools, each with its 20 questions.

**Settled in Step 5, in case somebody asks:** pictures without a section are the same to the byte as before. 8 bodies in `KR600` really are open: 5 have gaps of up to 96 mm although no face failed, and 3 have slits of 0.03 mm where a tiny face failed. The white and green star on its base is in the model: the floor of the arm (`b12`) lies exactly on the base (`b8`), and one only sees it in a section, because `b12` is open and its cut is not filled.

## Experiments

The owner asked for these on 2026-12-24, and to check the agents' work. An idea is only adopted if it wins by more than runs differ from each other, with the same faces, triangles, IDs and values. Repeat the main claims before adopting anything.

| Question | Report |
|---|---|
| Ottogeo: which features of this MCP server are worth having? | `docs/ottogeo-report.md`, done. Confirmed in its source so far: volume and area without a precision, boxes too large around curved faces, thickness measured in the wrong direction. Still to repeat before Step 6a: the answers and times. It does not finish `plate_5000_holes` within 2 minutes either. Its server and scripts are in `benchmarks/results/tools/ottogeo`, and the 20-question tests need them |
| mimalloc in the kernel, and the first body in under 1 s | `mimalloc/report.md`, done, repeated and **built** |
| Several kernel processes, and visible bodies first | `workers/report.md`, done. The processes lost. Hidden bodies last is **built** |
| meshoptimizer for STEP and STL meshes | `meshopt/report.md`, done. Skipped, and recorded in `docs/perf.md` |

The reports, the prototypes and earlier kernels to compare with are in `benchmarks/results/tools`, which git ignores. So are Ottogeo itself, and for the comparison at the end F3D 4.0.1 (`f3d-download`), Foxtrot's source (`foxtrot`, not built) and Papa's viewer (`papa`). `benchmarks/viewers.py` times them all in the same way, but has not run yet.

Every build and every timing takes the lock `benchmarks/results/.lock` first, so that they never overlap. `benchmarks/bench.py` does that by itself, and refuses to start inside `locked.py`. For everything else there is `benchmarks/results/tools/locked.py`: `python locked.py LOCKFILE PROGRAM ARGS...`. It stops a program that keeps the lock for more than 20 minutes (`LOCK_LIMIT`, in seconds)

## Decisions from the chat that are not in DESIGN.md or CLAUDE.md

- **Run every test, build check, timing, multi-line command and wait loop in the background**, also the fast ones. The owner asked for this. Never run anything else during a timing
- **Commits:** no Co-Authored-By line and no AI as author or contributor (the owner's global CLAUDE.md). One commit per milestone. The author address is the GitHub no-reply one, already set in this repository
- **Ponytail level is `lite`:** build what was asked, name the smaller option in one line. Final answers end with one or two lines on what was skipped or not checked, and any risk
- Superpowers for the workflow, but skip brainstorming. A plan per step goes into `docs/superpowers/plans`
- Subagents and worktrees are allowed for work that shares no files, and for the code reviews
- The release on GitHub stays a draft
- Look up a library in Context7 or in its unpacked sources before writing code against it
- STL benchmarks, Explorer thumbnails, icons, themes, speed experiments and analysis came later in the chat. All are written into DESIGN.md (sections 3, 5, 9, 10, 12 and Steps 5b, 6, 6a, 6b, 6c)
- Try to meet the speed targets, but quality comes first
- 2026-12-24: icons instead of words for the tools in the bottom bar (pointer, hand, dashed box, ruler), in one style, and a UI review with the skill `ui-ux-pro-max:ui-ux-pro-max`. Both in Step 6c, see its plan. Views, Section and Display at the top right become icons too
- 2026-12-24: edges and holes of STL files are not looked for by default, only as an option
- 2026-12-24: the owner asked for an audit of the menus and of how to ship. It is `docs/menus-and-shipping.md`. The owner has the summary, and has not answered yet. Build it like that unless they object
- Context7 may be used to look things up
- Geometry code taken from Ottogeo goes into our kernel program and is credited in `THIRD_PARTY_NOTICES.md`. Its Node server stays out
- From the reference page for the thumbnails (Papa's Best STL Viewer): Left and Right for the next file, Esc to close, and remembering the window's place are built

All decisions about the product itself are in the table in `docs/STATUS.md`.

## Needed from the owner

Nothing now. Making the repository or a release public is the owner's decision, and so are code signing and winget. The end of `docs/menus-and-shipping.md` has a suggestion for each.

## Known misses and open points

- Step 6a: a volume good to 1e-6 needs OCCT's precision at 1e-9, not 1e-6. On `Ventilator` even that does not settle (3.8e-5 between three settings, while OCCT reports less than 1e-7). From the Ottogeo report, not repeated yet. So `inspect` must not promise 1e-6 for every file
- First body of a new large file: 0.78 s (`KR600`) and 0.95 s (`RC_Buggy`), target 1 s. Slowest runs 1.1 and 1.3 s. `benchmarks/results/tools/mimalloc/compare.py` measures it
- Step 7: `THIRD_PARTY_NOTICES.md` needs mimalloc's MIT text too, because its two DLLs are shipped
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
| `python benchmarks/stl_time.py [RUNS] [NAME...]` | Start to first picture and memory for STL files. `stress` makes one with 9.5 million triangles and deletes it. Needs `SKIMVIEW_STL` as the folder with the files | 1 minute |

**Before a merge:** `just fixtures`, clippy, `python benchmarks/correctness_check.py`, `just test-safety`, `just test-visual`, and `just test` last and alone, because its 200 ms limit fails when the PC is busy.

**In a worktree** the files that git ignores are missing. Copy the three large models from `benchmarks/generated` of the main folder, or three safety tests skip themselves. The correctness check needs `ROOT` of the main folder. A copied `target/kernel/build` has the wrong paths: delete it, and CMake makes a new one.

`benchmarks/speed`, `correctness`, `stl` and `results` are only on this PC, ignored by git, and read-only except for `results`.

## Traps

- `just kernel` fails while any `skimview-kernel.exe` is running
- `target/kernel` holds the kernel of the branch that was built last. Run `just kernel` after changing branches
- A test program is locked while it runs, so a build next to it fails with "access denied"
- OCCT's area of a face can be 2 % off without saying so. See `measure_area` in `kernel/src/send.cpp` and `docs/perf.md` before touching it
- `SKIMVIEW_CACHE` moves the cache, `SKIMVIEW_SOFTWARE=1` draws without the graphics card. The tests use both
- Registry changes under HKCU, and new folders in `%LOCALAPPDATA%`, are private copies when made from inside the Claude desktop app. Test the thumbnails and the installer from a normal terminal
