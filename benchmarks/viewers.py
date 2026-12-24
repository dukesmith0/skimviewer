"""Times other viewers and ours the same way: from launch until the finished model is on screen, watched from the outside.

    python benchmarks/viewers.py OUT_FOLDER RUNS NAME=PROGRAM... -- FILE...

It opens real windows, so run it when that disturbs nobody. OUT_FOLDER gets results.json and the last picture of every
program, because a fast viewer that leaves faces out has not won: look at them. A program named "first" gets an empty
cache for every run. All others keep what they saved themselves.
"""
import json, os, shutil, statistics, subprocess, sys, tempfile, time
from pathlib import Path

from app import picture, save, u32, window_of

QUIET, LIMIT = 15, 180  # seconds without a change that count as finished, and the longest wait


def close(process, window):
    if window:
        u32.PostMessageW(window, 0x10, 0, 0)
    try:
        process.wait(5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def watch(program, file, final=None):
    """Seconds until the window, seconds until the finished picture, and that picture. Without `final` it waits until nothing changes."""
    cache = tempfile.mkdtemp(prefix="viewers ") if program[0] == "first" else str(Path(tempfile.gettempdir()) / "viewers kept")
    began = time.perf_counter()
    process, window = subprocess.Popen([program[1], file], env={**os.environ, "SKIMVIEW_CACHE": cache}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL), None
    try:
        while not (window := window_of(process.pid)):
            if process.poll() is not None:
                return f"ended with {process.returncode} and no window"
            if time.perf_counter() - began > LIMIT:
                return "no window"
            time.sleep(0.001)
        opened, last, changed = time.perf_counter() - began, None, 0
        while True:
            now = time.perf_counter() - began
            image = picture(window)
            if image != last:
                last, changed = image, now
            if image == final or final is None and now - changed > QUIET:
                return opened, changed, last
            if process.poll() is not None:
                return f"ended with {process.returncode} after {now:.1f} s"
            if now > LIMIT:
                return "never the same picture twice" if final else "the picture keeps changing"
            time.sleep(0.002)
    except OSError as e:
        return f"no picture of the window: {e}"
    finally:
        if process.poll() is None:
            saved = Path(OUT) / f"{Path(file).stem}-{program[0]}.png"
            if window and final is None:
                save(window, saved)
            close(process, window)
        if program[0] == "first":
            shutil.rmtree(cache, ignore_errors=True)


def main(runs, programs, files):
    report = {}
    for file in files:
        finals = {}
        for program in programs:  # this run is not timed. It also brings the file and the program into memory
            finals[program[0]] = watch(program, file)
        times = {name: [] for name, _ in programs}
        for _ in range(runs):
            for program in programs:  # in turns, so that a slow minute hits all of them
                final = finals[program[0]]
                times[program[0]].append(final if isinstance(final, str) else watch(program, file, final[2]))
        for name, results in times.items():
            good = [r for r in results if not isinstance(r, str)]
            row = {"problems": sorted({r for r in results if isinstance(r, str)}), "runs": len(good)}
            if good:
                row |= {key: [round(f([r[i] for r in good]) * 1000) for f in (statistics.median, max)] for i, key in enumerate(["window_ms", "finished_ms"])}
                row["size"] = finals[name][2][:2]
            report.setdefault(Path(file).name, {})[name] = row
            print(Path(file).name, name, row, flush=True)
        (Path(OUT) / "results.json").write_text(json.dumps(report, indent=1), encoding="utf-8")


if __name__ == "__main__":
    OUT, count, *rest = sys.argv[1:]
    split = rest.index("--")
    Path(OUT).mkdir(parents=True, exist_ok=True)
    main(int(count), [p.split("=", 1) for p in rest[:split]], rest[split + 1:])
