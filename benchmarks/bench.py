"""Heavy benchmarks. Always run in the background; read benchmarks/results/latest.json afterwards.

    python benchmarks/bench.py --sets speed --runs 10 --variant light="KERNEL bench FILE --repair light"

Variants are interleaved, so slow drift in the machine hits them all equally. In a variant's command,
KERNEL is target/kernel/skimview-kernel.exe, VIEWER is target/release/skimview.exe and FILE is the model.
VIEWER variants run once before the timing starts, so they always find the model in the cache.
"""
import argparse, ctypes, json, msvcrt, os, shlex, statistics, subprocess, sys, time
from ctypes import wintypes
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULTS = ROOT / "benchmarks/results"
BUILDERS = {"cl.exe", "link.exe", "rustc.exe", "cargo.exe", "ninja.exe", "skimview-kernel.exe", "skimview.exe", "skimviewer.exe"}
CORES = os.cpu_count()
PROGRAMS = {"KERNEL": str(ROOT / "target/kernel/skimview-kernel.exe"), "VIEWER": str(ROOT / "target/release/skimview.exe")}
os.environ["SKIMVIEW_CACHE"] = str(RESULTS / "cache")
k32 = ctypes.WinDLL("kernel32", use_last_error=True)
k32.CreateJobObjectW.restype = wintypes.HANDLE
k32.AssignProcessToJobObject.argtypes = [wintypes.HANDLE, wintypes.HANDLE]
k32.SetInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
k32.QueryInformationJobObject.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD, ctypes.c_void_p]
k32.CloseHandle.argtypes = [wintypes.HANDLE]


class Limits(ctypes.Structure):  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION
    _fields_ = [("process_time", ctypes.c_int64), ("job_time", ctypes.c_int64), ("flags", wintypes.DWORD),
                ("min_set", ctypes.c_size_t), ("max_set", ctypes.c_size_t), ("processes", wintypes.DWORD),
                ("affinity", ctypes.c_size_t), ("priority", wintypes.DWORD), ("scheduling", wintypes.DWORD),
                ("io", ctypes.c_uint64 * 6), ("process_memory", ctypes.c_size_t), ("job_memory", ctypes.c_size_t),
                ("peak_process", ctypes.c_size_t), ("peak_job", ctypes.c_size_t)]


class Usage(ctypes.Structure):  # JOBOBJECT_BASIC_ACCOUNTING_INFORMATION
    _fields_ = [("user", ctypes.c_int64), ("kernel", ctypes.c_int64), ("rest", ctypes.c_int64 * 2), ("counts", wintypes.DWORD * 4)]


def busy_seconds():
    idle, kernel, user = (ctypes.c_uint64() for _ in range(3))
    k32.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user))
    return (kernel.value + user.value - idle.value) / 1e7


def builders_running():
    names = subprocess.run(["tasklist", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout
    return sorted({line.split('"')[1].lower() for line in names.splitlines() if line.startswith('"')} & BUILDERS)


def run(command, memory_gb, timeout):
    job = k32.CreateJobObjectW(None, None)
    limits = Limits(flags=0x200 | 0x2000, job_memory=int(memory_gb * 2**30))  # memory limit, kill on close
    assert k32.SetInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits))
    busy, start = busy_seconds(), time.perf_counter()
    process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8")
    k32.AssignProcessToJobObject(job, int(process._handle))
    try:
        out, err = process.communicate(timeout=timeout)
        result = json.loads(out) if process.returncode == 0 else {"error": err.strip()[-300:] or f"exit code {process.returncode:#x}"}
    except subprocess.TimeoutExpired:
        result = {"error": f"timed out after {timeout} s"}
    wall = time.perf_counter() - start
    usage = Usage()
    k32.QueryInformationJobObject(job, 1, ctypes.byref(usage), ctypes.sizeof(usage), None)
    k32.QueryInformationJobObject(job, 9, ctypes.byref(limits), ctypes.sizeof(limits), None)
    k32.CloseHandle(job)  # also ends anything still running in it
    process.wait()
    others = busy_seconds() - busy - (usage.user + usage.kernel) / 1e7
    return {**result, "wall_ms": wall * 1000, "peak_mb": limits.peak_job / 2**20}, others, wall


def summarize(samples):
    good = [s for s in samples if "error" not in s]
    summary = {"runs": len(good), "errors": sorted({s["error"] for s in samples if "error" in s})}
    for key in good[0] if good else ():
        values = [s[key] for s in good]
        if key.endswith("_ms"):
            summary[key] = {"median": round(statistics.median(values), 1),
                            "p95": round(sorted(values)[min(len(values) - 1, round(0.95 * len(values)))], 1)}
        else:
            summary[key] = max(values) if isinstance(values[0], (int, float)) else values[0]
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--sets", default="speed")
    parser.add_argument("--only", default="", help="keep models whose name contains this")
    parser.add_argument("--skip", default="plate_5000_holes", help="comma-separated; the plate is known to defeat OCCT")
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--memory-gb", type=float, default=8)
    parser.add_argument("--variant", action="append", required=True)
    parser.add_argument("--out", default="latest.json")
    args = parser.parse_args()

    RESULTS.mkdir(exist_ok=True)
    lock = open(RESULTS / ".lock", "w")
    try:
        msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
    except OSError:
        sys.exit("another heavy run holds the lock")

    skip = [s for s in args.skip.split(",") if s]
    models = [f for s in args.sets.split(",") for f in sorted((ROOT / "benchmarks" / s).rglob("*"))
              if f.suffix.lower() in (".step", ".stp") and args.only in f.name and not any(s in f.name for s in skip)]
    variants = {name: shlex.split(command) for name, command in (v.split("=", 1) for v in args.variant)}
    commit = subprocess.run(["git", "-C", ROOT, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
    report = {"commit": commit, "started": time.strftime("%Y-%m-%d %H:%M:%S"), "cores": CORES, "finished": False, "models": {}}
    for model in models:
        samples, noise = {name: [] for name in variants}, set(builders_running())
        broken, other_cpu, elapsed = set(), 0, 0
        commands = {name: [PROGRAMS.get(p, str(model) if p == "FILE" else p) for p in parts] for name, parts in variants.items()}
        for name, parts in variants.items():
            if parts[0] == "VIEWER":
                run(commands[name], args.memory_gb, args.timeout)
        for _ in range(args.runs):
            for name, parts in commands.items():
                if name in broken:
                    continue
                sample, others, wall = run(parts, args.memory_gb, args.timeout)
                samples[name].append(sample)
                other_cpu, elapsed = other_cpu + others, elapsed + wall
                if "error" in sample:
                    broken.add(name)  # one failure is an answer; do not repeat a timeout ten times
        noise |= set(builders_running())
        if other_cpu / elapsed > 3:  # the idle desktop itself uses about 1.5
            noise.add(f"other programs used {other_cpu / elapsed:.1f} cores")
        key = model.relative_to(ROOT / "benchmarks").as_posix()
        report["models"][key] = {"noisy": sorted(noise), "other_cores": round(other_cpu / elapsed, 1), "variants": {n: summarize(s) for n, s in samples.items()}}
        (RESULTS / args.out).write_text(json.dumps(report, indent=1), encoding="utf-8")
    report["finished"] = True
    (RESULTS / args.out).write_text(json.dumps(report, indent=1), encoding="utf-8")


def table(path):
    """`bench.py show [file]`: print a report as a Markdown table, for docs/BENCHMARKS.md."""
    report = json.loads(Path(path).read_text(encoding="utf-8"))
    print(f"Commit {report['commit']}, {report['started'][:10]}{'' if report['finished'] else ', STILL RUNNING'}\n")
    columns = {"parse_ms": "Parse", "build_ms": "Build", "first_image_ms": "All bodies", "total_ms": "Everything", "wall_ms": "Whole program"}
    print("| Model | Variant |", " | ".join(columns.values()), "| Failed faces | Peak MB | |")
    print("|---" * (len(columns) + 5) + "|")
    for model, entry in report["models"].items():
        for name, s in entry["variants"].items():
            times = [f"{s[c]['median']:.0f} / {s[c]['p95']:.0f}" if c in s else "" for c in columns]
            faces = f"{s['failed_faces']} of {s['faces']}" if "faces" in s else ""
            notes = "; ".join(s["errors"] + (["noisy"] if entry["noisy"] else []))
            print(f"| {model.split('/')[-1]} | {name} |", " | ".join(times), f"| {faces} | {s.get('peak_mb', 0):.0f} | {notes} |")


if __name__ == "__main__":
    if sys.argv[1:2] == ["show"]:
        table(sys.argv[2] if len(sys.argv) > 2 else RESULTS / "latest.json")
    else:
        main()
