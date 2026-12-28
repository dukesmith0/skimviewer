# Handoff

Where the work is and what comes next, for a session with no other context. `CLAUDE.md` says what is in the other documents.

| | |
|---|---|
| Folder | `skimviewer\skimviewer` on the owner's PC. Start the session in here |
| Second repository | `..\skimviewerai`, `skimviewer-ai` on GitHub: the MCP plugin and the CLI skill |
| Published | v0.1.1 on 2026-12-26, https://github.com/dukesmith0/skimviewer. Both repositories are public |
| In work | Nothing. `main` has the version 0.1.2, which is not released |

## Next action

1. The owner tries the first real update from inside the app, from 0.1.0 to 0.1.1
2. Two pull requests of Dependabot are open: Rust 1.101.0 (#2) and base64 0.23.1 (#3). GitHub has passed both. The checks before a merge that need the owner's PC come first

On GitHub, `main` only takes commits on which the jobs `test`, `build`, `use` and `install` have passed, in `skimviewer-ai` the job `connect`. So everything goes there through a pull request: see "How a version is made" in section 10 of `DESIGN.md`.

SkimViewer is installed on this PC and belongs to the owner: do not start, change or remove it, and do not run `tools/install_check.py` here.

## Needed for what comes

- **To compare with other programs:** F3D 4.0.1 (`f3d-download`), Foxtrot (`foxtrot`, built), Papa's viewer (`papa`) and Ottogeo's server (`ottogeo`) are in `benchmarks/results/tools`, which git ignores. For an older kernel, unpack `SkimViewer-portable.zip` of a release

## Not tested

- An update from inside the app between two published releases. Possible for the first time with 0.1.1. GitHub tests its halves: both real installers over the published version, and the download of the newest release
- An `.exe` update that is cut off by a power failure. The app then says that the installer did not finish, and installing it again should repair everything. **Never try a failing update with the `.msi` on the owner's PC:** it once left an entry that only admin rights could remove. A throwaway Windows at GitHub is the place
- An `.msi` update with a click through its pages for repairing, for removing, and for programs that are in the way
- The installers on Windows 10, on a PC without any developer tools, and with thumbnails on while the program is on another drive than the temp folder
- The connection to Codex with somebody signed in, and to Claude Desktop
- Our thumbnails for real files in Explorer itself, and of files on OneDrive that are not on the PC yet
- "Copy picture" pasted into another program. A test sees the picture leave the app, but not arrive, because it would replace what the owner has on the clipboard
- The real window at another scale than this screen's 200 %. The pictures of the tests are at 100, 125, 150 and 200 %

## Ideas for more speed, not built

- Draw the first picture of a small STL file without the graphics driver, and change over when it is ready
- Take the area of single faces from the exact calculation for bodies. It would cost up to 4 s once for each file

## Needed from the owner

Nothing that stops the work. To look at when there is time: the grey `#9A9FA4` of parts without a color.
