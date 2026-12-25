# Handoff

Where the work is and what comes next, for a session with no other context. `CLAUDE.md` says what is in the other documents.

## Where the work is

| | |
|---|---|
| Folder | `C:\Users\craigs\source\projects\skimviewer\skimviewer`. It was one level higher until 2026-12-24. Start the session in here |
| Second repository | `..\skimviewerai`, `skimviewer-ai` on GitHub: the MCP plugin and the CLI skill |
| `main` | Steps 0 to 6b and the audit, all checks passed. Pushed |
| `step-6c-looks` | Step 6c, committed. Step 6d is on top of it. **Not merged and not pushed**: the owner tries 6d first, and has not said yes to a merge |
| `step-7-release` | Only on this PC: `tools/notices.py`, which writes the list of licenses. Sits on the first commit of `step-6c-looks` |
| Prepared | The branch `steps-6b-6c-7`, one commit, only on this PC: first code for the installer and the license list. None of it was ever compiled. Take single files with `git checkout steps-6b-6c-7 -- FILE`. Its documents are out of date |
| GitHub | https://github.com/dukesmith0/skimviewer. Both repositories are private. Only the owner makes them public |
| Running in the background | Nothing |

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
| 6b. Explorer thumbnails | done. Switched on with `just thumbnails on`, later by the installer |
| Audit, two repositories, `skimview open` | done |
| 6c. Icons, light and dark themes, menus, section handles, faster drawing | done. The owner accepted the look of the cuts |
| 6d. Tabs or library mode, one window for all files, sizes on the model, more for the section, all metadata | done, reviewed. The owner tries it with the installer |
| **7. Installer, file types, README, draft release** | **in progress on `step-7-release`** |
| Comparison with F3D, Foxtrot, Papa's Best STL Viewer, and Ottogeo on real files | last, as the owner decided. What may come later is under "Future ideas" in section 11 of `DESIGN.md` |

All 33 NIST files, 6 speed files and 12 STL files open and match the reviewed values, and every picture was looked at.

## Next action

**Step 7** on `step-7-release`, by its plan `docs/superpowers/plans/2026-12-24-step-7-release.md` and section 10 of `DESIGN.md`. The owner wants to go through the whole installation from GitHub: the draft release, the installer, then the plugins of `skimviewer-ai`. Also take in what they say about step 6d: the orange of "Contrast", the labels on the model, the tabs.

## Needed for what comes

- **Step 7:** the owner wants an `.exe` and an `.msi`. The release build should leave out the picture libraries of OCCT that nobody uses
- **Comparison:** F3D 4.0.1 (`f3d-download`), Foxtrot's source (`foxtrot`, not built), Papa's viewer (`papa`) and Ottogeo's server (`ottogeo`) are in `benchmarks/results/tools`, which git ignores. `benchmarks/viewers.py` times the viewers all in the same way, but has not run yet
- **Reports and prototypes of the speed experiments,** and earlier kernels to compare with, are in the same folder. `mimalloc/compare.py` measures the first body

## Not tested

- The connection to Codex with somebody signed in, and to Claude Desktop
- Our thumbnails for real `.stl` files in Explorer. PowerToys comes first on this PC until SkimViewer can be the default program (Step 7). With a made-up ending they work through Windows
- "Copy picture" pasted into another program. A test sees the picture leave the app, but not arrive, because it would replace what the owner has on the clipboard
- The real window at another scale than this screen's 200 %. The pictures of the tests are at 100, 125, 150 and 200 %
- Thumbnails of files on OneDrive that are not on the PC yet. Windows may download them, as it may for images

## Ideas for more speed, not built

- Draw the first picture of a small STL file without the graphics driver, and change over when it is ready. Worth it if another viewer turns out to be faster
- Take the area of single faces from the exact calculation for bodies. It would cost up to 4 s once for each file

## Needed from the owner

Nothing that stops the work. To look at when there is time: the grey `#9A9FA4` of parts without a color, and whether screen readers should be supported, which needs another library (`accesskit_winit`). Section 10 of `DESIGN.md` lists what only the owner can decide, with a suggestion for each.
