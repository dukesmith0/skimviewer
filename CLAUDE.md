# SkimViewer

Fast STEP/STL viewer for Windows: app, CLI (`skimview`) and MCP server on one engine.
`DESIGN.md` is the approved spec. `docs/STATUS.md` says where the work is.

## Commands

| Command | Does |
|---|---|
| `just setup` | One-time: conda env with OCCT 8.0.2 + cmake/ninja (needs network) |
| `just kernel` | Build the C++ kernel into `target/kernel` |
| `just build` | Release build of everything |
| `just test` | Fast tier, under 5 s. Run on every change |
| `just test-visual` | Render tests, under 20 s. Run after rendering or UI changes, then look at the images |
| `just bench` | Heavy tier. Background only, never wait on it. Results: `benchmarks/results/latest.json` |

Cargo is at `~/.cargo/bin`. After the first fetch, everything must build and test with `--offline`.

## Rules (DESIGN.md section 13)

- Never commit `benchmarks/speed`, `benchmarks/correctness`, `benchmarks/robustness` (the NIST files),
  `benchmarks/results`, or any other CAD file the owner supplies
- Keep C++ to the kernel program only, and small
- Minimalism applies to code, not to requirements. The kernel process split, input validation,
  failed-face reporting and tests are required, not over-engineering
- Measure before optimising, and record results in `docs/perf.md`
- After any visual change, render an image and look at it
- Add no dependency without a one-line reason in the commit message
- If a target cannot be met, say so with numbers. Do not lower it quietly
- Never loosen a test, budget or reference image to get a pass. Faster with missing faces is a failure
- No network connections of any kind in shipped code, not even localhost. MCP is stdio only

## OCCT trap

`SetShapeProcessFlags()` is silently ignored before `ReadFile()`. Call it after `ReadFile()` and before
`Transfer()`, and confirm the failed-face count and the timing both moved.
