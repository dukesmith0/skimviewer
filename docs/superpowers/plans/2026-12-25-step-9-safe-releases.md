# Step 9: safe updates and releases (v0.1.1)

What and why is in sections 3 and 10 of `DESIGN.md`. The owner agreed to parts 1 to 8 on 2026-12-25. Parts marked "review" come from the Ponytail review of the same day, each checked in the code first.

**Start:** `main` at `be3558e`. Branch `step-9`.

- [x] **GitHub's settings:** `main` cannot be deleted or force-pushed in either repository, a tag `v*` cannot be moved or deleted, a published release cannot be changed

## The program

- [x] **1. Signed updates.** `skimview-update.exe` only takes a list of SHA-256 that is signed by one of two keys, for the very version it asked for. ECDSA P-256 with Windows' own functions, no new dependency. The keys belong to the owner and are never on GitHub
- [x] **5. The same source gives the same program** (`/Brepro`), so files are not converted again after an update that did not change the converter
- [x] Review: no thumbnails while an update is installed. "Update" does not mistake our own look for a new version for somebody who uses SkimViewer

## Builds and releases

- [ ] **2. One command to publish:** `just publish VERSION` checks the draft that the tag made, signs it, checks the signature as the program will, and publishes it. Nothing else publishes
- [ ] **3. Nothing foreign runs where the installers are made.** The test of the plugins gets a job of its own, with the finished files
- [ ] **4. Pinned:** Rust, every conda package with its SHA-256, Inno Setup, GitHub's machines
- [ ] **6. All 33 NIST files** are opened with the finished files, on every push
- [x] **7. A test that skips itself** because a model is missing fails on GitHub
- [ ] Review: an update from the real v0.1.0, with both installers

## `skimviewer-ai`

- [ ] **8. Its test runs on GitHub,** with the newest release of SkimViewer, on every push and every week
- [x] Review: `questions.py` notes an error if `claude` says nothing

## Added by the owner on 2026-12-25, after a look at what is missing

- [x] GitHub's settings: secret scanning, private reports, actions only by their SHA, CodeQL, Dependabot, one commit for each pull request, branches deleted after it, every contributor from outside needs a yes before our tests run
- [ ] `main` only takes what has passed the tests. After the first pull request, or it could block every one
- [x] **OCCT from its source,** without FreeImage and 23 other DLLs that only pictures and fonts need
- [x] **Control Flow Guard** for all our programs except the kernel, with a check in `tools/dist_check.py`. The shadow stack made them up to 4 % slower
- [x] Newest C++ libraries: OCCT 8.0.2 and mimalloc 3.7.3 are. The conda environment went from 55 packages to 22. Looking for newer ones is now part of every version
- [ ] The owner has read the notes for the release that are written for people

## At the end

- [x] Findings of the audit
- [x] The tests looked through for what is redundant: one test, two timing scripts and a second run of the kernel's known answers are gone, and pushes that only change documents build nothing on `main`
- [x] The documents: 49,900 words in 25 files became 31,000 in 9. A plan is deleted when it is done
- [ ] Tried on GitHub with a pull request in each repository (all points above that are still open)
- [ ] All checks before a merge, documents, version 0.1.1
- [x] The owner has made the keys
- [ ] The owner says when to publish
