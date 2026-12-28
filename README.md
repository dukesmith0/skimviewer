<!-- Here: what people who use SkimViewer need, and how to build it. Not here: numbers without a graph (docs/BENCHMARKS.md), reasons (docs/superpowers/specs/DESIGN.md), connecting an assistant (skimviewer-ai). A test compares the keys with the app's list. -->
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
- **Weighs parts:** the volume of the selected body, and its mass if the file states a density. If there is none, it says why
- **Writes sizes on the model:** the length of an edge, both sides of a rectangular face, the diameter of a hole
- **Cuts** along any plane, with every part filled and hatched, or shows only the cut
- **Keeps many files open** in tabs, each with its own view, or goes through a folder one file at a time (Preferences, Library)
- **Says what it cannot show.** Faces that fail to convert are counted and listed, never left out quietly
- **Shows small pictures of models in Explorer,** if you switch that on
- **Exports** STL and PNG
- **Works offline.** Your models never leave your PC. Only if you switch on "Automatically check for updates" or click "Check for updates" does it ask GitHub for a new version, and only "Update" downloads it. GitHub then sees your IP address, as every website does, and nothing about you or your files

## How fast it is

The same files on the same laptop, 10 runs each, all programs timed from the outside by the same script.

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/time-dark.svg"><img alt="Seconds until the model is on screen, for five files, with SkimViewer, F3D, Foxtrot and Papa's Best STL Viewer. The numbers are in docs/BENCHMARKS.md" src="assets/benchmarks/time-light.svg"></picture>

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/memory-dark.svg"><img alt="Memory with the model open, for the same files and programs" src="assets/benchmarks/memory-light.svg"></picture>

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/processor-dark.svg"><img alt="Processor time to open the model, for the same files and programs" src="assets/benchmarks/processor-light.svg"></picture>

- **Quiet when nothing happens:** SkimViewer uses no processor time then, and neither do Foxtrot and Papa's viewer. F3D keeps drawing, with a third to half of a core
- **Not first everywhere:** Foxtrot opens many different parts faster the first time, but leaves out faces on some models. Papa's viewer needs less memory for a large STL file

[Benchmarks](docs/BENCHMARKS.md) has all measurements, how they were made, and what SkimViewer cannot do.

## Install

Download `SkimViewer-setup.exe` from the [latest release](https://github.com/dukesmith0/skimviewer/releases) and start it. It installs for you alone and needs no admin rights. Made for Windows 10 (22H2) and 11, 64 bit, and tested on Windows 11.

**Windows will warn you,** because the installer is not signed. Click **More info**, then **Run anyway**. To see whether the download is complete, compare what `Get-FileHash SkimViewer-setup.exe` says in PowerShell with `SHA256SUMS.txt`. To see that GitHub built it from the sources in here, use [GitHub's `gh`](https://cli.github.com): `gh attestation verify SkimViewer-setup.exe --repo dukesmith0/skimviewer` (from 0.1.1 on). Updates from inside SkimViewer are signed, and checked before anything is installed.

One page asks what you want. All of it can be changed later in SkimViewer, under Preferences, File types and Explorer.

| Option | Preset |
|---|---|
| Default program for `.step`, `.stp`, `.stl` | On for each type that no other program opens yet. For the others only you can change it, in Windows Settings, and the installer takes you there |
| Pictures of models in Explorer | Off |
| The command `skimview` for terminals and scripts | On. A terminal that is already open has to be started again to know it |
| Shortcut on the desktop | Off |

**Update:** click "Check for updates" under Help, then "Update". SkimViewer closes for up to a minute, and opens again with your files. The newer installer does the same. **Remove:** Windows Settings, Apps, Installed apps, SkimViewer.

| Other downloads | For |
|---|---|
| Portable: `SkimViewer-portable.zip` | No installation. Unpack it anywhere and start `skimviewer.exe` |
| MSI: `SkimViewer.msi` | The same as the installer, for whoever needs an MSI. It cannot tell which program opens your files, so no file type is ticked at first |

For many PCs, without any questions:

```
SkimViewer-setup.exe /VERYSILENT /TASKS="step,stp,stl,command"
msiexec /i SkimViewer.msi /qn OPTIONS="step,stp,stl,command"
```

Run it as the person who will use SkimViewer, because it installs for that person only. Removing the `.msi` keeps their settings and the converted copies of their models, in `%LOCALAPPDATA%\SkimViewer`.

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

`skimview mcp` is an [MCP](https://modelcontextprotocol.io) server over standard input and output. It reads only from the folders you allow, and changes none of your files. Like the app, it keeps a converted copy of each STEP file in SkimViewer's cache on your PC: at most 2 GB, and Preferences can clear it. [skimviewer-ai](https://github.com/dukesmith0/skimviewer-ai) connects it to Claude Code, Codex and others, or teaches them the command line instead.

**What an AI gains from it:** ten questions about CAD files, five times each, to Claude Haiku 5.5 at medium effort. No other model was tested.

<picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/dukesmith0/skimviewer-ai/main/assets/right-dark.svg"><img alt="Right answers and median seconds: 48 of 50 in 5.8 s with SkimViewer, 36 in 24 s alone, 8 in 4.5 s with a picture" src="https://raw.githubusercontent.com/dukesmith0/skimviewer-ai/main/assets/right-light.svg"></picture>

<picture><source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/dukesmith0/skimviewer-ai/main/assets/tokens-dark.svg"><img alt="Right answers and median tokens for one answer: 48 of 50 with 34,091 tokens with SkimViewer, 36 with 108,333 alone, 8 with 7,380 with a picture" src="https://raw.githubusercontent.com/dukesmith0/skimviewer-ai/main/assets/tokens-light.svg"></picture>

See [the questions with the right answers](docs/BENCHMARK-QUESTIONS.md) and [all numbers](docs/BENCHMARKS.md#answers-for-an-ai-alone-with-a-picture-with-skimviewer).

## Not there yet

`.obj` and `.3mf` files, Linux and macOS, changing metadata, your own accent color, and tolerances, datums and notes in STEP files (PMI).

## Build it yourself

You need Rust, the MSVC build tools, [just](https://github.com/casey/just) and [Miniforge](https://conda-forge.org/download/). `just setup` needs the network once and takes about 10 minutes, everything after that works offline.

```
just setup
just build
just test
```

The programs are then in `target/release`.

## License

[MIT](LICENSE). The STEP reader is [Open CASCADE Technology](https://github.com/Open-Cascade-SAS/OCCT) (LGPL-2.1), used as separate DLLs.
