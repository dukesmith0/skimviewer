# Ottogeo: what to take from it

- **Source:** github.com/mattmohandiss/cad-mcp-server, version 0.10.1, commit `f9ac1b18`. MIT, "Copyright (c) 2025-2026 Matt Mohandiss". Tested 2026-12-24.
- **Build:** their `sidecar.cpp` unchanged, compiled with MSVC against our OCCT 8.0.2 (they pin 8.0.1). Their ready-made binary was not run.
- **Files:** `benchmarks/generated` and `benchmarks/speed`. On `plate_5000_holes`, `inspect` **did not finish within 120 s** (one run, peak 362 MB of the 8 GB allowed).
- **Tokens:** `o200k_base`, an estimate for Claude. One copy counted. The server sends each answer twice (`content` and `structuredContent`), so a client that passes on both pays double.
- **Times:** median of 3 under the benchmark lock. "Small" means the simple generated parts.

**The claims:** five tools, about 1,470 lines of C++, no STL and no images are all true. "No pass/fail checks" is not quite true: `describe_pmi` marks diameter callouts satisfied or violated.

## Features

| Feature | Right or wrong | Tokens | Time | Verdict |
|---|---|---|---|---|
| inspect: volume, area | Simple solids right to 1e-12. **`spline_cylinder` volume 0.86% off, area 0.18%.** Worst KR600 body 0.75% off | 348-384 simple part | Small 66-108 ms, 11752 2.3 s, KR600 13.7 s, RC_Buggy 41 s. Repeat 2-88 ms | **Improve**: adaptive precision, once per unique body |
| inspect: size | **Wrong on curved parts.** Torus 54.1, not 50. KR600 5652 x 5650 x 3798, not 2517 x 1303 x 2941 mm | in inspect | in inspect | **Skip**: ours is right |
| inspect: units | **Wrong label.** `inch_block` reported as mm, 11752 as cm. Values agree with the label | in inspect | in inspect | **Skip** |
| inspect: counts, validity | KR600 61 bodies, not 60. RC_Buggy "invalid", without saying which body. Open shell: volume `null`, correct | in inspect | in inspect | **Adopt** validity and `null`, but name the body |
| find_entities | No wrong value seen in what it lists. **as1: 0 cylinders, though 28 unique spline faces are cylinders.** No axis, no hole or shaft | 111 per face; 50 KR600 faces 5,776 | Cylinders: small 2-10 ms, KR600 6.1 s, RC_Buggy 24 s, every time | **Skip**: ours finds them |
| measure: distance | 8 of 8 right, also overlapping balls (0). No closest points, angle or axis distance | 275-296 | Small 2-28 ms, one 11752 face pair 7.1 s | **Skip**: ours gives more |
| measure: thickness | Flat walls right. **Cylinder 1.2, not 10. Sphere 0.48, not 24** | about 300; 2,878 with samples | see "Not tested" | **Improve**: useful, wrong direction |
| measure: ray, ray_grid | Hits right. **Without an origin, a ray starts at 0,0,0, not at the documented center.** `bidirectional` ignored for `ray` | 250-302 | 50-653 ms in 3 large files | **Adopt** the caster only, inside `measure` |
| measure: section | Straight cuts right. Tilted ellipse 1.7e-4 off. No area | **2,560 for 31 edges, 22,191 for 342** | 49-387 ms | **Skip**: ours has filled outlines |
| measure: draft | Cone right to 1e-12. One point per face, so a sphere gives 0 | 269-297 | 7-40 ms | **Improve**: give min and max |
| measure: point in body | 3 of 3 right. Does not say which body | 273-296 | 48 ms to 2.5 s | **Adopt**, for one named body |
| measure: continuity | 15 of 15 edges right on one filleted block | 1,012 for 15 edges | not timed | **Skip** for now: no request for it |
| describe_pmi | No PMI in our two sets: says `none`, correct. Extra, 4 semantic NIST files: 3 match the file. **FTC 08: reports 23 of 33 tolerances and 6 of 10 dimensions, no warning** | about 200 empty; 2,104-8,481 | Small 2-8 ms. NIST 170-610 ms, no lock | **Adopt**, plus a count check |
| diff | Differences right for block and `inch_block`. No before or after values, no changed faces | about 500, also for identical files | Small 8-39 ms, KR600 17.8 s, RC_Buggy 65 s | **Improve** |
| Changed file refused | Works (SHA-256) | 76 per answer | in each call | **Adopt** the idea, with a short hash |

## Code worth reusing (`occt/sidecar/cpp/sidecar.cpp`)

We had none of these when I read our code.

- **`RayCaster`, line 390.** Loads the shape once for many rays and drops hits on the starting face. For thickness, line 682 already works out the normal at each sample, but line 689 casts along the normal of the face's middle. Using the first should fix the curved faces. I have not tested that fix.
- **`measureGeometry`, lines 513-520.** Point in body, with "on" as a separate answer. It loops over every solid; pass one body instead.
- **`measureGeometry`, lines 642-652.** Draft angle and undercut. Sample several points.
- **`inspect`, line 309.** The `BRepCheck_Analyzer` call. Run it per unique body.
- **`pmiInventory`, line 916.** Tells semantic PMI from drawn-only PMI, and marks values it could not resolve. Compare its counts with the entities in the file, or losses like FTC 08 stay hidden.

Do not reuse `volume` (148), `surfaceArea` (153) or `addFaceBounds` (173): they cause the wrong values above.

## Precision for our own `inspect`

Measured with my own small OCCT program, without the lock:

- On `spline_cylinder`, precision 1e-6 is 2.0e-6 off in volume, so it **misses the 1e-6 target**. Precision 1e-9 is 1.4e-7 off in volume and 1.7e-7 in area.
- 1e-9 costs 7.0 s for KR600 volumes and 12.1 s for RC_Buggy. Area costs about the same again.
- **On Ventilator the result does not settle.** 1e-6, 1e-9 and 1e-11 give 30,939.36, 30,938.20 and 30,939.28 mm3, a spread of 3.8e-5, while OCCT reports an error below 1e-7. Do not promise 1e-6 on every file.

## Where it wastes tokens or is unclear

- The tool list costs 3,234 tokens, or 6,303 with output schemas.
- A distance answer is 275 tokens, of which about 10 are the answer.
- `inspect` lists every component name and cannot page: 59,371 tokens for `screws_10000`.
- Filters say "mm" but use the file's label. In 11752, radius 1.05-1.1 finds 0 faces and 0.105-0.11 finds 89.
- An unknown ID in `find_entities` returns nothing, without an error.
- Empty, cut-off and text files all give "STEP read failed", without the reason.

## What it lacks that we need

STL, images, limits to check against, center of mass, area per body, assembly tree, colors, materials, closest points, angles, axis distances, hidden cylinders and section area.

## Not tested, or uncertain

- `plate_5000_holes`: `inspect` did not finish within 120 s, so there are no values to check. The other tools were not tried on it.
- Their ready-made binary and Node below 26 were not tested.
- "Ours is right", "ours finds them" and similar come from reading our code and docs. I did not run our tool.
- `measure` ran on known-answer parts and three large files, not on every file. In the large files I checked time and tokens, not the answers.
- Thickness in large files: my one sample per face missed the trimmed face, so there is no result.
- `measure` times in large files may be too high: another check of mine may have overlapped.
- `block` times are noisy (a build was running). `screws_10000` ran once, without `diff`.
