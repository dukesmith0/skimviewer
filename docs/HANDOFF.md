# Handoff

Written on 2026-12-24 for a session with no other context. Read in this order: `CLAUDE.md` (rules), this file, `DESIGN.md` (the approved spec), `docs/STATUS.md` (what works, decisions, measured numbers), `docs/perf.md` (timings), `docs/learnings.md` (traps, before touching OCCT, Windows or STL code).

## Where the work is

| | |
|---|---|
| Folder | `C:\Users\craigs\source\projects\skimviewer` |
| Branch to open | `step-6a-analysis`, in the worktree `.claude/worktrees/step-6` |
| `main` | Steps 0 to 6, complete, all checks passed. Pushed |
| Not finished | Step 6a. One commit on `step-6a-analysis` holds the state at the pause. It is not merged and not pushed, and its kernel test has not passed yet |
| Prepared | `.claude/worktrees/later`, branch `steps-6b-6c-7`, one commit, not pushed: plans for 6b, 6c and 7, and first code for the thumbnails, the theme colors, the installer, the license list and the README. None of it was ever compiled. Its copy of the 6a plan and its change to `DESIGN.md` are already in the other worktree: drop them |
| GitHub | https://github.com/dukesmith0/skimviewer, private. Only the owner makes it public |
| Running in the background | Nothing. **The owner paused the work on 2026-12-24.** Continue when they say so |

**Current step: 6a, analysis in the CLI and MCP.** Then 6b (Explorer thumbnails), 6c (icons, themes and menus) and 7 (installer, README, draft release). **Last of all, the comparison with other programs** for `docs/benchmarks.md`: F3D, Foxtrot, Papa's Best STL Viewer and Ottogeo. The owner decided on 2026-12-24 that our own work comes first.

## The brief, in short

The owner approved `DESIGN.md`, and on 2026-12-24 its changes for speed and analysis. They asked for all of it, Step 0 to Step 7, in order, without stopping for approval. Steps that ask for a choice take the sensible option and log it in `docs/STATUS.md`.

- **After each step:** full tests, code review, Ponytail review, merge to `main`, push, update `docs/STATUS.md` with measured numbers against the targets, and all other information files as listed in `CLAUDE.md`, then start the next step
- **Stop and ask only for** what DESIGN.md lists under "Working without the owner": money, admin rights or a credential; deleting work that is not yours; making the repository or a release public; a finding that breaks the architecture in section 2
- **A missed speed target does not stop the work:** record it, try at most two more ideas, move on
- **At the end, show the owner:** the results table, sample renders, what missed its target, how to install it, and a table of time, triangles and defects for the STL files against `expected.json`

## Next action

Step 6a, by its plan `docs/superpowers/plans/2026-12-24-step-6a-analysis.md`. The work stopped in the middle of task 2.

**State of the files in the worktree**

| Part | State |
|---|---|
| Requests shared by CLI and MCP, short answers, the new names, camera | Built. The fast tests passed. The picture tests, `just test-safety` and the correctness check have **not** run with it yet |
| Volume, area, center of mass, mass | Built. The fast tests passed. **The kernel test failed:** every area from the kernel was 0 and was called exact. Fixed in `kernel/src/exact.cpp`, but **not built and not tested yet** |
| Small changes after the last test run | `reply.rs`, `stl.rs`, `tests/models.rs`, `tests/kernel.rs`, for clippy and to compare areas. They compile without warnings, and their tests have not run |
| How faces meet, and the rules for holes, fillets, chamfers and pockets | `crates/core/src/features.rs`, a first draft. Not in `lib.rs` yet, so nothing has compiled it |
| Model `features.step` for these rules | In `benchmarks/generated/generate.py`. The finished file and its `expected.json` are in `benchmarks/results/tools/volumes`. The other 15 entries did not change |

**What to do, in this order**

1. `just kernel`. The one in `target/kernel` still has the wrong areas. Then the kernel test by itself, `cargo test --offline -p skimview-core --test kernel`, because `cargo test --workspace` leaves it out
2. `python benchmarks/results/tools/volumes/mass.py MAIN WORKTREE OUTPUT_FOLDER` under the lock: volumes and areas of all STEP files, compared with the areas of their faces. Write the times into `docs/perf.md`. The ones there are for volumes alone
3. clippy, all tests, the picture tests (look at the pictures), and `benchmarks/correctness_check.py` with a release build
4. Copy `features.step` and `expected.json` to `benchmarks/generated`, add `features` to `MODELS` in `crates/core/examples/fixtures.rs`, run `just fixtures`
5. Add `features` to `lib.rs`. `inspect` gets a group `features`, with equal ones counted together. `find` gets the neighbors of a face, with a filter for convex, concave or tangent. Then tests against `expected.json`, and every speed and NIST file with a look at pictures of each kind
6. The rest of the plan: `measure` extras, `check`, `section`, `diff`, instructions of the server
7. The 20 questions after each tool. **None of them has been asked yet**, also not for `inspect` and `render`
8. Commit, merge to `main`, push, then Step 6b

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
- 2026-12-24: `.obj` and `.3mf` files may come later. They are in the README under "Planned" and in DESIGN.md under "Not in version 1". Build nothing for them now
- Context7 may be used to look things up
- Geometry code taken from Ottogeo goes into our kernel program and is credited in `THIRD_PARTY_NOTICES.md`. Its Node server stays out
- From the reference page for the thumbnails (Papa's Best STL Viewer): Left and Right for the next file, Esc to close, and remembering the window's place are built

All decisions about the product itself are in the table in `docs/STATUS.md`.

## Needed from the owner

Nothing now. Making the repository or a release public is the owner's decision, and so are code signing and winget. The end of `docs/menus-and-shipping.md` has a suggestion for each.

## Known misses and open points

- Step 6a: not every volume is good to 1e-6. `Ventilator` and `nist_ctc_02_asme1_ap203` differ by 4e-5 and 6e-5 between two precisions, so theirs are marked "sampled" and not "exact". The Ottogeo report had found the same for `Ventilator`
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
- `cargo test --workspace` leaves out the kernel test (`test = false` in `crates/core/Cargo.toml`). Only `just test-safety` runs it, or `--test kernel`
- A test program is locked while it runs, so a build next to it fails with "access denied"
- OCCT's area of a face can be 2 % off without saying so. See `measure_area` in `kernel/src/send.cpp` and `docs/perf.md` before touching it
- `SKIMVIEW_CACHE` moves the cache, `SKIMVIEW_SOFTWARE=1` draws without the graphics card. The tests use both
- Registry changes under HKCU, and new folders in `%LOCALAPPDATA%`, are private copies when made from inside the Claude desktop app. Test the thumbnails and the installer from a normal terminal
