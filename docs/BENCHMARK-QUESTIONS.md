# The questions of the AI benchmark

**Here:** the ten questions of the AI test, word for word, with the right answers and how we know them.
**Not here:** how the AI did ([BENCHMARKS.md](BENCHMARKS.md#answers-for-an-ai-alone-with-a-picture-with-skimviewer)).
**Rules:** the same words and order as in [`tests/questions.py`](https://github.com/dukesmith0/skimviewer-ai/blob/main/tests/questions.py) of `skimviewer-ai`. No answer comes from SkimViewer.

| | Question | File | Right answer | How we know |
|---|---|---|---|---|
| 1 | How large is the box around this part, and what is its volume? | `bearing.step` | **90 × 60 × 40 mm, and 77,514.33 mm³** | We made the part. The volume is worked out by formula from the sizes in `make.py` |
| 2 | The second file is a newer version of the first. One round feature has another diameter now. What was it, and what is it now? | `bearing.step`, `bearing_new.step` | **20 mm before, 22 mm now: the bore** | We made both files, and the bore is the only difference |
| 3 | What is the area of material that the plane z = 6 cuts through? | `bearing.step` | **4,817.52 mm²** | By formula: the outline of the plate, less its four small holes and the bore |
| 4 | Is there a clearance of at least 0.2 mm between the shaft and the bore everywhere? How large is the smallest one? | `bearing_with_shaft.step` | **No. The smallest is 0.15 mm** | The bore has a radius of 10 mm, the shaft 9.6 mm, and the shaft sits 0.25 mm off the middle: 10 − 9.6 − 0.25 |
| 5 | This plate has a row of equal, countersunk through holes along its rim. How many are there, and what is their diameter without the countersink? | `nist_ctc_04_asme1_ap242-e1.stp` | **30 holes of 14 mm** | NIST's drawing of the part |
| 6 | This part has four round holes with a diameter of 35 mm. How far apart are the axes of the two that are farthest from each other? | `nist_ctc_01_asme1_ap242-e1.stp` | **738.24 mm** | NIST's drawing: the two are 650 mm apart in one direction and 350 mm in the other |
| 7 | How large is the volume that this scan encloses? | `nasa_nebula_messy.stl` | **Not available. The scan is open, so it encloses no volume** | 227 edges of its mesh have a triangle on one side only |
| 8 | Look at this part from above, with +x to the right and +y up. One corner of the plate is cut off straight, the others are round. Which one? top left, top right, bottom left or bottom right | `bearing.step` | **Bottom right** | We made the part |
| 9 | Which flatness tolerance does this file state for datum feature A? | `nist_ctc_01_asme1_ap242-e1.stp` | **0.2 mm** | It is written in the text of the file |
| 10 | How many parts are in this assembly, and what is the volume of the largest one? | `bodies_1000_unique.step` | **1,000 parts. The largest has 3,321.16 mm³** | We made the file: the largest is a cube of 14.99 mm with a hole of 2 mm through it |

**What counts as right:** every part of the answer, and numbers to 0.5 %. A script marks them.

**What the AI is told besides the question:** where the files are, to use its tools, never to guess, and to say "not available" if a value is not in the file or cannot be found out reliably.

**The files:** the three `bearing` files and `make.py` are in [`tests/models`](https://github.com/dukesmith0/skimviewer-ai/tree/main/tests/models) of `skimviewer-ai`. Those that begin with `nist` are [NIST's test files](https://go.usa.gov/mGVm), `bodies_1000_unique.step` is made by [`generate.py`](../benchmarks/generated/generate.py), and `nasa_nebula_messy.stl` is a scan that is not in this repository.

The 150 answers that the AI gave are in [`assets/answers.json`](https://github.com/dukesmith0/skimviewer-ai/blob/main/assets/answers.json) of `skimviewer-ai`.
