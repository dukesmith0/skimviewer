# Step 6d: tabs, sizes on the model, and more for the section

The owner's list of 2026-12-24, after trying Step 6c. The result goes into DESIGN.md, sections 5 to 7 and 13.

## Section

- [x] **Slider for the offset**, below its number. It goes from one end of the model to the other, along the plane's direction
- [x] **"Only the cut"**: no bodies, no edges, no ghost. Only the cut faces and their lines are left, from both sides. What is not drawn cannot be clicked either
- [x] **"Contrast"**: all cut faces in one strong color, so that they stand out from their bodies. The owner wrote "contract"
- [x] The three looks (ghost, only the cut, contrast) stay when the plane is moved, turned, reset or aligned

## Tabs

- [x] Every file opens in a tab of its own, also several at once: from the Open window, by drag and drop, from the command line (`skimview open a.step b.stl`) and from Explorer
- [x] A file that is open already is shown instead of opened twice
- [x] `Ctrl+← →` goes to the tab beside it, and from the last to the first. This takes the place of "previous and next file in the folder"
- [x] Drag a tab to move it. Close it with its X, the middle mouse button or `Ctrl+W`. Esc closes the tab, and with the last one the window
- [x] Each tab keeps its camera, section, selection, hidden bodies and measurement
- [x] **Light, however many there are.** One file is read at a time: the one on the screen, then the next ones in line. A tab in the background gives its memory on the graphics card back. Beyond 512 MB of geometry, the tabs that were not looked at for the longest time are read again when somebody comes back
- [x] **One window.** A second start hands its files to the window that is there, through a named pipe on this computer (no network). A start without a file still opens another window, for two models side by side

## Sizes on the model

With the measuring tool, for one item. The table in the corner stays.

- [x] Edge: the edge in bold with its length. Arc: also a line to its center with the radius
- [x] Rectangular flat face: width and height, each beside one of its sides. Holes in it do not matter
- [x] Round flat face, whole circle, cylinder, sphere: the diameter, across. If it is only a part of a circle, the radius
- [x] The numbers are those of the table: exact ones from the file, others with "about"

Core (`measure.rs`) says where a size is, the app draws it.

## Checks

Test first. Then clippy, all tests, a copy for the owner with steps, and the timings: changing tabs (cached STEP file and a large STL), memory with ten tabs, start time.

## Added by the owner on the way

- [x] The frame rate at the top left is off, and a preference turns it on
- [x] Shift + click takes a point, as before. No switch between edges and points
- [x] A preference changes between tabs and library mode, which is how it was before: one file, and `Ctrl+← →` go through its folder. It asks before it closes tabs
- [x] Long names of bodies and long metadata scroll sideways, each in its own place
- [x] A double-click on a body in the sidebar zooms in on it
- [x] The metadata says which STEP version a file is: AP203, AP214, AP242. Also in the reply of `inspect`
- [x] The metadata shows security classification, approval, revision, design date and accuracy, if the file states them. `inspect --expand metadata` gives an assistant everything the file says in words
- [x] The lines of a size stay where they were placed on the model, also when the camera moves
