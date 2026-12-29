# Handoff

**Here:** where the work is, what comes next, and what is not tested, for a session with no other context.
**Not here:** how to work (`CLAUDE.md`), ideas for later (section 11 of `DESIGN.md`), what is finished (git).
**Rules:** update it with every step. Delete what is done.

| | |
|---|---|
| Released | v0.1.1, on 2026-12-26 |
| On `main` | 0.1.2, not released |
| In work | 0.1.2, by the plan in `docs/superpowers/plans`. Branches: `app`, `kernel`, `cuts` and `fields`, in `skimviewer-ai` `fields` |

## Next action

1. The branches that are not on `main` yet, in the order of the plan. `fields` is built but not merged before step 2
2. The AI test, version 2 of its questions, on the owner's plan, who allowed 200 sessions in all: 56 to see which of four changes to the texts for AI help, then 140 for the numbers that get published
3. The owner types `/release`

For the next list, not approved yet:

- A pocket in the floor of another pocket is not listed
- `skimview diff` without `--json` does not warn of missing faces in the old file
- `charts.py ai` would mix results of two versions of the questions

## Needed from the owner

Steps 2 and 3. When there is time: the grey of parts without a color (section 5 of `DESIGN.md`).

## Not tested

- An update from inside the app with the `.exe`. With the `.msi` the owner has done it, from 0.1.0 to 0.1.1. GitHub tests its halves: both real installers over the published version, and the download of the newest release
- An `.exe` update that is cut off by a power failure. The app then says that the installer did not finish, and installing again should repair everything
- An `.msi` update with a click through its pages for repairing, for removing, and for programs that are in the way
- The installers on Windows 10, on a PC without developer tools, and with thumbnails on while the program is on another drive than the temp folder
- Our thumbnails for real files in Explorer itself, and of files on OneDrive that are not on the PC yet
- "Copy picture" pasted into another program. A test only sees the picture leave the app
- The real window at another scale than 200 %. The tests' pictures are at 100, 125, 150 and 200 %
- What `skimviewer-ai` has not tested is in its README
