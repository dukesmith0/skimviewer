# Handoff

**Here:** where the work is, what comes next, and what is not tested, for a session with no other context.
**Not here:** how to work (`CLAUDE.md`), ideas for later (section 11 of `DESIGN.md`), what is finished (git).
**Rules:** update it with every step. Delete what is done.

| | |
|---|---|
| Released | v0.1.1, on 2026-12-26 |
| On `main` | 0.1.2, not released |
| In work | `moved`: `diff` says which hole moved, and `find` how many places it leaves out. `builds`: faster builds and tests. `fields` of `skimviewer-ai` (its pull request 4): the texts and the test for the shorter answers of 0.1.2. Merged after the release |

## Next action

1. `moved` and `builds` are merged
2. The owner tries the changes in the app, and looks at the pictures of the search and of the cuts. The reference pictures stay as they are
3. The owner types `/release`. Then `fields` of `skimviewer-ai` is merged
4. Later: the table of other viewers once more, with the screen on and nobody at the PC, 25 minutes. The old one still holds, because 0.1.2 opens files as fast as 0.1.1

## For the next list

Found on the way, not approved yet.

**Reading files**
- A wide hole over a narrower one with a rounded edge between them is called a blind hole. **For the version after 0.1.2** (owner), built on the local branch `openings`: 23 holes in two real files change
- These crash the kernel, so the file does not open: a missing face in a `TESSELLATED_SOLID`, a `VECTOR` without a direction, a validation property that lists something missing (`reader.cpp`)
- Still shown although the file hides them: one copy deep inside an assembly, a mapped copy of a part of loose faces, a linked representation, and a body whose faces are all hidden one by one
- A hollow inside a body that touches the outer wall counts as a second solid. Its volume is then added instead of taken away, and called "exact": 1,141,175 mm³ for a block that has 800,000 without the hollow. As in 0.1.1
- The color of one copy goes to all copies of a part. A missing inner shell is not reported
- Notes over 2,000 letters are cut, and notes drawn only as lines cannot be read. The app shows no notes

**Measuring**
- A pocket in the floor of another pocket is not listed. An island that touches a pocket's wall still gives two depths
- The distance between two rings can be too large and still "exact" ("Limitations" in `BENCHMARKS.md`)
- OCCT can leave out a line of a cut. The face to click is then wrong, such as 368 instead of 340 mm², but not the area that the command gives. With edges of an STL on, edges in the plane of removed parts stay
- Where a body touches itself, such as two teeth of a comb or a hollow at the outer wall, a cut has no face to click, and the command answers from the triangles. The same if one area cannot be decided. A pin that fills its hole is missing from the face to click, without a warning, as in 0.1.1. Earlier cuts of a body in one call of the kernel can change later ones (289 instead of 271 mm²)
- A cut 0.00005 mm under the top of a crowned face gives 240 instead of 240.31 mm², "exact". One through a broken body can be wrong and "exact" too
- Cutting a plate through all of its 5,000 holes takes 17 GB of memory and 100 s, as in 0.1.1
- A hole with a narrow groove in its floor gets the diameter of the groove
- A body whose volume is known but whose area is not says no basis, and so reads as exact (`told` in `inspect.rs`)
- Thickness does not look for the thinnest place. Nothing says by how much two bodies overlap

**CLI and assistants**
- `diff` is 14 to 38 % slower than in 0.1.1 for four files (`BENCHMARKS.md`). Accepted for now (owner)
- `skimview diff` without `--json` does not warn of missing faces in the old file
- `--expand file --from 99` ignores the 99, and MCP ignores `limit` and `from` without `expand`
- `--fields id,mass_kg` leaves out why a body has no mass
- A list that was cut short does not always say how to get the rest. `at` does not say how many places it left out
- `--json` leaves DEL and U+0080 to U+009F as they are. Text turns `_` into a space
- `charts.py ai` would mix results of two versions of the questions. `viewers.py` does not notice a locked screen (`LEARNINGS.md`)
- **Seen in the AI test, and the first to fix:** `diff` shows a moved hole only as face numbers, and `find` 3 of its 6 places without saying so, also with a higher `limit`. In 6 of 9 sessions the AI then confirmed that nothing had moved, and in none of 5 without SkimViewer
- Seen there too. For two groups of four holes and a size in inches, the AI took the wrong group in 8 of 9 sessions. `inspect` does not say that a picture would help, and nobody saw that three nameless bodies are a hinge. Calls that often fail: a unit for a STEP file, `check` without a limit, `measure` of "whole"

**App and installer**
- The search does not find an accent that is stored as a character of its own
- An `.exe` update without the desktop option deletes any `SkimViewer.lnk` on the desktop
- `replace()` in `crates/update/src/install.rs` takes a folder inside `kernel` for a file
- A sender that ends before the window listens may end the listener (`handover.rs`)

**Building and code**
- `just fixtures` with the test build takes 3 instead of 64 s. Then `just build` has to come before the correctness check
- `lto = "off"` and `debug = "line-tables-only"` for tests: building after an edit in `core` takes 9 to 11 instead of 16 to 18 s, and the tests are as fast. A debugger then shows no variables
- A new worktree with the built dependencies copied from another one: its first test build takes 60 instead of 173 s. Never copy our own crates (`skim*`), cargo could take another branch's code as current
- GitHub: one cache for everything was missed by 11 of 22 runs. Split, a miss would cost 2 to 3 minutes less (estimated)

## Needed from the owner

Steps 2 and 3. When there is time: the grey of parts without a color (section 5 of `DESIGN.md`).

## Not tested

- An update from inside the app with the `.exe`. With the `.msi` the owner has done it, from 0.1.0 to 0.1.1. GitHub tests its halves: both real installers over the published version, and the download of the newest release
- An `.exe` update that is cut off by a power failure. The app then says that the installer did not finish, and installing again should repair everything
- An `.msi` update with a click through its pages for repairing, for removing, and for programs that are in the way
- The installers on Windows 10, on a PC without developer tools, and with thumbnails on while the program is on another drive than the temp folder
- Our thumbnails for real files in Explorer itself, and of files on OneDrive that are not on the PC yet
- Very long paths in the real window: "Show in Explorer", thumbnails, a file on a server, and a PC on which Windows does not allow them
- Parts that a real CAD program scaled or mirrored. The files for that test are made up
- "Copy picture" pasted into another program. A test only sees the picture leave the app
- The real window at another scale than 200 %. The tests' pictures are at 100, 125, 150 and 200 %
- What `skimviewer-ai` has not tested is in its README
