# Handoff

**Here:** where the work is, what comes next, and what is not tested, for a session with no other context.
**Not here:** how to work (`CLAUDE.md`), ideas for later (section 11 of `DESIGN.md`), what is finished (git).
**Rules:** update it with every step. Delete what is done.

| | |
|---|---|
| Released | v0.1.1, on 2026-12-26 |
| On `main` | 0.1.2, not released |
| In work | Nothing |

## Next action

1. The owner tries the first real update from inside the app, from 0.1.0 to 0.1.1
2. Two pull requests of Dependabot are open: Rust 1.101.0 (#2) and base64 0.23.1 (#3). GitHub has passed both. The checks before a merge that need the owner's PC come first
3. A plan for moving the MCP server to `skimviewer-ai`, for the owner to approve (section 11 of `DESIGN.md`)

## Needed from the owner

Nothing that stops the work. When there is time: the grey of parts without a color (section 5 of `DESIGN.md`).

## Not tested

- An update from inside the app between two published releases, possible for the first time with 0.1.1. GitHub tests its halves: both real installers over the published version, and the download of the newest release
- An `.exe` update that is cut off by a power failure. The app then says that the installer did not finish, and installing again should repair everything
- An `.msi` update with a click through its pages for repairing, for removing, and for programs that are in the way
- The installers on Windows 10, on a PC without developer tools, and with thumbnails on while the program is on another drive than the temp folder
- Our thumbnails for real files in Explorer itself, and of files on OneDrive that are not on the PC yet
- "Copy picture" pasted into another program. A test only sees the picture leave the app
- The real window at another scale than 200 %. The tests' pictures are at 100, 125, 150 and 200 %
- What `skimviewer-ai` has not tested is in its README
