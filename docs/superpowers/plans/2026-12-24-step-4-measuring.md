# Step 4: Measuring

**Goal:** measure one or two items exactly in the app, the CLI and over MCP, and list faces by type and radius.

**Architecture:** `crates/core/src/measure.rs` answers everything that follows from the tables (radius, axis, angle, axis and plane distances, distances between points and straight edges). The smallest distance between anything else needs the trimmed shapes, so a new kernel command `measure` works it out with OCCT on the exact geometry that is already saved beside the cache.

**Spec:** DESIGN.md sections 6, 8 and 9, and Step 4 in section 11.

## Global constraints

- STEP measurements use exact geometry, never triangles. Known dimensions match to 1e-6 mm
- The smallest distance between two faces respects their boundaries
- Everything is stored in mm at 64 bits and converted only for display
- Results say `exact`, `recognized` (a spline that is really a cylinder, plane, cone or sphere) or `fitted` (from triangles)
- C++ only in the kernel, and small. No new dependency

## Decisions

- **Only one place works out trimmed distances: the kernel.** Rust versions of all pairs of plane, cylinder, cone, sphere and torus faces with boundaries would be long and would be a second answer to keep equal. Rust does points and straight edges, and the infinite-surface facts (angle, axis distance, plane distance)
- Points are written `b1.e4.start`, `.end`, `.middle` and `.center`, and `b1.f3.center`. So an AI can name every point a person can click
- Recognition happens once, while loading, so the face table already says "cylinder". Flag 8 marks it
- Clicking snaps in the order vertex, center, edge, face. Nothing lights up before the click

## Interfaces

```rust
// model.rs
pub const FACE_RECOGNIZED: u32 = 8;            // Edge.pad becomes Edge.flags with the same meaning
pub enum Item { Whole(Id), Point(Id, Spot), Free(DVec3) }     // Display and FromStr: "b1.e4.center"; Free is for a click on a face or edge
pub enum Spot { Start, End, Middle, Center }

// measure.rs
pub enum Basis { Exact, Recognized, Fitted }
pub enum Kind { Length, Angle, Area }
pub struct Value { pub name: &'static str, pub value: f64, pub kind: Kind, pub basis: Basis }
pub struct Measured { pub values: Vec<Value>, pub points: Vec<DVec3>, pub closest: Option<[DVec3; 2]> }
pub fn one(scene: &Scene, item: Item) -> Result<Measured, String>;
pub fn two(scene: &Scene, a: Item, b: Item) -> Result<Measured, String>;   // `closest` is None if the kernel must work it out
pub fn distance(scene: &Scene, a: Item, b: Item, exact: &Path, wanted) -> Result<(f64, [DVec3; 2]), String>;
```

Kernel: `skimview-kernel measure EXACT A B M` with `A` and `B` written `BODY`, `BODY.fN`, `BODY.eN` or `x,y,z`, and `M` the twelve numbers that place B relative to A. Prints one line of JSON: `{"distance":..,"a":[..],"b":[..]}`.

## Tasks

1. **Kernel.** Test first in `benchmarks/kernel_check.py`: block faces 10 mm apart; cylinder to plane; two skew edges; `trimmed_distance` (its two faces are far apart although their planes touch); a point to a sphere; a wrong index gives exit code 2. Then the command, with one shared function that numbers faces and edges for `pack` and `measure`
2. **Recognition.** Test: `spline_cylinder` gives kind cylinder, radius within 1e-6, flag 8. A real freeform face stays freeform. Measure the loading time of every speed file before and after
3. **Rust tables.** Tests with the fixtures: parallel, perpendicular and 45-degree planes, coaxial and parallel cylinders, circle center to circle center, moved and rotated copies, items without an axis
4. **CLI** `faces` and `measure`, with `--json`. MCP `find_faces` and `measure`
5. **App.** Tool in the bottom bar. Nothing selected: size box. One or two items: values in the sidebar, points and a line with the distance in the view. A distance from the kernel shows "Measuring…" and is dropped if the selection changes

## Review focus

- Copies of one body: two different placed copies share one shape, so B must be moved relative to A
- A face that could not be displayed, or that only has triangles, must give an answer in words and no wrong number
- Items that touch or cross: distance 0, and both points at the same place
- The cache was emptied while the file is open, so the exact geometry is gone: load again, do not fail
- 25.4 mm shown as 1 in, and angles never converted
