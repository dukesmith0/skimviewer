# Step 8: volume and mass, new versions, builds on GitHub, benchmarks

What and why is in sections 10 and 11 of `DESIGN.md`. The order is the owner's (2026-12-25).

**Start:** `main` at `3979a2c`. Branch `step-8`.

## 1. Audit by an agent

- [x] 13 findings, each checked in the code first. Failing test, then the fix
- [x] The three that had to be fixed: a file that was saved again is noticed when its tab is shown, a cut through ready-made triangles no longer crashes the kernel, the skill no longer allows commands without asking
- [x] The 63 AI sessions of 2026-12-24 marked again: Ottogeo has three more right answers

## 2. Volume and mass in the app (subagent)

- [x] The same code as `inspect`, on a thread of its own, once for each opened file
- [x] Reviewed, merged into the branch
- [x] Tested together with the fixes from the audit. The checks before a merge are in part 6

## 3. Prompt for a new version (subagent)

- [x] A small program of its own is the only one that goes online, only to GitHub, only after permission. The daily look and the question at the first start were built, and replaced by 3b
- [x] Built, and replaced by 3b: Download, Later, "Don't ask again", Help > "Check for updates", a switch in Preferences
- [x] The network check still proves that nothing else has a connection
- [x] Reviewed: what is sent, what an answer that is wrong, huge or slow does, and what the installers do with the new file

### 3b. Updating inside the app (the owner, 2026-12-25: nobody should have to download an installer)

- [x] Preferences: a checkbox "Automatically check for updates", off at first, and then everything is offline. With it on, it checks at each start. Beside it a button "Check for updates", also in Help. No question at the first start and no daily look any more (the owner, 2026-12-25)
- [x] The prompt asks whether to update now. It offers Update instead of Download. One click downloads, checks, closes the app, installs without questions, and opens it again with the same files
- [x] The same kind of installer that was used, `.exe` or `.msi`, and all options stay as they were. A portable copy still gets the page
- [x] Only the file of that version from our releases, over HTTPS, and only if its SHA-256 is the one in `SHA256SUMS.txt`. That finds a damaged file, not a stolen GitHub account: only a signed installer can do that
- [x] If anything fails, the old version is still there, opens again and says why
- [x] Installed for real only on GitHub's machines, never on the owner's PC: both installers update from inside the app, also with Explorer's DLL loaded and with somebody opening files meanwhile
- [x] Reviewed

## 4. Builds and tests on GitHub (subagent)

- [x] Every push: build, lint, fast tests, visual and safety tests, licenses. 6 minutes instead of 30
- [x] Installers are made, installed, updated and removed there, also the cases that must never run on the owner's PC
- [x] Reviewed: pinned actions, permissions, nothing is published. Changed: nothing from the Python index runs where the installers are made

## 5. Benchmarks

- [x] The 10 questions replace the old 140 in `../skimviewerai/tests`. **Never more than 150 sessions in all** (the owner, 2026-12-25), and trials and failed ones count: first 3, then the other 27 of the first round, then 120
- [x] Fixed requests to our tools without an AI: length of the answer and time
- [x] The timings against other viewers. They run while the owner is away, because windows open and the PC has to be left alone
- [x] Graphs in both READMEs, drawn by a script from the results

## 6. End

- [x] Final audit by an agent, after everything above. Nine findings, all real. Fixed, except the volume of an STL whose pieces overlap: the owner wants no more work on those
- [x] Everything under "Before a merge" in `CLAUDE.md`, one commit, merge, push
- [x] How large the cache gets, which the owner asked for meanwhile: `benchmarks/cache_size.py`
- [x] New installers in the draft
- [x] Stop. Only the owner publishes the release
