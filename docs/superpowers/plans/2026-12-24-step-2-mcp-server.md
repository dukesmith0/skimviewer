# Step 2: MCP server, labels, envelope and sheet

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude Code can ask for a view of a STEP file, see it, and read the IDs of what it sees.

**Architecture:** `skimview mcp` answers over stdio with `rmcp`. One worker owns the graphics device and the current model. Pictures come from the same `shot::take` as the CLI. Labels and dimensions are drawn on the finished image, so the CLI and the server share them.

**Tech stack:** `rmcp` 3 without default features (`base64`, `macros`, `server`, `transport-io`), `tokio` (`rt`, required by rmcp), GDI for text (already in the `windows` crate).

**Spec:** `DESIGN.md` sections 8, 9, 13

## Global constraints

- stdio only. `cargo deny` must stay green: no `mio` networking, `socket2`, `hyper`
- Only the five tools of section 9 will ever exist. This step adds `render` and `inspect`
- Default image 1024 px on a plain background
- Text from STEP files goes into JSON fields only
- Errors say what to do next: "No body b9. This file has b1 to b6."
- Read only inside the folders given at start-up
- Fast tests: 200 ms each

## Review focus

1. A path such as `\\server\share\x.step` from a tricked AI: refused before Windows contacts the server, which would send the user's sign-in hash
2. `..`, links and different letter case leading out of, or into, an allowed folder: judged by where the file really is
3. An assembly with 10,000 bodies: `inspect` stays small and says how to get the rest
4. The file changes on disk between two calls: the new contents are used
5. The graphics driver restarts while the server runs: the next picture still works

## Tasks

### Task 1: labels

**Files:** create `crates/core/src/annotate.rs`; modify `shot.rs`, `crates/cli/src/main.rs`; test in `annotate.rs`, `tests/visual.rs`

**Produces:** `annotate::anchors(ids: &IdImage) -> Vec<Anchor>` where `Anchor { key: (u32, u32), x: u32, y: u32, room: u32 }`, largest room first; `annotate::text(&str, height) -> Mask`; `annotate::label(&mut Image, ...)`; `Shot::labels: Labels::{None, Bodies, Faces}`; facts gain `"labels": {"drawn": [...], "left_out": n}`.

An anchor is the pixel of an area that is farthest from the area's border, so it is always on the visible part, also for a ring. One two-pass distance transform over the ID image finds all of them. A label that would cover another moves along a short line; if there is no room, it is left out and counted.

- [ ] Test: an L-shaped, a ring-shaped and a one-pixel area get anchors inside themselves
- [ ] Test: labels never overlap, stay inside the image, and `drawn + left_out` is the number of visible IDs
- [ ] Test: the same picture twice is the same bytes
- [ ] Visual: `block` with faces, `as1` with bodies. Look at both

### Task 2: envelope and sheet

**Files:** modify `annotate.rs`, `shot.rs`, `crates/cli/src/main.rs`

**Produces:** `Shot::envelope: bool`; `shot::sheet(renderer, model, scene, &Shot) -> Result<(Image, Value), String>`; CLI `render --envelope`, `skimview sheet`.

The envelope is the exact box from the kernel, with its three sizes in mm written at the edges nearest the viewer. A sheet is four half-size pictures: iso, front, top, right, each with its name.

- [ ] Test: a cube seen from the front shows two sizes and not three (the third has no length on screen)
- [ ] Test: a sheet has the requested size, also when it is odd
- [ ] Visual: look at both

### Task 3: the server

**Files:** create `crates/cli/src/mcp.rs`, `crates/cli/tests/mcp.rs`; modify `crates/cli/src/main.rs`, `deny.toml` if needed, `tools/network_check.py`

**Produces:** `skimview mcp [--allow FOLDER]...` (default: the folder it is started in); tools `render` and `inspect`.

- `render`: `file`, `view` or `azimuth` + `elevation`, `width`, `height`, `style`, `labels`, `envelope`, `fit`, `hide`, `isolate`, `highlight`. Returns the PNG and the facts as text
- `inspect`: `file`, `first_body` (default 1), `max_bodies` (default 50). Long text is cut at 200 characters
- [ ] Test, over real pipes: `initialize`, `tools/list` (exactly the expected names, all read-only), `render` returns a PNG and JSON, `inspect` returns the bodies
- [ ] Test: outside folder, `..`, UNC path, missing file, folder instead of file, unknown ID, bad JSON: a clear error, and the next call still works
- [ ] Test: a changed file is read again; a second render of the same model does not open it again
- [ ] Network check runs an MCP session
- [ ] Ask the real Claude Code for a view, with only this server, and see that it describes the picture correctly

### Task 4: close the step

- [ ] Full tests, code review, Ponytail review, `docs/BENCHMARKS.md` (repeat render in one session), `docs/HANDOFF.md`, merge, push
