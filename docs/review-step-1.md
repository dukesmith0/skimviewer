# Open findings from the Step 1 review

Two reviews of `git diff main..cf3c4b8`, by reading only. Delete this file when the list is empty.

# Drawing and command line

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

# Kernel, loader and cache

## Fix before merging

- K1. **Geometry that OCCT cannot translate vanishes uncounted** (`reader.cpp:319-329`, `440-456`). OCCT only warns and returns the rest, so we say "0 failed faces". Repair can also remove a face (`process.cpp:45-62`). Count STEP faces without a shape, and faces that repair maps to nothing, and report them
- K2. **Assemblies placed with MAPPED_ITEM are drawn wrong** (`reader.cpp:250-254`, `436-437`): every part twice, once in the wrong place. Skip unplaced children when the assembly has its own shape, otherwise report them. Add a fixture
- K3. **The cache can hold the wrong model for good** (`load.rs:65-79`), if the file is saved between hashing and reading. Compute the key again after converting and publish only if it is the same
- K4. **Overlapping ranges pass validation** (`model.rs:139-166`): a 2 MB file can ask for gigabytes. The counts must add up to their totals. Refuse a face without triangles that is not marked as failed
- K5. **The cache reader skips checks the pipe reader makes** (`cache.rs:229-239`): body number, stage, empty blocks

## Fix before the app relies on streaming

- K6. Face IDs can differ between app and CLI (`main.cpp:130-152`): full repair must be decided from the fine mesh in both modes
- K7. One bad edge loses the whole file (`send.cpp:110`, `main.cpp:132-145`). Catch per edge and per face
- K8. A kernel can keep a load going forever by repeating a body (`load.rs:182-187`)
- K9. Structure size and depth are unlimited (`model.rs:242-251`, `292-307`)
- K10. Opening a `.skim` by path maps the user's file (`cache.rs:85-87`): a removed USB stick would end the viewer. Read it into memory
- K11. Outlines beside a failed face are missing (`send.cpp:187-197`)
- K12. The preview stream has no test in Rust, and the kernel check does not reach it
- K13. `correctness_check.py` can pass without checking: empty folders, a crash in the full-repair run

## Smaller

- `cache.rs:73`: only the `.skim` is marked as used, so its `.brep` goes first and never comes back. Step 4 needs it
- `load.rs:110-126`: a body over 1 GB says "stopped responding". Say that it is too large
- `main.cpp:46`: half the logical processors is not one thread per core without hyper-threading
- `send.h:9` names a file that does not exist; `quoted` can be private
- To check by running: a STEP file cut at 90%, an unbounded plane, and a body that mixes surfaces and ready-made triangles
