"""Times the app on STL files: from launch to the first picture of the model, and to the last change, when its edges are there. docs/BENCHMARKS.md has the targets.

    python benchmarks/stl_time.py RUNS [NAME...]    files of benchmarks/stl. "stress" is 10 copies of the largest one, 9.5 million triangles

It opens real windows. Run it alone, under the lock. SKIMVIEW_STL is the folder, if it is not benchmarks/stl.
"""
import ctypes, os, statistics, struct, sys, tempfile, time
from array import array
from ctypes import wintypes
from pathlib import Path

import app

FOLDER = Path(os.environ.get("SKIMVIEW_STL", app.ROOT / "benchmarks/stl"))
COPIES = 10


class Counters(ctypes.Structure):
    _fields_ = [("size", ctypes.c_uint32), ("faults", ctypes.c_uint32), *((n, ctypes.c_size_t) for n in ("peak", "now", "a", "b", "c", "d", "commit", "most"))]


def stress(path):
    """Copies side by side. One byte of a coordinate at a time, because the 50 bytes of a triangle are no multiple of 4."""
    data = (FOLDER / "nasa_moon_tycho.stl").read_bytes()
    count = struct.unpack_from("<I", data, 80)[0]
    body = bytearray(data[84:84 + 50 * count])
    columns = {}
    for at in (12, 24, 36):  # the first number of each corner
        raw = bytearray(4 * count)
        for byte in range(4):
            raw[byte::4] = body[at + byte::50]
        columns[at] = array("f", bytes(raw))
    width = (max(map(max, columns.values())) - min(map(min, columns.values()))) * 1.05
    with open(path, "wb") as out:
        out.write(b"stress".ljust(80, b"\0") + struct.pack("<I", count * COPIES))
        for copy in range(COPIES):
            for at, column in columns.items():
                moved = array("f", (x + width * copy for x in column)).tobytes()
                for byte in range(4):
                    body[at + byte::50] = moved[byte::4]
            out.write(body)


def samples(window):
    width, height, pixels = app.picture(window)
    places = [(y * height // 48 * width + x * width // 64) * 4 for y in range(8, 40) for x in range(20, 56)]
    return [pixels[at:at + 3] for at in places]


def once(file):
    process, window, launched, _ = app.start(file)
    titled = now = app.named(window, file)  # the app names the file right after its first picture
    seen, answers = [], []
    quiet = 1.5 + Path(file).stat().st_size / 100e6  # seconds without a change that count as finished
    while not seen or now - seen[-1][0] < quiet:
        now, image = time.perf_counter(), samples(window)
        answers.append(time.perf_counter() - now)
        if not seen or image != seen[-1][1]:
            seen.append((now, image))
        assert now - launched < 60, "never finished"
    counters = Counters(size=ctypes.sizeof(Counters))
    ctypes.WinDLL("psapi").GetProcessMemoryInfo(wintypes.HANDLE(int(process._handle)), ctypes.byref(counters), counters.size)
    app.close(process, window)
    final = seen[-1][1]
    empty = final[0]  # no model reaches the corner
    model = [i for i, pixel in enumerate(final) if pixel != empty]
    assert model, "there is no model in the last picture"
    there = [at for at, image in seen if sum(image[i] != empty for i in model) >= 0.9 * len(model)]
    first = titled if there[0] == seen[0][0] else there[0]
    return [(first - launched) * 1000, (seen[-1][0] - launched) * 1000, max(answers) * 1000, counters.peak / 2**20, counters.now / 2**20]


def main(runs, *names):
    with tempfile.TemporaryDirectory(prefix="skimview stress ") as folder:
        for name in names:
            file = FOLDER / f"{name}.stl"
            if name == "stress":
                file = Path(folder) / "stress.stl"
                stress(file)
            results = list(zip(*[once(file) for _ in range(int(runs) + 1)][1:]))  # the first one only warms up
            shown = [f"{statistics.median(r):.0f} / {max(r):.0f}" for r in results]
            print(f"{name:24} {file.stat().st_size >> 20:4} MB  first picture {shown[0]} ms, last change {shown[1]} ms, longest wait for a picture {shown[2]} ms, memory {shown[3]} MB at most and {shown[4]} MB in the end", flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
