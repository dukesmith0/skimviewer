# Step 6: STL, Export, Preferences

**Goal:** STL files open in the app, the CLI and over MCP, without the kernel. Models can be saved as STL and PNG. Preferences holds the settings and the cache.

**Architecture:** `stl.rs` turns a file into the same `Structure` and `Geometry` blocks that the kernel sends, so the renderer, picking, sections and the sidebar work as they are. It sends the raw triangles. Edges and a report on its defects come only on request, as a second version of the body that shares the triangles in memory and on the graphics card.

**State on 2026-12-24: done.** The owner turned edges and holes off by default while this was built. Results are in `docs/BENCHMARKS.md`, decisions in DESIGN.md.

**Spec:** DESIGN.md Step 6 in section 11 (reader rules, tests, speed targets), sections 5, 6 and 12.

## Global constraints

- Pure Rust, no new dependency. An STL never starts the kernel process
- The file is untrusted: no allocation from its triangle count, no number that is not finite, no text from the file in an error message
- Nothing is left out silently. Triangles that cannot be read are counted and reported
- Broken meshes still open. The CLI and MCP never assume a unit
- No target or test is loosened. `benchmarks/stl` is never committed

## Decisions

- **Binary or text:** binary if the size is exactly 84 + 50 x count bytes. Otherwise text, if it has at least one triangle that reads as text. Otherwise it is binary with a wrong count: more bytes than the count needs are ignored, fewer are an error that says how much is missing. A text file cannot pass the first test by accident, because four letters read as a count mean more than 7 GB
- **A file is one body**, also with several objects in it. The pieces are counted and reported
- **Points are the same only if their coordinates match exactly**, as in `expected.json`. 0 and -0 are the same
- **"Without area" in `expected.json` means two equal corners**, checked on six files. Such a triangle is left out when sides are counted. One with three different corners in a line stays: `3dbenchy` has 11 of them, and would get 29 open edges without them
- **One body with one surface.** No faces, and no radii fitted to triangles: the owner does not need them
- **Edges** are drawn where two triangles meet at more than 30°, and where the mesh is open. Each is a straight line between two points, so distances can be measured from there. A mesh so rough that most of its sides are such lines gets none
- **Normals** come from the triangles. The stored ones are ignored
- **No cache for STL.** Reading is only 40 of 216 ms for 950,000 triangles, and a cache file would be larger than the STL
- **Unit:** the app assumes mm, says so and offers to change it. If the largest dimension is under 1, it suggests meters or inches, but converts nothing by itself

## Tasks

1. **Reader** (`stl.rs`). Tests in code: binary, text, uppercase, CRLF, "solid" in a binary header, 0 bytes, header only, cut off in a triangle, a count of 4 billion, NaN, flipped normals, missing `endsolid`, comma decimals, byte order mark, several objects, a name that contains keywords
2. **Defects:** equal points, pieces, open edges, edges shared by more than two, triangles without area, and whether all triangles face the same way. Tests: a cube, a cube without one triangle, two cubes, a turned triangle. In the background: every file against `expected.json`
3. **First picture:** `load::open` sends STL files to the reader. Raw triangles first. Measure against the targets before anything is made faster. One vertex buffer may not be larger than the graphics card allows, so a large body may need several
4. **Finished body:** edges. Sections stay unfilled where the mesh is not closed
5. **App:** file types in the dialog, dropping, leafing through a folder; the sidebar; a note such as "333 open edges"; the unit
6. **CLI and MCP:** STL in every command and tool. Mesh-based, unit "not stated in the file". What needs STEP data says so
7. **Export:** STL of the whole model or of one body, coarse or fine, and PNG of the view. File menu and CLI. Test: export and read back, with the same triangles, volume and size
8. **Preferences:** defaults for the view, mouse style, clear cache with its size
9. **Stress**, in the background: 9.5 million triangles made from 10 copies of `nasa_moon_tycho` in the temp folder, deleted afterward
10. **Speed experiment 4** (meshoptimizer), if its prototype wins. It lost, see `docs/BENCHMARKS.md`

## Review focus

- 9.5 million triangles: memory, buffer sizes, and stopping while it loads
- Files made to be slow: all points with the same hash, a million pieces, one endless line of text
- Text files with only CR as line ends, or everything on one line
- Copies of one mesh inside each other, and triangles that are there twice
