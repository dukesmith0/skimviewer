# Handoff

Where the work is and what comes next, for a session with no other context. `CLAUDE.md` says what is in the other documents.

## Where the work is

| | |
|---|---|
| Folder | `skimviewer\skimviewer` on the owner's PC. It was one level higher until 2026-12-24. Start the session in here |
| Second repository | `..\skimviewerai`, `skimviewer-ai` on GitHub: the MCP plugin and the CLI skill |
| `main` | Steps 0 to 8 and both audits, all checks passed. Pushed |
| Release | v0.1.0, published on 2026-12-25 on the owner's word, with the installers that GitHub built and tested (run 51887603995) |
| Old | The branch `steps-6b-6c-7`, only on this PC: first drafts for step 7, all used or replaced by now |
| GitHub | https://github.com/dukesmith0/skimviewer. Both repositories are public since 2026-12-24, on the owner's word. |

## Progress

| Step | State |
|---|---|
| 0. Kernel and timing | done |
| 1. Cache, renderer, first CLI | done |
| 2. MCP server, labels | done |
| 3. App window | done |
| 4. Measuring | done |
| 5. Section view | done |
| 5b. Speed experiments | done. mimalloc, "hidden bodies last" and a thread for each logical processor are in, the others lost |
| 6. STL, export, preferences | done |
| 6a. Analysis in the CLI and MCP | done. An AI got all 20 questions right for each tool, in all 21 sessions |
| 6b. Explorer thumbnails | done. Switched on by the installer or under Preferences |
| Audit, two repositories, `skimview open` | done |
| 6c. Icons, light and dark themes, menus, section handles, faster drawing | done. The owner accepted the look of the cuts |
| 6d. Tabs or library mode, one window for all files, sizes on the model, more for the section, all metadata | done, reviewed. The owner tries it with the installer |
| 7. Installers, file types, README, draft release | done, reviewed. The owner tries the whole installation from GitHub |
| 8. Volume and mass, updates inside the app, builds on GitHub, comparison with other viewers and AI test with graphs, final audit | done, reviewed. What may come later is under "Future ideas" in section 11 of `DESIGN.md` |

All 33 NIST files, 6 speed files and 12 STL files open and match the reviewed values, and every picture was looked at.

## Next action

**Nothing, until the owner says so.** Only they decide when something is published. SkimViewer is installed on this PC and belongs to them, so do not start, change or remove it, and do not run `tools/install_check.py` here.

**Suggested next:** protect `main` and the tags `v*` on GitHub, because updates are not signed. Then a small v0.1.1, because only with it an update between two published releases can be tested. The owner has tried the installer, volume and mass, the prompt for updates, and the MCP plugin in Claude Code, and all are good.

**A suggestion to decide on:** the key of the cache holds the bytes of the kernel program, so after every update each STEP file is converted and stored once more, also if the kernel's sources are the same. A key made of its sources would avoid that. See "how large the cache gets" in `docs/BENCHMARKS.md`.

## Needed for what comes

- **Comparison:** F3D 4.0.1 (`f3d-download`), Foxtrot (`foxtrot`, built), Papa's viewer (`papa`) and Ottogeo's server (`ottogeo`) are in `benchmarks/results/tools`, which git ignores. `benchmarks/viewers.py` times the viewers all in the same way, with memory and processor use
- **`target` is empty** since a cleanup on 2026-12-25, so the first `just build` and `just test` take minutes. The trial builds of the speed experiments are gone as well. Their scripts are still in that folder (`mimalloc/compare.py` measures the first body), their results in `docs/BENCHMARKS.md`. For an older kernel to compare with, unpack `SkimViewer-portable.zip` of a release

## Not tested

- The connection to Codex with somebody signed in, and to Claude Desktop
- Our thumbnails for real files in Explorer itself. PowerToys came first on this PC until SkimViewer could be the default program. With a made-up ending they work through Windows
- The installers on Windows 10, on a PC without any developer tools, and with thumbnails on while the program is on another drive than the temp folder
- An update from inside the app between two published releases. Its halves are tested on their own: installing with both real installers on GitHub's machines, and the download with a release of another project
- An `.exe` update that is cut off by a power failure. The app then says that the installer did not finish, and installing it again should repair everything. **Never try a failing update with the `.msi` on the owner's PC:** it once left an entry that only admin rights could remove. A throwaway Windows at GitHub is the place
- An `.msi` update with a click through its pages for repairing, for removing, and for programs that are in the way
- "Copy picture" pasted into another program. A test sees the picture leave the app, but not arrive, because it would replace what the owner has on the clipboard
- The real window at another scale than this screen's 200 %. The pictures of the tests are at 100, 125, 150 and 200 %
- Thumbnails of files on OneDrive that are not on the PC yet. Windows may download them, as it may for images

## Ideas for more speed, not built

- Draw the first picture of a small STL file without the graphics driver, and change over when it is ready. Worth it if another viewer turns out to be faster
- Take the area of single faces from the exact calculation for bodies. It would cost up to 4 s once for each file

## Needed from the owner

Nothing that stops the work. To look at when there is time: the grey `#9A9FA4` of parts without a color. Section 10 of `DESIGN.md` lists what only the owner can decide, with a suggestion for each.
