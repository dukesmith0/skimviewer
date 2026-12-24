# Step 5: Section view

**Goal:** cut the model with any plane in the app, the CLI and over MCP, with filled and hatched cuts that can be measured.

**Architecture:** the shader clips, the stencil buffer finds what is inside a body, and one rectangle per cut body is filled there. The exact outline of the cut comes from a new kernel command after dragging stops, in the same record as a body, so everything that measures edges also works on it.

**Spec:** DESIGN.md section 7, `--section` in section 8, Step 5 in section 11.

## Global constraints

- The plane is a normal and an offset, never a choice of X, Y or Z
- Fill per body, in that body's color, with hatching. A body that is not closed stays open
- The hidden half is a faint ghost, which can be turned off
- Pictures without a section stay the same to the byte. No reference picture changes
- No new dependency. C++ only in the kernel, and small

## Decisions

- **The side that the normal points to is cut away.** `--section 0,0,1,10` removes everything above z = 10
- **Inside is found by parity.** The line of sight from a point of the plane into the kept half crosses the surface of a body an odd number of times if the point is inside. So every surface of the body flips one bit of the stencil buffer (`INVERT`), without a depth test, and the rectangle is filled where the bit is set, which also clears it
- **Bodies whose cuts cannot overlap share a stencil pass.** One pass per body would mean 20,000 draw calls for `screws_10000`. The box of each body gives a rectangle on the plane. Each cell of a 128 x 128 grid on the plane holds one bit for each of 64 groups, and a body goes into the first group that is free in all its cells. Inside a group at most one body can contain a point of the plane
- **Closed** means: every side of a triangle, taken by the positions of its ends, occurs an even number of times in the body. That is exactly what parity needs. The exclusive or of a hash of every side is zero then, so it takes one pass and no memory. It is worked out the first time a body is cut
- Surfaces and edges are clipped with `SV_ClipDistance`. The stencil pass discards per sample instead, because clipping can move the shared side of two triangles by a hair, and then single points are counted wrongly
- The plane is moved into the kept half by a millionth of the model's size. A face that lies exactly in the plane is then cut away and filled, and never flickers
- Hatching is drawn in pixels, so it stays as dense when zooming. Its direction changes from body to body
- The stencil needs another depth format. It is only used while there is a section
- A click on a cut selects its body
- Caps write depth and IDs, so hidden edges stay hidden and labels do not name what the cut covers

## Interfaces

As built. The plan had these partly in other files and under other names.

```rust
// section.rs. View.section: Option<Section>
pub struct Section { normal: DVec3 /* length 1, read with normal() */, pub offset: f64, pub ghost: bool }
impl Section { new, at, with_ghost, normal, above, kept, nearest, turned, flipped, seen_from, axes }
pub fn closed(g: &Geometry) -> bool
pub fn groups(rectangles: &[[DVec2; 2]]) -> Vec<usize>      // which cuts can share a stencil pass

// render.rs
pub const CAP: u32 = u32::MAX - 1;                          // the face number of a cut in `Ids`
Scene.outline: BTreeMap<u32, (Section, Geometry)>           // for each cut body, in its own coordinates

// load.rs. Each plane is in the coordinates of its body. Lines arrive one by one, and `take` can stop it
pub fn outlines(kernel, exact, cuts: &[(usize, Section)], take: &mut dyn FnMut(Option<(usize, Geometry)>) -> bool) -> Result<(), String>

// measure.rs. Id::Cut(body, edge) is written b3.c5: a line of the cut
pub fn along(model, scene, id, toward_viewer: DVec3) -> Result<Section, String>
```

Kernel: `skimview-kernel section EXACT BODY:NX,NY,NZ,OFFSET...` sends one body record per item, with edges and no faces.

## Tasks

1. **Clip and fill.** Tests: `nested_boxes` cut through its center gives 1100, 700 and 400 mm² of the three colors, counted in pixels at a known scale; an open shell stays open; a plane beside the model changes nothing; copies that are turned or mirrored; two bodies that overlap. Reference pictures: solid, transparent, ghost, hatching
2. **CLI and MCP.** `--section`, and `section` in `render`. Bad input: a zero normal, not a number, three numbers
3. **App.** Button `Section`, a panel with offset, two angles, X, Y, Z, Flip, Reset and Ghost; an arrow to drag along the normal; two rings to turn; a click on a flat face or a cylinder aligns
4. **Exact outline.** Kernel command, drawn as lines, measurable. Test: the outlines of `nested_boxes` have the known lengths, and a cut cylinder gives a circle with its radius

## Review focus

- The plane lies exactly on a face
- The camera looks along the plane, so that the cut is a line
- Sections while the file is still loading, and after another file was opened
- Far from the origin, and 0.1 mm parts
- 10,000 bodies cut at once: time per picture
