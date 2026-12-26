# SkimViewer

Fast STEP/STL viewer for Windows: app, CLI (`skimview`) and MCP server on one engine.
What connects AI assistants (an MCP plugin and a CLI skill) is in a second repository, `skimviewer-ai`, in the folder `../skimviewerai`.

## Documents

Each fact lives in one file. Update it in the same commit as the change, and before every handoff. Point to it from elsewhere instead of repeating it.

| File | Holds | Changes when |
|---|---|---|
| `docs/HANDOFF.md` | State, next action, open points. **Read it first** | A step or a part of it is done, or the next action changes |
| `docs/superpowers/specs/DESIGN.md` | What is built and why: the owner's decisions and ours | Something was decided |
| `docs/BENCHMARKS.md` | Every number, targets, other programs, limitations | Something was timed, also when the idea lost. A limitation came or went. Only measured claims |
| `docs/LEARNINGS.md` | Traps. **Read it before touching OCCT, Windows or STL code** | Something surprised us or cost time. One line with the number or file that shows it |
| `docs/BENCHMARK-QUESTIONS.md` | The ten questions of the AI test with the right answers, for readers | `../skimviewerai/tests/questions.py` gets other questions |
| `docs/superpowers/plans` | The plan of the step in work. It is deleted when the step is merged: git keeps it, and what was decided is in `DESIGN.md` | A step begins or ends |
| `README.md` | For people who use SkimViewer | What they can do changes |
| `CLAUDE.md` | How to work here | A command or a rule changes |

Only `README.md` and `CLAUDE.md` are in the root. Add no other document without asking.

## Commands

The tools are not on the PATH. In Git Bash:
`export PATH="$HOME/miniforge3/envs/skimviewer/Library/bin:$HOME/miniforge3/envs/skimviewer/bin:$HOME/.cargo/bin:$PATH"`

| Command | Does | Takes |
|---|---|---|
| `just setup` | One-time: conda env with mimalloc, cmake and ninja, and OCCT 8.0.2 from its source with `just setup-occt` (needs network) | 6 to 15 minutes |
| `just kernel` | Build the C++ kernel into `target/kernel` | 10 to 20 s |
| `just build` | Kernel and release build of everything | 10 s to minutes |
| `just test` | Fast tier. Limits: 5 s together, 200 ms each. Run on every change | 2 s |
| `just test-visual` | Render tests, limit 20 s. After rendering or UI changes, then look at the images in `target/visual` | 2 s |
| `just accept` | Saves the pictures as references. Only after looking at every one | 2 s |
| `just fixtures` | Saves the small models for the fast tests. After any change to the kernel or the cache format | 30 s |
| `just test-safety` | Crashes, hangs, memory limits, damaged files, known answers of the kernel, no network, licenses | 1 to 2 minutes |
| `just test-stl` | The 12 real STL files: every fact in `expected.json`, and drawing them. Only on the owner's PC | 3 s, and a build |
| `cargo clippy --offline --workspace --all-targets -- -D warnings` | Lint. Must be clean | 10 s |
| `python benchmarks/correctness_check.py` | All NIST and speed files against reviewed values. Needs the release build. `--only correctness` leaves out the speed files, `--program FOLDER` takes an unpacked release | 1 minute |
| `python benchmarks/same.py OLD.exe NEW.exe` | Do two kernels give the same result to the byte, on all files? Before a change that must not change anything | 30 s |
| `python ../skimviewerai/tests/connect.py EXE` | Do the plugins still fit this `skimview`? After a change to a command, an option or the MCP server | seconds |
| `python ../skimviewerai/tests/questions.py NEW.exe [OLD.exe] --nist benchmarks/correctness/NIST-PMI-STEP-Files` | 10 questions to an AI, 5 times: alone, with a picture, with SkimViewer. After a change to what a tool answers. Uses the plan of whoever is signed in, so ask first | 40 minutes for all 150 sessions |
| `just setup-dist` | One-time: Inno Setup and WiX, which make the installers (needs network) | |
| `just dist` | What people download, in `target/dist`: both installers, the portable zip and their SHA-256 | 1 minute, and what `just build` takes |
| `python tools/install_check.py SETUP.exe PACKAGE.msi OLDER.exe`, and once more with the `.msi` first | Installs, updates and removes SkimViewer for the signed-in user, and compares registry, PATH and folders before and after. Not while it is installed. Also the update from inside the app. After a change to an installer, `registration.rs` or `crates/update` | 1 minute |
| `just publish VERSION KEY` | For the owner only: checks the draft of a tag, signs it and publishes it. `just new-keys FOLDER` made the keys, once. `python tools/release.py test` tests both without them | 1 minute |
| `cargo test --offline --workspace --bin skimview-update -- --ignored` | Downloads our newest release as the app does it. Needs the network | 3 s |
| `target\release\skimviewer.exe --register thumbnails` | Explorer shows thumbnails from this folder's release build, for the signed-in user. Without a name, all is off again. Windows keeps the DLL loaded for a while, and then it cannot be rebuilt | |
| `just bench --sets speed,generated --variant "..."` | Load timings into `benchmarks/results/latest.json`. `python benchmarks/bench.py show FILE` prints them | minutes |
| `python benchmarks/answers.py NEW.exe [OLD.exe]` | Length and time of the MCP server's answers to 15 fixed requests, pictures too, without an AI | 30 s |
| `python benchmarks/viewers.py OUT_FOLDER RUNS NAME=PROGRAM... -- FILE...` | Ours alone or with other viewers: time to the window and to the finished picture, memory, processor time, also when idle. Opens windows, and nobody may touch the PC | 3 to 6 minutes a file |
| `python benchmarks/learn.py EXE OUT.json`, then `python benchmarks/charts.py viewers` or `ai` | Tokens of whole files, and the graphs of both READMEs from the saved results. The start of `charts.py` says what goes in | seconds |
| `python benchmarks/cache_size.py [FILE...]` | How large the cache gets, file by file and at its limit. Needs 2.5 GB on the disk for a moment | 1 to 2 minutes |
| `python benchmarks/stl_time.py [RUNS] [NAME...]` | Start to first picture and memory for STL files, from the folder in `SKIMVIEW_STL`. `stress` makes one with 9.5 million triangles and deletes it | 1 minute |

- **Before a merge:** `just fixtures`, clippy, the correctness check, `just test-stl`, `just test-safety`, `just test-visual`, and `just test` last and alone, because its 200 ms limit fails when the PC is busy
- **Run every test, build, timing and multi-line command in the background,** also the fast ones
- **Nothing else may run during a timing, and the charger must be plugged in.** Whoever times or builds takes `benchmarks/results/.lock` first. `bench.py` does it by itself, everything else through `python benchmarks/results/tools/locked.py LOCKFILE PROGRAM ARGS...`, which stops a program after 20 minutes (`LOCK_LIMIT`, in seconds)
- **GitHub runs `.github/workflows/build.yml` for every pull request and for `main`:** lint, all tests that need no file of the owner, the installers, then with the finished files the kernel's known answers, all files of NIST, the plugins, and installing, updating and removing. Not the clock of `just test`, and no timings. Two tests check nothing there: `hardware_and_software_agree` needs a graphics card, and the one for the first quick version in `kernel_check.py` needs a file of the owner. "How a version is made" is in section 10 of `DESIGN.md`
- **Never run `install_check.py --throwaway` on a PC that somebody uses.** It can restart it, or leave an entry that only an administrator can remove
- **The keys that sign updates belong to the owner.** Never ask for them, open them or put them on GitHub
- After the first fetch, everything must build and test with `--offline`
- `SKIMVIEW_CACHE` moves the cache, `SKIMVIEW_SOFTWARE=1` draws without the graphics card

## Rules for the code

- Never commit `benchmarks/speed`, `benchmarks/correctness` (the NIST files), `benchmarks/stl`, `benchmarks/results`, or any other CAD file the owner supplies. They are only on this PC, and read-only except for `results`
- Keep C++ to the kernel program only, and small
- Minimalism applies to code, not to requirements. The kernel process split, input validation,
  failed-face reporting and tests are required, not over-engineering
- Measure before optimising
- After any visual change, render an image and look at it
- Look up a library in Context7 or in its unpacked sources before writing code against it
- Add no dependency without a one-line reason in the commit message
- If a target cannot be met, say so with numbers. Do not lower it quietly
- Never loosen a test, budget or reference image to get a pass. Faster with missing faces is a failure
- No network connections in shipped code, not even localhost, except in `crates/update`. MCP is stdio only
- At most seven MCP tools: inspect, find, measure, section, check, render, diff. Each has a CLI command
  that calls the same code and returns the same JSON
- Quality before speed: drop an experiment that loses a face, moves an ID or changes a measured value, or that makes
  answers longer or harder for an AI to read. Speed targets are goals. Being slower than another program that is at
  least as good is the failure to avoid
- An idea is adopted only if it wins by more than runs differ from each other. Repeat the main claims of an agent's report first
- Never redraw or rescale the files in `assets/skimviewer-icons`, and never ship its `index.html` or `preview/`

## Working without the owner

They approved the design and asked for all steps in order, without stopping for approval. Where a step asks for a choice, take the sensible option and log it in `DESIGN.md`.

- **`main` is the latest working code, tags record what shipped** (the owner, 2026-12-25). Short feature branches into `main` through a pull request, a tag for each release, a release branch only to patch an old version. Never push to `main` directly. See "How a version is made" in `DESIGN.md`
- **Worktrees** go into a lasting folder beside the repositories, never into a temporary one, and are removed with their branch after the merge
- **For each feature:** a plan in `docs/superpowers/plans` if it is large, tests first, full tests, a code review and a Ponytail review, documents, one commit, the pull request
- **A missed speed target does not stop the work:** record it, try at most two more ideas, move on
- **Stop and ask only for** money, admin rights or a credential; deleting work that is not yours; making a repository or a release public; a finding that breaks the architecture in section 2 of `DESIGN.md`
- **Commits:** no Co-Authored-By line and no AI as author or contributor. The author address is GitHub's no-reply one, already set here. A release stays a draft until the owner says to publish it
- **Subagents and worktrees** are allowed for work that shares no files, and for code reviews
- **Superpowers** for the workflow, but skip brainstorming. **Ponytail** at `lite`: final answers end with one or two lines on what was skipped or not checked, and any risk
- **At the very end, show the owner:** the results table, sample renders, what missed its target, how to install it, and a table of time, triangles and defects for the STL files against `expected.json`
