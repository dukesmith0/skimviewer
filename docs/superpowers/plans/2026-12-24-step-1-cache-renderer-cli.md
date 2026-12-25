# Step 1: Cache, Renderer, CLI `render` and `info`

> **For agentic workers:** execute with superpowers:executing-plans. The owner asked for no approval stops.

**Goal:** `skimview render part.step -o out.png` and `skimview info part.step`, with a cached render under 300 ms.

**Architecture:** The kernel streams binary messages over its stdout pipe. Rust validates them, builds one flat model, writes it to the cache and draws it with Direct3D 11. A cached file never starts the kernel.

**Tech Stack:** Rust 1.100, `windows` (D3D11, job objects), `glam` (f64 math), `bytemuck` (typed views of the cache), `memmap2`, `blake3` (cache key), `png`, `clap`, `serde_json`.

**Spec:** `DESIGN.md` sections 2, 3, 4, 8, 12.

## Global Constraints

- Every size, offset and index from the kernel or the cache is validated before use
- The kernel runs in a job object with a memory limit and dies with its parent
- Everything in mm at 64-bit; 32-bit only for vertices relative to each body's origin
- Repeats are drawn as instances. IDs: `b3` is the third placed body, `b3.f17` its 17th face, both from 1, numbered after repair
- Failed faces are always reported. Nothing is dropped silently
- Fast tests: 5 s total, 200 ms each, no kernel except one smoke test
- No networking crates (`cargo deny`), and everything builds with `--offline`

## Review Focus

- Cache file truncated or edited by hand: deleted and rebuilt, never a crash
- Two `skimview` processes opening the same new file at once: both succeed
- Kernel killed or crashing part way: a readable error and exit code, no partial cache file
- Output path in a missing folder, or not writable: says so, non-zero exit
- Mirrored or very thin parts, and a model 1 km from the origin: still drawn correctly and framed

## Files

| File | Responsibility |
|---|---|
| `crates/core/src/lib.rs` | Product name constants, module list |
| `crates/core/src/model.rs` | Flat model arrays, record types, validation, IDs |
| `crates/core/src/cache.rs` | Key, location, map, write then rename, 2 GB limit |
| `crates/core/src/kernel.rs` | Start the kernel in a job, read messages, build a `Model` |
| `crates/core/src/render.rs`, `shaders.hlsl`, `build.rs` | D3D11 device, scene upload, draw, read back. Shaders compiled at build time |
| `crates/core/src/camera.rs` | Named views, azimuth/elevation, fit |
| `crates/cli/src/main.rs` | Commands, `--json`, exit codes |
| `kernel/src/send.{h,cpp}` | Messages: structure, body, done |

## Interfaces

- Kernel: `skimview-kernel load FILE [--preview] [--brep OUT]` writes `u32 kind, u32 bytes, payload` records to stdout. Kinds: 1 structure (JSON), 2 body, 3 done (JSON). Errors go to stderr with exit code 2
- `Model::open(path, &mut dyn FnMut(Progress)) -> Result<Model, Error>` is the one way in: cache hit or kernel
- `Renderer::new(warp: bool)`, `Renderer::upload(&Model) -> Scene`, `Renderer::draw(&Scene, &View) -> Image { width, height, rgba, ids }`
- `Camera::named(View, &Bounds)`, `Camera::angles(az, el, &Bounds)`

### Task 1: Kernel `load`, model and validation

- [ ] Failing tests in `model.rs`: a hand-built body payload round-trips; each of truncated, index out of range, NaN vertex, face range past the end and count overflow is rejected
- [ ] Kernel sends structure, bodies with face and edge tables, done. Failed faces listed by body and face
- [ ] Smoke test: `nested_assembly_colors.step` gives 6 bodies, 2 unique, the expected tree, names and colors, and known areas to 1e-6. Commit

### Task 2: Cache

- [ ] Failing tests: write then map gives equal arrays; any flipped byte in the header or tables, or any truncation, is an error and never a panic; the key changes with contents, format version, kernel version and mesh settings; oldest removed first past the limit
- [ ] Implement. `just fixtures` saves caches of the small models for the fast tests. Commit

### Task 3: Renderer

- [ ] Failing visual tests: image not blank; silhouette of `block` matches its projected size within 1 px; both colors present in `nested_assembly_colors`; the instanced count matches; WARP and hardware agree
- [ ] Implement solid and transparent styles, edges, face colors, hide, isolate, highlight. Look at every image, then save references. Commit

### Task 4: CLI

- [ ] Failing tests: `info --json` against `expected.json`; exit codes; `render` options; unknown ID lists the valid range
- [ ] Implement `render`, `info`. Cached render under 300 ms as a benchmark budget. Commit

### Task 5: Close out

- [ ] Kernel kill, crash, memory-limit and socket tests; `cargo deny`; full tests; reviews; `docs/BENCHMARKS.md`, `docs/HANDOFF.md`; merge and push
