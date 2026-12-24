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
| Make SkimViewer the default for STEP and STL… | only in the installer | Add. Opens the page in Windows Settings, because Windows lets no program do it by itself |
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

**One installer, with the AI tools as a part that is off by default.**

| Part | Default | Adds |
|---|---|---|
| SkimViewer | always | 6.8 MB app and 49 MB engine |
| Command line and AI tools (`skimview`) | off | 4.7 MB. Asks separately whether the command goes on the PATH |
| Pictures of models in Explorer | off | a small DLL, Step 6b |

The text beside the second one: "Lets scripts and AI assistants, such as Claude, measure and draw your models. Nothing runs in the background, and nothing goes online."

**Why not a second installer for the AI tools?** They use the same 49 MB engine, so it would save people only 4.7 MB. And two installers can have two versions, which would convert and cache every model twice.

**Three files to download:**

| File | For |
|---|---|
| `SkimViewer-setup.exe` | Most people. No admin rights |
| `SkimViewer-AI.mcpb` | People who only want it in Claude Desktop. A double-click installs it, and a dialog asks which folders it may read. It holds the command and the engine, and works without the app |
| `SkimViewer-portable.zip` | PCs where nothing may be installed |

**Connecting an assistant.** The installer never changes the settings of other programs. "Help > Connect an AI assistant…" shows the finished text with a Copy button, with the right path and the folder of the current file:

- Claude Code: `claude mcp add --scope user skimviewer -- "C:\…\skimview.exe" mcp --allow "C:\Models"`
- Claude Desktop: the `.mcpb` file
- Others: the same as JSON

If the part is not installed, the dialog says how to add it: run the installer again and tick it.

**Notes for building it**

- Inno Setup: `[Components]` instead of `[Tasks]` for the two parts, so that the installer shows their size, and unticking removes the files
- `.mcpb` is a zip with a `manifest.json`: server type `binary`, platform `win32`, and `user_config` of type `directory` with `multiple`. Several folders arrive as several arguments after one `--allow`, which has to accept that. Test it in Claude Desktop itself
- Claude's directory takes no `.mcpb` files any more. A plugin is the way in there, if that is ever wanted

**Only the owner can decide**

| Question | Suggestion |
|---|---|
| Sign the installer? Costs money every year. Without it, Windows warns at the first start | Not for the first release. Say so in the README |
| Make the repository and the release public | After looking at the draft |
| winget, so that `winget install` works | Later. It needs a public release |

Sources, read on 2026-12-24: [MCPB manifest](https://github.com/modelcontextprotocol/mcpb/blob/main/MANIFEST.md), [building desktop extensions](https://claude.com/docs/connectors/building/mcpb), [MCP in Claude Code](https://code.claude.com/docs/en/mcp), [Inno Setup examples](https://github.com/jrsoftware/issrc).
