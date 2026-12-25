<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/skimviewer-icons/svg/logo-dark-background.svg">
    <img src="assets/skimviewer-icons/svg/logo-light-background.svg" alt="SkimViewer" width="420">
  </picture>
</p>

**A fast viewer for STEP and STL files on Windows, for people and for AI assistants.** One engine, three ways in: an app, a command line and an MCP server.

## What it does

- **Opens** `.step`, `.stp` and `.stl`, shows parts while the rest still loads, and opens them in a fifth of a second the next time
- **Measures** on the exact geometry: lengths, radii, areas, distances, angles. Every number says how far to trust it
- **Writes sizes on the model:** the length of an edge, both sides of a rectangular face, the diameter of a hole
- **Cuts** along any plane, with every part filled and hatched, or shows only the cut
- **Keeps many files open** in tabs, each with its own view. Or goes through a folder one file at a time: Preferences, Library
- **Says what it cannot show.** Faces that fail to convert are counted and listed, never left out quietly
- **Shows small pictures of models in Explorer,** if you switch that on
- **Exports** STL and PNG
- **Works offline.** It makes no network connection of any kind

[Benchmarks](docs/BENCHMARKS.md) has all measurements, how they were made, what SkimViewer cannot do, and how it compares with other programs.

## Install

There is no release yet. Until then, [build it yourself](#build-it-yourself). It is made for Windows 10 (22H2) and 11, 64 bit, and was tested on Windows 11.

## Mouse and keyboard

| Mouse | |
|---|---|
| `Left drag` | Rotate |
| `Middle drag, Shift + drag` | Pan |
| `Wheel` | Zoom in and out where the pointer is |
| `Click` | Select a face, an edge or a body |
| `Click again` | Select the body it belongs to |
| `Double click` | In the list of bodies: zoom in on it |
| `Ctrl + click` | Select more, or less |
| `Shift + click` | While measuring: exactly this point |
| `Right click` | Hide, isolate and fit |

| Keyboard | |
|---|---|
| `Ctrl+O` | Open one or more files, each in a tab |
| `Ctrl+← →` | Previous and next tab, or file of the folder in library mode |
| `Ctrl+W` | Close the tab |
| `F5` | Reload the file, and keep looking at the same place |
| `Ctrl+C` | Copy the value or the text that is selected |
| `Ctrl+Shift+C` | Copy the picture, at any time |
| `4` | Home view |
| `F` | Fit everything into the view |
| `Shift+← → ↑ ↓` | Turn to the next view of the cube |
| `M` | Measure |
| `Shift+T` | Solid or transparent |
| `Ctrl+Plus, Ctrl+Minus` | Larger and smaller text and buttons |
| `Ctrl+0` | Normal size of text and buttons |
| `F1` | This list |
| `Esc` | Put the tool away, or close the tab, and the window after the last one |

Preferences can let the middle button rotate instead of the left one, turn the direction of the wheel around, allow more than 60 frames a second, and show how many there are.

## Command line

```
skimview open    bracket.step plate.stl
skimview inspect bracket.step
skimview measure bracket.step b1.f3 b1.f8
skimview render  bracket.step -o bracket.png --view iso
skimview export  bracket.step -o bracket.stl
```

`skimview help` lists everything. Add `--json` for scripts.

## For AI assistants

`skimview mcp` is an [MCP](https://modelcontextprotocol.io) server over standard input and output. It reads only from the folders you allow and writes nothing. [skimviewer-ai](https://github.com/dukesmith0/skimviewer-ai) connects it to Claude Code, Codex and others, or teaches them the command line instead.

An installer comes next.

## Future ideas

- `.obj` and `.3mf` files. They do not open yet
- Linux and macOS. Only Windows works today
- Changing metadata, such as the author or a part's material
- Your own accent color
- Tolerances, datums and notes in STEP files (PMI)

## Build it yourself

You need Rust, the MSVC build tools, [just](https://github.com/casey/just) and [Miniforge](https://conda-forge.org/download/). `just setup` needs the network once, everything after that works offline.

```
just setup
just build
just test
```

The programs are then in `target/release`.

## License

[MIT](LICENSE). The STEP reader is [Open CASCADE Technology](https://github.com/Open-Cascade-SAS/OCCT) (LGPL-2.1), used as separate DLLs.
