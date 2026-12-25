# Step 7: installer, file types, README, draft release

**Goal:** somebody downloads one file, installs it without admin rights, and opens a STEP file with a double-click. Uninstalling leaves nothing behind.

**Architecture:** `just release` builds everything, collects it in `target/dist/SkimViewer`, and makes the installer and the portable zip from that one folder. `installer/skimviewer.iss` (Inno Setup) only copies files and asks. `skimviewer.exe` does the rest.

**Spec:** DESIGN.md section 10, Step 7 in section 11. Needs Steps 6 to 6c.

## Decisions

- **The pages of the installer** are in section 10 of DESIGN.md. No page for the license and none for the folder
- **Per user, no admin rights:** `PrivilegesRequired=lowest`, into `%LOCALAPPDATA%\Programs\SkimViewer`, registry under HKCU
- **File types:** ProgIDs `SkimViewer.step` and `SkimViewer.stl`, `OpenWithProgids`, and `RegisteredApplications` with its capabilities. "Make SkimViewer the default for:" has a checkbox for each ending (the owner, 2026-12-24), see DESIGN.md section 10. For a type without a chosen program, the default value of `Software\Classes\.ext` becomes our ProgID, and uninstalling puts the old value back if ours is still there. For the others the last page opens our page in the Default Apps settings
- **Everything is copied, and options only switch things on** (the owner, 2026-12-24): the app has to be able to do it later, and never goes online. A module in `crates/app` registers and unregisters the default types, the thumbnails and the PATH. The installer calls `skimviewer.exe` with the choices, the uninstaller calls it to undo all, and Preferences shows the same switches. Tests use a registry key of their own. `installer/skimviewer.iss` loses its `[Registry]` part, and `tools/thumbnails.ps1` can go
- **Thumbnails are registered in two places:** under our ProgIDs, which win when SkimViewer is the default program, and under `SystemFileAssociations`, for when it is not and nobody else has any
- **Options:** default program for each type (on where nobody has chosen one), `skimview` on the PATH (on), thumbnails and desktop shortcut (both off). Nothing about AI
- **`SkimViewer.mcpb`** for Claude Desktop lives in the repository `skimviewer-ai`. Only settings: it starts the installed `skimview`, with a dialog for the folders. `--allow` has to take several folders at once for that
- **PATH:** added at the end of the user's PATH, never twice, and exactly that entry is removed on uninstall
- **Uninstall** asks whether to delete the cache and the settings as well. Both are in `%LOCALAPPDATA%\SkimViewer`
- **Microsoft's runtime DLLs** stay beside the kernel, so nothing has to be installed first. Our own programs link theirs in (`+crt-static`), if that works with every dependency
- **Licenses:** `tools/notices.py` writes `THIRD_PARTY_NOTICES.txt` from what is really shipped: the package of each DLL in `target/kernel`, and every crate in our programs. It fails if one has no license text
- **OCCT and LibRaw are LGPL-2.1,** FreeImage can be used under its own license or the GPL. All are separate DLLs, and the notices say where their source is
- **The release on GitHub stays a draft.** Publishing it is the owner's decision. The repositories are public since 2026-12-24, on the owner's word

## Found while planning

OCCT's package pulls in picture libraries that we never use: FreeImage, LibRaw, OpenEXR, TIFF, WebP, JPEG and their helpers come with `TKService`, which `TKDESTEP` needs through `TKVCAF`. 67 DLLs and 49 MB. Our own OCCT build without FreeImage would drop about 20 DLLs and the LGPL of LibRaw. Measure how much smaller the installer gets before deciding: this is the only reason to build OCCT ourselves.

**Not done:** the installer is 19 MB with all of them, so an OCCT build of our own is not worth its upkeep. The `.mcpb` is not built either: nobody could test it here without Claude Desktop, and the plugins for Claude Code and Codex work without it.

## Tasks

1. `tools/notices.py`, with a test that it notices a DLL without a license
2. `just dist`: one folder with everything, and a check that it runs without the conda environment on the PATH
3. `installer/skimviewer.iss`, and an `.msi` from the same folder (the owner, 2026-12-24). First look up which tool makes the `.msi`, its license, and whether it can install for one user without admin rights. If one tool can make both, take that one. Test each over the other: one entry under Apps, and nothing left behind
4. Install, open one file of each type, uninstall, and compare registry, PATH and folders before and after. From a normal terminal
5. Upgrade over an older version while the app is open
6. `README.md`: what it does with pictures, how to install and why SmartScreen warns, the CLI, connecting an AI over MCP, measured speed, limitations, building it yourself
7. In `skimviewer-ai`: the `.mcpb`. Pack it, install it in Claude Desktop, ask for a size, remove it. Then follow its README with an assistant on an installed SkimViewer
8. Portable zip: runs from any folder, also one with spaces and umlauts
9. Draft release with both installers, the zip and their SHA-256. The `.mcpb` goes into a draft release of `skimviewer-ai`

## Review focus

- A PATH with `%VARIABLES%` in it must keep them: read and write it as `REG_EXPAND_SZ`
- A person who already has another program for STL files keeps it as the default
