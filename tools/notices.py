"""Writes the licenses of everything we ship: the DLLs beside the kernel, the crates in our programs, and Rust's own library.

    python tools/notices.py FOLDER      THIRD_PARTY_NOTICES.txt and RUST_NOTICES.html

Fails if something has no license text. The few that crates.io has without one are in tools/licenses, copied from their projects.
"""
import json, os, re, shutil, subprocess, sys
from collections import namedtuple
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENV = Path(os.environ.get("SKIMVIEW_ENV", Path.home() / "miniforge3/envs/skimviewer"))
PROGRAMS = ["skimviewer", "skimview", "skimview-thumbnail", "skimview-update"]
TEXT = re.compile(r"(un)?licen[sc]e|copying|copyright|notice|ftl", re.I)
EGUI = ["ecolor", "egui", "egui-winit", "emath", "epaint"]
OURS = {name: name for name in ("accesskit", "clipboard-win", "profiling")} | dict.fromkeys(EGUI, "egui")
# Microsoft lets everybody pass these on with a program. The texts are long contracts about its compiler, and not about them.
MICROSOFT = ("ucrt", "vc14_runtime")
OCCT = "https://github.com/Open-Cascade-SAS/OCCT"
HEAD = """SkimViewer is under the MIT license. It comes with the software below, each under its own license.

OCCT is the DLLs with TK in the folder `kernel`, built from its unchanged source. You may replace them with your own builds.
The notices of Rust's own library, which is in every program, are in RUST_NOTICES.html.
"""
Entry = namedtuple("Entry", "name version license texts files", defaults=[()])


def read(files):
    return [p.read_text(encoding="utf-8", errors="replace").strip() for p in sorted(files) if p.is_file() and p.suffix.lower() not in (".docx", ".rtf", ".rs")]


def libraries(dlls):
    """Where each DLL comes from: OCCT, which `just setup` builds, or a conda package."""
    occt = {p.name.lower() for p in (ENV / "occt/bin").glob("*.dll")}
    owners = {}
    for record in (ENV / "conda-meta").glob("*.json"):
        package = json.loads(record.read_text(encoding="utf-8"))
        owners |= {Path(file).name.lower(): package for file in package["files"] if file.lower().endswith(".dll")}
    found = {}
    for dll in sorted(dlls, key=str.lower):
        if dll.lower() in occt:
            version = re.search(r'VERSION "([\d.]+)"', next((ENV / "occt").rglob("OpenCASCADEConfigVersion.cmake")).read_text())[1]
            texts = read((ENV / "occt").rglob("*LGPL*.txt"))
            found.setdefault("occt", Entry("occt", version, f"LGPL-2.1-only WITH OCCT-exception-1.0, source: {OCCT}", texts, [])).files.append(dll)
            continue
        if dll.lower() not in owners:
            sys.exit(f"nobody knows where {dll} comes from")
        package = owners[dll.lower()]
        texts = read((Path(package["extracted_package_dir"]) / "info/licenses").rglob("*"))
        found.setdefault(package["name"], Entry(package["name"], package["version"], package.get("license") or "", texts, [])).files.append(dll)
    return list(found.values())


def crates():
    """Every crate that ends up in a program. Not the ones that only run while building or testing."""
    command = ["cargo", "metadata", "--offline", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"]
    data = json.loads(subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, check=True, encoding="utf-8").stdout)
    packages, nodes = {p["id"]: p for p in data["packages"]}, {n["id"]: n for n in data["resolve"]["nodes"]}
    waiting, seen = [i for i, p in packages.items() if p["name"] in PROGRAMS and p["source"] is None], set()
    while waiting:
        this = waiting.pop()
        if this in seen or any("proc-macro" in t["kind"] for t in packages[this]["targets"]):
            continue
        seen.add(this)
        waiting += [d["pkg"] for d in nodes[this]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for p in sorted((packages[i] for i in seen if packages[i]["source"]), key=lambda p: (p["name"], p["version"])):
        texts = read(f for f in Path(p["manifest_path"]).parent.rglob("*") if TEXT.match(f.name))
        if p["name"] in OURS:
            texts += read([ROOT / f"tools/licenses/{OURS[p['name']]}.txt"])
        yield Entry(p["name"], p["version"], p["license"] or "", texts)


def entries():
    return [*libraries(p.name for p in (ROOT / "target/kernel").glob("*.dll")), *crates()]


def write(entries):
    """A list of everything, then each different text once, with the names of all it belongs to."""
    if missing := [f"{e.name} {e.version} ({e.license})" for e in entries if not e.texts]:
        sys.exit("no license text: " + ", ".join(missing))
    out, groups = [HEAD], {}
    for e in entries:
        out.append(f"{e.name} {e.version}, {e.license}" + (f"\n    {', '.join(e.files)}" if e.files else ""))
        for text in e.texts if e.name not in MICROSOFT else []:
            groups.setdefault(" ".join(text.split()), (text, []))[1].append(f"{e.name} {e.version}")
    for text, names in groups.values():
        out += ["", "=" * 100, ", ".join(names), "=" * 100, "", text]
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    folder, found = Path(sys.argv[1]), entries()
    text = write(found)
    (folder / "THIRD_PARTY_NOTICES.txt").write_text(text, encoding="utf-8", newline="\r\n")
    rust = subprocess.run(["rustc", "--print", "sysroot"], stdout=subprocess.PIPE, check=True, text=True).stdout.strip()
    shutil.copyfile(Path(rust) / "share/doc/rust/COPYRIGHT-library.html", folder / "RUST_NOTICES.html")
    print(f"{len(found)} entries, {len(text) >> 10} KB")
