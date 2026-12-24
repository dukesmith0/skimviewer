# Step 6c: icons, light and dark themes

**Goal:** the owner's icons in both programs, and a light and a dark theme that follow Windows.

**Architecture:** `crates/app/src/theme.rs` holds every color as a named token, once for light and once for dark. Nothing else in the app has a color of its own. The renderer gets the few colors that depend on the theme with each picture, in `View`.

**Spec:** DESIGN.md section 5, "Icons and themes". Needs Step 6 (preferences).

## Decisions

- **Icons and version details** are put into `skimviewer.exe` and `skimview.exe` by `winresource`, a build-time dependency only. Without version details, the Task Manager and "Open with" show the file name instead of SkimViewer
- **The window icon** comes from the same resource, so there is one source for all sizes
- **Theme setting:** System, Light, Dark in Preferences. System follows Windows while the app runs (`ThemeChanged` of winit). The title bar follows with `set_theme`
- **Highlighting in the model** uses the accent color in the app. The CLI and MCP keep theirs, because their pictures ignore the theme
- **CLI and MCP background** becomes the light viewport `#E9EBED`, with `--background RRGGBB` to change it. This changes the reference pictures: look at every one before accepting
- **Selection** also gets thicker lines, so it does not depend on color alone. Edges already do (2.5 times), bodies and faces need an outline

- **Tool icons** (the owner, 2026-12-24): pointer, hand, dashed box and ruler instead of "Select", "Pan", "Zoom to box" and "Measure" in the bottom bar. Drawn by the app as lines on a 16 x 16 grid, so they are sharp on every screen, follow the theme and need no image files. Each keeps its name for the tooltip, with its key, and for screen readers if we ever support them. In the menu behind the arrow, the icon stands beside the word

- **Views, Section and Display** at the top right become icons too (the owner, 2026-12-24): a cube, a cube with a cut, and an eye, drawn like the others
- **Menus** as proposed in `docs/menus-and-shipping.md`: Help is new, Preferences no longer repeats Display, and File gets Reload, Copy picture, Previous, Next and Show in Explorer

## Tasks

1. `theme.rs` with the ten tokens. Tests: contrast of every text token on panel and control is at least 4.5:1, in both themes; no color literal in any other file of the app
2. All of `ui.rs`, `cube.rs` and `window.rs` on tokens
3. Viewport, grid, edge and accent colors through `View`. Tests: the background pixel, the highlight color, and a part without color against both viewports
4. Preferences: System, Light, Dark. Test: the choice is kept, and a change in Windows only counts with System
5. Icons and version details. Test: the finished programs contain the nine sizes of `skimviewer.ico`, byte for byte
6. Axes in red, green and blue that read well on both
7. Tool icons in the bottom bar and at the top right. Tests: each one is found by its name and works as the word did; pictures at 100, 150 and 200 %
8. Menus. Tests: every entry by its name; a file that changed on disk is offered again and keeps the camera; `Ctrl+C` still copies selected text; Licenses shows the notices that ship
9. Pictures of both themes: sidebar open, a face selected, a measurement, a section, with a dark, a white and a teal part. Look at all of them
10. **UI review with the skill `ui-ux-pro-max:ui-ux-pro-max`** (asked for by the owner, 2026-12-24), on the pictures of task 9 and the running app: contrast, spacing, target sizes, keyboard use, wording, empty and error states. Fix what fits DESIGN.md. List what would change a decision of the owner, and ask

## Not decided by the design, to be shown to the owner afterward

- The part color for models without one: a neutral grey that has to be clear on `#E9EBED` and on `#141517`
