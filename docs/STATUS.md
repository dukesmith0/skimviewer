# Status

Where the work is, what was decided without asking, and what was missed. `docs/perf.md` has the full timings.

| Step | State |
|---|---|
| 0. Kernel and timing | done |
| 1. Cache, renderer, CLI `render` and `info` | built and tested, half reviewed, not merged |
| 2. MCP server | started |
| 3. App window | |
| 4. Measuring | |
| 5. Section view | |
| 6. STL, export, preferences | |
| 6b. Explorer thumbnails (added by the owner on 2026-12-23) | |
| 7. Installer, file types, README, draft release | |

## Resume here

Everything is on the branch `step-0-kernel`. `main` still has only the first commit.

1. Fix the findings in `docs/review-step-1.md`. Number 4 can overwrite the user's CAD file
2. Review the other half of `git diff main..cf3c4b8`: kernel, loader and cache. That review was stopped before it reported. The Ponytail review has not been done either. Then merge and push
3. Step 2, by the plan in `docs/superpowers/plans/2026-12-24-step-2-mcp-server.md`:
   - `crates/core/src/annotate.rs` (labels) is written and its 5 tests pass. Nothing uses it yet
   - `crates/cli/src/mcp.rs` is a first draft that has never been compiled and is not part of the build. It expects `Labels` and `envelope` in `shot::Shot`, a body range in `shot::info`, and `Renderer::lost`, none of which exist yet
   - Do not turn on rmcp's `transport-io` feature: it brings in tokio's networking. The draft passes standard input and output itself, which needs tokio's `rt` and `io-std` and the `base64` crate

## What works

- `skimview render` and `skimview info` on STEP files, with a cache, instancing, colors, edges, transparency, hide, isolate and highlight
- All 33 NIST files and all 6 speed files open. Every render was looked at
- A kernel that crashes, hangs, lies, runs out of memory or is killed gives a readable error and leaves nothing in the cache

## Step 0: what was chosen

**Light repair, one thread per processor core, in one kernel process.** If faces still fail, that body gets full repair. No file loses more faces than with full repair.

- Splitting repair across processes was slower than threads on every file
- More threads than cores gained nothing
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
| Cache files (`.skim`) can be opened directly | The fast tests use this, so that they never start the kernel |

## Missed or open

- `plate_5000_holes` does not finish. The time limit stops it cleanly, as DESIGN.md expects
- `KR600` has 60 bodies here and 61 in DESIGN.md, with the same 4,123 faces. The file itself lists 60 solids, so 60 is right
- `KR600` has 8 faces that cannot be displayed, all under 1.6 mm. DESIGN.md expected 10
- Two of the 65 DLLs that conda's OCCT brings link to Windows' socket library: `TKernel` (it can ask for the computer's name) and `raw` (part of an image library we do not use). Nothing opens a connection, which is tested. The release build will leave out what is not needed
