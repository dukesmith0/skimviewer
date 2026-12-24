# Step 5b: speed experiments

Goal: adopt the experiments that win without any loss of quality, and record the others. The prototypes were made and measured by agents. Their reports and patches are in the temporary folder named in `docs/HANDOFF.md`. **Nothing is adopted on their word alone.**

| Idea | Agent's verdict | What has to be true before it goes in |
|---|---|---|
| mimalloc in the kernel (`mimalloc/patches/mi.patch`) | adopt: first body of `KR600` 1,070 to 758 ms, `RC_Buggy` 1,307 to 949 ms | Tasks 1 and 2 |
| Hidden bodies last (`workers/order.patch`) | adopt: visible bodies finished 1.0 s sooner on a copy of `RC_Buggy` with 30 of 91 bodies hidden | Task 3 |
| Several kernel processes | skip: the first body comes later in every variant | Task 4 answers the open point |
| meshoptimizer | skip: no gain on STEP, the large STL draws 20 % slower | nothing, only record it |
| Skipping OCCT's unread check | skip for now: 6 to 9 % on three large models, for 40 lines around OCCT's reader | nothing, only record it |
| Our own reader on all cores | rejected: fails on one NIST file and hangs on another | nothing, only record it |

## Task 1: mimalloc, is it safe?

- [ ] Look at the unsigned `mimalloc-redirect.dll`: does conda's file match the one in mimalloc's own release of the same version? Scan both DLLs with Defender
- [ ] Decide on the version. 3.7.3 is two days old, and fixes a problem with exactly this DLL on Windows 11 (#1544)
- [ ] If the DLL cannot be traced to its project, do not ship it. Then try mimalloc without the takeover, only for OCCT's own allocator, and measure again

## Task 2: mimalloc, does it hold?

- [ ] Apply the patch. `test_mimalloc` fails without the library and passes with it
- [ ] `just kernel` copies both DLLs by itself
- [ ] All 39 files: the output is the same to the byte as today's (`mimalloc/all_files.sh` ends with "0 not the same"). The agent only got through 2 NIST files
- [ ] The exact shapes for `measure` give the same answers
- [ ] `just test-safety`: memory limit, crash, hang, no network, licenses
- [ ] Time it with conda's DLL, 12 runs. The agent timed its own build

## Task 3: hidden bodies last

- [ ] Test first: in a file with hidden bodies, no hidden body arrives before the last visible one is repaired, and the result is the same as today
- [ ] Apply the patch without its `--order` switch and without the old orders
- [ ] A body that is shown while the file still loads appears when it is ready, and nothing looks broken until then. The agent measured up to 4.9 s for that, instead of 1.6 s

## Task 4: more threads

- [ ] `--threads 16` on today's kernel, `KR600` and `RC_Buggy`. Two processes with 8 threads each finished `RC_Buggy` 14 % sooner, and the threads may be the reason. Needs no new code

## Done when

- [ ] `docs/perf.md` has every idea with its numbers, also those that lost. `docs/learnings.md`, `docs/STATUS.md` and `docs/HANDOFF.md` are current
- [ ] The three worktrees and the agents' branches are gone
- [ ] All checks passed, merged to `main`, pushed
