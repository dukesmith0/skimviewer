# Step 6d: tabs, sizes on the model, and more for the section

The owner's list of 2026-12-24, after trying Step 6c. The result goes into DESIGN.md, sections 5 to 7 and 13.

## Section

- [ ] **Slider for the offset**, below its number. It goes from one end of the model to the other, along the plane's direction
- [ ] **"Only the cut"**: no bodies, no edges, no ghost. Only the cut faces and their lines are left, from both sides. What is not drawn cannot be clicked either
- [ ] **"Contrast"**: all cut faces in one strong color, so that they stand out from their bodies. The owner wrote "contract"
- [ ] The three looks (ghost, only the cut, contrast) stay when the plane is moved, turned, reset or aligned

## Tabs

- [ ] Every file opens in a tab of its own, also several at once: from the Open window, by drag and drop, from the command line (`skimview open a.step b.stl`) and from Explorer
- [ ] A file that is open already is shown instead of opened twice
- [ ] `Ctrl+← →` goes to the tab beside it, and from the last to the first. This takes the place of "previous and next file in the folder"
- [ ] Drag a tab to move it. Close it with its X, the middle mouse button or `Ctrl+W`. Esc closes the tab, and with the last one the window
- [ ] Each tab keeps its camera, section, selection, hidden bodies and measurement
- [ ] **Light, however many there are.** One file is read at a time: the one on the screen, then the next ones in line. A tab in the background gives its memory on the graphics card back. Beyond 512 MB of geometry, the tabs that were not looked at for the longest time are read again when somebody comes back
- [ ] **One window.** A second start hands its files to the window that is there, through a named pipe on this computer (no network). A start without a file still opens another window, for two models side by side

## Sizes on the model

With the measuring tool, for one item. The table in the corner stays.

- [ ] Edge: the edge in bold with its length. Arc: also a line to its center with the radius
- [ ] Rectangular flat face: width and height, each beside one of its sides. Holes in it do not matter
- [ ] Round flat face, whole circle, cylinder, sphere: the diameter, across. If it is only a part of a circle, the radius
- [ ] The numbers are those of the table: exact ones from the file, others with "about"

Core (`measure.rs`) says where a size is, the app draws it.

## Checks

Test first. Then clippy, all tests, a copy for the owner with steps, and the timings: changing tabs (cached STEP file and a large STL), memory with ten tabs, start time.
