# Future idea: choose the accent color

Asked for by the owner on 2026-12-24, for after Step 7 and the comparison with other programs. Nothing is built.

**Goal:** the turquoise of selections, active buttons, measurements, the section plane and the keyboard focus can be any color.

- **Where:** Preferences, in the row of System, Light and Dark: a button that shows the color. It opens a color picker, a field for hex (`#3CC8C4`) and three for red, green and blue. All three always show the same color. "Default" brings the turquoise back
- **At once:** the app changes while the color is picked. It is saved with the other preferences
- **It has to be readable.** Text needs a contrast of 4.5:1 and lines need 3:1, in both themes. No single color does that on black and on white, which is why there are two turquoises today. So the picked color is used as it is where it can be read, and otherwise made only as much lighter or darker as it takes. The picker says so: "A little lighter in the dark theme"
- **Gray, or the color of the part:** a highlight could be mistaken for the part itself. The picker warns and does not forbid it
- **Not changed by it:** pictures of the CLI and MCP and the thumbnails, which ignore the app's theme, and the orange of "Contrast"

## Tasks

1. `theme.rs`, tests first: from one color to the accent of each theme. The test "everything can be read" goes through many colors instead of two
2. The two themes are fixed in the program today. They have to come from the settings instead
3. The row in Preferences. egui has a color picker, but no field for hex
4. The owner judges it with a few colors, in both themes
