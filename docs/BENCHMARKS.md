# Benchmarks

Every number about SkimViewer: against its targets, against other programs, and what it cannot do. Measured on one PC, and all of it can be repeated.

**State on 2026-12-25:** compared are three other viewers, Ottogeo's answers with the tokens they need, and the thumbnails of PowerToys. Not compared: Ottogeo on real files, and on tolerances, which we cannot answer.

## In short

- **A model opened before is on screen in 0.17 to 0.18 s**, from launch, also an assembly with 5,744 faces
- **Small STEP and STL files are on screen in 0.15 to 0.24 s the first time.** F3D takes 0.67 to 0.83 s, Foxtrot 0.54 s, Papa's Best STL Viewer 0.53 s
- **Not the fastest at everything:** Foxtrot opens 1,000 different parts in 0.67 s, SkimViewer in 3.07 s the first time and 0.16 s after that
- **The window is there after about 0.06 s**
- **An STL file with 950,000 triangles is on screen 0.22 s after launch**, and one with 9.5 million after 1.2 s
- **An AI gets a picture in 15 to 42 ms** once the model is loaded, also with 10,000 bodies
- **An AI answers 48 of 50 questions about CAD files right with SkimViewer**, 36 alone and 8 with a picture. A typical answer takes 5.8 s instead of 24, and a third of the tokens
- **10,000 placed screws load in 0.45 s.** With OCCT's own way of reading the structure it was 22 s
- **A lost face is never kept quiet.** Every load counts the faces that could not be shown. In the 39 real files that is 8 of 4,123 faces in `KR600`, all under 1.6 mm, and none in the other 38
- **Every measured number says how far to trust it**: exact, sampled, or recognized from a spline
- **No network,** except to ask GitHub for a new version, if somebody allows that. Tests check that nothing else opens a connection
- **Explorer thumbnails of STEP files**, in 0.07 s for a small part and 1.9 s for `KR600`. PowerToys makes none for STEP

## Against our own targets

Median, then the slowest. Release build. A target is a goal to try for. The real failure would be another program that does the same faster and at least as well, or answers that get worse to gain speed.

| What | Target | Measured (median, slowest) | |
|---|---|---|---|
| Window visible after launch | under 100 ms | 57 to 64 ms, 81 ms. The very first start after a build took 125 ms, while Windows looked through the new program | met |
| Reopen a cached file in the app | under 200 ms | `as1` 166 ms, `KR600` 170 ms, `RC_Buggy` 180 ms, 194 ms | met |
| CLI render of a cached file | under 300 ms | 158 to 250 ms | met |
| Large assembly, first visible geometry | under 1 s where reading allows | The first body leaves the kernel after 0.78 s (`KR600`) and 0.95 s (`RC_Buggy`), a quick version of all of them 0.1 s later. One run in twenty takes 1.1 to 1.3 s. It was 1.07 and 1.35 s before mimalloc | met, except for the slowest runs |
| Typical single part, first complete picture | under 1 s | `11752`, 1,018 faces, leaves the kernel after 0.67 s, one run in twenty after 0.77 s. `as1` after 0.16 s | met, without the start of the app |
| MCP render, model loaded | under 50 ms | `as1` 15 ms, `KR600` 18 ms, `screws_10000` 42 ms. With face labels 34, 49 and 60 ms | met, except for 10,000 bodies with face labels |
| Turning, moving and zooming | 60 pictures a second, 16.7 ms each | 2.4 to 3.3 ms, with 10,000 bodies 10.2 ms | met |
| Dragging a section | the same | 3.3 to 5.2 ms. With 10,000 cut bodies 9.4 to 11.2 ms, slowest one in twenty 20 to 26 ms. Once their exact lines are there, moving the camera takes 23 ms more | met, except with 10,000 bodies |
| First picture of an STL file, from launch: under 250,000 triangles | under 150 ms | 155 to 171 ms, 193 ms | **missed** by 5 to 21 ms |
| The same with 950,000 triangles | under 300 ms | 219 ms, 223 ms | met |
| The same with 9.5 million triangles | under 2 s | 1.04 s, 1.07 s | met |
| Reopen an STL file | under 200 ms | the same as the first time, because it is not cached | met for the three files under 250,000 triangles. **Missed** by 10 ms at 807,000 (`nasa_vesta`), by 19 ms at 950,000, and by a second at 9.5 million |
| Processor use when nothing happens | none | 0.0 % | met |
| Lengths | 1e-6 mm | plane, cylinder, circle and trimmed faces match | met |

## Against other programs

### STL thumbnails: PowerToys 0.97.2

**SkimViewer is 9 to 24 times faster** on all five files that were tried. Windows asked both for 256 pixels, taking turns, with a new copy of the file for every picture. The copies had made-up endings, one for each program, so that nobody else could answer. ms, median of three rounds after one to warm up, slowest in brackets.

| File | Triangles | SkimViewer | PowerToys |
|---|---|---|---|
| voron_filter_housing | 44,000 | 54 (55) | 934 (969) |
| prusa_motor_holder | 2,800 | 82 (85) | 726 (737) |
| 3dbenchy | 226,000 | 95 (110) | 2254 (2265) |
| nasa_rover_simplified | 385,000 | 133 (140) | 3170 (3201) |
| nasa_vesta | 807,000 | 253 (260) | 5557 (5855) |

PowerToys makes none for STEP files. Files over 100 MB keep their icon with SkimViewer.

### Answers for an AI: alone, with a picture, with SkimViewer

2026-12-25. Ten questions, five times each and every time in a session of its own, to the same AI in three ways: with its normal tools, with one picture of 512 px, and with its normal tools and our MCP server. 150 sessions, none failed. Claude Haiku 5.5 at medium effort, Claude Code 2.1.358. The three ways of one question ran at the same moment. Seconds and tokens are medians, slowest in brackets.

| Question | Alone | | | Picture | | | SkimViewer | | |
|---|---|---|---|---|---|---|---|---|---|
| | Right | Seconds | Tokens read | Right | Seconds | Tokens read | Right | Seconds | Tokens read |
| Size and volume | 2 of 5 | 71.1 (177.1) | 187,121 | 0 | 4.7 (5.1) | 6,960 | **5** | 2.5 (2.9) | 19,795 |
| What changed in the new version | 5 | 8.1 (8.5) | 28,770 | 0 | 5.6 (6.1) | 8,040 | **5** | 5.4 (6.1) | 33,369 |
| Area of a cut | 3 | 44.3 (93.5) | 138,638 | 0 | 4.6 (6.6) | 6,955 | **5** | 2.8 (3.0) | 20,092 |
| Clearance of a shaft | 5 | 33.1 (57.7) | 178,747 | 0 | 4.2 (4.8) | 7,012 | **5** | 9.1 (9.5) | 43,341 |
| Number and size of holes | 4 | 59.6 (198.4) | 317,323 | 0 | 3.5 (4.0) | 4,329 | **5** | 11.7 (13.1) | 44,954 |
| Distance between two axes | 5 | 21.2 (23.1) | 91,884 | 0 | 3.7 (6.6) | 4,316 | **5** | 5.9 (7.4) | 32,915 |
| Volume of an open scan: there is none | 4 | 18.0 (24.5) | 42,049 | **5** | 4.4 (4.6) | 6,868 | **5** | 2.9 (3.9) | 19,578 |
| Which corner is cut off | 5 | 19.3 (27.0) | 63,180 | 3 | 13.2 (18.5) | 8,184 | **5** | 5.4 (5.9) | 32,496 |
| A tolerance written in the file | 0 | 16.3 (18.7) | 76,028 | 0 | 4.0 (6.0) | 6,959 | **3** | 17.0 (18.1) | 85,118 |
| Largest of 1,000 parts | 3 | 150.9 (255.5) | 358,365 | 0 | 4.1 (5.2) | 4,291 | **5** | 10.8 (12.8) | 61,545 |
| **All** | **36 of 50** | **23.8** | **103,746** | **8 of 50** | **4.5** | **6,884** | **48 of 50** | **5.8** | **33,142** |

**[All ten questions, word for word, with the right answers](BENCHMARK-QUESTIONS.md)**

Read and written together, one answer takes a median of 34,091 tokens with SkimViewer, 108,333 alone and 7,380 with a picture. Those numbers are in the graph of `skimviewer-ai`.

- **The AI alone is better than one might think.** It writes programs that read the text of the file. For the change between two versions it needs no help, and reads fewer tokens than with us
- **SkimViewer's two misses are the tolerance,** which it cannot read, and it says so. The AI then searches the text of the file. Both misses were "not available". Alone, the AI gave a wrong value twice: 12 holes of 10 mm instead of 30 of 14 mm, and a volume for the open scan
- **The picture reads the fewest tokens,** because it mostly answers "not available" at once
- **Limits:** we wrote the questions, before the first run, and picked the files: our own models, three files from NIST and a scan. One AI, one PC. The seconds include the AI's provider
- **Marked again once:** in the first round, right answers about the clearance counted as wrong, because the AI had shortened a name. The rule was corrected and all saved answers marked again. No question was changed and no session repeated
- **To repeat:** `tests/questions.py` in `skimviewer-ai`. All 150 answers are in its `assets/answers.json`. A round of 30 sessions takes 4 to 10 minutes, and the command line put all 150 at 0.65 dollars

**Tokens of a whole file, and of the summary that `inspect` gives of it.** A count of both texts, not a test of what an AI knows afterwards. Counted with `o200k_base`, which is only an estimate for Claude (`benchmarks/learn.py`):

| File | The file itself | `inspect` |
|---|---|---|
| `features.step`, one part, 0.1 MB | 47,665 | **480** |
| `as1-oc-214.stp`, 18 parts, 0.4 MB | 177,296 | **463** |
| `bodies_1000_unique.step`, 24 MB | 8,640,219 | **467** |

**Fixed requests to the server, without an AI** (`benchmarks/answers.py`, 20 runs, against the build of 2026-12-24): 14 of 15 answers are the same to the byte, and the list of tools is 10 bytes longer. All 15 together are 23,878 bytes and take 156 ms once the models are loaded, 158 ms before. A distance between two bodies takes 45 ms every time, and a picture of 10,000 bodies with labels 46 ms. Everything else is under 6 ms.

### Answers for an AI: Ottogeo 0.10.1

**20 questions for each tool.** An AI (Claude Haiku 5.5) answers 20 questions with known answers about the generated models, in one session. Three of them cannot be answered from the file. It has either our MCP server, or Ottogeo 0.10.1, or one picture of 512 px for each model. Three sessions for each. Tokens and seconds are the median. "New" tokens are those that are not in the cache of the AI's provider, "read" is everything it got to see over all turns. Up to four sessions ran side by side, so the seconds are only good for a rough comparison.

| Tool | | Right, of 20 | Tokens new | read | written | Seconds |
|---|---|---|---|---|---|---|
| `inspect` | **SkimViewer** | **20, 20, 20** | 15,263 | 32,623 | 3,750 | 16 |
| | Ottogeo | 17, 17, 18 | 12,888 | 57,737 | 4,557 | 21 |
| | picture | 5, 5, 5 | 6,159 | 9,529 | 2,767 | 13 |
| `find` | **SkimViewer** | **20, 20, 20** | 13,795 | 63,930 | 6,195 | 31 |
| | Ottogeo | 20, 20, 20 | 26,382 | 69,238 | 11,239 | 53 |
| | picture | 7, 7, 7 | 3,797 | 7,219 | 2,315 | 13 |
| `measure` | **SkimViewer** | **20, 20, 20** | 17,299 | 58,107 | 6,640 | 27 |
| | Ottogeo | 20, 20, 20 | 41,624 | 113,256 | 12,373 | 54 |
| | picture | 3, 3, 3 | 6,678 | 10,185 | 1,670 | 8 |
| `section` | **SkimViewer** | **20, 20, 20** | 12,154 | 47,755 | 4,163 | 18 |
| | Ottogeo | 20, 20, 20 | 35,368 | 123,655 | 21,741 | 94 |
| | picture | 3, 3, 3 | 5,244 | 8,761 | 1,425 | 9 |
| `check` | **SkimViewer** | **20, 20, 20** | 11,265 | 46,876 | 4,238 | 19 |
| | Ottogeo | 20, 20, 19 | 25,591 | 125,095 | 9,085 | 41 |
| | picture | 3, 3, 3 | 5,880 | 9,527 | 1,706 | 9 |
| `render` | **SkimViewer** | **20, 20, 20** | 17,625 | 93,481 | 7,915 | 38 |
| | Ottogeo | 15, 14, 14 | 19,347 | 59,675 | 9,362 | 43 |
| | picture | 11, 12, 12 | 4,807 | 8,360 | 5,324 | 28 |
| `diff` | **SkimViewer** | **20, 20, 20** | 11,412 | 46,000 | 4,050 | 20 |
| | Ottogeo | 20, 20, 20 | 26,684 | 104,711 | 6,988 | 35 |
| | picture | 8, 5, 8 | 3,419 | 7,063 | 2,291 | 13 |

- **Every tool stays**: each one is far more accurate than the picture
- **"Not available" was right in all 63 sessions.** No way made an AI invent a material, a tolerance or a name
- **Limits of this test:** we wrote the questions, about small models that we made ourselves, for the seven tools that we have. The `render` questions ask about colors and places, which Ottogeo has no tool for. Its strength, tolerances stored in the file, is not asked about, because these models have none
- **Corrected on 2026-12-25:** Ottogeo's three `diff` sessions were published as 19 of 20. Its answer `pin_on_its_own` was right, and our script had marked it wrong. All 63 sessions were marked again with stricter rules, and nothing else changed
- **An earlier version got 15 and then 20 of 20 for `render`, and 19 and 20 for `diff`.** The colors were hard to find, and "Author" passed for a person's name. Both are changed
- To repeat, from the repository `skimviewer-ai` at `d1ce4aa`: `python tests/questions.py SKIMVIEW.exe --ottogeo FOLDER`. Later versions of that script ask other questions. 63 sessions take about 8 minutes, and use the plan of whoever is signed in. The command line puts them at 0.42 dollars. The conversations are in `benchmarks/results/questions`

Single answers, theirs from `docs/OTTOGEO-REPORT.md` and ours from our tests:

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

**Tokens.** One answer to "what is in this file", counted with `o200k_base`, which is only an estimate for Claude. Theirs is counted once, although their server sends each answer twice. The answers do not hold the same. Both have volume and area. Ours also has the largest parts with name, size and color, the faces by type, the radii, and how many holes, fillets, chamfers and pockets there are.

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

### MCP server or CLI with a skill?

Four questions about `features.step` in one session of Claude Code (Haiku), three sessions each: volume, holes with their diameters, longest side, material. The last one cannot be answered from the file.

| | Right | Turns | Seconds | Dollars for a session |
|---|---|---|---|---|
| MCP plugin | 12 of 12 | 3 | 6.4 to 6.5 | 0.020 |
| CLI with the skill | 12 of 12 | 5 | 8.4 to 9.6 | 0.019 |

- **No reason to prefer one for its cost.** This is one easy set of questions, and the sessions ran side by side, so the seconds are rough
- **The skill depends on the command being found.** In a first try the shell did not find `skimview`. Only 1 of the 12 answers was right, a "not stated", and the sessions took 23 to 29 s. The skill now names the folder of the installer as well

### Other viewers

Measured on 2026-12-25 with `benchmarks/viewers.py`, SkimViewer from `dc0ab4a`. Median, then the slowest of 10 runs, in turns. Memory and processor time are the median of 3 more runs that nobody watched. The graphs in the README show the same numbers, from `assets/benchmarks/viewers.json`.

| | | Window, ms | Finished picture, ms | Memory then, MB | At most, MB | Processor time to open, s | When idle, % of a core |
|---|---|---|---|---|---|---|---|
| STEP, one part, 0.1 MB: `features` | **SkimViewer**, first time | 41, 46 | 146, 153 | 105 | 239 | 0.31 | 0 |
|  | **SkimViewer**, opened before | 41, 46 | 138, 141 | 104 | 104 | 0.17 | 0 |
|  | F3D 4.0.1 | 267, 286 | 756, 841 | 1,097 | 1,098 | 1.95 | 33 |
|  | Foxtrot | 27, 32 | 536, 560 | 92 | 92 | 0.45 | 0 |
| STEP, 18 parts, 0.4 MB: `as1` | **SkimViewer**, first time | 41, 44 | 237, 342 | 106 | 237 | 0.47 | 0 |
|  | **SkimViewer**, opened before | 47, 56 | 144, 153 | 105 | 105 | 0.14 | 0 |
|  | F3D 4.0.1 | 273, 286 | 834, 873 | 1,106 | 1,107 | 2.09 | 35 |
|  | Foxtrot | 28, 47 | 542, 700 | 93 | 93 | 0.47 | 0 |
| STEP, 1,000 different parts, 24 MB: `bodies_1000_unique` | **SkimViewer**, first time | 42, 47 | 3,073, 3,118 | 127 | 360 | 11.97 | 0 |
|  | **SkimViewer**, opened before | 50, 54 | 159, 165 | 118 | 118 | 0.23 | 0 |
|  | F3D 4.0.1 | 268, 275 | 8,270, 8,331 | 1,408 | 1,587 | 20.14 | 48 |
|  | Foxtrot | 28, 35 | 674, 687 | 128 | 345 | 2.30 | 0 |
| STL, 226,000 triangles: `3dbenchy` | **SkimViewer**, first time | 45, 50 | 153, 158 | 135 | 135 | 0.27 | 0 |
|  | **SkimViewer**, opened before | 46, 52 | 151, 156 | 136 | 136 | 0.23 | 0 |
|  | F3D 4.0.1 | 268, 285 | 670, 695 | 1,001 | 1,002 | 1.95 | 35 |
|  | Papa's Best STL Viewer | 183, 211 | 532, 553 | 148 | 229 | 0.41 | 0 |
| STL, 950,000 triangles: `nasa_moon_tycho` | **SkimViewer**, first time | 45, 48 | 364, 385 | 356 | 449 | 0.52 | 0 |
|  | **SkimViewer**, opened before | 44, 50 | 351, 389 | 356 | 449 | 0.53 | 0 |
|  | F3D 4.0.1 | 263, 268 | 788, 801 | 1,124 | 1,125 | 2.20 | 33 |
|  | Papa's Best STL Viewer | 181, 203 | 566, 631 | 214 | 262 | 0.41 | 0 |

- **"Finished" means that nothing in the window changes any more,** for every program. SkimViewer's large STL model is there earlier, but a message about loading stays until 0.36 s
- **Foxtrot is faster with 1,000 different parts that SkimViewer has not opened before:** 0.67 s instead of 3.07 s, with a fifth of the processor time. It calls itself experimental, only shows the model, and has a price: on four of our six real files its log lists faces that it left out, 221 of 1,018 in `11752`, 84 of 4,123 in `KR600`, 82 in `RC_Buggy` and 289 in `Ventilator`. SkimViewer leaves out 8 in `KR600` and none in the others. In the three files above Foxtrot lists none, but it shows the green brackets of `as1` in gray
- **Papa's viewer needs less memory for the large STL file:** 214 MB instead of 356 MB, and slightly less processor time. Foxtrot needs about 12 MB less than SkimViewer for the small STEP files
- **F3D draws all the time,** also when nothing happens. That is how it comes. It opens many more file types
- **The windows are not the same size,** because each opens as its makers want: SkimViewer 1920 x 1200, F3D 2000 x 1200, Papa's viewer 1894 x 981, Foxtrot 1024 x 768. Foxtrot has the least to draw
- **"Opened before" is a row of its own,** because SkimViewer keeps converted STEP files. The other programs had opened each file before too, as they always do in this test
- **`as1` was timed twice,** because the mouse or a key was touched during its first timing. That happened in the second one too. The table shows the second, and the medians until the finished picture agree to 4 ms. The slowest runs of the first were shorter: 263 ms instead of 342 for SkimViewer, 550 instead of 700 for Foxtrot
- **Not compared:** speed while turning, because the others do not tell it, and Papa's thumbnails. The final pictures were looked at by an AI, not by a person

## Limitations

- **A cut through many round bodies takes long** in the CLI and over MCP: 1.7 s for `RC_Buggy`, 2.9 s for 1,000 different bodies. Everything else that is asked about a loaded model takes less than 0.15 s
- **Names for holes, fillets, chamfers and pockets come from rules** and are marked as inferred. What no rule fits is "unknown", such as slots, bosses and bent sheet metal. Smooth waves count as fillets, such as the ribs of a hose
- **Windows only**
- **An STL whose closed pieces overlap has too large a volume,** because the pieces are added up. A hollow whose triangles face outward is added too. Nobody looks for that
- **An open STL has no volume**, such as a scan with gaps, and neither has one with a part that is inside out. Nothing is repaired or guessed. The area is still there, and the answer says why the volume is missing
- **STL files have no faces here**, so no radii, holes or flat areas are recognized on them. Points, corners and distances can be measured. Whether a mesh has holes is only checked on request
- **A very large STL file needs much memory**: 2.8 GB for a moment and then 1.1 GB for 9.5 million triangles. For 950,000 it is 0.42 GB and then 0.33 GB. If there is not enough, it says so and does not open
- **A new large file takes about a second** until its first body: 0.78 s for `KR600` and 0.95 s for `RC_Buggy`, and 1.1 to 1.3 s in one run of twenty. Everything is there after 3.1 and 3.7 s
- **`plate_5000_holes` does not finish.** A time limit stops it cleanly, and it gets no thumbnail. Ottogeo did not finish it within 2 minutes either
- **8 faces of `KR600` cannot be shown,** all under 1.6 mm
- **10,000 bodies cut by a section** are slower than 60 pictures a second. So is an MCP picture of 10,000 bodies with face labels: 60 ms instead of 50. It was 560 ms, before text sizes were remembered and free places looked up in a grid
- **The area of a single face can be 1.3 % off** if its outline is a spline. It is marked "sampled" then. The area and volume of the whole body are not affected
- **Tolerances and other notes in a STEP file (PMI) are not read.** Ottogeo reads them, although not all: 23 of 33 on one NIST part
- **`diff` compares each part in its own coordinates.** If an edit moves the part's own origin, all of its faces look different
- **The first `inspect` of a large new file takes up to 7.4 s** (`KR600`), about 4 s of it for exact volumes and areas. It is kept with the cached model
- **Small STL files miss their target of 150 ms by 5 to 21 ms.** Most of the time is the graphics driver starting
- **A body that the file hides comes at the very end.** Who shows it while the file still loads waits longer for it
- **A face that could only be converted with coarser triangles** can be up to 10 times further off than `check` assumes, but only in the size of a turned body or a distance marked "sampled". Nothing marks such a face yet
- **Two of the kernel's 67 DLLs link to Windows' socket library:** `TKernel`, which can ask for the computer's name, and `raw`, part of a picture library that we do not use. Nothing opens a connection, which is tested
- **Screen readers get nothing from the app,** because egui's support for them (accesskit) was left out
- **Two volumes are only good to about 1e-4,** and are marked "sampled": `Ventilator` and `nist_ctc_02_asme1_ap203`

## How it is measured

- **PC:** AMD Ryzen 9 7940HS (8 cores, 16 threads), Radeon 780M with driver 32.0.32031.5009, 32 GB, Windows 11 Home build 26300, mains power, "Balanced" power plan
- **Release build, 10 runs, a new process for every run,** unless a table says otherwise. The file is already in Windows' file cache. Variants take turns, so that a slow moment hits all of them. Nothing else runs during a timing
- **Times are in ms,** as median / 95th percentile, unless a table says otherwise. Budgets fail the local benchmark on a miss
- **Faster with missing faces is a failure,** so failed faces are always shown
- **First load, a file from the cache, and a warm MCP server are separate rows,** because we keep a cache and others may not
- **Viewers:** `benchmarks/viewers.py` starts every program with a file and watches its window from the outside, until the finished picture is there. It keeps the last picture of each, because a viewer that leaves faces out has not won. Mouse and keyboard must rest
- **Where another tool is better, this page says so**
- **A new table names its date or commit,** and the PC if it is another one
- **To repeat a load timing:** `just bench --sets speed,generated --variant "..."`, then `python benchmarks/bench.py show FILE`

Words in the tables:

- **Parse**: OCCT reads the text. **Build**: it makes the shapes. **All bodies**: every body can be shown, coarse where that is quicker. **Everything**: fine meshes and exact tables too. **Whole program**: from start to exit
- **Noisy**: other programs used more than 3 processor cores on average. Such a line cannot settle a question about speed. Very small models are nearly always marked, because starting a process is most of what they do

# All timings

Newest first. An idea that lost is here too, so that nobody tries it again.

## Step 8: how large the cache gets (2026-12-25)

`benchmarks/cache_size.py`, with a cache of its own that was empty at first. Each file is opened with `inspect`, which also keeps the volumes, so this is the most that a file leaves behind. STL files are not cached.

| | |
|---|---|
| The 39 real STEP files, 86 MB, opened one after another | 70 MB. Half of the files add less than 0.7 MB. The largest add 23.7 MB (`RC_Buggy`) and 13.7 MB (`KR600`) |
| What that is | 38.6 MB to show the models, 31.4 MB exact shapes to measure them, 0.1 MB volumes |
| All opened again | nothing is added |
| A file that was saved again | counts as a new one, and adds as much again |
| The limit of 2 GB | about 1,200 files like these. After that the models that nobody has opened for longest are deleted: 2,148 MB with 2,165 files became 2,128 MB |
| `11752` saved again, median of 5: cache with 89 MB, and full | 2,241 and 2,237 ms. Opened after that: 63 and 47 ms. A full cache is not slower |

**A new build of the kernel makes every model new.** Its bytes are part of the key, and two builds from the same sources differ. So after an update each STEP file is converted once more, and the old copies stay until the limit is reached. The cache of the owner's PC had 425 MB in 184 models after two days, in which the kernel was built many times.

## Step 6d: tabs (2026-12-24)

Same laptop and files as in the next section. Release build.

| | |
|---|---|
| To the next tab, until its picture is there, 2560 x 1500 | 18 ms between a large assembly and a single part, 20 ms between an STL with 0.95 million triangles and a medium one. The slowest of 40 took 21 and 27 ms. Most of it is bringing the model back to the graphics card |
| Nine files handed to the open window, each by a start of its own as Explorer does it | 0.10 to 0.17 s for all nine |
| Memory with one file, and with ten tabs (the six files of the owner's list and four small parts) | 100 to 103 MB, and 152 to 257 MB in ten runs. How much of it Windows has back already differs. All ten were ready: showing each took 0 to 31 ms of processor time |
| Start with a large assembly that was opened before | 163 ms, slowest 171 ms. As before the tabs |

## Step 6c: smoother drawing (2026-12-24)

The owner asked for it: large sections and STL files lagged. The files are `RC_Buggy_2_front_suspension.stp`, `3dbenchy.stl` (0.2 million triangles) and `nasa_moon_tycho.stl` (0.95 million), on a laptop without a graphics card of its own (Radeon 780M) and a screen of 2560 x 1600 at 165 Hz.

**In the real window**, 10 seconds of turning each. First version of the new drawing / now. "With a section" includes the ghost of what is cut away.

| | Frames a second, limit 240 | Graphics card busy, limit 60 | Memory of the app |
|---|---|---|---|
| Medium STL | 162 / 165 | 13 / 9 % | 211 / 182 MB |
| with a section | 162 / 165 | 19 / 12 % | 226 / 194 MB |
| with a section, zooming in and out | 151 / 153 | 22 / 21 % | 195 MB |
| Complex STL | 82 / 123 | 29 / 18 % | 403 / 350 MB |
| with a section | 81 / 84 | 43 / 26 % | 429 / 359 MB |
| with a section, zooming in and out | 83 / 106 | 35 / 29 % | 363 MB |
| Large assembly | 162 / 165 | 19 / 15 % | 179 / 177 MB |
| with a section | 161 / 164 | 23 / 18 % | 203 / 202 MB |
| with a section, zooming in and out | 83 / 83 | 27 / 26 % | 193 MB |

With the usual limit of 60, all nine hold 60, and the longest gap between two frames is 18.4 ms instead of 16.7. The processor is 7 to 18 % of one core busy, which is about 1 % of all 16.

**One frame**, everything together in ms, 2560 x 1500, one every 16.7 ms (`frames` in `ui.rs`). Before any of this / now:

| | Large assembly | Medium STL | Complex STL |
|---|---|---|---|
| Turning | 6.1 / 6.1 | 4.1 / 3.6 | 8.3 / 7.0 |
| Turning with a section | 12.8 / 8.8 | 9.2 / 6.3 | 14.0 / 13.3 |
| the same without the ghost | 8.7 / 6.6 | 6.4 / 5.5 | 13.1 / 10.7 |
| Moving the section | 11.3 / 7.1 | | |

What helped:

- **Sorting an STL's triangles by place, and sharing corners.** A file can hold its triangles in almost any order. In the complex one, 1,000 that follow each other were spread over 70 % of the model. Now about one corner is stored for each triangle instead of three. It happens after the first picture, so opening is about as fast as before: 0.95 million triangles after 219 ms (216 before), 9.5 million after 1.04 s (1.15 s before). While it sorts, the app needs more memory for a moment, up to 2.8 GB instead of 2.0 for that largest file. See Step 6
- **Drawing an STL in blocks of 4,096 triangles,** the nearest first, and none that are outside the window or cut away
- **Reading the depth back from the graphics card** to find the point to turn around, instead of looking through all triangles
- **Mixing the ghost straight into the picture** instead of sorting its layers, and drawing bodies that lie on one side of the plane once instead of twice
- **The graphics card draws the lines of a cut**, not the panels

What did not help and is not in: leaving out triangles that face away (0.5 ms, and wrong where a mesh is inside out), and a simpler shader for small triangles (nothing).

## Step 6c: what lights up under the mouse (2026-12-24)

What one mouse move costs, from the event until it is known what a click would take. 200 moves across the model in a window of 1900 x 1100, release build, on the graphics card. The median, and in brackets what 95 % stay under. Drawing the panels alone is 0.1 ms.

| File | Select | Measure |
|---|---|---|
| `RC_Buggy` (211 bodies) | 1.6 ms (1.9) | 2.0 ms (11.9) |
| `KR600` | 1.3 ms (2.0) | 1.2 ms (1.8) |
| `screws_10000` | 3.1 ms (3.6) | 3.5 ms (3.7) |
| `plate_5000_holes` | 5.7 ms (11.7) | 6.0 ms (11.4) |
| `nasa_moon_tycho.stl` (950,000 triangles) | nothing lights up | 47 ms (52) |

- Before triangles and edges far from the mouse were left out with rounded numbers, the plate took 15 ms and the moon 91 ms
- 47 ms would make the mouse stutter. Where it takes 10 ms or more, the app waits until the mouse rests

**The faces of a cut** cost the kernel 3 % more than its lines alone. The 14 largest bodies of `RC_Buggy`, each cut once at half its height, took 46.1 s together instead of 44.8 s, one run each, taking turns. **A limitation that was there before:** three of them take nearly all of that, 23, 17 and 3 s. The picture of the cut does not wait for it, but its lines and faces can only be clicked afterwards.

## Step 6b: Explorer thumbnails (2026-12-24)

One picture of 256 pixels, median of 5 runs, slowest in brackets. The kernel runs at low priority and with 1 GB. Nothing is kept from one run to the next. 6 % of the processor was in use before.

| Model | Load before, one run | Load now | Load and draw |
|---|---|---|---|
| block | | 57 | 70 (91) |
| face_recognition_sample_part | 46 | 65 | 76 (77) |
| as1-oc-214 | 125 | 125 | 136 (145) |
| Ventilator | 969 | 437 | 454 (469) |
| 11752 | 933 | 661 | 633 (639) |
| screws_10000 | | 637 | 881 (905) |
| KR600_R2830-4 | 2835 | 1860 | 1931 (1969) |
| bodies_1000_unique | | 2251 | 2218 (2292) |
| RC_Buggy_2_front_suspension | 3253 | 2292 | 2353 (2402) |
| 3dbenchy (STL) | | 9 | 48 (75) |
| nasa_vesta (STL, 807,000 triangles) | | 34 | 160 (194) |

**Before:** the whole file at an error of 0.005 of its size (`--fine 0.005`). **Now:** `--preview --coarse 0.01`, and the kernel is stopped as soon as every visible body has a version with all of its faces.

**Without the graphics card.** Starting its driver costs more than it saves for one small picture. Making the renderer and drawing twice, median of 7:

| | With the card | Without |
|---|---|---|
| Most models | 73 to 91 ms | 10 to 42 ms |
| RC_Buggy | | 128 ms |
| STL with 950,000 triangles | 124 to 142 ms | 158 ms |
| screws_10000 | | 264 ms |

**A folder with 58 STEP files** (131 MB: all speed, NIST and generated ones), asked from Windows one after the other, as Explorer does:

| Visit | All 58 files | Median |
|---|---|---|
| First, 96 pixels | 28.0 s | 311 ms |
| Again | 0.5 s | 5 ms |
| Then 256 pixels | 23.9 s | 278 ms |
| Again, and back to 96 | 0.5 s | 5 ms |

Windows keeps the pictures, for each size on its own.

Ideas that lost:

- **The very first version of each body, before the repair** (0.8 s instead of 1.6 s for `KR600`): 1,952 of 4,123 faces are missing. The robot had no arm, and `RC_Buggy` looked like a skeleton
- **Always 256 pixels, so that Windows can make the small ones itself:** it asks again for the larger size anyway. 25.1 instead of 23.9 s
- `--coarse 0.02` saves nothing, and no first version at all (`--threads 256`) is slower

## Step 6a: names for holes, fillets, chamfers and pockets (2026-12-24)

Counts after every kind was looked at in pictures, one color for each. "Unknown" are curved faces that no rule fits, and nearly all of them are the outsides of pins, shafts and bosses.

| Model | Through holes | Blind holes | Pockets | Fillets | Chamfers | Unknown |
|---|---|---|---|---|---|---|
| KR600_R2830-4.stp | 83 | 70 | 8 | 543 | 6 | 845 |
| RC_Buggy_2_front_suspension.stp | 218 | 114 | 53 | 2,564 | 350 | 2,696 |
| 11752.stp | 91 | 2 | | 104 | 12 | 326 |
| as1-oc-214.stp | 22 | | | | | 13 |
| Ventilator.stp | 1 | | 1 | 40 | | 42 |
| face_recognition_sample_part.stp | | | 1 | 5 | | 1 |
| nist_ctc_02_asme1_rc.stp | 10 | 74 | 3 | 128 | | 35 |
| nist_ctc_04_asme1_rd.stp | 34 | 22 | 6 | 158 | | 23 |
| nist_ftc_08_asme1_rc.stp | 20 | | 3 | 132 | | 14 |
| nist_ftc_10_asme1_rb.stp | 22 | 8 | 1 | 104 | | 7 |

- **The same part exported as AP203 and by its own program gives the same counts**, for all five NIST parts that we have in both. The first draft had 104 unnamed drill tips in one of them, because that export cuts every hole in two halves
- **Known limit:** smooth waves meet the rule for fillets, such as the ribs of the hoses of `KR600` and the wavy back of `nist_ftc_10`

## Step 6a: the analysis commands (2026-12-24)

Whole program of the CLI from start to exit, model and volumes already in the cache. Median of 5 runs, the commands take turns, nothing else running. Over MCP the start of the program and the loading fall away, which is 15 to 60 ms of each.

| ms | KR600 | RC_Buggy | 11752 | Ventilator | as1 | 10,000 screws | 1,000 different bodies |
|---|---|---|---|---|---|---|---|
| `inspect` | 39 | 54 | 34 | 23 | 17 | 29 | 66 |
| `find`, all holes by name | 38 | 52 | 34 | 23 | 16 | 27 | 67 |
| `find`, neighbors of a face | 29 | 34 | 28 | 21 | 16 | 26 | 55 |
| `measure`, one face with thickness | 34 | 40 | 61 | 52 | 16 | 26 | 53 |
| `check`, volume of a body | 28 | 34 | 19 | 18 | 16 | 27 | 55 |
| `diff` with itself | 62 | 98 | 54 | 31 | 19 | 54 | 119 |
| `section` across z | 507 | **1699** | 238 | 397 | 16 | 257 | **2932** |
| `section` across x | 955 | 323 | 201 | 188 | 89 | | 58 |

- **`section` is the slow one**, because the kernel starts, reads the exact shapes and works out the outline of every round body. `as1` across z cuts only flat walls and needs no kernel. If only flat walls are cut, the triangles give the exact answer
- **The first `inspect` of a new file** also loads it and works out all volumes: 7.4 s for `KR600`, 6.4 s for `RC_Buggy`, 4.6 s for the 1,000 bodies, 1.5 s for `Ventilator`
- **Length of the answers:** `inspect` has 0.6 to 1.8 KB for every file, also for 10,000 bodies. The target is 2 KB. In tokens see above
- **Naming holes, fillets and so on** takes 20 to 23 ms for the 1,018 faces of `11752`, 11 to 18 ms for the 4,123 and 5,744 faces of `KR600` and `RC_Buggy`, 1 to 12 ms for the NIST parts. It is part of the times above
- This run found that `diff` of `KR600` with itself named 3 changed bodies: those with faces that cannot be shown. Fixed, and tested

## Step 6a: volume, area and center of mass (2026-12-24)

The kernel command `mass`, once for each unique body, all faces on 16 threads. The answer is then kept beside the cached model, so this is paid once for each file. One run each.

| Model | Unique bodies | Volumes and areas, ms | Volumes alone, ms | Largest difference between precision 1e-6 and 1e-9 |
|---|---|---|---|---|
| KR600_R2830-4.stp | 60 | 3955 | 1986 | 3.1e-6 |
| RC_Buggy_2_front_suspension.stp | 91 | 2992 | 1763, and 2443 in a second run | 3.2e-6 |
| bodies_1000_unique.step | 1000 | 667 | 450 | |
| 11752.stp | 1 | 582 | 378 | 1.9e-7 |
| Ventilator.stp | 1 | 515 | 315 | 3.7e-5 |
| as1-oc-214.stp | 5 | 64 | 74 | 4.7e-9 |
| The NIST files | | 37 to 647 | 35 to 370 | 5.6e-5 in `nist_ctc_02_asme1_ap203` |

- **Areas against the sum of the faces' own areas**, all STEP files: within 1e-7, and 1.5e-6 for one body of `RC_Buggy`, as long as none of its faces is marked as rough. If one is, up to 2.2e-3 apart (`as1`), and the new value is the right one: the rod, the nut and the bolt of `as1` worked out by hand are 6440.265, 747.168 and 1562.942 mm², the same as here to every digit, and `spline_cylinder` is right to 1.7e-7. **A single rough face can be 1.3 % off** (174.358 instead of 176.715 mm² for the head of the bolt). It is marked "sampled", and `check` allows for 3 %
- **Awkward shapes with known sizes**, made in the kernel test: a cylinder with a slanted end is off by 2.0e-6 in volume and 2.3e-6 in area, and is called exact. That is why "exact" promises 1e-5 and not 1e-6. On a block with a zigzag side the two precisions disagree by 4 %, and it is marked as sampled

- **Against known sizes:** the generated models are right to 6e-13, and `spline_cylinder` to 1.4e-7. The target is 1e-6
- **Against a precision of 1e-11**, on 8 files: where the two results agree to 1e-5, the careful one is right to 2e-7. `nist_ctc_02_asme1_ap203` does not agree, and is off by 7.1e-5
- To repeat: `mass.py` and `truth.py` in `benchmarks/results/tools/volumes`

## Step 5b: ideas that won (2026-12-24)

**mimalloc 3.7.3 in the kernel program: in.** It takes the place of Windows' own memory management, which all threads have to share. Median / 95th percentile of 10 runs with the DLLs that are shipped, in turns with the kernel before it.

| Model | | First body | All bodies | Everything | Failed faces | Peak MB |
|---|---|---|---|---|---|---|
| KR600_R2830-4.stp | before | 1074 / 1600 | 1999 / 3102 | 3606 / 5821 | 8 of 4123 | 153 |
| | mimalloc | **780** / 1121 | 1601 / 2350 | 3187 / 4650 | 8 of 4123 | 167 |
| RC_Buggy_2_front_suspension.stp | before | 1351 / 2310 | 2789 / 4562 | 5146 / 7805 | 0 of 5744 | 174 |
| | mimalloc | **948** / 1341 | 2190 / 3091 | 4511 / 6629 | 0 of 5744 | 199 |
| 11752.stp | before | 781 / 1313 | 781 / 1313 | 1295 / 2214 | 0 of 1018 | 148 |
| | mimalloc | **666** / 768 | 666 / 768 | 1153 / 1375 | 0 of 1018 | 198 |
| as1-oc-214.stp, 6 and 7 quiet runs | before | 180 / 260 | 218 / 300 | 286 / 364 | 0 of 53 | 67 |
| | mimalloc | **132** / 145 | 162 / 178 | 217 / 238 | 0 of 53 | 126 |

- Structure, finished bodies and exact shapes of 53 files (speed, NIST, generated) are the same to the byte with both kernels: `python benchmarks/same.py OLD NEW`
- It costs 14 to 59 MB. Stopping at the memory limit still works, and has a test
- The research agent measured the same with its own build on three more models, first body: `bodies_1000_unique` 2548 to 1829, `screws_10000` 482 to 377, `Ventilator` 554 to 447

**Hidden bodies last: in.** A copy of `RC_Buggy` with 30 of its 91 bodies hidden (`random:0.33`), both kernels with mimalloc, median / slowest of 10 runs in turns.

| | First body | Everything visible is finished | Everything |
|---|---|---|---|
| largest first, hidden or not | 928 / 958 | 4246 / 4380 | 4351 / 4485 |
| hidden bodies last | 918 / 947 | **3313** / 3413 | 4021 / 4080 |

- The hidden ones skip both quick versions, which also makes the whole file faster
- The price: who shows a hidden body while the file still loads waits for it until the end. The research agent measured up to 4.9 s instead of 1.6 s
- The result is the same to the byte for all 53 files and for this one. Files without hidden bodies load as before

**One thread for each logical processor, not for each core: in.** On this PC 16 instead of 8. Before mimalloc this gained nothing. Both kernels with mimalloc and hidden bodies last, median / slowest of 8 runs in turns, times in ms.

| Model | Threads | First body | All repaired once | Everything | Peak MB |
|---|---|---|---|---|---|
| KR600_R2830-4.stp | 8 | 742 / 817 | 1559 / 1596 | 3056 / 3138 | 167 |
| | 16 | 738 / 835 | 1563 / 1631 | 3073 / 3158 | 232 |
| RC_Buggy_2_front_suspension.stp | 8 | 934 / 937 | 2170 / 2194 | 4441 / 4498 | 199 |
| | 16 | 927 / 956 | 1922 / 2022 | **3699** / 3783 | 263 |
| bodies_1000_unique.step | 8 | 1775 / 1920 | 2472 / 2595 | 2826 / 2950 | 229 |
| | 16 | 1770 / 1856 | 2315 / 2420 | **2568** / 2707 | 230 |

- `11752`, `Ventilator` and `as1` stay the same, within what runs differ from each other
- The whole app, 5 runs from launch until the model is in the cache: `RC_Buggy` 4696 / 4708 to **4016** / 4137, `KR600` 3197 / 3297 and 3299 / 3488. The window answers just as fast meanwhile: 0.1 ms, 6 ms for the slowest one in a hundred
- It costs up to 65 MB, and 9 to 15 % more processor time on the two large assemblies
- The kernel asks Windows for the number, so a PC with 4 threads uses 4. The result is the same to the byte for all 53 files

## Step 5b: ideas that lost (2026-12-24)

Measured by research agents with throwaway prototypes, commit 317d331. The main session read the reports, and did not repeat these runs, because nothing here goes into the program.

**Several kernel processes: skip.** Median / slowest of 5 runs. "2x8" is 2 processes with 8 threads each, today is 1x8. The results were the same to the byte. The first body comes later in every variant, because each process has to read the file again.

| Model | Variant | First body | All bodies | Everything | Peak MB |
|---|---|---|---|---|---|
| KR600_R2830-4.stp | today | 1119 / 1517 | 2122 / 2970 | 3795 / 5473 | 159 |
| | 2x4 | 1210 / 1845 | 2092 / 3314 | 3546 / 5954 | 213 |
| | 4x2 | 1302 / 1936 | 2288 / 3434 | 3639 / 5696 | 425 |
| | 2x8 | 1229 / 2181 | 2302 / 3655 | 3741 / 5927 | 283 |
| RC_Buggy_2_front_suspension.stp | today | 1364 / 1543 | 2829 / 3050 | 5178 / 5431 | 189 |
| | 2x4 | 1500 / 1692 | 2927 / 3156 | 5076 / 5417 | 238 |
| | 4x2 | 1588 / 1683 | 3047 / 3203 | 5313 / 5480 | 441 |
| | 2x8 | 1505 / 1538 | 2669 / 2767 | 4456 / 4571 | 302 |

2x8 finished `RC_Buggy` 14 % sooner, but only because it uses 16 threads. One process with 16 threads gains 17 %, see above.

**meshoptimizer: skip.** Another order of the triangles, in ms per picture on the graphics card, median of 132 pictures of 1920 x 1200 from 12 directions.

| Order | 11752.stp | RC_Buggy | nasa_moon_tycho.stl, 950,000 triangles |
|---|---|---|---|
| today | 1.17 | 1.50 | 2.15 |
| today's mesh again, which shows the noise | 1.16 | 1.50 | 2.17 |
| `meshopt-pure` 1.3.0 | 1.18 | 1.52 | **2.56** |
| the C++ library | 1.18 | 1.52 | **2.58** |
| random order, the worst case | 1.28 | 1.57 | **30.05** |

- The loss on the STL comes with the step against overdraw. Without it, it breaks even
- Only one STL was measured, and it came in a good order. One in a bad order turned up in Step 6c. Sorting it by place, in our own 60 lines, solved that
- Merging equal corners makes the same file 2.1 times faster to draw than its raw triangles. The app does it since Step 6c

**Reading STEP text differently**, first body in ms, median of 12 runs:

- **Without OCCT's check of every entity, whose result nobody reads: skip for now.** `KR600` 1070 to 980, `RC_Buggy` 1307 to 1189, `bodies_1000_unique` 2548 to 2388, nothing clear on the other four models. It takes 40 lines that go around OCCT's reader
- **Our own reader on all cores: rejected.** It fails on `nist_ctc_04_asme1_ap242-e1` and hangs on `nist_ftc_08_asme1_ap242-e2`
- Where the time until the first body goes (`KR600` / `RC_Buggy`): reading the text 43 / 42 %, building shapes 25 / 24 %, names, colors and structure 18 / 16 %, who refers to whom 8 / 8 %, the unread check 7 / 10 %. No single step stands out

## Step 6: STL files (2026-12-24)

From launch of the app to the first picture of the model, as median / slowest of 5 runs (7 for the last two). Edges and holes are not looked for, which is the default. `python benchmarks/stl_time.py 5` repeats it.

| File | Triangles | First picture | Target | Memory, at most |
|---|---|---|---|---|
| prusa_motor_holder.stl | 2,802 | 155 / 159 | 150 | 91 MB |
| prusa_einsy_base_ascii.stl (text) | 9,142 | 165 / 183 | 150 | 87 MB |
| 3dbenchy.stl | 225,706 | 171 / 193 | 150 | 107 MB |
| nasa_vesta.stl | 807,327 | 210 / 215 | 300 | 356 MB |
| nasa_moon_tycho.stl | 950,000 | 219 / 223 | 300 | 418 MB |
| ten copies of it side by side | 9,500,000 | 1043 / 1071 | 2000 | 2825 MB |

These are the times since the triangles are sorted (Step 6c), which happens after the first picture: 0.09 s later for `nasa_vesta`, 0.14 s for `nasa_moon_tycho` and 2.3 s for the ten copies. The file with text is from before.

- An earlier series of two runs with the last file took 1226 and 1244 ms
- The app answers within 40 ms while it loads. With the last file usually within 102 ms, once 517 ms
- **The small files miss their target because of the graphics driver.** The CLI, median / slowest of 15: 136 / 157 ms for a picture of a block, 52 / 55 ms if Windows draws it without the driver (`SKIMVIEW_SOFTWARE=1`), 15 / 18 ms for `info` without a picture
- **Looking for edges and holes, always on until the owner turned it off:** the last change on the screen came after 160 ms (`prusa_motor_holder`), 182 (`3dbenchy`), 341 (`nasa_vesta`), 436 (`nasa_moon_tycho`) and 5249 ms (ten copies). So it adds 0.2 s to 950,000 triangles and 4 s to 9.5 million
- **Memory with the check:** 3761 MB for the ten copies at first, and 2674 MB since both versions of the body share their triangles and a single body is not copied for the upload

Inside, for `nasa_moon_tycho`, one run of the release build: reading 10 ms, making the body 30 ms, looking for edges and holes 263 ms. All 12 files in `benchmarks/stl` give exactly the triangles and defects in `expected.json`.

## Step 5: dragging a section (2026-12-24)

180 pictures of 1920 x 1200 each, along three directions, until the graphics card is done. Target: under 16.7 ms, which is 60 pictures a second. The exact lines of the cut are not in these times, because they are only worked out when the plane rests.

| Model | Bodies cut, at most | No section | Section | Section, with the rest see-through |
|---|---|---|---|---|
| KR600_R2830-4.stp | 24 | 2.4 / 3.0 | 3.3 / 4.2 | 3.8 / 5.1 |
| RC_Buggy_2_front_suspension.stp | 72 | 3.3 / 5.1 | 4.2 / 5.7 | 5.2 / 6.1 |
| bodies_1000_unique.step | 1,000 | 2.7 / 3.3 | 3.3 / 5.5 | 3.5 / 6.5 |
| screws_10000.step | 10,000 | 10.2 / 12.3 | 9.4 / 20.1 | 11.2 / 25.7 |

Met, except that with 10,000 bodies some pictures take longer than the target. The very first picture of a model takes 26 to 58 ms, and the first one after the section is switched on 16 to 42 ms. Each time includes one click test, which is how the program waits for the graphics card.

**The exact lines of the cut**, which the kernel works out when the plane rests. "Panels" is what everything outside the 3D picture takes for each picture, with the lines. Without them it is 0.2 ms.

| Model | Bodies cut | Lines | First lines | All lines | Panels |
|---|---|---|---|---|---|
| KR600_R2830-4.stp | 3 | 25 | 528 | 546 | 0.2 |
| RC_Buggy_2_front_suspension.stp | 29 | 284 | 310 | 806 | 0.4 |
| bodies_1000_unique.step | 1,000 | 5,000 | 267 | 2,346 | 3.7 |
| screws_10000.step | 10,000 | 10,000 | 423 | 424 | 23 |

- **Leaving out points closer than 2 pixels: adopted.** 640,000 points became 80,000 for the screws, and the panels went from 78 to 23 ms. With 1,000 bodies from 8.9 to 3.7 ms
- **Leaving out the lines of bodies under 8 pixels, and those outside the window: no gain here** (78 instead of 72 ms, which is noise), because the screws are larger than that. Kept anyway, so that lines do not cover tiny bodies completely. The edges of the model follow the same rule
- With 10,000 cut bodies, moving the camera is still slower than 60 pictures a second. Accepted

## Step 4: measuring (2026-12-24)

**Areas.** OCCT can work out an area in a quick and in a careful way, and neither says how good the answer is. Compared on 11,190 faces of four real files, with the careful way at 1e-9 as the reference:

| Outline | Surface | Faces | Quick way, worst error | Do the two ways disagree when the quick one is wrong? |
|---|---|---|---|---|
| Lines and circles | not a sphere | 4,779 | 0.0001 % | not needed |
| Lines and circles | sphere | 78 | 0.002 % | always |
| Anything else | plane, cylinder, cone, sphere, torus, extruded, revolved | 4,931 | 1.3 % | always |
| Anything else | free-form | 1,402 | 2.6 % | not always: 29 faces, up to 0.04 % off |

So an area is only called exact if the outline is lines and circles (not on a sphere), or if both ways agree to 0.001 % (not on a free-form surface). All others are shown as "about", with the careful value at 1e-3. For a circle stored as a spline, that is 0.004 % off, where the quick way was 0.16 % off. At 1e-4 it would be right to 10 digits, but `KR600` would then take 0.7 s longer until everything is there.

Cost: nothing until all bodies can be seen. Until everything is there, about 7 % more on `KR600`, 3 % on `RC_Buggy` and 8 % on `11752`.

**First visible geometry** (4 runs, ms after the kernel starts). Target for a large assembly: 1 s, where reading allows it. This is the quick version from before the repair, which can lack faces for a moment. "All bodies" in the tables below is the repaired one.

| Model | Structure known | First body | All bodies, quick version |
|---|---|---|---|
| KR600_R2830-4.stp | 973 | 1054 | 1154 |
| RC_Buggy_2_front_suspension.stp | 1195 | 1277 | 1381 |
| 11752.stp (one body) | 303 | 1432 | 1432 |
| Ventilator.stp (one body) | 216 | 823 | 823 |

**App and MCP server** (`benchmarks/app.py time`, `benchmarks/mcp_time.py`, cached files, median / slowest)

| Model | Window visible | Model shown | MCP render | MCP render, face labels |
|---|---|---|---|---|
| none | 78 / 125 (first start after a build) | | | |
| as1-oc-214.stp | 57 / 70 | 166 / 186 | 15 / 19 | 34 / 48 |
| KR600_R2830-4.stp | 64 / 72 | 170 / 179 | 18 / 21 | 49 / 61 |
| RC_Buggy_2_front_suspension.stp | 64 / 81 | 180 / 194 | | |
| screws_10000.step | 61 / 70 | 171 / 182 | 42 / 60 | 60 / 124 |

**Recognizing splines** costs less than the noise from run to run.

## Step 1: cache and renderer (commit cf3c4b8, 2026-12-24)

- **stream**: first load, as the app does it. Coarse meshes first, then fine
- **cached render**: `skimview render` at 1024 x 1024 of a model that was opened before. Target: under 300 ms. **Met on every model**

About 140 ms of a cached render is the AMD driver starting up.

| Model | Variant | Parse | Build | All bodies | Everything | Whole program | Failed faces | Peak MB | |
|---|---|---|---|---|---|---|---|---|---|
| 11752.stp | stream | 109 / 151 | 50 / 93 | 1014 / 1473 | 1528 / 2108 | 1579 / 2177 | 0 of 1018 | 157 |  |
| 11752.stp | cached render |  |  |  |  | 190 / 244 |  | 133 |  |
| as1-oc-214.stp | stream | 27 / 51 | 18 / 32 | 104 / 172 | 138 / 222 | 176 / 337 | 0 of 53 | 79 | noisy |
| as1-oc-214.stp | cached render |  |  |  |  | 181 / 285 |  | 127 | noisy |
| face_recognition_sample_part.stp | stream | 12 / 14 | 3 / 4 | 42 / 78 | 50 / 113 | 111 / 191 | 0 of 23 | 84 | noisy |
| face_recognition_sample_part.stp | cached render |  |  |  |  | 250 / 389 |  | 126 | noisy |
| KR600_R2830-4.stp | stream | 711 / 797 | 280 / 298 | 2454 / 2594 | 3415 / 3604 | 3496 / 3680 | 8 of 4123 | 171 |  |
| KR600_R2830-4.stp | cached render |  |  |  |  | 195 / 201 |  | 141 |  |
| RC_Buggy_2_front_suspension.stp | stream | 862 / 1087 | 293 / 351 | 2864 / 3338 | 4882 / 5444 | 5014 / 5558 | 0 of 5744 | 196 |  |
| RC_Buggy_2_front_suspension.stp | cached render |  |  |  |  | 197 / 218 |  | 154 |  |
| Ventilator.stp | stream | 99 / 119 | 28 / 32 | 574 / 614 | 1137 / 1178 | 1179 / 1298 | 0 of 305 | 125 |  |
| Ventilator.stp | cached render |  |  |  |  | 169 / 175 |  | 127 |  |
| block.step | stream | 5 / 6 | 1 / 1 | 11 / 13 | 13 / 14 | 50 / 139 | 0 of 6 | 40 | noisy |
| block.step | cached render |  |  |  |  | 167 / 175 |  | 127 | noisy |
| bodies_1000_unique.step | stream | 1555 / 1690 | 591 / 629 | 3349 / 3565 | 3676 / 3903 | 3759 / 3974 | 0 of 7000 | 215 |  |
| bodies_1000_unique.step | cached render |  |  |  |  | 182 / 196 |  | 141 |  |
| cone.step | stream | 4 / 5 | 1 / 2 | 10 / 10 | 23 / 24 | 58 / 64 | 0 of 3 | 23 | noisy |
| cone.step | cached render |  |  |  |  | 158 / 162 |  | 127 | noisy |
| cylinder.step | stream | 4 / 6 | 1 / 2 | 9 / 11 | 11 / 14 | 46 / 53 | 0 of 3 | 23 | noisy |
| cylinder.step | cached render |  |  |  |  | 158 / 173 |  | 127 | noisy |
| far_from_origin.step | stream | 4 / 5 | 1 / 2 | 9 / 10 | 12 / 13 | 48 / 137 | 0 of 3 | 24 | noisy |
| far_from_origin.step | cached render |  |  |  |  | 160 / 164 |  | 127 | noisy |
| inch_block.step | stream | 5 / 6 | 1 / 2 | 13 / 15 | 16 / 17 | 51 / 54 | 0 of 7 | 43 | noisy |
| inch_block.step | cached render |  |  |  |  | 161 / 166 |  | 127 | noisy |
| nested_assembly_colors.step | stream | 6 / 7 | 2 / 2 | 14 / 22 | 17 / 25 | 52 / 164 | 0 of 9 | 39 | noisy |
| nested_assembly_colors.step | cached render |  |  |  |  | 159 / 167 |  | 127 | noisy |
| nested_boxes.step | stream | 8 / 10 | 2 / 3 | 27 / 30 | 33 / 38 | 68 / 163 | 0 of 30 | 69 | noisy |
| nested_boxes.step | cached render |  |  |  |  | 159 / 167 |  | 127 | noisy |
| screws_10000.step | stream | 295 / 374 | 78 / 112 | 435 / 554 | 439 / 559 | 479 / 604 | 0 of 12 | 93 |  |
| screws_10000.step | cached render |  |  |  |  | 210 / 250 |  | 132 |  |
| sphere.step | stream | 5 / 6 | 1 / 1 | 13 / 15 | 96 / 115 | 142 / 219 | 0 of 1 | 22 | noisy |
| sphere.step | cached render |  |  |  |  | 191 / 200 |  | 127 | noisy |
| spline_cylinder.step | stream | 6 / 7 | 2 / 2 | 14 / 15 | 22 / 23 | 61 / 64 | 0 of 3 | 23 | noisy |
| spline_cylinder.step | cached render |  |  |  |  | 190 / 200 |  | 127 | noisy |
| tiny.step | stream | 7 / 8 | 2 / 2 | 16 / 19 | 20 / 22 | 61 / 158 | 0 of 7 | 42 | noisy |
| tiny.step | cached render |  |  |  |  | 190 / 201 |  | 127 | noisy |
| torus.step | stream | 5 / 7 | 1 / 1 | 17 / 19 | 64 / 83 | 102 / 122 | 0 of 1 | 17 | noisy |
| torus.step | cached render |  |  |  |  | 176 / 219 |  | 127 | noisy |
| trimmed_distance.step | stream | 6 / 6 | 1 / 2 | 16 / 17 | 19 / 20 | 54 / 165 | 0 of 12 | 42 | noisy |
| trimmed_distance.step | cached render |  |  |  |  | 159 / 168 |  | 127 | noisy |

## Step 0: which repair strategy (commit 0139293, 2026-12-23)

- **light** and **full**: how much OCCT repairs, straight to fine meshes
- **stream**: light repair, coarse meshes first. `KR600` failed here because of a bug that is fixed since

The 32 NIST parts that opened at the time: light takes 10.4 s for all of them and full 11.0 s. Neither loses a face. The other one holds only triangles, and opens since Step 1.

| Model | Variant | Parse | Build | All bodies | Everything | Whole program | Failed faces | Peak MB | |
|---|---|---|---|---|---|---|---|---|---|
| 11752.stp | light | 89 / 108 | 42 / 60 | 1111 / 1250 | 1111 / 1250 | 1155 / 1298 | 0 of 1018 | 141 |  |
| 11752.stp | full | 92 / 102 | 43 / 52 | 1248 / 1368 | 1248 / 1368 | 1292 / 1425 | 0 of 1018 | 148 |  |
| 11752.stp | stream | 90 / 108 | 42 / 55 | 853 / 950 | 1228 / 1377 | 1302 / 1431 | 0 of 1018 | 165 |  |
| as1-oc-214.stp | light | 23 / 28 | 14 / 20 | 104 / 118 | 104 / 118 | 138 / 153 | 0 of 53 | 76 |  |
| as1-oc-214.stp | full | 24 / 31 | 15 / 18 | 114 / 126 | 114 / 126 | 156 / 268 | 0 of 53 | 78 |  |
| as1-oc-214.stp | stream | 23 / 25 | 14 / 16 | 90 / 91 | 121 / 125 | 157 / 258 | 0 of 53 | 80 |  |
| face_recognition_sample_part.stp | light | 7 / 8 | 2 / 3 | 26 / 28 | 26 / 28 | 60 / 67 | 0 of 23 | 76 | noisy |
| face_recognition_sample_part.stp | full | 7 / 9 | 2 / 3 | 26 / 32 | 26 / 32 | 60 / 156 | 0 of 23 | 81 | noisy |
| face_recognition_sample_part.stp | stream | 6 / 10 | 2 / 3 | 24 / 30 | 29 / 36 | 70 / 163 | 0 of 23 | 83 | noisy |
| KR600_R2830-4.stp | light | 627 / 694 | 236 / 275 | 2463 / 2586 | 2463 / 2586 | 2537 / 2681 | 8 of 4123 | 145 |  |
| KR600_R2830-4.stp | full | 640 / 663 | 248 / 289 | 2493 / 2596 | 2493 / 2596 | 2568 / 2678 | 8 of 4123 | 140 |  |
| KR600_R2830-4.stp | stream |  |  |  |  |  |  | 0 | error: BRepMesh_IncrementalMesh::initParameters : invalid parameter value |
| RC_Buggy_2_front_suspension.stp | light | 892 / 1376 | 302 / 496 | 4094 / 6456 | 4155 / 6552 | 4254 / 6656 | 0 of 5744 | 143 |  |
| RC_Buggy_2_front_suspension.stp | full | 944 / 1415 | 323 / 494 | 6155 / 9651 | 6214 / 9750 | 6310 / 9879 | 2 of 5744 | 154 |  |
| RC_Buggy_2_front_suspension.stp | stream | 919 / 1328 | 309 / 461 | 3158 / 4615 | 5156 / 7774 | 5248 / 7946 | 0 of 5744 | 190 |  |
| Ventilator.stp | light | 99 / 188 | 27 / 55 | 1103 / 1887 | 1103 / 1887 | 1144 / 1940 | 0 of 305 | 121 |  |
| Ventilator.stp | full | 101 / 128 | 28 / 36 | 1174 / 1480 | 1174 / 1480 | 1215 / 1524 | 0 of 305 | 115 |  |
| Ventilator.stp | stream | 98 / 163 | 27 / 44 | 579 / 907 | 1092 / 1811 | 1135 / 1865 | 0 of 305 | 124 |  |
| block.step | light | 5 / 6 | 1 / 1 | 12 / 13 | 12 / 13 | 45 / 146 | 0 of 6 | 39 |  |
| block.step | full | 5 / 6 | 1 / 1 | 12 / 12 | 12 / 12 | 45 / 142 | 0 of 6 | 38 |  |
| block.step | stream | 5 / 6 | 1 / 2 | 11 / 13 | 13 / 15 | 47 / 148 | 0 of 6 | 39 |  |
| bodies_1000_unique.step | light | 1526 / 1655 | 569 / 643 | 3161 / 3338 | 3161 / 3338 | 3233 / 3434 | 0 of 7000 | 217 |  |
| bodies_1000_unique.step | full | 1514 / 1669 | 576 / 592 | 3205 / 3423 | 3205 / 3424 | 3280 / 3600 | 0 of 7000 | 217 |  |
| bodies_1000_unique.step | stream | 1508 / 1577 | 574 / 674 | 3245 / 3423 | 3585 / 3753 | 3663 / 3826 | 0 of 7000 | 215 |  |
| cone.step | light | 4 / 5 | 1 / 1 | 22 / 22 | 22 / 22 | 55 / 62 | 0 of 3 | 22 | noisy |
| cone.step | full | 5 / 6 | 1 / 2 | 22 / 24 | 22 / 24 | 55 / 164 | 0 of 3 | 22 | noisy |
| cone.step | stream | 4 / 5 | 1 / 2 | 10 / 10 | 24 / 26 | 57 / 161 | 0 of 3 | 22 | noisy |
| cylinder.step | light | 5 / 5 | 1 / 1 | 10 / 10 | 10 / 10 | 44 / 142 | 0 of 3 | 22 | noisy |
| cylinder.step | full | 4 / 5 | 1 / 1 | 10 / 10 | 10 / 10 | 43 / 142 | 0 of 3 | 22 | noisy |
| cylinder.step | stream | 4 / 4 | 1 / 1 | 8 / 9 | 10 / 11 | 44 / 47 | 0 of 3 | 23 | noisy |
| far_from_origin.step | light | 4 / 5 | 1 / 2 | 10 / 12 | 10 / 12 | 44 / 135 | 0 of 3 | 23 | noisy |
| far_from_origin.step | full | 4 / 6 | 1 / 1 | 10 / 11 | 10 / 11 | 44 / 132 | 0 of 3 | 21 | noisy |
| far_from_origin.step | stream | 4 / 5 | 1 / 2 | 9 / 10 | 11 / 14 | 46 / 135 | 0 of 3 | 24 | noisy |
| inch_block.step | light | 5 / 6 | 1 / 2 | 14 / 15 | 14 / 15 | 47 / 54 | 0 of 7 | 41 | noisy |
| inch_block.step | full | 5 / 7 | 1 / 2 | 14 / 15 | 14 / 15 | 48 / 139 | 0 of 7 | 41 | noisy |
| inch_block.step | stream | 5 / 6 | 1 / 2 | 13 / 14 | 15 / 17 | 49 / 52 | 0 of 7 | 42 | noisy |
| nested_assembly_colors.step | light | 6 / 8 | 2 / 3 | 15 / 19 | 15 / 19 | 54 / 155 | 0 of 9 | 39 |  |
| nested_assembly_colors.step | full | 6 / 7 | 2 / 2 | 15 / 18 | 15 / 18 | 50 / 55 | 0 of 9 | 38 |  |
| nested_assembly_colors.step | stream | 6 / 7 | 2 / 2 | 14 / 17 | 17 / 19 | 51 / 54 | 0 of 9 | 39 |  |
| nested_boxes.step | light | 8 / 9 | 2 / 3 | 28 / 30 | 28 / 30 | 62 / 69 | 0 of 30 | 63 | noisy |
| nested_boxes.step | full | 9 / 10 | 2 / 2 | 30 / 32 | 30 / 32 | 63 / 66 | 0 of 30 | 64 | noisy |
| nested_boxes.step | stream | 8 / 10 | 2 / 3 | 27 / 30 | 34 / 37 | 67 / 166 | 0 of 30 | 63 | noisy |
| screws_10000.step | light | 294 / 328 | 80 / 86 | 439 / 475 | 440 / 476 | 491 / 575 | 0 of 12 | 85 |  |
| screws_10000.step | full | 294 / 309 | 81 / 86 | 442 / 468 | 443 / 469 | 481 / 510 | 0 of 12 | 86 |  |
| screws_10000.step | stream | 291 / 304 | 79 / 92 | 437 / 462 | 441 / 466 | 485 / 579 | 0 of 12 | 86 |  |
| sphere.step | light | 4 / 5 | 1 / 1 | 76 / 80 | 76 / 80 | 108 / 118 | 0 of 1 | 22 |  |
| sphere.step | full | 4 / 5 | 1 / 1 | 76 / 78 | 76 / 78 | 108 / 115 | 0 of 1 | 22 |  |
| sphere.step | stream | 4 / 4 | 1 / 1 | 10 / 11 | 79 / 83 | 114 / 223 | 0 of 1 | 22 |  |
| spline_cylinder.step | light | 5 / 5 | 2 / 2 | 16 / 16 | 16 / 16 | 48 / 55 | 0 of 3 | 23 | noisy |
| spline_cylinder.step | full | 5 / 6 | 2 / 2 | 16 / 17 | 16 / 17 | 48 / 54 | 0 of 3 | 23 | noisy |
| spline_cylinder.step | stream | 5 / 6 | 2 / 2 | 11 / 12 | 17 / 18 | 49 / 54 | 0 of 3 | 23 | noisy |
| tiny.step | light | 5 / 6 | 1 / 2 | 14 / 15 | 14 / 15 | 47 / 137 | 0 of 7 | 41 |  |
| tiny.step | full | 5 / 6 | 1 / 2 | 15 / 17 | 15 / 17 | 48 / 148 | 0 of 7 | 40 |  |
| tiny.step | stream | 6 / 6 | 1 / 2 | 13 / 15 | 16 / 18 | 50 / 53 | 0 of 7 | 41 |  |
| torus.step | light | 5 / 6 | 1 / 1 | 52 / 59 | 52 / 59 | 87 / 172 | 0 of 1 | 17 | noisy |
| torus.step | full | 4 / 6 | 1 / 1 | 51 / 55 | 51 / 55 | 85 / 98 | 0 of 1 | 17 | noisy |
| torus.step | stream | 4 / 5 | 1 / 1 | 15 / 17 | 58 / 64 | 90 / 200 | 0 of 1 | 17 | noisy |
| trimmed_distance.step | light | 6 / 7 | 2 / 2 | 17 / 19 | 17 / 19 | 51 / 162 | 0 of 12 | 38 | noisy |
| trimmed_distance.step | full | 6 / 7 | 2 / 2 | 18 / 19 | 18 / 19 | 52 / 56 | 0 of 12 | 40 | noisy |
| trimmed_distance.step | stream | 6 / 6 | 1 / 2 | 16 / 18 | 19 / 21 | 54 / 57 | 0 of 12 | 40 | noisy |

## Before Step 0: the first try, on Linux

OCCT 8.0.2 on a slow 2-core 2.1 GHz Linux server. Times are approximate, in ms. "First image" is parse + build + coarse mesh. Use the ratios, not the absolute values.

| File | Repair | Parse | Build | Coarse mesh | First image | Faces lost |
|---|---|---|---|---|---|---|
| 1 body, 1.5 MB, 1,018 faces | full | 85 | 626 | 175 | 900 | 0 |
| | light | 86 | 500 | 180 | 770 | 0 |
| | off | 83 | 37 | 108 | 227 | 566 |
| 1 body, 2.2 MB, 305 faces | full | 90 | 395 | 56 | 540 | 0 |
| | light | 90 | 320 | 60 | 470 | 0 |
| | off | 88 | 22 | 9 | 119 | 295 |
| 61 bodies, 12 MB, 4,123 faces | full | 564 | 3,380 | 590 | 4,540 | 10 |
| | off | 556 | 260 | 357 | 1,175 | 1,951 |
| 211 bodies (91 unique), 14.6 MB, 5,744 faces | full | 743 | 7,900 | 1,090 | 9,750 | 2 |
| | light | 760 | 4,040 | 1,050 | 5,850 | 2 |
| | off | 747 | 300 | 391 | 1,440 | 4,070 |

The file with 61 bodies is `KR600`. It lists 60 solids, and 60 is what we show now.

Reading a flat file of the finished mesh back took under 4 ms every time (up to 8 MB, already in the OS file cache).

The hard cases, on the same server:

| File | Result | Meaning |
|---|---|---|
| `screws_10000`: one 12-face part placed 10,000 times | 22 s, of which 21 s is "build". Turning repair off barely helped | OCCT spends the time on the assembly structure, not geometry. Real assemblies full of fasteners will hit this. Solved in Step 0: we read the structure ourselves, and it takes 0.45 s |
| `bodies_1000_unique` | 4.9 s to first image | A fair streaming test |
| `plate_5000_holes`: 5,000 holes in one face | Did not finish in 45 s with light repair. With repair off, it did not finish either and probably ran out of memory (7 GB machine) | Extreme on purpose. The kernel process limits must stop it cleanly. Making it fast is a bonus and must not block other work |
