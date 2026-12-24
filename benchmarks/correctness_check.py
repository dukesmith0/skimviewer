"""Opens every file in benchmarks/correctness and benchmarks/speed and compares it with the first reviewed run.

    python benchmarks/correctness_check.py [--pictures FOLDER] [--accept]

--pictures draws every model, to be looked at. --accept records the numbers; only after looking at the pictures.
"""
import argparse, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "benchmarks/reviewed.json"  # numbers only, no geometry
VIEWER = ROOT / "target/release/skimview.exe"
KERNEL = ROOT / "target/kernel/skimview-kernel.exe"


def examine(file, folder, pictures):
    """What we can say about one file, and what is wrong with it."""
    environment = os.environ | {"SKIMVIEW_CACHE": str(folder)}
    info = subprocess.run([VIEWER, "info", file, "--json"], capture_output=True, env=environment)
    if info.returncode:
        return {}, [f"does not open: {info.stderr.decode(errors='replace').strip()}"]
    info = json.loads(info.stdout)
    full = subprocess.run([KERNEL, "bench", file, "--repair", "full"], capture_output=True)
    # Counted per shape, as the kernel does, and not per placed body.
    shapes = {b["shape"]: b for b in info["bodies"]}
    ids = {b["id"]: b["shape"] for b in info["bodies"]}
    failed = {(ids[f.split(".")[0]], f.split(".")[1]) for f in info["failed_faces"]}
    facts = {
        "bodies": info["body_count"], "shapes": info["unique_shapes"], "faces": sum(b["faces"] for b in shapes.values()),
        "failed_faces": len(failed), "warnings": info["warnings"], "colors": sorted({b["color"] for b in info["bodies"] if b["color"]}),
        "envelope": [round(v, 5) for v in info["envelope"]["size"]],
    }
    problems = []
    if full.returncode:
        problems.append(f"full repair fails: {full.stderr.decode(errors='replace').strip()}")
    elif len(failed) > json.loads(full.stdout)["failed_faces"]:
        problems.append(f"{len(failed)} failed faces, more than with full repair")
    if not info["file"]["schema"]:
        problems.append("no schema")
    named = re.search(rb"[=\s]PRODUCT\s*\(\s*(''\s*,\s*)?'[^']", file.read_bytes())  # one file has only empty names
    if named and not any(b["name"] or b["part"] for b in info["bodies"]):
        problems.append("names are missing")
    if pictures:
        name = "-".join(file.relative_to(ROOT / "benchmarks").with_suffix(".png").parts[-2:]).replace(" ", "_")
        subprocess.run([VIEWER, "render", file, "-o", pictures / name, "--size", "480x400"], capture_output=True, env=environment, check=True)
    return facts, problems


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--pictures", type=Path)
    parser.add_argument("--accept", action="store_true")
    args = parser.parse_args()
    if args.pictures:
        args.pictures.mkdir(parents=True, exist_ok=True)
    files = [f for s in ("correctness", "speed") for f in sorted((ROOT / "benchmarks" / s).rglob("*")) if f.suffix.lower() in (".step", ".stp")]
    known = json.loads(BASELINE.read_text(encoding="utf-8")) if BASELINE.exists() else {}
    found, bad = {}, 0
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(4) as pool:
        for file, (facts, problems) in zip(files, pool.map(lambda f: examine(f, folder, args.pictures), files)):
            name = file.relative_to(ROOT / "benchmarks").as_posix()
            found[name] = facts
            if not args.accept and facts != known.get(name):
                problems.append(f"changed from {known.get(name)}")
            bad += bool(problems)
            print("BAD " if problems else "ok  ", name.split("/", 1)[1], facts, *problems, sep="  ")
    gone = [] if args.accept else sorted(known.keys() - found.keys())
    bad += len(gone) + (not files)
    for name in gone:
        print("BAD ", name, "is not here")
    if args.accept and not bad:
        BASELINE.write_text(json.dumps(found, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(files)} files, {bad} problems")
    sys.exit(bool(bad))


if __name__ == "__main__":
    main()
