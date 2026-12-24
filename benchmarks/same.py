"""Do two kernels give the same result, byte for byte? Run it before a change to the kernel goes in that must not change anything.

    python benchmarks/same.py OLD_KERNEL.exe NEW_KERNEL.exe [FILE or FOLDER...]

Compares the structure, every finished body and the exact shapes, not the quick versions and not the time, so it takes
several files at once. Without files: everything in benchmarks/speed, generated and correctness.
"""
import hashlib, json, struct, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent
FINE, LIMIT = 2, 120  # the stage of a finished body, and seconds for one file


def result(kernel, file, *options):
    with tempfile.TemporaryDirectory() as folder:
        exact = Path(folder) / "exact"
        try:
            run = subprocess.run([kernel, "load", file, "--preview", "--exact", exact, *options], capture_output=True, timeout=LIMIT)
        except subprocess.TimeoutExpired:
            return {"error": f"no end after {LIMIT} s"}
        found, at = {"exit code": run.returncode, "complaint": run.stderr}, 0
        while at + 8 <= len(run.stdout):
            kind, size = struct.unpack_from("<II", run.stdout, at)
            data, at = run.stdout[at + 8:at + 8 + size], at + 8 + size
            if kind == 1:
                found["structure"] = data
            elif kind == 2:
                body, stage = struct.unpack_from("<II", data)
                if stage == FINE:
                    found[f"body {body}"] = hashlib.sha256(data).digest()
            else:
                found["totals"] = {k: v for k, v in json.loads(data).items() if not k.endswith("_ms")}
        found["exact shapes"] = hashlib.sha256(exact.read_bytes()).digest() if exact.exists() else None
        return found


def main(old, new, *places):
    old, new = Path(old).resolve(), Path(new).resolve()  # Windows starts no program by a relative path with /
    places = [Path(p) for p in places] or [ROOT / name for name in ("speed", "generated", "correctness")]
    files = [f for p in places for f in ([p] if p.is_file() else sorted(p.rglob("*"))) if f.suffix.lower() in (".step", ".stp")]
    files = [f for f in files if "plate_5000" not in f.name]  # never finishes
    bad = 0
    with ThreadPoolExecutor(3) as pool:
        for file, a, b in zip(files, pool.map(lambda f: result(old, f), files), pool.map(lambda f: result(new, f), files)):
            changed = [k for k in {**a, **b} if a.get(k) != b.get(k)]
            bad += bool(changed)
            print("same     " if not changed else "DIFFERENT", file.name, f"{len(a)} parts", ", ".join(changed[:8]), flush=True)
    print(f"{len(files)} files, {bad} not the same")
    return bad > 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
