# Benchmarks

**Here:** every measured number, beside its target or other programs, and what SkimViewer cannot do.
**Not here:** why something was decided (`DESIGN.md`), traps (`LEARNINGS.md`), the questions of the AI test (`BENCHMARK-QUESTIONS.md`).
**Rules:** only what was measured, each number once, with its date or commit, and the PC if it is another one. Also when an idea lost, and where another tool is better. A newer measurement replaces the older one.

**Not compared yet:** Ottogeo on real files, and on tolerances, which SkimViewer cannot read. [build123d-mcp](https://github.com/pzfreo/build123d-mcp) (Apache-2.0) in the AI test: an assistant builds and measures parts with it in Python. It measures with OCCT too, so it cannot show whether OCCT is wrong.

## In short

- **Small files are on screen in 0.15 to 0.24 s the first time.** F3D takes 0.67 to 0.83 s, Foxtrot 0.54 s, Papa's Best STL Viewer 0.53 s
- **Not the fastest at everything:** Foxtrot opens 1,000 different parts in 0.67 s, SkimViewer in 3.07 s the first time and 0.16 s after that
- **An AI answers questions about CAD files in 0.40 of the time with SkimViewer, and with a third fewer tokens,** but not more often right: 56 of 70, and 58 alone. It loses on a tolerance, and on a hole that only moved
- **Lost faces are counted:** 8 of 4,123 in `KR600`, all under 1.6 mm, and none in the other 38 real files
- **Explorer thumbnails** come 9 to 24 times faster than from PowerToys, which makes none for STEP

## Against our own targets

Median, then the slowest.

| What | Target | Measured (median, slowest) | |
|---|---|---|---|
| Window visible after launch | under 100 ms | 57 to 64 ms, 81 ms. The very first start after a build took 125 ms, while Windows looked through the new program | met |
| Reopen a cached file in the app | under 200 ms | `as1` 166 ms, `KR600` 170 ms, `RC_Buggy` 180 ms, 194 ms | met |
| CLI render of a cached file | under 300 ms | 158 to 250 ms | met |
| Large assembly, first visible geometry | under 1 s where reading allows | The first body leaves the kernel after 0.78 s (`KR600`) and 0.95 s (`RC_Buggy`), a quick version of all of them 0.1 s later. One run in twenty takes 1.1 to 1.3 s. It was 1.07 and 1.35 s before mimalloc | met, except for the slowest runs |
| Typical single part, first complete picture | under 1 s | `11752`, 1,018 faces, leaves the kernel after 0.67 s, one run in twenty after 0.77 s. `as1` after 0.16 s | met, without the start of the app |
| MCP render, model loaded | under 50 ms | `as1` 15 ms, `KR600` 18 ms, `screws_10000` 42 ms. With face labels 34, 49 and 60 ms | met, except for 10,000 bodies with face labels |
| Turning, moving and zooming | 60 pictures a second, 16.7 ms each | 2.4 to 3.3 ms, with 10,000 bodies 10.2 ms | met |
| Searching the body list, for each letter | under 5 ms | with 10,000 bodies 0.4 ms, slowest one in a hundred 2.1 ms | met |
| Dragging a section | the same as for turning | 3.3 to 5.2 ms. With 10,000 cut bodies 9.4 to 11.2 ms, slowest one in twenty 20 to 26 ms. Once their exact lines are there, moving the camera takes 23 ms more | met, except with 10,000 bodies |
| First picture of an STL file, from launch: under 250,000 triangles | under 150 ms | 155 to 171 ms, 193 ms | **missed** by 5 to 21 ms |
| The same with 950,000 triangles | under 300 ms | 219 ms, 223 ms | met |
| The same with 9.5 million triangles | under 2 s | 1.04 s, 1.07 s | met |
| Reopen an STL file | under 200 ms | the same as the first time, because it is not cached | met for the three files under 250,000 triangles. **Missed** by 10 ms at 807,000 (`nasa_vesta`), by 19 ms at 950,000, and by a second at 9.5 million |
| Processor use when nothing happens | none | 0.0 % | met |
| Lengths | 1e-6 mm | plane, cylinder, circle and trimmed faces match | met |

## Against other programs

### STL thumbnails: PowerToys 0.97.2

Windows asked both for 256 pixels, taking turns, with a new copy of the file for every picture. The copies had made-up endings, one for each program, so that nobody else could answer. ms, median of three rounds after one to warm up, slowest in brackets.

| File | Triangles | SkimViewer | PowerToys |
|---|---|---|---|
| voron_filter_housing | 44,000 | 54 (55) | 934 (969) |
| prusa_motor_holder | 2,800 | 82 (85) | 726 (737) |
| 3dbenchy | 226,000 | 95 (110) | 2254 (2265) |
| nasa_rover_simplified | 385,000 | 133 (140) | 3170 (3201) |
| nasa_vesta | 807,000 | 253 (260) | 5557 (5855) |

### Answers for an AI: alone, and with SkimViewer

2026-12-29, 0.1.2 before its release (`2348253`). Version 2 of the questions: 14 as people really ask them, five times each, every time in a new session, to the same AI: with its normal tools, and with these and our MCP server. 140 sessions, none failed. Claude Haiku 5.5 at medium effort, Claude Code 2.1.358. Both ways of one question ran at the same moment. Tokens are read and written together. Seconds and tokens are medians, slowest in brackets.

| Question | Alone | | | SkimViewer | | |
|---|---|---|---|---|---|---|
| | Right | Seconds | Tokens | Right | Seconds | Tokens |
| 1. Smallest piece to buy | 5 | 23.6 (42.6) | 205,521 | 5 | 6.1 (7.7) | 74,648 |
| 2. Screws to order | 5 | 23.7 (46.3) | 196,862 | 5 | 7.8 (9.2) | 98,854 |
| 3. Size and thread of blind holes | 5 | 23.7 (27.7) | 188,057 | 5 | 7.9 (9.0) | 101,074 |
| 4. Thickness of a wall | 3 | 36.9 (76.5) | 195,623 | **5** | 13.0 (16.3) | 137,222 |
| 5. Weight of two parts | 5 | 62.1 (112.2) | 217,247 | 5 | 6.8 (7.6) | 74,283 |
| 6. What changed in the new version | 1 | 25.9 (37.5) | 136,577 | **2** | 21.1 (32.6) | 142,012 |
| 7. Cutter for a pocket | 4 | 24.9 (37.5) | 192,608 | **5** | 12.6 (13.3) | 107,725 |
| 8. Screw that is too long | **5** | 144.7 (173.2) | 528,244 | 4 | 33.3 (46.1) | 265,799 |
| 9. Does it fit the printer | 5 | 8.0 (8.2) | 70,684 | 5 | 7.1 (8.7) | 99,839 |
| 10. Filament for a print | 5 | 11.2 (13.7) | 75,040 | 5 | 6.8 (8.0) | 74,082 |
| 11. Is the mesh closed | 5 | 14.0 (15.2) | 73,449 | 5 | 4.9 (5.9) | 72,748 |
| 12. What is this part | 0 | 11.0 (11.7) | 98,510 | 0 | 6.2 (8.3) | 96,777 |
| 13. Is a hole within its tolerance | **5** | 67.5 (90.1) | 647,111 | 0 | 45.1 (64.3) | 484,049 |
| 14. Material, from a note | 5 | 15.9 (21.4) | 153,154 | 5 | 7.7 (10.7) | 94,622 |
| **All** | **58 of 70** | **23.1** | **189,686** | **56 of 70** | **7.9** | **100,545** |
| Without 14 | **53 of 65** | 23.7 (173.2) | 191,314 | 51 of 65 | 7.9 (64.3) | 100,958 |

[The questions, word for word, with the right answers](BENCHMARK-QUESTIONS.md#version-2).

- **Faster and with fewer tokens, but not more often right.** Question by question, an answer with SkimViewer takes 0.40 of the seconds (0.28 to 0.58) and 0.66 of the tokens (0.52 to 0.83). In brackets is where the true value lies with a certainty of 95 %, for questions like these. It is faster on average for all 14, and needs fewer tokens for 12. 56 and 58 right answers show no difference, in either direction
- **SkimViewer loses question 13.** It cannot read tolerances. It lists both groups of four holes with their right sizes, and the AI took the first every time, although 0.425 inch cannot be one of its holes of 0.281 inch. Alone, the AI found the tolerance in the text of the file, every time
- **On question 6 it is worse than the marks say.** Alone, the AI always noticed that something had moved by 3 mm, but only once called it a hole. Read more kindly, it would have up to 61 right answers. With SkimViewer it said three times of five that the supplier was right: `diff` named a moved hole only by the numbers of its faces, and `find` showed three of the six places without saying so. After the test, both were changed for it: `diff` says which hole moved and how far, and `find` lists all six places. The test was not repeated
- **It wins where a program would have to be written:** the thickness of the wall, where the AI alone twice missed a cut corner, and the weight. For small STL files it saves time, but hardly any tokens
- **Nobody recognized the hinge** of question 12. All ten answers were about the file, such as "STEP 3D CAD assembly", and nobody looked at a picture
- **Installing:** in 8 of its 70 sessions the AI alone installed a CAD library for Python, all for questions 5 and 8. Without that time, SkimViewer takes 0.45 of the seconds (0.35 to 0.57)
- **Limits:** one AI, one of the small ones, one PC, locked and with its screen off, one hour, and mostly small files. The seconds include the AI's provider. Which of our texts help was tried on these same questions before, which favors SkimViewer
- **Checked:** a second reviewer worked everything out again from the logs, without knowing the first result, and came to the same marks and ratios

### Which changes to our texts help an AI

2026-12-29, at `skimviewer` `bf8ae44`. Four changes, each on in half of 16 programs that were otherwise the same. Version 2 of the questions, each of the 14 asked to four new sessions at the same moment, with four different programs: 56 sessions, none failed. Claude Haiku 5.5 at medium effort, Claude Code 2.1.358. Less is better. In brackets, where the true value lies with a certainty of 97.5 %. The score is the middle of tokens and seconds. A change is taken if its score is better, or better on the harder questions and at most 3 % worse over all, and if it does not cost two or more right answers. This rule was written down before the first session. A second reviewer worked it out again from the logs, without knowing the first result, and came to the same.

| Change | Tokens | Seconds | Score, all | Score, harder questions | |
|---|---|---|---|---|---|
| "Send calls that do not need each other's answer together" | +8.8 % (−5 to +25) | +18.6 % (−0.4 to +41) | +13.6 % | −0.2 % | **left out** |
| The tools for each kind of question instead of "Start with inspect" | −2.9 % (−15 to +12) | −3.1 % (−19 to +15) | −3.0 % | +1.9 % | taken, **low** |
| The volume of each of the largest parts in `inspect` | −8.8 % (−21 to +5) | −7.5 % (−22 to +10) | −8.1 % | −6.3 % | taken, **medium** |
| The file types and what can be asked, at the beginning of the server's instructions | −6.5 % (−19 to +7) | −2.7 % (−18 to +16) | −4.6 % | −4.0 % | taken, **low** |

- **Nothing here is proven.** All intervals include zero. Without any effect, a change would still be called "medium" in about one of three such tests. "High" was kept for a proven one
- **Right answers: 46 of 56,** and for each change 23 of 28 with it and 23 without
- **The volumes did what they were meant to:** for the weight of two parts, one call was enough. The first change made the AI call tools before it knew how, so that more calls failed
- **The second change did not keep its main promise:** asked what an unnamed part is, no AI looked at a picture, and all four said "three bodies" instead of "a hinge"

### Answers for an AI: alone, with a picture, with SkimViewer

An older test with simpler questions. Its results cannot be compared with those of version 2. 2026-12-25, a build between 0.1.0 and 0.1.1. Version 1 of the questions: ten, five times each, every time in a new session, to the same AI: with its normal tools, with one picture of 512 px, and with its normal tools and our MCP server. 150 sessions, none failed. Claude Haiku 5.5 at medium effort, Claude Code 2.1.358. The three ways of one question ran at the same moment. Seconds and tokens are medians, slowest in brackets.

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

Read and written together, one answer takes a median of 34,091 tokens with SkimViewer, 108,333 alone and 7,380 with a picture.

- **The AI alone is better than one might think.** It writes programs that read the text of the file. For the change between two versions it needs no help, and reads fewer tokens
- **SkimViewer's two misses are the tolerance,** which it cannot read, and says so. The AI then searches the text of the file. Both misses were "not available". Alone, the AI gave a wrong value twice: 12 holes of 10 mm instead of 30 of 14 mm, and a volume for the open scan
- **The picture reads the fewest tokens,** because it mostly answers "not available" at once
- **Limits:** we wrote the questions, before the first run, and picked the files. One AI, one PC. The seconds include the AI's provider
- **Marked again once:** right answers about the clearance had counted as wrong, because the AI had shortened a name. The rule was corrected and all saved answers marked again. No question was changed and no session repeated
- **Cost:** a round of 30 sessions takes 4 to 10 minutes, and the command line put all 150 at 0.65 dollars

**Tokens of a whole file, and of its summary from `inspect`.** A count of text, not a test of what an AI knows afterwards. `o200k_base`, which is only an estimate for Claude (`benchmarks/learn.py`):

| File | The file itself | `inspect` |
|---|---|---|
| `features.step`, one part, 0.1 MB | 47,665 | **487** |
| `as1-oc-214.stp`, 18 parts, 0.4 MB | 177,296 | **493** |
| `bodies_1000_unique.step`, 24 MB | 8,640,219 | **498** |

**Fixed requests to the server, without an AI** (`benchmarks/answers.py`, 20 runs): all 15 answers together are 20,982 bytes, 7,844 of them the list of tools, instead of 23,878 and 11,186 in 0.1.1. They take 120 ms once the models are loaded, as in 0.1.1. A distance between two bodies takes 32 ms, a picture of 10,000 bodies with labels 41 ms, everything else up to 5 ms.

### Answers for an AI: Ottogeo 0.10.1

**20 questions for each tool** of ours and of [Ottogeo](https://github.com/mattmohandiss/cad-mcp-server), about the generated models, in one session, to Claude Haiku 5.5. Three of them cannot be answered from the file. It has either our MCP server, or Ottogeo 0.10.1, or one picture of 512 px for each model. Three sessions for each. Tokens and seconds are medians. "New" tokens are not in the cache of the AI's provider, "read" is everything over all turns. Up to four sessions ran side by side, so the seconds are rough.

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
- **"Not available" was right in all 63 sessions.** Nothing made an AI invent a material, a tolerance or a name
- **Limits:** we wrote the questions, about small models of our own, for the seven tools that we have. The `render` questions ask about colors and places, for which Ottogeo has no tool. Its strength, tolerances stored in the file, is not asked about
- **Corrected on 2026-12-25:** Ottogeo's three `diff` sessions were published as 19 of 20, because our script had marked a right answer wrong. All 63 sessions were marked again with stricter rules
- **To repeat,** from `skimviewer-ai` at `d1ce4aa`, because later versions ask other questions: `python tests/questions.py SKIMVIEW.exe --ottogeo FOLDER`. 63 sessions take about 8 minutes, at 0.42 dollars. The conversations are in `benchmarks/results/questions`

Single answers. Theirs from 2026-12-24 (its C++ part built against our OCCT), ours from our tests:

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

**Tokens** of one answer to "what is in this file", `o200k_base`. Theirs is counted once, although their server sends each answer twice. Both have volume and area. Ours also has the largest parts with name, size and color, the faces by type, the radii, and the number of holes, fillets, chamfers and pockets.

| Model | Bodies | Ottogeo | SkimViewer |
|---|---|---|---|
| `block` | 1 | 348 | **233** |
| `torus` | 1 | 374 | **242** |
| `spline_cylinder` | 1 | 374 | **290** |
| `nested_assembly_colors` | 6 | 395 | **330** |
| `as1-oc-214` | 18 | 486 | **458** |
| `KR600` | 60 | **382** | 656 |
| `RC_Buggy` | 211 | 3,663 | **643** |
| `screws_10000` | 10,000 | 59,371 | **332** |
| The list of tools, once per session | | 3,234 | **2,632** for 7 tools |

Ottogeo is shorter for `KR600`, but the size it gives there is wrong.

### MCP server or CLI with a skill?

Four questions about `features.step` in one session of Claude Code (Haiku), three sessions each: volume, holes with their diameters, longest side, material. The last cannot be answered from the file.

| | Right | Turns | Seconds | Dollars for a session |
|---|---|---|---|---|
| MCP plugin | 12 of 12 | 3 | 6.4 to 6.5 | 0.020 |
| CLI with the skill | 12 of 12 | 5 | 8.4 to 9.6 | 0.019 |

- **No reason to prefer one for its cost.** One easy set of questions, and the sessions ran side by side
- **The skill depends on the command being found.** Where the shell did not find `skimview`, only 1 of 12 answers was right, a "not stated", and the sessions took 23 to 29 s. The skill now names the installer's folder as well

### Other viewers

2026-12-25, SkimViewer from `dc0ab4a`. Median, then the slowest of 10 runs, in turns. Memory and processor time are the median of 3 more runs that nobody watched. The README's graphs show the same numbers, from `assets/benchmarks/viewers.json`.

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

- **"Finished" means that nothing in the window changes any more.** SkimViewer's large STL model is there earlier, but a message about loading stays until 0.36 s
- **Foxtrot is faster with 1,000 different parts that were not opened before,** with a fifth of the processor time. But on four of our six real files its log lists faces that it left out: 221 of 1,018 in `11752`, 84 of 4,123 in `KR600`, 82 in `RC_Buggy` and 289 in `Ventilator`. In the three files above it lists none, but shows the green brackets of `as1` in gray
- **Papa's viewer needs less memory for the large STL file,** and slightly less processor time. Foxtrot needs about 12 MB less than SkimViewer for the small STEP files
- **F3D draws all the time,** also when nothing happens. It opens many more file types
- **The windows are not the same size,** because each opens as its makers want: SkimViewer 1920 x 1200, F3D 2000 x 1200, Papa's viewer 1894 x 981, Foxtrot 1024 x 768. Foxtrot has the least to draw
- **"Opened before" is a row of its own,** because SkimViewer keeps converted STEP files. The other programs had opened each file before too, as they always do in this test
- **`as1` was timed twice,** because the mouse or a key was touched, also the second time. The table shows the second. Its medians until the finished picture agree with the first to 4 ms, but its slowest runs were longer: 342 instead of 263 ms for SkimViewer, 700 instead of 550 for Foxtrot
- **Not compared:** speed while turning, because the others do not tell it, and Papa's thumbnails. An AI looked at the final pictures, not a person

## Limitations

- **A cut through many round bodies takes seconds** in the CLI and over MCP ("Analysis" below)
- **Slots, bosses and bent sheet metal have no name** and are "unknown". Smooth waves count as fillets, such as the ribs of a hose
- **Windows only**
- **An STL whose closed pieces overlap has too large a volume,** because the pieces are added up. So is a hollow whose triangles face outward
- **An open STL has no volume,** and neither has one with a part that is inside out
- **STL files have no radii, holes or flat areas.** Points, corners and distances can be measured
- **A very large STL file needs much memory:** 2.8 GB for a moment and then 1.1 GB for 9.5 million triangles, 0.42 and then 0.33 GB for 950,000. If there is not enough, it says so and does not open
- **`plate_5000_holes`,** with 5,000 holes in one face, does not finish with any repair. A time limit stops it cleanly. Ottogeo did not finish it within 2 minutes either
- **10,000 bodies** are slower than 60 pictures a second when a section cuts them, and miss the 50 ms for an MCP picture with face labels
- **The distance between two rings can be too large** if they are almost equally close in two places, and is still marked "exact": 2 of 3,000 random pairs of rings, by up to 0.8 mm
- **The area of a single face can be 1.3 % off** if its outline is a spline. It is marked "sampled" then. The area of a whole body can be "sampled" too, or missing: for an ellipse of 10 x 5, extruded by 20, the two ways to work it out differ by 2.9 %, and more than 1 % is no answer. Its volume is right
- **The area of a strongly curved spline face can be 0.03 % off** although it says "exact": 5,702.71 instead of 5,701.00 mm²
- **Lengths on flat parts of 10 m and more are good to 7 digits,** such as 0.0002 mm on 12,345 mm
- **Tolerances and datums in a STEP file (PMI) are not read,** only the notes, and those only if the file has them as text and not just as lines. Ottogeo reads some: 23 of 33 on one NIST part
- **`diff` compares each part in its own coordinates.** If an edit moves the part's origin, all of its faces look different
- **`diff` gives a moved pin or boss as its faces, not as one thing.** A hole that moved along its axis, and a pocket that was turned on its floor, are only in the faces too. A flat face that moved and got another size is one removed and one added
- **`diff` can miss a dent and a bump that change places within one spline face,** and says "same"
- **`diff` of two STL files with different numbers of triangles can miss an edit that is smaller than the steps of their curves.** It says how far apart the surfaces are then. With equal numbers it sees every edit larger than six digits. If one was exported in steps over 30°, or with a broken mesh, it can say "changed" for an unchanged part. So it did for 1 of 150 random parts, exported in steps of 17° and of 6°
- **The first `inspect` of a large new file takes seconds** ("Analysis" below)
- **A body that the file hides comes last.** Who shows it while the file still loads waits longer
- **A face that could only be converted with coarser triangles** can be up to 10 times further off than `check` assumes, but only in the size of a turned body or a distance marked "sampled". Nothing marks such a face yet
- **The MCP server's folder guard ignores letter case,** as Windows does (`folders.rs`). In a folder that was switched to tell upper from lower case (`fsutil file setCaseSensitiveInfo`, rare), a neighbor whose name differs only in that can be read too. Accepted (O)
- **One of the kernel's 42 DLLs links to Windows' socket library:** `TKernel`, which can ask for the computer's name. Nothing opens a connection, which is tested
- **Screen readers get nothing from the app**
- **Two volumes are only good to about 1e-4,** and are marked "sampled": `Ventilator` and `nist_ctc_02_asme1_ap203`

## How it is measured

- **PC:** AMD Ryzen 9 7940HS (8 cores, 16 threads), Radeon 780M with driver 32.0.32031.5009, 32 GB, Windows 11 Home build 26300, mains power, "Balanced" power plan
- **Power mode:** the timings of 23 to 26 December 2026 were most likely taken in "Best power efficiency", in which this PC is slower. Windows' log (event 51, UserModePowerService) has that mode for the plugged-in PC from 2026-08-20 to 2026-12-28. The same loading command, whole program, on 28 December in "Best performance": `KR600` 1,751 ms instead of 2,563 on 25 December (32 % less), `RC_Buggy` 2,180 instead of 2,937 (26 % less). Not proven directly, because nobody has measured the same build in both modes. The comparisons with other viewers stay fair: they took turns on the same PC in the same mode
- **Release build, 10 runs, a new process for every run,** unless a table says otherwise. The file is already in Windows' file cache. Variants take turns, so that a slow moment hits all of them
- **Times are in ms,** as median / 95th percentile, unless a table says otherwise. Budgets fail the local benchmark on a miss
- **First load, a file from the cache, and a warm MCP server are separate rows,** because we keep a cache and others may not
- **Viewers:** `benchmarks/viewers.py` watches each window from the outside, until the finished picture is there. It keeps the last picture of each, because a viewer that leaves faces out has not won

Words in the tables:

- **Parse**: OCCT reads the text. **Build**: it makes the shapes. **All bodies**: every body can be shown, coarse where that is quicker. **Everything**: fine meshes and exact tables too. **Whole program**: from start to exit
- **Noisy**: other programs used more than 3 processor cores on average. Very small models are nearly always marked, because starting a process is most of what they do

# All timings

Newest first. The full tables of the first steps are in git: `git show v0.1.0:docs/BENCHMARKS.md`.

## 0.1.2 against 0.1.1 (2026-12-29)

`2348253` before its release, against the published 0.1.1. The two took turns, with nothing beside them. The screen was locked and off, in which this PC is slower than otherwise, so only the differences count and not the times. Whole program of the CLI, median, 100 timings with 12 files, of which 5 are more than 10 % slower:

| | 0.1.1 | 0.1.2 | |
|---|---|---|---|
| `diff` of `RC_Buggy` with itself | 80 ms | 111 ms | +38 % |
| `diff` of `KR600` with itself | 60 ms | 82 ms | +36 % |
| `diff` of the 1,000 bodies with themselves | 72 ms | 92 ms | +27 % |
| `section` through the 10,000 screws | 210 ms | 242 ms | +15 % |
| `diff` of `11752` with itself | 55 ms | 62 ms | +14 % |
| `measure`, two bodies of `as1` | 83 ms | 62 ms | −26 % |
| `measure`, two bodies of `KR600` | 536 ms | 163 ms | −70 % |

- **`diff` is slower because it compares more,** so that two exports of the same part show no difference. Saying which holes and faces moved came after these timings and takes up to 4 % more, for five pairs of files with 5 runs each
- **Opening a file for the first time,** with all volumes: −6 to +8 %, the most for `RC_Buggy` (5.4 to 5.9 s). The kernel alone (`just bench`) is within 3 % for the real files, and so is the finished picture in the window for five files
- **`inspect`, `find`, pictures and all other cuts and distances:** −7 to +8 %
- **STL files** are on screen as soon as before: `3dbenchy` after 114 ms in both, `nasa_moon_tycho` after 158 and 160 ms
- **Drawing** is as fast: turning, zooming, the mouse, and a section that is turned or moved, for `RC_Buggy`, 10,000 screws, 1,000 bodies and `nasa_moon_tycho`. The middle frame takes at most 14.4 and 14.2 ms

## How large the cache gets (2026-12-25)

`benchmarks/cache_size.py`, with an empty cache of its own. Each file is opened with `inspect`, which also keeps the volumes, so this is the most that a file leaves behind.

| | |
|---|---|
| The 39 real STEP files, 86 MB, opened one after another | 70 MB. Half of the files add less than 0.7 MB. The largest add 23.7 MB (`RC_Buggy`) and 13.7 MB (`KR600`) |
| What that is | 38.6 MB to show the models, 31.4 MB exact shapes to measure them, 0.1 MB volumes |
| All opened again | nothing is added |
| A file that was saved again | counts as a new one, and adds as much again |
| The limit of 2 GB | about 1,200 files like these. After that the models that nobody has opened for longest are deleted: 2,148 MB with 2,165 files became 2,128 MB |
| `11752` saved again, median of 5: cache with 89 MB, and full | 2,241 and 2,237 ms. Opened after that: 63 and 47 ms. A full cache is not slower |

**The programs themselves** take 8 MB for the app, 6 MB for `skimview`, 2 MB for the thumbnails, 1 MB for the updater and 43 MB for the kernel (0.1.1).

## Tabs (2026-12-24)

| | |
|---|---|
| To the next tab, until its picture is there, 2560 x 1500 | 18 ms between a large assembly and a single part, 20 ms between an STL with 0.95 million triangles and a medium one. The slowest of 40 took 21 and 27 ms |
| Nine files handed to the open window, each by a start of its own as Explorer does it | 0.10 to 0.17 s for all nine |
| Memory with one file, and with ten tabs | 100 to 103 MB, and 152 to 257 MB in ten runs |
| Start with a large assembly that was opened before | 163 ms, slowest 171 ms, as before the tabs |

## Drawing (2026-12-24)

`RC_Buggy`, `3dbenchy.stl` (0.2 million triangles) and `nasa_moon_tycho.stl` (0.95 million) in the real window, 2560 x 1600 at 165 Hz. 10 seconds of turning each. "With a section" includes the ghost.

| | Frames a second, limit 240 | Graphics card busy, limit 60 | Memory of the app |
|---|---|---|---|
| Medium STL | 165 | 9 % | 182 MB |
| with a section | 165 | 12 % | 194 MB |
| with a section, zooming in and out | 153 | 21 % | 195 MB |
| Complex STL | 123 | 18 % | 350 MB |
| with a section | 84 | 26 % | 359 MB |
| with a section, zooming in and out | 106 | 29 % | 363 MB |
| Large assembly | 165 | 15 % | 177 MB |
| with a section | 164 | 18 % | 202 MB |
| with a section, zooming in and out | 83 | 26 % | 193 MB |

With the usual limit of 60, all nine hold 60, and the longest gap between two frames is 18.4 ms instead of 16.7. The processor is 7 to 18 % of one core busy, about 1 % of all 16.

**One frame**, everything together in ms, 2560 x 1500 (`frames` in `ui.rs`), before the ideas below and with them:

| | Large assembly | Medium STL | Complex STL |
|---|---|---|---|
| Turning | 6.1 / 6.1 | 4.1 / 3.6 | 8.3 / 7.0 |
| Turning with a section | 12.8 / 8.8 | 9.2 / 6.3 | 14.0 / 13.3 |
| Moving the section | 11.3 / 7.1 | | |

- **Won:** sorting an STL's triangles by place and sharing corners, after the first picture (in a bad file, 1,000 triangles in a row were spread over 70 % of the model). Drawing it in blocks of 4,096, the nearest first. Reading the depth back from the graphics card to find the point to turn around. Mixing the ghost into the picture without sorting. Drawing the lines of a cut on the graphics card
- **Lost:** leaving out triangles that face away (0.5 ms, and wrong where a mesh is inside out), and a simpler shader for small triangles (nothing)

**What lights up under the mouse:** one move costs 1.2 to 3.5 ms (median, 1900 x 1100), 6 ms for `plate_5000_holes`, and 47 ms for measuring on 950,000 triangles.

**Dragging a section**, 180 pictures of 1920 x 1200, median / 95 %, without the exact lines:

| Model | Bodies cut, at most | No section | Section | With the ghost | All exact lines |
|---|---|---|---|---|---|
| KR600_R2830-4.stp | 24 | 2.4 / 3.0 | 3.3 / 4.2 | 3.8 / 5.1 | 546 |
| RC_Buggy_2_front_suspension.stp | 72 | 3.3 / 5.1 | 4.2 / 5.7 | 5.2 / 6.1 | 806 |
| bodies_1000_unique.step | 1,000 | 2.7 / 3.3 | 3.3 / 5.5 | 3.5 / 6.5 | 2,346 |
| screws_10000.step | 10,000 | 10.2 / 12.3 | 9.4 / 20.1 | 11.2 / 25.7 | 424 |

- Points closer than 2 pixels are left out of the lines: 640,000 became 80,000 for the screws. With 10,000 cut bodies, moving the camera still takes 23 ms more. Accepted
- **The faces of a cut** cost the kernel 3 % more than its lines alone. Three bodies of `RC_Buggy` take 23, 17 and 3 s. The picture does not wait for it, but its lines and faces can only be clicked afterwards

## Explorer thumbnails (2026-12-24)

One picture of 256 pixels, load and draw, ms, median of 5 runs, slowest in brackets. The kernel runs at low priority and with 1 GB, with `--preview --coarse 0.01`, until every visible body has a version with all of its faces.

| Model | |
|---|---|
| block | 70 (91) |
| as1-oc-214 | 136 (145) |
| Ventilator | 454 (469) |
| 11752 | 633 (639) |
| screws_10000 | 881 (905) |
| KR600_R2830-4 | 1931 (1969) |
| bodies_1000_unique | 2218 (2292) |
| RC_Buggy_2_front_suspension | 2353 (2402) |
| 3dbenchy (STL) | 48 (75) |
| nasa_vesta (STL, 807,000 triangles) | 160 (194) |

- **Without the graphics card:** 10 to 42 ms instead of 73 to 91 for most models. With 950,000 triangles the card is a little faster, 124 to 142 ms instead of 158
- **A folder with 58 STEP files** (131 MB), asked from Windows one after the other as Explorer does: 28.0 s the first time, 0.5 s again. Windows keeps the pictures, for each size on its own
- **Lost:** the very first version of each body, before the repair (0.8 s instead of 1.6 s for `KR600`, but 1,952 of 4,123 faces are missing). Always 256 pixels, so that Windows can make the small ones itself: it asks again for the larger size anyway

## Analysis in the CLI and MCP (2026-12-24)

Whole program of the CLI from start to exit, model and volumes already in the cache, ms, median of 5 runs in turns. Over MCP the start of the program and the loading fall away, which is 15 to 60 ms of each.

| | KR600 | RC_Buggy | 11752 | Ventilator | as1 | 10,000 screws | 1,000 different bodies |
|---|---|---|---|---|---|---|---|
| `inspect` | 39 | 54 | 34 | 23 | 17 | 29 | 66 |
| `find`, all holes by name | 38 | 52 | 34 | 23 | 16 | 27 | 67 |
| `measure`, one face with thickness | 34 | 40 | 61 | 52 | 16 | 26 | 53 |
| `check`, volume of a body | 28 | 34 | 19 | 18 | 16 | 27 | 55 |
| `diff` with itself | 62 | 98 | 54 | 31 | 19 | 54 | 119 |
| `section` across z | 507 | **1699** | 238 | 397 | 16 | 257 | **2932** |

- **`section` is the slow one,** because the kernel starts, reads the exact shapes and works out the outline of every round body. If only flat walls are cut, as in `as1`, the triangles give the exact answer
- **The first `inspect` of a new file** also loads it and works out all volumes: 7.4 s for `KR600`, about 4 s of it for the volumes, 6.4 s for `RC_Buggy`, 4.6 s for the 1,000 bodies, 1.5 s for `Ventilator`
- **Length of the answers:** `inspect` has 0.6 to 1.8 KB for every file, also for 10,000 bodies. The target is 2 KB

**Names for holes, fillets, chamfers and pockets** take 1 to 23 ms of that. Every kind was looked at in pictures. "Unknown" are nearly all the outsides of pins, shafts and bosses.

| Model | Through holes | Blind holes | Pockets | Fillets | Chamfers | Unknown |
|---|---|---|---|---|---|---|
| KR600_R2830-4.stp | 83 | 62 | 8 | 543 | 6 | 853 |
| RC_Buggy_2_front_suspension.stp | 218 | 78 | 53 | 2,564 | 350 | 2,732 |
| 11752.stp | 91 | 2 | | 104 | 12 | 326 |
| as1-oc-214.stp | 22 | | | | | 13 |
| nist_ctc_02_asme1_rc.stp | 10 | 74 | 3 | 128 | | 35 |
| nist_ftc_10_asme1_rb.stp | 22 | 8 | 1 | 104 | | 7 |

The same part exported as AP203 and by its own program gives the same counts, for all five NIST parts that we have in both.

## Volume, area and center of mass (2026-12-24)

The kernel command `mass` works out everything twice, with a precision of 1e-6 and of 1e-9, once for each unique body on 16 threads.

| Model | Unique bodies | ms | Largest difference between the two |
|---|---|---|---|
| KR600_R2830-4.stp | 60 | 3955 | 3.1e-6 |
| RC_Buggy_2_front_suspension.stp | 91 | 2992 | 3.2e-6 |
| bodies_1000_unique.step | 1000 | 667 | |
| 11752.stp | 1 | 582 | 1.9e-7 |
| Ventilator.stp | 1 | 515 | 3.7e-5 |
| as1-oc-214.stp | 5 | 64 | 4.7e-9 |
| The NIST files | | 37 to 647 | 5.6e-5 in `nist_ctc_02_asme1_ap203` |

- **Against known sizes:** the generated models are right to 6e-13, `spline_cylinder` to 1.4e-7, and the rod, the nut and the bolt of `as1`, worked out by hand, to every digit
- **Against a precision of 1e-11**, on 8 files: where the two agree to 1e-5, the careful one is right to 2e-7. `nist_ctc_02_asme1_ap203` does not agree, and is off by 7.1e-5
- **Awkward shapes with known sizes** (kernel test): a cylinder with a slanted end is off by 2.0e-6 in volume and 2.3e-6 in area, so "exact" promises 1e-5. For a block with a zigzag side OCCT gets 4,841 and, with more care, 5,061 mm³ instead of 5,100
- **Areas of single faces** use OCCT's quick way. Compared on 11,190 faces with the careful one at 1e-9: right to 0.002 % for outlines of lines and circles, else up to 2.6 % off. If the two disagree, or on a free-form surface, the face is worked out at 1e-3 and marked "sampled". The head of a bolt was still 1.3 % off, and `check` allows for 3 %. At 1e-4 `KR600` would take 0.7 s longer
- **Areas of extruded and turned faces** are an integral along the outline (`swept_area` in `send.cpp`). Against a table of 100,000 steps, all 64 extruded faces of `KR600` and `Ventilator` are right to 3e-6, and all 11 turned ones to 2e-6. Where the outline has a gap of more than 5e-6 of the area, one face of `KR600`, it is marked "sampled"

## Loading STEP files (2026-12-24)

`just bench`, first load, ms, median / slowest of 8 runs, the last two median / 95 % of 10. "First body" is the quick version from before the repair, "all bodies" the repaired one.

| Model | First body | All bodies | Everything | Failed faces | Peak MB |
|---|---|---|---|---|---|
| KR600_R2830-4.stp | 738 / 835 | 1563 / 1631 | 3073 / 3158 | 8 of 4123 | 232 |
| RC_Buggy_2_front_suspension.stp | 927 / 956 | 1922 / 2022 | 3699 / 3783 | 0 of 5744 | 263 |
| bodies_1000_unique.step | 1770 / 1856 | 2315 / 2420 | 2568 / 2707 | 0 of 7000 | 230 |
| 11752.stp | 666 / 768 | 666 / 768 | 1153 / 1375 | 0 of 1018 | 198 |
| as1-oc-214.stp | 132 / 145 | 162 / 178 | 217 / 238 | 0 of 53 | 126 |

**A file from the cache:** about 140 ms of a CLI render are the graphics driver starting.

What won, with the result the same to the byte for 53 files (`benchmarks/same.py`):

| Idea | First body | Everything | Costs |
|---|---|---|---|
| Light repair instead of full | | `RC_Buggy` 6214 to 4155, and 0 faces lost instead of 2 | |
| mimalloc 3.7.3 in the kernel | `KR600` 1074 to 780, `RC_Buggy` 1351 to 948 | 3606 to 3187, 5146 to 4511 | 14 to 59 MB |
| A thread for each logical processor, not for each core | the same | `RC_Buggy` 4441 to 3699, the 1,000 bodies 2826 to 2568 | up to 65 MB |
| Bodies that the file hides come last | the same | all visible ones of a copy of `RC_Buggy` with 30 hidden ones: 4246 to 3313 | who shows a hidden one meanwhile waits |
| Reading the assembly structure ourselves | | `screws_10000` 22 s to 0.45 s | |

**OCCT from its source instead of conda-forge's package** (2026-12-25, `Everything`, median of 6 in turns): as fast, with 43 instead of 68 files and an installer of 17.5 instead of 20.3 MB. Against the package, `Ventilator` took 3 % longer, `KR600` 2 %, `11752` 1 %, and `RC_Buggy` 1 % less, `as1-oc-214` 2 %. A copy of the same program differs by up to 3 %. Without `/Ob3` it was 3 to 5 % slower.

What lost:

- **Control Flow Guard and the shadow stack (CET) in the kernel:** `Ventilator` from about 970 ms to 1040 with the first and 1203 with both, all without `/Ob3`, probably because OCCT makes very many small calls
- **The shadow stack in `skimview`:** 3.6 % longer for a picture of a STEP file from the cache (163 to 169 ms), 2.5 % for its features, 1.0 % for a cut and 0.4 % for a picture of an STL file. Two equal copies differed by at most 1.2 %
- **No repair at all:** 47 to 97 % of the faces vanish
- **Several kernel processes:** the first body comes 8 to 16 % later, because each has to read the file again. Two processes with 8 threads finish `RC_Buggy` 14 % sooner, one with 16 threads 17 %
- **meshoptimizer:** no gain on STEP files, and 20 % slower on an STL that comes in a good order (2.15 to 2.56 ms a picture), because of its step against overdraw
- **Reading without OCCT's check of every entity, whose result nobody reads:** 6 to 9 % sooner on three files, nothing on four. It takes 40 lines that go around OCCT's reader
- **Our own STEP reader on all cores:** fails on `nist_ctc_04_asme1_ap242-e1` and hangs on `nist_ftc_08_asme1_ap242-e2`
- Where the time until the first body goes (`KR600` / `RC_Buggy`): reading the text 43 / 42 %, building shapes 25 / 24 %, names, colors and structure 18 / 16 %, who refers to whom 8 / 8 %, the unread check 7 / 10 %. No single step stands out

## STL files (2026-12-24)

From launch of the app to the first picture of the model, median / slowest of 5 runs (7 for the last two), without looking for edges and holes.

| File | Triangles | First picture | Target | Memory, at most |
|---|---|---|---|---|
| prusa_motor_holder.stl | 2,802 | 155 / 159 | 150 | 91 MB |
| prusa_einsy_base_ascii.stl (text) | 9,142 | 165 / 183 | 150 | 87 MB |
| 3dbenchy.stl | 225,706 | 171 / 193 | 150 | 107 MB |
| nasa_vesta.stl | 807,327 | 210 / 215 | 300 | 356 MB |
| nasa_moon_tycho.stl | 950,000 | 219 / 223 | 300 | 418 MB |
| ten copies of it side by side | 9,500,000 | 1043 / 1071 | 2000 | 2825 MB |

- The triangles are sorted 0.14 s after the first picture for `nasa_moon_tycho`, and 2.3 s for the ten copies. Reading and preparing `nasa_moon_tycho` takes 40 ms
- The app answers within 40 ms while it loads. With the last file usually within 102 ms, once 517 ms
- **The small files miss their target because of the graphics driver.** The CLI, median / slowest of 15: 136 / 157 ms for a picture of a block, 52 / 55 ms if Windows draws it without the driver
- **Looking for edges and holes** adds 0.2 s to 950,000 triangles and 4 s to 9.5 million
- All 12 files in `benchmarks/stl` give exactly the triangles and defects in `expected.json`
