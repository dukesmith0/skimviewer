# Open findings from the Step 1 review

Review of the drawing and command-line half of `git diff main..cf3c4b8`, by reading only. Nothing here has been reproduced or fixed yet. The kernel, loader and cache half still needs its review. Delete this file when the list is empty.

## Fix before merging

1. **`info` gives wrong sizes for rotated bodies** (`shot.rs:180`, `render.rs:231`). The corners of the local box are turned, so a cylinder of radius 5 turned 45 degrees about its axis reports 14.14 instead of 10. Unless the placement is a quarter turn, use the placed vertices and say the size is not exact. The only rotated fixture is turned 90 degrees, so tests miss it
2. **`visible` is wrong for transparent pictures** (`shot.rs:136-141`, `render.rs:662`). Inner bodies can be seen but are not listed. List every shown body whose box overlaps the picture, and assert it in `transparent_shows_what_is_inside`
3. **`--fit` on something without geometry draws an unrelated 1 mm view** (`shot.rs:114`, `camera.rs:44`), for example on a failed face of `KR600`. Return an error. `--fit` has no test at all
4. **The output can destroy the input or an earlier picture** (`main.rs:157`). `render part.step -o part.step` replaces the CAD file. A full disk leaves half a PNG. Refuse equal paths; write beside the target, then rename

## Fix before Step 2 relies on it

5. **A `Scene` drawn by a second `Renderer` uses the first device's buffers** (`render.rs:487`). Undefined behaviour after the graphics driver restarts. Keep the device in `Scene` and start over if it differs in `prepare`

## Should fix

6. **Edges show through thin walls** (`render.rs:735`, `shaders.hlsl:139`): 1 mm sheet on a 1 m cabinet. Use a slope-scaled depth bias on surfaces and a tiny constant for edges, then look at the references again
7. **Highlighting one edge with edges off draws all edges** (`render.rs:649-650`). Matters for the app
8. **Very large pictures** (`render.rs:583-604`, `shot.rs:41`): 8192 x 8192 needs 2.25 GB of graphics memory, or 4.75 GB transparent, and keeps it. The error does not suggest a smaller size
9. **A stray far-away body makes zoomed views jagged** (`render.rs:492,512`): positions are 32-bit from the middle of the scene

## Smaller

- `shot.rs:109`: when the file hides every part, the error does not mention `--isolate`
- `main.rs:120`: all write errors are ignored, so `info --json > file` on a full disk gives cut-off JSON and exit code 0. Ignore only a closed pipe
- `main.rs:203`: a line break inside a part name can forge lines in `info`
- `main.rs:159`: `json!(path)` panics on a path that is not valid Unicode
- `main.rs:106`: messages count failed faces per shape, JSON per placement
- `render.rs:641` and `render.rs:755-759`: views and buffers are set up again more often than needed
- No tests for a mirrored placement, a highlighted edge, and the Parts and Realistic colors
- Can go: the `Look` enum that copies `Style`, `Model::failed_faces` beside `shot::failed_faces`, the `Option` in `Ids`
