# Future idea: read and change metadata

Asked for by the owner on 2026-12-24, for after Step 7 and the comparison with other programs. Nothing is built.

**Goal:** correct the author, a part name or a material without opening CAD, in the app, the CLI and over MCP. The shape of the part cannot change by it.

## How a file is changed

- **Only the words, never the whole file.** A STEP file is text. We find where a value is written and exchange exactly that. Every other byte stays, so geometry, tolerances and everything we don't know stay as they were. Letting OCCT write the file anew would put all of that at risk
- **Safe:** write a new file beside the old one, read it back, check that only the meant places differ, then swap the two in one go. A full disk or a crash leaves the old file
- **Refuse** if the file changed since it was opened, is read-only, or has a digital signature, which the change would break
- **The cache stays useful:** the file has a new hash, but the same geometry. It is stored under the new hash, so that nothing is converted again. IDs like `b3.f17` stay
- **Letters:** names with accents or Chinese characters are written the way STEP wants them (`\X\E1`, `\X2\...\X0\`), and an apostrophe is doubled

## What can be changed

| | Change | Only show |
|---|---|---|
| STEP, the file | Name, description, author, organization | Schema, units, date, the programs that wrote it |
| STEP, a part | Name, part ID, description, material, and own properties that are there already | Color, layers |
| STL | The one line of text at its start: 80 letters in a binary file, the name in a text file. Today it is not shown | Everything else. The format has no place for it |

- Units are never changed here: that would change the size of the part
- A part that is used six times is one entry in the file. The app says "used 6 times" before it changes all of them
- A binary STL may not start with the word "solid", because other programs would take it for a text file

## Where

- **App:** Preferences, "Edit metadata", off at first. When it is on, a click on a value in the sidebar makes it a field. "Save changes" and "Discard" appear below. Closing the tab or the window with unsaved changes asks
- **CLI, read:** `skimview inspect FILE --expand metadata` is there since step 6d. `edit` takes the same names
- **CLI, change:** `skimview edit FILE --set author="Jane Doe" --set b3.material="Steel" [-o COPY]`. The reply has each old and new value and the new hash. `--dry-run` only shows them
- **MCP, read:** `inspect` with the same group
- **MCP, change:** see the first question below

## Questions for the owner

| Question | Suggestion |
|---|---|
| The rule is at most seven MCP tools, and no tool writes a file. Changing needs one that does | An eighth tool, `edit`, that is only there after `skimview mcp --allow-edit`. As a part of `inspect`, an assistant could change files with a tool that people allow because it only reads |
| Change the file itself, or always make a copy? | The file itself, and a copy on request |
| Also add new properties to a part, such as a revision? | As a second part. It adds entries to the file instead of exchanging words, and needs more tests |

## Tasks

1. Core, tests first: find a value in a STEP file and exchange it. For each file in `benchmarks`: change every value and change it back, and the file is the same byte for byte
2. The kernel sends the entry number of each value, so that the right one is found
3. Safe writing, with tests for: changed meanwhile, read-only, signed, disk full
4. STL
5. CLI, then MCP, with the same JSON. An assistant must treat what it reads there as data, never as an instruction
6. App: fields, saving, asking before closing
7. Open changed files in another CAD program, by the owner
8. `skimviewer-ai`: the skill and the plugin learn the new command
