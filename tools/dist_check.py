"""Does the folder that people install work on a PC that has nothing of ours?    python tools/dist_check.py FOLDER"""
import json, os, re, struct, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUNTIME = re.compile(rb"(?:vcruntime|msvcp|concrt|vcomp)\d+[a-z0-9_]*\.dll", re.I)


def missing(folder):
    """Microsoft's runtime DLLs that a program asks for and that are not beside it. Many PCs have them, but not all."""
    out = []
    for program in [*folder.rglob("*.exe"), *folder.rglob("*.dll")]:
        for name in {m.decode().lower() for m in RUNTIME.findall(program.read_bytes())}:
            if not (program.parent / name).exists():
                out.append(f"{program.name} needs {name}")
    return out


def unprotected(folder):
    """Programs that Windows cannot defend as well as it could, if a damaged file ever gets the better of them."""
    wanted = {0x20: "ASLR with 64 bits", 0x40: "ASLR", 0x100: "DEP", 0x4000: "Control Flow Guard"}
    out = []
    for program in [*folder.rglob("*.exe"), *folder.rglob("*.dll")]:
        data = program.read_bytes()
        has = struct.unpack_from("<H", data, struct.unpack_from("<I", data, 60)[0] + 94)[0]
        lacks = [name for bit, name in wanted.items() if not has & bit]
        if program.parent.name == "kernel" and lacks == ["Control Flow Guard"]:  # it makes the kernel 7 % slower
            continue
        if lacks:
            out.append(f"{program.name} lacks {', '.join(lacks)}")
    return out


def run(folder):
    """Reads a STEP file with nothing but Windows in the PATH, from a folder with a space and an umlaut in its name."""
    windows = Path(os.environ["SystemRoot"])
    with tempfile.TemporaryDirectory(prefix="skimview größe ") as other:
        env = {"SystemRoot": str(windows), "PATH": str(windows / "System32"), "TEMP": other, "TMP": other, "SKIMVIEW_CACHE": other}
        done = subprocess.run([folder / "skimview.exe", "inspect", ROOT / "benchmarks/generated/block.step", "--json"], cwd=other, env=env, capture_output=True, encoding="utf-8")
        if done.returncode or json.loads(done.stdout)["bodies"] != 1:
            return [f"skimview does not work alone: {done.stdout}{done.stderr}"]
    return []


def unlisted(folder):
    """An update that fails brings back the old files, but only those that skimview-update.exe knows, and all of the kernel."""
    known = (ROOT / "crates/update/src/install.rs").read_text(encoding="utf-8")
    beside = [p for p in folder.iterdir() if p.is_file()] + [p for p in (folder / "kernel").iterdir() if p.is_dir()]
    return [f"FILES in crates/update/src/install.rs needs {p.name}" for p in beside if f'"{p.name}"' not in known]


if __name__ == "__main__":
    folder = Path(sys.argv[1]).resolve()
    if problems := missing(folder) + unprotected(folder) + unlisted(folder) + run(folder):
        sys.exit("\n".join(problems))
    print(f"{folder.name}: {len(list(folder.rglob('*')))} files, {sum(p.stat().st_size for p in folder.rglob('*')) / 1e6:.0f} MB, works alone")
