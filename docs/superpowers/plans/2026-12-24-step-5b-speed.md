# Step 5b: speed experiments

Goal: adopt the experiments that win without any loss of quality, and record the others. The prototypes were made and measured by agents. Their reports and patches are in `benchmarks/results/tools`, only on this PC. **Nothing is adopted on their word alone.**

| Idea | Agent's verdict | What has to be true before it goes in |
|---|---|---|
| mimalloc in the kernel (`mimalloc/patches/mi.patch`) | adopt: first body of `KR600` 1,070 to 758 ms, `RC_Buggy` 1,307 to 949 ms | Tasks 1 and 2 |
| Hidden bodies last (`workers/order.patch`) | adopt: visible bodies finished 1.0 s sooner on a copy of `RC_Buggy` with 30 of 91 bodies hidden | Task 3 |
| Several kernel processes | skip: the first body comes later in every variant | Task 4 answers the open point |
| meshoptimizer | skip: no gain on STEP, the large STL draws 20 % slower | nothing, only record it |
| Skipping OCCT's unread check | skip for now: 6 to 9 % on three large models, for 40 lines around OCCT's reader | nothing, only record it |
| Our own reader on all cores | rejected: fails on one NIST file and hangs on another | nothing, only record it |

## Task 1: mimalloc, is it safe?

- [x] Look at the unsigned `mimalloc-redirect.dll`: does conda's file match the one in mimalloc's own release of the same version? Scan both DLLs with Defender. **Yes:** git blob `9c74cb347298` in `microsoft/mimalloc` at v3.7.3 is the same file. Defender finds nothing
- [x] Decide on the version. 3.7.3 is two days old, and fixes a problem with exactly this DLL on Windows 11 (#1544). **3.7.3.** #1544 only concerns programs that open web addresses through the shell
- [x] If the DLL cannot be traced to its project, do not ship it. Then try mimalloc without the takeover, only for OCCT's own allocator, and measure again (not needed)

## Task 2: mimalloc, does it hold?

- [x] Apply the patch. `test_mimalloc` fails without the library and passes with it
- [x] `just kernel` copies both DLLs by itself
- [x] All 39 files: the output is the same to the byte as today's (`mimalloc/all_files.sh` ends with "0 not the same"). The agent only got through 2 NIST files. **53 files**, with the generated ones, by the new `benchmarks/same.py`
- [x] The exact shapes for `measure` give the same answers (they are the same to the byte)
- [x] `just test-safety`: memory limit, crash, hang, no network, licenses
- [x] Time it with conda's DLL, 12 runs. The agent timed its own build. 10 runs, see `docs/perf.md`

## Task 3: hidden bodies last

- [x] Test first: in a file with hidden bodies, no hidden body arrives before the last visible one is repaired, and the result is the same as today
- [x] Apply the patch without its `--order` switch and without the old orders (written anew, because it is smaller that way)
- [x] A body that is shown while the file still loads appears when it is ready, and nothing looks broken until then (`a_hidden_body_can_be_shown_before_it_arrives`). The agent measured up to 4.9 s for that, instead of 1.6 s

## Task 4: more threads

- [x] `--threads 16` on today's kernel, `KR600` and `RC_Buggy`. Two processes with 8 threads each finished `RC_Buggy` 14 % sooner, and the threads may be the reason. They were: the default is now as many threads as the machine has. 1, 2, 4 and 16 threads give the same bytes, also on a single processor

## Done when

- [x] `docs/perf.md` has every idea with its numbers, also those that lost. `docs/learnings.md`, `docs/STATUS.md` and `docs/HANDOFF.md` are current
- [x] The three worktrees and the agents' branches are gone. Their changes and reports are in `benchmarks/results/tools`
- [x] All checks passed, merged to `main`, pushed
