# Step 6a: analysis in the CLI and over MCP

**Goal:** an AI finds out what a part is, how large it is and whether it meets a limit, with right answers in few tokens. The CLI gives the same answers.

**Architecture:** every tool is one function in `crates/cli/src/desk.rs` that takes a request and returns JSON, and `skimview-core` calculates. The CLI and the MCP server only read the request and pass the answer on. What needs exact geometry is asked from the kernel once for each unique body, and kept beside the cached model.

**Spec:** DESIGN.md sections 8, 9 and 12. `docs/ottogeo-report.md` says what to adopt. Needs Step 6.

**State on 2026-12-24, paused by the owner:** task 1 is built. Tasks 2 and 3 are built and not fully tested. Task 4 and 5 have a first draft in `features.rs` that nothing has compiled. The 20 questions have not run for any of them. `docs/HANDOFF.md` has the next actions.

## Global constraints

- Seven tools: `inspect`, `find`, `measure`, `section`, `check`, `render`, `diff`. No tool writes a file
- Each value is measured, inferred or not available. Measured ones are exact, sampled or fitted
- Never a guess: units of an STL, a material, or a hole that no rule fits
- C++ only for what OCCT alone can answer. Rules and everything that reads the cached tables are Rust
- Tests first. Fast tests on the saved models, the kernel only in `just test-safety`

## Decisions

- **One `request.rs`** with a struct for each tool, read by `clap` and by `rmcp` from the same fields, so that they cannot drift apart. A test sends the same request both ways and compares the bytes
- **Short numbers:** nine significant digits are cut to what the value is good for, so 50.0000002 becomes 50. The rounding never crosses a limit in `check`
- **File hash:** the first 12 letters of BLAKE3 of the file, already worked out for the cache. For an STL it is worked out on loading
- **Volume, area, center of mass:** a kernel command `mass EXACT` for all bodies, only when somebody asks, stored as `<key>.mass`. OCCT's own error estimate cannot be trusted (3.8e-5 off on `Ventilator` while it says 1e-7), so it is worked out with two precisions, 1e-6 and 1e-9. If they agree to 1e-5 the value is exact, otherwise it is sampled (changed from 1e-6: `spline_cylinder` differs by 2.1e-6 and is right to 1.4e-7). On a large file this takes seconds, so the first answer says that it is "being worked out" after 20 s, and what to ask next
- **Convex, concave or tangent** comes from the mesh: the vertex normals come from the exact surface. At the middle of a shared edge, compare the normal of one face with the direction into the other. Within 1° it is tangent. If start, middle and end do not agree, it is "unknown"
- **Features** are rules over faces, their edges and these three words, in Rust. Each rule is a small function that returns its faces, sizes and reason. If two rules claim a face, it is "unknown"
- **`inspect`** counts and groups, and never lists bodies unless asked with `expand`. Names are cut to 60 letters, with "…"
- **`check`** never passes if a face of the body failed to load, if the value is not measurable, or if limit and value are closer than the value's own error

## Tasks

Each one ends with its 20 questions before the next is started.

1. **Same answers:** `request.rs`, the CLI names `inspect` and `find` (the old names are gone, because nothing has been released), file hash, short numbers, `--limit` and `--from`
2. **`inspect`** under 2 KB, with `expand`. Test in memory with 10,000 bodies and names of 1,000 letters. Then volume, area, center of mass, mass from a density
3. **`render`:** any angle, zoom, fit to a face, camera settings back and forth, 512 px by default, up to 2048
4. **`find`:** neighbors with the kind of edge. Model `features` in `make_models.py`, with a through, a blind and a stepped hole, a fillet, a chamfer, a pocket, a boss, and a shape that no rule fits
5. **Features:** hole, fillet, chamfer, pocket, unknown. Background: every speed and NIST file, look at pictures of each kind, record the counts
6. **`measure`:** draft angle (smallest and largest), thickness along the normal at each sample, point inside a named body. Ideas from Ottogeo, written anew in our kernel where OCCT is needed, and credited
7. **`check`** with exit codes 0, 3 and 4
8. **`section`:** length, area and size of each cut
9. **`diff`:** before and after, for bodies, faces, sizes, volume
10. **Instructions of the server:** run `check` or `measure` on the current hash before saying that a part is right
11. **PMI**, only if the seven tools are done and good: tolerances that the file states, with a count against the entities in the file, because Ottogeo loses 10 of 33 on one NIST file

## The 20 questions

`benchmarks/questions.py` holds the questions with their answers from `expected.json`, three of them without an answer in the file. An AI gets all 20 in one session, in three ways: our server, Ottogeo, or one picture of 512 px. Recorded: right answers, tokens, seconds. That is 21 sessions on the owner's plan, with a small model, and never with a file from `benchmarks/speed`.

## Review focus

- A name in a STEP file that looks like an instruction
- Mirrored and scaled placements: volumes, axes, convex or concave
- Holes split into two half cylinders, and holes through several bodies
- A volume of a body with one failed face
