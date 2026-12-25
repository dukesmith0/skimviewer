# Audit: the top bar, and how SkimViewer ships

Asked for by the owner on 2026-12-24. Compared: what the app has, what DESIGN.md plans, and what people do with a viewer. The menus are built in Step 6c and the shipping in Step 7, unless the owner says otherwise.

## 1. The top bar

Today: **File**, **Preferences** and "Hide sidebar". Proposed: **File**, **Preferences**, **Help**, and an icon for the sidebar.

### File

| Entry | Today | Proposal |
|---|---|---|
| Open… `Ctrl+O`, Open recent | yes | Add "Clear this list" at the end of the recent files |
| Previous file `←`, Next file `→` | only as keys, nobody can discover them | **Add.** This is the fastest way through a folder |
| Reload `F5` | no | **Add.** While someone works on a part, they save it again and again. When the file on disk changes, a note offers to reload, and the camera stays |
| Export STL…, Export this body as STL…, Export PNG… | yes | Put them into one submenu, "Export" |
| Copy picture `Ctrl+C` | no | **Add.** Pasting into a mail or a chat is what most exported pictures are for. No new dependency |
| Show in Explorer | no | Add. One line of code |
| Exit | yes | Keep |

### Preferences

It repeats the whole Display menu today, so two places change the same thing. Proposed: only what stays the same from file to file.

| Entry | Today | Proposal |
|---|---|---|
| Copy of the Display menu | yes | **Remove.** "Always start like this" and "Forget that" move into the Display menu, below what they refer to |
| Theme: System, Light, Dark | planned | Step 6c |
| Mouse buttons, scroll direction | yes | Keep |
| Find edges and holes in STL files | yes, off | Keep it here only, because it is about speed and not about looks |
| Pictures of models in Explorer; `skimview` in every terminal | only in the installer | **Add**, as switches (the owner, 2026-12-24), so that somebody who did not want them at first can have them later. With "Connect an AI assistant…" beside them |
| Make SkimViewer the default for: .step, .stp, .stl | only in the installer | Add, with a checkbox for each, as in the installer (the owner, 2026-12-24). If another program was chosen for a type, it opens the page in Windows Settings, because Windows lets no program change that choice |
| Cache: size, clear | yes | Keep |

### Help (new)

| Entry | Why |
|---|---|
| Mouse and keyboard `F1` | Ten keys and four mouse actions exist, and only some tooltips tell about them |
| Connect an AI assistant… | See section 2 |
| Licenses | **Required.** OCCT and LibRaw are LGPL, so people must be able to find the notices |
| About SkimViewer | DESIGN.md plans the logo and version there, but nothing opens it. The project's address is text to copy, because the app never goes online |

### The buttons at the top right

Views, Section and Display become icons in the style of the bottom bar (the owner, 2026-12-24): a cube, a cube with a cut, and an eye. Names and keys appear under the mouse.

### Left out on purpose

- **Save, Undo, Edit:** a viewer never changes the file
- **Print:** Copy picture and Export PNG do it, and a print dialog is a lot of code
- **Check for updates:** not allowed by "No network, ever"
- **Tabs:** two windows side by side do it
- **Close file:** Esc or the next file does it

Not for the top bar, but missing: a search field above the body list. `RC_Buggy` has 211 bodies.

### Order

Licenses and About have to be there before a release. Reload, Copy picture, and Previous and Next are worth the most to people. The rest is small.

## 2. How it ships

**One installer for everything that runs, and it is only about the viewer** (the owner, 2026-12-24). It copies everything, and its options only switch things on. What connects an assistant is in a second repository, `skimviewer-ai`, and is installed with commands in a terminal.

The app never goes online, so it could not fetch a missing part later. With all files there, the installer and Preferences switch the same things on and off.

| Part | Switched on | Size |
|---|---|---|
| SkimViewer | always | 6.8 MB app and 49 MB engine |
| Command line (`skimview`), with the MCP server in it | on | 5.9 MB. On means that the command works in every terminal |
| Pictures of models in Explorer | off | 0.9 MB, Step 6b |

The text beside the second one: "The command skimview, for terminals and scripts. Nothing runs in the background, and nothing goes online." The installer does not mention AI.

**Why not a second installer for the CLI or the MCP server?** They use the same 49 MB engine, so it would save people 7 of 63 MB. And two installers can have two versions, which would convert and cache every model twice.

**Three files to download:**

| File | For |
|---|---|
| `SkimViewer-setup.exe` | Most people. No admin rights |
| `SkimViewer.mcpb`, in `skimviewer-ai` | Claude Desktop, which has no terminal commands. A dialog asks which folders it may read. It holds only settings and starts the installed `skimview`, so SkimViewer has to be there. Not built or tested yet |
| `SkimViewer-portable.zip` | PCs where nothing may be installed |

**Connecting an assistant.** The installer never changes the settings of other programs. The README of `skimviewer-ai` has the commands, for people and for an assistant that does it for them. People take one of the two:

| | MCP server, seven tools | CLI with a skill |
|---|---|---|
| Claude Code | `claude plugin marketplace add dukesmith0/skimviewer-ai`, then `claude plugin install skimviewer-mcp@skimviewer` | The same first command, then `claude plugin install skimviewer-cli@skimviewer` |
| Codex | `codex mcp add skimviewer -- skimview mcp` | `codex plugin marketplace add dukesmith0/skimviewer-ai`, then `codex plugin add skimviewer-cli@skimviewer` |

"Help > Connect an AI assistant…" in the app shows one sentence to give to the assistant, with a Copy button: "Set up SkimViewer for me, following github.com/dukesmith0/skimviewer-ai".

**The installer, page by page** (asked for by the owner on 2026-12-24, built in Step 7). One page with choices, then a progress bar, then the end. Install with nothing changed gives a working viewer.

| Page | What is on it |
|---|---|
| Before it starts | Windows warns, because the installer is not signed: "More info", then "Run anyway". No question for admin rights |
| 1. Options | "Make SkimViewer the default for:" `.step`, `.stp`, `.stl`, each with the name of the current program if somebody chose one. Pictures of models in Explorer: off. The command `skimview` for terminals and scripts: on. Shortcut on the desktop: off. Below: "All of this can be changed later under Preferences" |
| 2. Installing | The progress bar. Nothing to click |
| 3. Finished | "Start SkimViewer": on. "Choose SkimViewer for .stl in Windows Settings": only if a ticked type needs it. |

- **Not asked:** the license, because the MIT license needs no agreement and all of them are under Help > Licenses. Neither the folder, `%LOCALAPPDATA%\Programs\SkimViewer`: `/DIR="D:\Tools\SkimViewer"` changes it. The start menu always gets an entry
- **Update:** the same installer over the old version. It closes SkimViewer after asking, and the page shows what is switched on now
- **Change something later:** in the app, under Preferences. Or run the installer again
- **If another program makes the pictures for a type**, such as PowerToys for `.stl`: ours are used if SkimViewer is the default program for it, because Windows asks that one first (tested, see `docs/STATUS.md`). If it is not, the switch says so
- **Uninstall:** in Windows Settings under Apps. One question: delete the cache and the settings too? Preset: no. Then a progress bar
- **For many PCs:** `/VERYSILENT` with `/TASKS=`, which Inno Setup brings along

**Notes for building it**

- Inno Setup only copies files and asks. `skimviewer.exe` registers and unregisters, called with the choices, and tests of ours can reach that code
- If the portable folder was moved, what is registered points to the old place. The app notices when Preferences opens and offers to correct it
- A terminal or an assistant that is already open does not know the new command. It has to be started again, and the last page says so
- `.mcpb` is a zip with a `manifest.json`: server type `binary`, platform `win32`, and `user_config` of type `directory` with `multiple`. Several folders arrive as several arguments after one `--allow`, which has to accept that. Test it in Claude Desktop itself
- Claude's directory takes no `.mcpb` files any more. A plugin is the way in there, if that is ever wanted

**Only the owner can decide**

| Question | Suggestion |
|---|---|
| Sign the installer? Costs money every year. Without it, Windows warns at the first start | Not for the first release. Say so in the README |
| Make the repository and the release public | After looking at the draft |
| winget, so that `winget install` works | Later. It needs a public release |

Sources, read on 2026-12-24: [MCPB manifest](https://github.com/modelcontextprotocol/mcpb/blob/main/MANIFEST.md), [building desktop extensions](https://claude.com/docs/connectors/building/mcpb), [MCP in Claude Code](https://code.claude.com/docs/en/mcp), [Inno Setup examples](https://github.com/jrsoftware/issrc).
