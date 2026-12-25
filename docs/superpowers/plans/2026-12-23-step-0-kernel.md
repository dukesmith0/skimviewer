# Step 0: Kernel and Timing Implementation Plan

> **For agentic workers:** execute with superpowers:executing-plans. The owner asked for no approval stops.

**Goal:** a C++ kernel that turns a STEP file into repaired, meshed bodies and reports timings and failed faces, used to pick the repair strategy on the owner's PC.

**Architecture:** `STEPControl_Reader` with repair off builds the shapes. Our own walk of the result finds the assembly tree, names and colors (no XCAF document: it is the suspected cost in `screws_10000`, and it opens externally referenced files, which could be `\\server` paths and so break the no-network rule). Repair and meshing then run per unique body.

**Tech Stack:** C++20, OCCT 8.0.2 (conda-forge, novtk), CMake + Ninja, MSVC 14.44.

**Spec:** `DESIGN.md` sections 3, 11, 12, 13.

## Global Constraints

- Shape process flags are set after `ReadFile()` and before `Transfer()`; confirm failed faces and timing both moved
- Light repair sets to `NotFix`: `FixSelfIntersectionMode`, `FixIntersectingEdgesMode`, `FixNonAdjacentIntersectingEdgesMode`, `FixSelfIntersectingEdgeMode`, `FixIntersectingWiresMode`
- Coarse deflection 0.5% of the model diagonal, fine 0.05%
- Keep the fastest strategy that loses no more faces than full repair
- No timing is trusted if anything was compiling or testing. Heavy runs take a lock

## Review Focus

- Empty, truncated or non-STEP input: error text and non-zero exit, never a crash
- Non-English characters and spaces in the path: loads normally
- A STEP file naming an external file: never opened; the missing part is reported
- Files with loose shells or faces and no solid: they still count as bodies
- Bodies sharing faces or edges: never repaired by two threads at once

### Task 1: Reader and `bench` command

**Files:** `kernel/CMakeLists.txt`, `kernel/src/reader.{h,cpp}`, `kernel/src/process.{h,cpp}`, `kernel/src/main.cpp`, `justfile`, `benchmarks/kernel_check.py`

**Interfaces:**
- `Model read_step(const std::filesystem::path&, Timings&)`: `bodies` (unique `TopoDS_Shape` + name + color + per-face colors), `nodes` (tree: name, parent, transform, body index or -1)
- `void repair(Body&, Repair)` with `enum class Repair { off, light, full }`; face colors follow the repaired faces
- `skimview-kernel bench FILE --repair off|light|full [--threads N] [--deflection 0.005]` prints one JSON line: `parse_ms build_ms repair_ms mesh_ms first_image_ms bodies unique_bodies faces failed_faces triangles envelope_mm`

- [ ] Failing test: `benchmarks/kernel_check.py` runs `bench` on the 12 small generated models and compares `bodies`, `unique_bodies`, `faces` and `envelope_mm` (1e-6) with `expected.json`; plus empty, truncated, non-STEP and unicode-path cases
- [ ] Implement until it passes. Commit

### Task 2: Benchmark runner

**Files:** `benchmarks/bench.py`

- [ ] `bench.py kernel --sets speed,generated,correctness --runs 10 --args ...`: takes a lock file, records busy CPU before each model and marks the result noisy if a compiler or test was running, writes median and p95 to `benchmarks/results/latest.json`, per-run timeout and job memory limit
- [ ] Commit

### Task 3: Three strategies, one worktree each

- [ ] `step0-light`: light repair, one thread
- [ ] `step0-threads`: light repair, bodies spread over threads
- [ ] `step0-procs`: light repair, bodies split across kernel processes, results returned through files
- [ ] Bench all three on an idle PC, against full repair. Merge the winner; delete the others

### Task 4: Record

- [ ] `docs/BENCHMARKS.md` table, `docs/HANDOFF.md`, code review, Ponytail review, merge, push
