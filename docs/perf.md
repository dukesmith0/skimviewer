# Measured performance

Newest first. Times are in ms, as median / 95th percentile. A faster run that loses faces counts as a failure, so failed faces are always shown.

- PC: AMD Ryzen 9 7940HS (8 cores, 16 threads), Radeon 780M with driver 32.0.32031.5009, 32 GB, Windows 11 Home build 26300, mains power, "Balanced" power plan
- Release build, 10 runs, a new process for every run, file already in Windows' file cache. The variants take turns, so that a slow moment hits all of them
- **Parse**: OCCT reads the text. **Build**: it makes the shapes. **All bodies**: every body can be shown, coarse where that is quicker. **Everything**: fine meshes and exact tables too. **Whole program**: from start to exit
- **Noisy**: other programs used more than 3 processor cores on average. Such a line cannot settle a question about speed. Very small models are nearly always marked, because starting a process is most of what they do

To repeat: `just bench --sets speed,generated --variant "..."`, then `python benchmarks/bench.py show FILE`.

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
