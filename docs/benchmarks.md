# SkimViewer compared with other tools

What SkimViewer does better than other programs, what it does worse, and what nobody has measured yet. Every number here was measured on one PC and can be repeated. `docs/perf.md` has all timings of our own versions.

**State on 2026-12-24: the quality of Ottogeo's answers and the tokens of one kind of answer are compared. No speed is.** Until that table is filled, this page does not say that we are faster than anybody.

## What we can already say

Our own numbers. Median, on the PC described in `docs/perf.md`.

- **A model opened before is on screen in 0.17 to 0.18 s**, from launch, also an assembly with 5,744 faces
- **The window is there after about 0.06 s**
- **An STL file with 950,000 triangles is on screen 0.22 s after launch**, and one with 9.5 million after 1.2 s
- **An AI gets a picture in 15 to 42 ms** once the model is loaded, also with 10,000 bodies
- **10,000 placed screws load in 0.45 s.** With OCCT's own way of reading the structure it was 22 s
- **A lost face is never kept quiet.** Every load counts the faces that could not be shown. In the 39 real files that is 8 of 4,123 faces in `KR600`, all under 1.6 mm, and none in the other 38
- **Every measured number says how far to trust it**: exact, recognized from a spline, or fitted to triangles
- **No network.** Tests check that nothing opens a connection

## Quality: Ottogeo 0.10.1, an MCP server for STEP files

Its answers come from `docs/ottogeo-report.md`. Ours come from our tests. The same questions have not been put to both in one run yet.

| Question | Right answer | Ottogeo | SkimViewer |
|---|---|---|---|
| Size of a ring, `torus` | 50 x 50 x 10 mm | 54.1 mm wide | right |
| Size of `KR600` | 2517 x 1303 x 2941 mm, by our own calculation | 5652 x 5650 x 3798 mm | see left |
| Bodies in `KR600` | 60, the file lists 60 solids | 61 | right |
| Distance between trimmed faces | known | right, 8 of 8 | right, and also gives the closest points and the angle |
| Volume, area and validity of a whole model | known | volume right on simple solids, 0.86 % off on `spline_cylinder` | **cannot answer yet.** In work: volume right to 0.000014 % on `spline_cylinder`, area not tested |
| Tolerances written in the file (PMI) | known for 4 NIST files | right on 3 of 4, and does not say what is missing on the fourth | **cannot answer yet** |
| Differences between two files | known | finds them | **cannot answer yet** |
| Pictures | | none | yes |

## Tokens: Ottogeo 0.10.1

One answer to "what is in this file", counted with `o200k_base`, which is only an estimate for Claude. Theirs is counted once, although their server sends each answer twice. The answers do not hold the same: theirs has volume and area, ours has the size, color, place and name of each body.

| Model | Bodies | Ottogeo | SkimViewer |
|---|---|---|---|
| `block` | 1 | 348 | 295 |
| `torus` | 1 | 374 | 336 |
| `spline_cylinder` | 1 | 374 | 377 |
| `nested_assembly_colors` | 6 | 395 | 914 |
| `as1-oc-214` | 18 | 486 | 3,070 |
| `KR600` | 60 | 382 | **9,365** for the first 50 bodies |
| `RC_Buggy` | 211 | 3,663 | **12,024** for the first 50 bodies |
| `screws_10000` | 10,000 | **59,371** | 6,709 for the first 50 bodies |
| The list of tools, once per session | | 3,234 | 1,257 |

**For real assemblies ours is far too long today.** Step 6a replaces it with a summary under 2 KB. That is built, but neither released nor counted in tokens, so the table shows what we had before it. Rounding the numbers alone would save 16 to 24 %.

## Still to be measured

This comes after Step 7, when our own program is complete.

| Compared with | On | State |
|---|---|---|
| Ottogeo 0.10.1 | The same questions: right or wrong, tokens, time. Also questions that we cannot answer | first token counts, see above |
| [F3D](https://github.com/f3d-app/f3d) 4.0.1 | STEP and STL: launch to finished picture, and the picture itself | downloaded |
| [Foxtrot](https://github.com/Formlabs/foxtrot), commit `69fb376` | STEP: the same, and its volumes, because its own README says that it fails on some surfaces | to be built |
| [Papa's Best STL Viewer](https://papas-best.com/stlviewer_en) 23.12.9 | STL: launch to finished picture | downloaded |

## Limitations

- **`inspect` is too long for an AI on real assemblies**: 9,365 tokens for `KR600`, where Ottogeo needs 382
- **Windows only**
- **STL files have no faces here**, so no radii, holes or flat areas are recognized on them. Points, corners and distances can be measured. Whether a mesh has holes is only checked on request
- **A very large STL file needs much memory**: 2.0 GB for 9.5 million triangles and 0.34 GB for 950,000. If there is not enough, it says so and does not open
- **A new large file takes about a second** until its first body: 0.78 s for `KR600` and 0.95 s for `RC_Buggy`, and 1.1 to 1.3 s in one run of twenty. Everything is there after 3.1 and 3.7 s
- **`plate_5000_holes` does not finish.** A time limit stops it cleanly. Ottogeo did not finish it within 2 minutes either
- **8 faces of `KR600` cannot be shown**
- **10,000 bodies cut by a section** are slower than 60 pictures a second. So is an MCP picture of 10,000 bodies with face labels: 60 ms instead of 50
- **No volume, mass, tolerances, pass/fail checks or comparison of two files yet.** They come with Step 6a, which is in work

## How it is measured

- **Viewers**: `benchmarks/viewers.py` starts every program with a file and watches its window from the outside, until the finished picture is there. The programs take turns. It keeps the last picture of each, because a viewer that leaves faces out has not won
- **First load and later loads are separate rows**, because we keep a cache and others may not
- **Nothing else runs during a timing**, and the file is already in Windows' file cache
- **Where another tool is better, this page says so**
