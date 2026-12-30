"""Opens every file in benchmarks/correctness and benchmarks/speed and compares it with the first reviewed run.

    python benchmarks/correctness_check.py [--pictures FOLDER] [--accept] [--only correctness] [--program FOLDER]

--pictures draws every model, to be looked at. --accept records the numbers; only after looking at the pictures.
--only takes one of the two folders: GitHub has the NIST files, but not the owner's. --program is an unpacked SkimViewer,
otherwise `just build` runs first, so that this never checks an older build.
"""
import argparse, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "benchmarks/reviewed.json"  # numbers only, no geometry


def examine(file, folder, pictures, viewer, kernel):
    """What we can say about one file, and what is wrong with it."""
    environment = os.environ | {"SKIMVIEW_CACHE": str(folder)}
    inspect = lambda *more: subprocess.run([viewer, "inspect", file, "--json", *more], capture_output=True, env=environment)
    first = inspect()
    if first.returncode:
        return {}, [f"does not open: {first.stderr.decode(errors='replace').strip()}"]
    info = json.loads(first.stdout)
    parts, bodies = (json.loads(inspect("--expand", group, "--limit", "1000000").stdout)["list"] for group in ("parts", "bodies"))
    full = subprocess.run([kernel, "bench", file, "--repair", "full"], capture_output=True)
    # Counted per shape, as the kernel does, and not per placed body.
    failed = sum(p.get("failed_faces", 0) for p in parts)
    facts = {
        "bodies": info["bodies"], "shapes": info["different_parts"], "faces": sum(p["faces"] for p in parts),
        "failed_faces": failed, "warnings": info.get("warnings", []), "colors": sorted({b["color"] for b in bodies if "color" in b}),
        "envelope": [round(float(v), 5) for v in info["envelope"]["size"]],
        "volume": info["whole"]["volume"], "area": info["whole"]["area"],  # or why not
    }
    problems = []
    if len(first.stdout) > 2048:
        problems.append(f"the summary has {len(first.stdout)} bytes")
    if full.returncode:
        problems.append(f"full repair fails: {full.stderr.decode(errors='replace').strip()}")
    elif failed > json.loads(full.stdout)["failed_faces"]:
        problems.append(f"{failed} failed faces, more than with full repair")
    if not info["file"].get("format"):
        problems.append("no schema")
    named = re.search(rb"[=\s]PRODUCT\s*\(\s*(''\s*,\s*)?'[^']", file.read_bytes())  # one file has only empty names
    if named and not any("name" in entry for entry in parts + bodies):
        problems.append("names are missing")
    if pictures:
        name = "-".join(file.relative_to(ROOT / "benchmarks").with_suffix(".png").parts[-2:]).replace(" ", "_")
        subprocess.run([viewer, "render", file, "-o", pictures / name, "--size", "480x400"], capture_output=True, env=environment, check=True)
    return facts, problems


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--pictures", type=Path)
    parser.add_argument("--accept", action="store_true")
    parser.add_argument("--only", choices=("correctness", "speed"))
    parser.add_argument("--program", type=Path)
    args = parser.parse_args()
    if args.only and args.accept:
        parser.error("--accept records both folders, or the other one would be lost")
    viewer, kernel = (args.program / p for p in ("skimview.exe", "kernel/skimview-kernel.exe")) if args.program else (ROOT / "target" / p for p in ("release/skimview.exe", "kernel/skimview-kernel.exe"))
    if not args.program:
        subprocess.run(["just", "build"], cwd=ROOT, check=True)
    if args.pictures:
        args.pictures.mkdir(parents=True, exist_ok=True)
    files = [f for s in ([args.only] if args.only else ("correctness", "speed")) for f in sorted((ROOT / "benchmarks" / s).rglob("*")) if f.suffix.lower() in (".step", ".stp")]
    known = json.loads(BASELINE.read_text(encoding="utf-8")) if BASELINE.exists() else {}
    known = {name: facts for name, facts in known.items() if name.startswith(args.only or "")}
    found, bad = {}, 0
    with tempfile.TemporaryDirectory() as folder, ThreadPoolExecutor(4) as pool:
        for file, (facts, problems) in zip(files, pool.map(lambda f: examine(f, folder, args.pictures, viewer, kernel), files)):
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
