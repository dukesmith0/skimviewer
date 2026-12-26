"""How large the cache for opened models gets: after each STEP file, when they are opened again, and at its limit.

    python benchmarks/cache_size.py [FILE...]

Without FILE it takes all files in benchmarks/speed and benchmarks/correctness. It uses a cache of its own in the temp
folder, which needs 2.5 GB for a moment and is deleted at the end. "inspect" also keeps the volumes, so this is the most
that opening a file can leave behind.
"""
import os, secrets, shutil, statistics, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VIEWER = ROOT / "target/release/skimview.exe"
LIMIT = 2 << 30  # as in crates/core/src/cache.rs
MB = 1e6


def size(cache, ending=""):
    return sum(f.stat().st_size for f in cache.glob(f"*{ending}"))


def main(files):
    files = files or [f for s in ("speed", "correctness") for f in sorted((ROOT / "benchmarks" / s).rglob("*")) if f.suffix.lower() in (".step", ".stp")]
    with tempfile.TemporaryDirectory(prefix="cache size ") as folder:
        cache = Path(folder) / "cache"
        cache.mkdir()

        def opened(file):
            began = time.perf_counter()
            subprocess.run([VIEWER, "inspect", file], env=os.environ | {"SKIMVIEW_CACHE": str(cache)}, check=True, capture_output=True)
            return time.perf_counter() - began

        grown = []
        for n, file in enumerate(files, 1):
            before = size(cache)
            opened(file)
            grown.append(size(cache) - before)
            print(f"{n:3}  {file.name[:44]:44}  STEP {file.stat().st_size / MB:6.1f} MB  adds {grown[-1] / MB:6.1f} MB  cache {size(cache) / MB:7.1f} MB", flush=True)
        all_of_it, source = size(cache), sum(f.stat().st_size for f in files)
        print(f"{len(files)} files, {source / MB:.0f} MB of STEP: {all_of_it / MB:.0f} MB, half of them add less than {statistics.median(grown) / MB:.1f} MB")
        print("  " + ", ".join(f"{size(cache, e) / MB:.1f} MB {what}" for e, what in ((".skim", "to show"), (".brep", "to measure"), (".mass", "volumes"))))
        for file in files:
            opened(file)
        print(f"all opened again: {size(cache) / MB:.0f} MB")
        assert size(cache) == all_of_it

        def changed(file):
            """A STEP file that was saved again is a new file for the cache."""
            name = secrets.token_hex(4)
            copy = Path(folder) / f"{name}.step"
            copy.write_bytes(file.read_bytes() + f"/* {name} */".encode())
            return copy

        probe = files[0]
        for full in (False, True):
            if full:  # copies of real models under other names, last opened long ago
                models, number, total = [m for m in cache.glob("*.skim") if m.with_suffix(".brep").exists()], 0, size(cache)
                while total < LIMIT:
                    name = secrets.token_hex(20)
                    for ending in (".skim", ".brep"):
                        copy = cache / (name + ending)
                        shutil.copyfile(models[number % len(models)].with_suffix(ending), copy)
                        os.utime(copy, (1e9 + number, 1e9 + number))
                        total += copy.stat().st_size
                    number += 1
                print(f"filled up with {number} copies: {len(list(cache.iterdir()))} files, {total / MB:.0f} MB, the limit is {LIMIT / MB:.0f} MB")
            copies = [changed(probe) for _ in range(5)]
            new, again = (statistics.median(map(opened, copies)) for _ in range(2))
            print(f"{'full' if full else 'small'} cache, {size(cache) / MB:.0f} MB: {probe.name} saved again opens in {new * 1000:.0f} ms, and after that in {again * 1000:.0f} ms", flush=True)
            assert size(cache) <= LIMIT + max(grown), "the cache grows over its limit"  # the last model may come after the last look at it


if __name__ == "__main__":
    main([Path(f).resolve(strict=True) for f in sys.argv[1:]])
