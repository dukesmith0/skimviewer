# SkimViewer

Fast STEP/STL viewer for Windows: app, CLI (`skimview`) and MCP server on one engine. The plugins for AI assistants are in a second repository, `skimviewer-ai`, in `../skimviewerai`.

**Here:** the commands and rules for working in this repository.
**Not here:** the owner's PC and way of working (`../CLAUDE.md`, not in git), and everything in the table below.

## Where a fact goes

Each fact is in one file, and the others point to it. Change it in the same commit as the code. Every file starts with what belongs in it.

| The fact is | File |
|---|---|
| State, next action, what is not tested | `docs/HANDOFF.md`. **Read it first** |
| A decision and its reason | `docs/superpowers/specs/DESIGN.md` |
| A measured number or a limitation | `docs/BENCHMARKS.md` |
| A trap | `docs/LEARNINGS.md`. **Read its section before touching** OCCT, Windows, the installer, drawing, the app window, STL or MCP |
| A question of the AI test, with its answer | `docs/BENCHMARK-QUESTIONS.md` |
| Something people who use SkimViewer need | `README.md` |
| The plan of the step in work | `docs/superpowers/plans`. Deleted when the step is merged |

Add no other document without asking.

## Commands

In Git Bash, unless the session was started in the folder above, which does it:
`export PATH="$HOME/miniforge3/envs/skimviewer/Library/bin:$HOME/miniforge3/envs/skimviewer/bin:$HOME/.cargo/bin:$PATH"`

| Command | Does | Takes |
|---|---|---|
| `just setup` | Once: conda env with mimalloc, cmake and ninja, and OCCT from its source with `just setup-occt`. Needs the network | 6 to 15 minutes |
| `just worktree NAME` | `../skimviewer-NAME` with the branch `NAME`, from the commit of the main folder. Copies built dependencies from the folder that has the most, never our own crates. The first test build then takes 40 instead of 100 s | 6 s |
| `just kernel` | The C++ kernel, into `target/kernel` | 10 to 20 s |
| `just build` | Kernel and release build of everything | 10 s to minutes |
| `just test` | Fast tier, after every change. Limits: 5 s together, 400 ms each, with or without the charger | 2 s |
| `just test-visual` | Render tests, limit 20 s. After changes to drawing or UI | 2 s |
| `just accept` | Redraws the reference pictures in `crates/core/tests/reference`, not those in `target/visual`. Only after the owner has accepted them | 2 s |
| `just fixtures` | Saves the small models for the fast tests. After any change to the kernel or the cache format. Makes the kernel and the test build, not the release build | 7 s, and a build |
| `just test-safety` | Crashes, hangs, memory limits, damaged files, known answers of the kernel, no network, licenses. Runs `just build` | 1 to 2 minutes, and a build |
| `just test-stl` | The 12 real STL files against `expected.json`, and drawing them. Only on the owner's PC | 3 s, and a build |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | Lint. Must be clean | 10 s |
| `python benchmarks/correctness_check.py` | NIST and speed files against reviewed values. Runs `just build` first. `--only correctness` leaves out the speed files, `--program FOLDER` takes an unpacked release and builds nothing | 1 minute, and a build |
| `python benchmarks/same.py OLD.exe NEW.exe` | Do two kernels give the same bytes on all files? For a change that must not change anything | 30 s |
| `python ../skimviewerai/tests/connect.py EXE` | Do the plugins still fit this `skimview`? After a change to a command, an option or the MCP server | seconds |
| `python ../skimviewerai/tests/questions.py NEW.exe [OLD.exe] --nist benchmarks/correctness/NIST-PMI-STEP-Files` | The AI test. After a change to what a tool answers. Uses the plan of whoever is signed in, so ask first | About an hour for all 210 sessions |

**Releases** ("How a version is made" in section 10 of `DESIGN.md`):

| Command | Does | Takes |
|---|---|---|
| `just setup-dist` | Once: Inno Setup and WiX. Needs the network | |
| `just dist` | Both installers, the portable zip and their SHA-256, in `target/dist` | 1 minute, and `just build` |
| `python tools/install_check.py SETUP.exe PACKAGE.msi OLDER.exe`, and once more with the `.msi` first | Installs, updates and removes SkimViewer for the signed-in user, and compares registry, PATH and folders. Not while it is installed. After a change to an installer, `registration.rs` or `crates/update` | 1 minute |
| `just publish VERSION KEY` | Only for the owner: checks the draft of a tag, signs and publishes it. `just new-keys FOLDER` made the keys. `python tools/release.py test` tests both without them | 1 minute |
| `cargo test --offline --workspace --bin skimview-update -- --ignored` | Downloads our newest release as the app does it. Needs the network | 3 s |
| `target\release\skimviewer.exe --register thumbnails` | Explorer shows thumbnails from this build. Without a name, all is off again. Windows keeps the DLL loaded for a while, and then it cannot be rebuilt | |

**Measuring** ("How it is measured" in `BENCHMARKS.md`):

| Command | Does | Takes |
|---|---|---|
| `just bench --sets speed,generated --variant "..."` | Load timings into `benchmarks/results/latest.json`. `python benchmarks/bench.py show FILE` prints them | minutes |
| `python benchmarks/answers.py NEW.exe [OLD.exe]` | Length and time of the MCP server's answers to 15 fixed requests | 30 s |
| `python benchmarks/viewers.py OUT_FOLDER RUNS NAME=PROGRAM... -- FILE...` | Our app alone or with other viewers: window, finished picture, memory, processor time. Opens windows, and nobody may touch the PC | 3 to 6 minutes a file |
| `python benchmarks/learn.py EXE OUT.json`, then `python benchmarks/charts.py viewers` or `ai` | Tokens of whole files, and graphs from saved results: `viewers` for this README, `ai` for the one of `skimviewer-ai` | seconds |
| `python benchmarks/cache_size.py [FILE...]` | How large the cache gets. Needs 2.5 GB on the disk for a moment | 1 to 2 minutes |
| `python benchmarks/stl_time.py [RUNS] [NAME...]` | Start to first picture and memory for STL files, from the folder in `SKIMVIEW_STL`. `stress` makes one with 9.5 million triangles and deletes it | 1 minute |

`SKIMVIEW_CACHE` moves the cache, `SKIMVIEW_SOFTWARE=1` draws without the graphics card.

## Before a merge

1. `just fixtures`, clippy, the correctness check, `just test-stl`, `just test-safety`, `just test-visual`
2. `just test` last and alone: its time limits fail when the PC is busy

GitHub runs `.github/workflows/build.yml` for every pull request, and `main` only takes commits on which `test`, `build`, `use` and `install` have passed. It has no real STL files, speed files, timings or clock of `just test`. Two tests check nothing there: `hardware_and_software_agree` needs a graphics card, and the one for the first quick version in `kernel_check.py` needs a file of the owner.

## Rules

**Running things**

- Tests, builds, timings and multi-line commands run in the background, also the fast ones
- Nothing else runs during a timing, and the charger is plugged in. Whoever times or builds takes `benchmarks/results/.lock` first: `bench.py` does it by itself, everything else through `python benchmarks/results/tools/locked.py LOCKFILE PROGRAM ARGS...`, which stops a program after 20 minutes (`LOCK_LIMIT`, in seconds)
- Never run `install_check.py --throwaway` on a PC that somebody uses. It can restart it, or leave an entry that only an administrator can remove
- After the first fetch, everything must build and test with `--offline`. `Cargo.lock` is in git

**Never in git**

- `benchmarks/speed`, `benchmarks/correctness`, `benchmarks/stl`, `benchmarks/results`, or any other CAD file of the owner. They have no backup, so copy one before changing it
- The keys that sign updates. Never ask for them or open them

**Code**

- C++ only in the kernel program, and small
- Minimalism is for code, not for requirements. The kernel process, input validation, reporting failed faces and tests are required
- Measure before optimising
- Look a library up in Context7 or its unpacked sources before writing code against it
- A new dependency needs a one-line reason in the commit message
- No network in shipped code, except in `crates/update` (section 3 of `DESIGN.md`)
- Never an eighth MCP tool. Each tool has a CLI command that calls the same code
- Never redraw or rescale the files in `assets/skimviewer-icons`, and never ship its `index.html` or `preview/`

**Quality before speed**

- If a change is meant to alter what a test checks, such as a text or a button, change the test with it, also its expected values, and say which and why in the pull request
- Never loosen a test, budget or reference image only to get a pass. If one is wrong, say why and ask
- If a target cannot be met, say so with numbers
- Drop an experiment that loses a face, moves an ID, changes a measured value, or makes answers longer or harder for an AI to read
- An idea is adopted only if it wins by more than runs differ from each other. Repeat the main claims of an agent's report first
