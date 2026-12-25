# SkimViewer compared with other tools

What SkimViewer does better than other programs, what it does worse, and what nobody has measured yet. Every number here was measured on one PC and can be repeated. `docs/perf.md` has all timings of our own versions.

**State on 2026-12-24: Ottogeo's answers are compared, with the tokens they need, and the thumbnails of PowerToys. No viewer is.** Until that table is filled, this page does not say that we open files faster than anybody.

## What we can already say

Our own numbers. Median, on the PC described in `docs/perf.md`.

- **A model opened before is on screen in 0.17 to 0.18 s**, from launch, also an assembly with 5,744 faces
- **The window is there after about 0.06 s**
- **An STL file with 950,000 triangles is on screen 0.22 s after launch**, and one with 9.5 million after 1.2 s
- **An AI gets a picture in 15 to 42 ms** once the model is loaded, also with 10,000 bodies
- **An AI answers 20 of 20 questions about a model right with our server**, for each of our seven tools and in each of three sessions. With one picture of 512 px instead it gets 3 to 12
- **10,000 placed screws load in 0.45 s.** With OCCT's own way of reading the structure it was 22 s
- **A lost face is never kept quiet.** Every load counts the faces that could not be shown. In the 39 real files that is 8 of 4,123 faces in `KR600`, all under 1.6 mm, and none in the other 38
- **Every measured number says how far to trust it**: exact, recognized from a spline, or fitted to triangles
- **No network.** Tests check that nothing opens a connection
- **Explorer thumbnails of STEP files**, in 0.07 s for a small part and 1.9 s for `KR600`. PowerToys makes none for STEP

## Speed: STL thumbnails of PowerToys 0.97.2

**SkimViewer is 9 to 24 times faster**, on all five files that were tried. Windows asked both for the same 256 pixels, on the same PC, and each took its turn. Median of three.

| File | Triangles | SkimViewer | PowerToys | Times faster |
|---|---|---|---|---|
| `voron_filter_housing` | 44,000 | **0.05 s** | 0.93 s | 17 |
| `prusa_motor_holder` | 2,800 | **0.08 s** | 0.73 s | 9 |
| `3dbenchy` | 226,000 | **0.10 s** | 2.25 s | 24 |
| `nasa_rover_simplified` | 385,000 | **0.13 s** | 3.17 s | 24 |
| `nasa_vesta` | 807,000 | **0.25 s** | 5.56 s | 22 |

Files over 100 MB keep their icon with SkimViewer.

## Quality: Ottogeo 0.10.1, an MCP server for STEP files

**20 questions with known answers for each tool**, put to the same AI (Claude Haiku 5.5) with either server, three sessions each. Medians, with all tokens that the AI had to take in for the first time. The full table and its limits are in `docs/perf.md`.

| Questions about | Right, SkimViewer | Right, Ottogeo | New tokens, SkimViewer | New tokens, Ottogeo | Seconds, SkimViewer | Seconds, Ottogeo |
|---|---|---|---|---|---|---|
| what is in the file (`inspect`) | **20, 20, 20** | 17, 17, 18 | 15,263 | **12,888** | **16** | 21 |
| finding faces (`find`) | 20, 20, 20 | 20, 20, 20 | **13,795** | 26,382 | **31** | 53 |
| sizes and distances (`measure`) | 20, 20, 20 | 20, 20, 20 | **17,299** | 41,624 | **27** | 54 |
| cuts (`section`) | 20, 20, 20 | 20, 20, 20 | **12,154** | 35,368 | **18** | 94 |
| limits kept or not (`check`) | **20, 20, 20** | 20, 20, 19 | **11,265** | 25,591 | **19** | 41 |
| looks and places (`render`) | **20, 20, 20** | 15, 14, 14 | **17,625** | 19,347 | **38** | 43 |
| changes (`diff`) | **20, 20, 20** | 19, 19, 19 | **11,412** | 26,684 | **20** | 35 |

We wrote these questions, about our own small models and for the tools that we have. Ottogeo has no pictures or colors, which explains `render`, and it has tolerances (PMI), which nobody was asked about. Where both are right, the difference is that ours works things out and Ottogeo's AI has to do it from what it is given.

Single answers, theirs from `docs/ottogeo-report.md` and ours from our tests:

| Question | Right answer | Ottogeo | SkimViewer |
|---|---|---|---|
| Size of a ring, `torus` | 50 x 50 x 10 mm | 54.1 mm wide | right |
| Size of `KR600` | 2517 x 1303 x 2941 mm, by our own calculation | 5652 x 5650 x 3798 mm | see left |
| Bodies in `KR600` | 60, the file lists 60 solids | 61 | right |
| Distance between trimmed faces | known | right, 8 of 8 | right, and also gives the closest points and the angle |
| Volume, area and validity of a whole model | known | volume right on simple solids, 0.86 % off on `spline_cylinder` | volume right to 0.000014 % on `spline_cylinder`, area to 0.000017 %. No check for validity |
| Tolerances written in the file (PMI) | known for 4 NIST files | right on 3 of 4, and does not say what is missing on the fourth | **does not read them**, and says so |
| Differences between two files | known | finds them | finds them, and says what each part and face was and is |
| Pictures | | none | yes |

## Tokens: Ottogeo 0.10.1

One answer to "what is in this file", counted with `o200k_base`, which is only an estimate for Claude. Theirs is counted once, although their server sends each answer twice. The answers do not hold the same. Both have volume and area. Ours also has the largest parts with name, size and color, the faces by type, the radii, and how many holes, fillets, chamfers and pockets there are.

| Model | Bodies | Ottogeo | SkimViewer | SkimViewer before Step 6a |
|---|---|---|---|---|
| `block` | 1 | 348 | **233** | 295 |
| `torus` | 1 | 374 | **242** | 336 |
| `spline_cylinder` | 1 | 374 | **290** | 377 |
| `nested_assembly_colors` | 6 | 395 | **330** | 914 |
| `as1-oc-214` | 18 | 486 | **458** | 3,070 |
| `KR600` | 60 | **382** | 656 | 9,365 |
| `RC_Buggy` | 211 | 3,663 | **643** | 12,024 |
| `screws_10000` | 10,000 | 59,371 | **332** | 6,709 |
| The list of tools, once per session | | 3,234 | **2,632** for 7 tools | 1,257 for 4 |

Ottogeo is shorter for `KR600`, but the size it gives there is wrong, see above.

## Still to be measured

This comes after Step 7, when our own program is complete.

| Compared with | On | State |
|---|---|---|
| Ottogeo 0.10.1 | Questions about real files, and about tolerances, which we cannot answer | done for our own models, see above |
| [F3D](https://github.com/f3d-app/f3d) 4.0.1 | STEP and STL: launch to finished picture, and the picture itself | downloaded |
| [Foxtrot](https://github.com/Formlabs/foxtrot), commit `69fb376` | STEP: the same, and its volumes, because its own README says that it fails on some surfaces | to be built |
| [Papa's Best STL Viewer](https://papas-best.com/stlviewer_en) 23.12.9 | STL: launch to finished picture. Its thumbnails too, if they can be tried without installing them for all users | downloaded |

## Limitations

- **A cut through many round bodies takes long** in the CLI and over MCP: 1.7 s for `RC_Buggy`, 2.9 s for 1,000 different bodies. Everything else that is asked about a loaded model takes less than 0.15 s
- **Names for holes, fillets, chamfers and pockets come from rules** and are marked as inferred. What no rule fits is "unknown", such as slots, bosses and bent sheet metal. Smooth waves count as fillets, such as the ribs of a hose
- **Windows only**
- **An open STL has no volume**, such as a scan with gaps, and neither has one with a part that is inside out. Nothing is repaired or guessed. The area is still there, and the answer says why the volume is missing
- **STL files have no faces here**, so no radii, holes or flat areas are recognized on them. Points, corners and distances can be measured. Whether a mesh has holes is only checked on request
- **A very large STL file needs much memory**: 2.0 GB for 9.5 million triangles and 0.34 GB for 950,000. If there is not enough, it says so and does not open
- **A new large file takes about a second** until its first body: 0.78 s for `KR600` and 0.95 s for `RC_Buggy`, and 1.1 to 1.3 s in one run of twenty. Everything is there after 3.1 and 3.7 s
- **`plate_5000_holes` does not finish.** A time limit stops it cleanly. Ottogeo did not finish it within 2 minutes either
- **8 faces of `KR600` cannot be shown**
- **10,000 bodies cut by a section** are slower than 60 pictures a second. So is an MCP picture of 10,000 bodies with face labels: 60 ms instead of 50
- **The area of a single face can be 1.3 % off** if its outline is a spline. It is marked "sampled" then. The area and volume of the whole body are not affected
- **Tolerances and other notes in a STEP file (PMI) are not read.** Ottogeo reads them, although not all: 23 of 33 on one NIST part
- **`diff` compares each part in its own coordinates.** If an edit moves the part's own origin, all of its faces look different

## How it is measured

- **Viewers**: `benchmarks/viewers.py` starts every program with a file and watches its window from the outside, until the finished picture is there. The programs take turns. It keeps the last picture of each, because a viewer that leaves faces out has not won
- **First load and later loads are separate rows**, because we keep a cache and others may not
- **Nothing else runs during a timing**, and the file is already in Windows' file cache
- **Where another tool is better, this page says so**
