# SkimViewer

Fast STEP/STL viewer for Windows: app, CLI (`skimview`) and MCP server on one engine.
What connects AI assistants (an MCP plugin and a CLI skill) is in a second repository, `skimviewer-ai`, in the folder `../skimviewerai`.
`DESIGN.md` is the approved spec. `docs/STATUS.md` says what works and what was decided, and
`docs/HANDOFF.md` what comes next. `docs/perf.md` has every timing,
`docs/benchmarks.md` how we compare with other programs, and `docs/learnings.md` the traps we fell into.

**Keep all of these files current.** Update them in the same commit as the change, and before every handoff:

| When | Update |
|---|---|
| A step or a part of it is done, or the next action changes | `docs/HANDOFF.md`, `docs/STATUS.md` |
| Something was decided, missed or left open | `docs/STATUS.md` |
| Something was timed, also when the idea lost | `docs/perf.md` |
| We were compared with another program, or a limitation came or went | `docs/benchmarks.md`. Only measured claims, and the limitations next to them |
| Something surprised us or cost time | `docs/learnings.md`, one line with the number or file that shows it |
| The owner changed what is to be built | `DESIGN.md` |
| A command or a rule changed | this file |

## Commands

| Command | Does |
|---|---|
| `just setup` | One-time: conda env with OCCT 8.0.2 + cmake/ninja (needs network) |
| `just kernel` | Build the C++ kernel into `target/kernel` |
| `just build` | Release build of everything |
| `just test` | Fast tier, under 5 s. Run on every change |
| `just test-visual` | Render tests, under 20 s. Run after rendering or UI changes, then look at the images |
| `just fixtures` | Saves the small models for the fast tests. After any change to the kernel or the cache format |
| `just accept` | Saves the pictures as references. Only after looking at every one |
| `just test-safety` | Crashes, hangs, memory limits, damaged files, no network, licenses. 1 to 2 minutes, in the background |
| `python benchmarks/correctness_check.py` | All NIST and speed files against reviewed values. In the background |
| `python benchmarks/same.py OLD.exe NEW.exe` | Do two kernels give the same result to the byte, on all files? Before a change that must not change anything. Half a minute, in the background |
| `python ../skimviewerai/tests/connect.py EXE` | In the second repository, `skimviewer-ai`: do its plugins still fit this `skimview`? Seconds. After a change to a command, an option or the MCP server |
| `python ../skimviewerai/tests/questions.py EXE --ottogeo FOLDER` | 20 questions with known answers to an AI for each MCP tool, against Ottogeo and a picture. After a change to what a tool answers. 8 minutes, in the background, and uses the plan of whoever is signed in |
| `just thumbnails on` | Explorer shows thumbnails from this folder's release build, for the signed-in user. `off` takes them away. Windows keeps the DLL loaded for a while, and then it cannot be rebuilt |
| `just bench` | Heavy tier. Background only, never wait on it. Results: `benchmarks/results/latest.json` |

The tools are not on the PATH. In Git Bash:
`export PATH="$HOME/miniforge3/envs/skimviewer/Library/bin:$HOME/miniforge3/envs/skimviewer/bin:$HOME/.cargo/bin:$PATH"`

After the first fetch, everything must build and test with `--offline`.

## Rules (DESIGN.md section 13)

- Never commit `benchmarks/speed`, `benchmarks/correctness` (the NIST files), `benchmarks/stl`,
  `benchmarks/results`, or any other CAD file the owner supplies
- Keep C++ to the kernel program only, and small
- Minimalism applies to code, not to requirements. The kernel process split, input validation,
  failed-face reporting and tests are required, not over-engineering
- Measure before optimising, and record results in `docs/perf.md`
- After any visual change, render an image and look at it
- Add no dependency without a one-line reason in the commit message
- If a target cannot be met, say so with numbers. Do not lower it quietly
- Never loosen a test, budget or reference image to get a pass. Faster with missing faces is a failure
- No network connections of any kind in shipped code, not even localhost. MCP is stdio only
- At most seven MCP tools: inspect, find, measure, section, check, render, diff. Each has a CLI command
  that calls the same code and returns the same JSON
- Quality before speed: drop an experiment that loses a face, moves an ID or changes a measured value, or that makes
  answers longer or harder for an AI to read. Speed targets are goals. Being slower than another program that is at
  least as good is the failure to avoid
- Nothing else may run during a timing. Whoever times or builds takes `benchmarks/results/.lock` first
- Never redraw or rescale the files in `assets/skimviewer-icons`, and never ship its `index.html` or `preview/`

## OCCT trap

`SetShapeProcessFlags()` is silently ignored before `ReadFile()`. Call it after `ReadFile()` and before
`Transfer()`, and confirm the failed-face count and the timing both moved.
