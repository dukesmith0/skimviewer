"""Other viewers and ours, measured the same way and from the outside: from launch until the finished model is on screen,
and in runs of their own, because watching costs time too, the memory and the processor time of the program and all that it starts.

    python benchmarks/viewers.py OUT_FOLDER RUNS NAME=PROGRAM... -- FILE...

It opens real windows, so run it when that disturbs nobody. OUT_FOLDER gets results.json and the last picture of every
program, because a fast viewer that leaves faces out has not won: look at them. A program named "first" gets an empty
cache for every run. All others keep what they saved themselves. Start it in the folder of Foxtrot's sources, because
Foxtrot looks for its shaders where it is started.
"""
import ctypes, json, os, shutil, statistics, subprocess, sys, tempfile, time
from ctypes import wintypes
from pathlib import Path

from app import k32, picture, save, u32, window_of

QUIET, LIMIT = 15, 180  # seconds without a change that count as finished, and the longest wait
WEIGHED, IDLE = 3, 5  # runs for memory and processor time, and the seconds in which nothing should happen


class Job:
    """A program and all that it starts, as Windows counts them together."""

    def __init__(self, command, environment):
        k32.CreateJobObjectW.restype = k32.OpenProcess.restype = wintypes.HANDLE
        self.handle = wintypes.HANDLE(k32.CreateJobObjectW(None, None))
        self.process = subprocess.Popen(command, env=environment, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=4)  # suspended, so that nothing escapes
        assert k32.AssignProcessToJobObject(self.handle, wintypes.HANDLE(int(self.process._handle))), ctypes.GetLastError()
        ctypes.WinDLL("ntdll").NtResumeProcess(wintypes.HANDLE(int(self.process._handle)))

    def ask(self, what, size):
        data = (ctypes.c_uint64 * (size // 8))()
        assert k32.QueryInformationJobObject(self.handle, what, data, size, None), ctypes.GetLastError()
        return data

    def cpu(self):
        """Seconds of processor time so far, on all cores together."""
        return sum(self.ask(1, 48)[:2]) / 1e7

    def peak(self):
        """The most memory in use at one moment, in MB, as Windows has promised it, whether in RAM or not."""
        return self.ask(9, 144)[17] / (1 << 20)

    def memory(self):
        """What is in use now, in MB, and by how many processes."""
        ids, total = self.ask(3, 8 + 8 * 64), 0
        count = ids[0] >> 32
        for pid in ids[1:1 + count]:
            handle = wintypes.HANDLE(k32.OpenProcess(0x1000, False, wintypes.DWORD(pid)))
            counters = (ctypes.c_uint64 * 10)(80)
            if k32.K32GetProcessMemoryInfo(handle, counters, 80):
                total += counters[9]
            k32.CloseHandle(handle)
        return total / (1 << 20), count


def close(process, window):
    if window:
        u32.PostMessageW(window, 0x10, 0, 0)
    try:
        process.wait(5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def cache_of(program):
    """Ours: a folder for the models it has opened before."""
    folder = Path(tempfile.mkdtemp(prefix="viewers ") if program[0] == "first" else Path(tempfile.gettempdir()) / "viewers kept")
    folder.mkdir(exist_ok=True)
    return folder / "cache"


def weigh(program, file, seconds):
    """Memory and processor time without anybody watching the window, once the picture must be finished for long."""
    cache = cache_of(program)
    job = Job([program[1], file], {**os.environ, "SKIMVIEW_CACHE": str(cache)})
    try:
        time.sleep(seconds)
        if job.process.poll() is not None:
            return f"ended with {job.process.returncode}"
        opened, (memory, processes) = job.cpu(), job.memory()
        time.sleep(IDLE)
        return {"open_cpu_s": opened, "idle_cpu_percent_of_a_core": (job.cpu() - opened) / IDLE * 100, "peak_mb": job.peak(), "then_mb": memory, "processes": processes}
    finally:
        close(job.process, window_of(job.process.pid))
        k32.TerminateJobObject(job.handle, 0)
        k32.CloseHandle(job.handle)
        if program[0] == "first":
            shutil.rmtree(cache.parent, ignore_errors=True)


def watch(program, file, final=None):
    """Seconds until the window, seconds until the finished picture, and that picture. Without `final` it waits until nothing changes."""
    cache = cache_of(program)
    began = time.perf_counter()
    process, window = subprocess.Popen([program[1], file], env={**os.environ, "SKIMVIEW_CACHE": str(cache)}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL), None
    try:
        while not (window := window_of(process.pid)):
            if process.poll() is not None:
                return f"ended with {process.returncode} and no window"
            if time.perf_counter() - began > LIMIT:
                return "no window"
            time.sleep(0.001)
        opened, last, changed = time.perf_counter() - began, None, 0
        u32.EnableWindow(window, False)  # deaf to the mouse. Whatever it happens to rest on would light up, and no two pictures be the same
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
            shutil.rmtree(cache.parent, ignore_errors=True)


def plugged_in():
    power = (ctypes.c_ubyte * 12)()
    k32.GetSystemPowerStatus(power)
    assert power[0] == 1, "on battery everything takes longer: these times would not compare with others"


def main(runs, programs, files):
    k32.SetThreadExecutionState(ctypes.c_uint(0x80000003))  # until the end the screen stays on, because nothing is drawn while it is off
    report = {}
    for file in files:
        plugged_in()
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
                weighed = [w for w in (weigh((name, dict(programs)[name]), file, row["finished_ms"][1] / 1000 * 1.5 + 3) for _ in range(WEIGHED)) if not isinstance(w, str)]
                row |= {key: round(statistics.median(w[key] for w in weighed), 2) for key in (weighed[0] if weighed else {})}
            report.setdefault(Path(file).name, {})[name] = row
            print(Path(file).name, name, row, flush=True)
        plugged_in()  # still
        (Path(OUT) / "results.json").write_text(json.dumps(report, indent=1), encoding="utf-8")


if __name__ == "__main__":
    OUT, count, *rest = sys.argv[1:]
    split = rest.index("--")
    Path(OUT).mkdir(parents=True, exist_ok=True)
    full = lambda path: str(Path(path).resolve(strict=True))  # Windows finds no program under a relative path with /
    main(int(count), [(name, full(path)) for name, path in (p.split("=", 1) for p in rest[:split])], [full(file) for file in rest[split + 1:]])
