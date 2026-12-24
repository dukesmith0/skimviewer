# Step 3: app window

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `skimviewer.exe part.step` shows its window at once and the model as it arrives, and lets people look around in it.

**Architecture:** One new crate, `crates/app`. The window thread owns egui, the graphics device and the scene. One loader thread runs `load::open` and sends events. `render.rs` draws the model into its texture, the frame copies that into the window, and egui is painted on top.

**Tech stack:** `egui` 0.38, `egui-winit` 0.38 without default features (`clipboard`; `links` would bring in the banned `webbrowser`), `winit` 0.30, `rfd` 0.18 for the open dialog. A painter of our own, because `egui-directx11` stops at egui 0.35.

**Spec:** `DESIGN.md` sections 1 (targets), 3 (load sequence), 5, 7 of the Display list, 13

## Global constraints

- Window under 100 ms after launch, cached file under 200 ms, 60 fps, no work at all when idle
- No network libraries. `cargo deny` and the import check in `tools/network_check.py` cover the new program too
- "Never move the camera when a body arrives, unless the user has not touched it yet"
- "N faces could not be displayed" is always on screen when it is true
- Text from files is shown as plain text
- Measuring, section view, export and saved preferences belong to later steps. Their buttons come with them, not before

## Review focus

1. A second file is opened while the first still loads: the first kernel stops, and nothing of it shows up in the second
2. The graphics driver restarts, or the PC wakes up: the window recovers with the same view
3. The window is minimized, made 1 pixel high, or moved to a screen with another scale: no crash, no blur
4. 10,000 bodies in the tree: still 60 fps
5. A file that cannot be opened: the message says why, and the previous model stays usable

## Files

| File | Holds |
|---|---|
| `crates/app/src/main.rs` | Start-up, winit events, when to redraw |
| `crates/app/src/window.rs` | Swap chain, egui painter |
| `crates/app/src/app.rs` | State and what each command does. No drawing, so the fast tests cover it |
| `crates/app/src/ui.rs` | Panels, menus, tree, bottom bar |
| `crates/app/src/cube.rs` | The view cube: geometry, picking, drawing with egui shapes |
| `crates/core/src/camera.rs` | gains `orbit`, `pan`, `zoom_at`, `zoom_box`, `turn_to` |
| `crates/core/src/render.rs` | gains `pick(scene, view, x, y)`: one pixel of the ID pass |

## Tasks

### Task 1: camera moves (`camera.rs`)

**Produces:** `orbit(&mut self, right: f64, up: f64, about: DVec3)`, `pan(&mut self, pixels: DVec2, picture_height)`, `zoom_at(&mut self, factor, pixel, width, height)`, `up_axis: Up::{Z, Y}`

- [ ] Test: orbiting keeps `about` on the same pixel; elevation stops at the poles; 360 degrees come back to the start
- [ ] Test: zooming keeps the point under the pointer on the same pixel; panning moves it with the pointer

### Task 2: picking (`render.rs`)

**Produces:** `Renderer::pick(&mut self, scene, view, x, y) -> Result<Option<(u32, u32)>>`, under 5 ms on the largest file

- [ ] Test: agrees with `ids()` at 50 pixels of three models, also outside the picture

### Task 3: state (`app.rs`)

**Produces:** `App` with `open(path)`, `on(Event)`, `select`, `hide`, `isolate`, `show_all`, `neighbour(±1)`; `Loading { done, total }`; it holds the `Model`, `Show`, camera, and whether the user has touched the camera

- [ ] Test: bodies that arrive move the camera only until the first touch
- [ ] Test: events of an earlier file are dropped after a second one is opened
- [ ] Test: next and previous file in a folder, in the order Explorer shows them, with one file and with none
- [ ] Test: hide, isolate and show all, for a body and for an assembly

### Task 4: window and painter (`main.rs`, `window.rs`)

- [ ] The window is created visible with its background color before any other work. Device creation and loading start on threads first
- [ ] Redraw only after input, an event of the loader, or when egui asks for it
- [ ] `SKIMVIEWER_SHOT=path.png` is not added: a test hook in the shipped program is not needed, because Windows can photograph the window

### Task 5: panels (`ui.rs`, `cube.rs`)

- [ ] File menu, recent files, drag and drop, sidebar with tree and details, views, display, bottom bar with pointer modes, status and in/mm
- [ ] The tree is laid out flat, and only its visible rows are drawn
- [ ] Test of the cube: a click in the middle of each face gives that view; 26 places in total

### Task 6: measure and close

- [ ] `benchmarks/app.py`: launch to window, launch to first complete image, for a cached and an uncached file, ten times each, from the outside
- [ ] CPU use over 10 idle seconds
- [ ] Look at the window at 100% and 150%, light and heavy file, in every display mode
- [ ] Network check includes the app. Full tests, code review, Ponytail review, STATUS, merge, push
