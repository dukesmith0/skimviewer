"""Makes a worktree with a branch of its own beside the main folder, and copies built dependencies into it.

    python tools/worktree.py NAME       ../skimviewer-NAME with the branch NAME, from the commit of the main folder

They come from whichever folder of this repository has built the most of them with the same versions and settings. Our own
crates are left out: cargo goes by the time of a file, and could take another branch's code for this one's.
"""
import msvcrt, re, subprocess, sys, time, tomllib
from pathlib import Path

SETTINGS = ("Cargo.lock", "Cargo.toml", "rust-toolchain.toml", ".cargo/config.toml")  # with others, cargo would build most of it again


def settings(folder):
    return [(folder / name).read_bytes() if (folder / name).is_file() else None for name in SETTINGS]


def built(folder, profile):
    """How many libraries are ready there. Clippy leaves none, and a build that has just begun only a few."""
    return len(list((folder / "target" / profile / "build").glob("*/*/out/*.rlib")))


def lock(folder):
    """Takes cargo's own lock, so that nobody builds in there during the copy. Windows gives it back when the file is closed."""
    file = open(folder / ".cargo-build-lock", "rb")
    waits = False
    while True:
        try:
            msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
            return file
        except OSError:
            if not waits:
                print(f"Waiting for the build in {folder}", flush=True)
            waits = True
            time.sleep(0.5)


def copy(source, target, ours):
    """False if it did not work. Cargo trusts what it finds, so half a copy never gets the name it looks for."""
    with lock(source):
        done = subprocess.run(["robocopy", source / "build", target / "build.part", "/E", "/MT:16", "/R:1", "/W:1", "/XD", *ours, "/NFL", "/NDL", "/NJH", "/NJS", "/NP"])
    if done.returncode >= 8:  # less is no error
        return False
    (target / "build.part").rename(target / "build")
    return True


def main(name):
    if not re.fullmatch(r"\w[\w.-]{0,39}", name):
        sys.exit("The name becomes a folder and a branch: at most 40 letters, digits, - _ and .")  # link.exe opens no path of over 260 characters
    listed = subprocess.run(["git", "worktree", "list", "--porcelain"], cwd=Path(__file__).parent, check=True, capture_output=True, encoding="utf-8").stdout
    folders = [Path(line.removeprefix("worktree ")) for line in listed.splitlines() if line.startswith("worktree ")]  # the main one is first
    new = folders[0].with_name(f"{folders[0].name}-{name}")
    if new.exists():
        sys.exit(f"{new} is there already")  # git would refuse too, but only after it has made the branch
    if made := subprocess.run(["git", "-C", folders[0], "worktree", "add", new, "-b", name]).returncode:
        sys.exit(made)
    ours = [package["name"] for package in tomllib.loads((new / "Cargo.lock").read_text(encoding="utf-8"))["package"] if "source" not in package]
    same = [folder for folder in folders if settings(folder) == settings(new)]
    for profile, what in ("debug", "test"), ("release", "release"):
        source = max(same, key=lambda folder: built(folder, profile), default=None)
        if not source or not built(source, profile):
            print(f"No folder has a {what} build with this Cargo.lock and these settings, so the first one here takes some minutes")
        elif copy(source / "target" / profile, new / "target" / profile, ours):
            print(f"Dependencies of the {what} build: copied from {source}")
        else:
            print(f"Dependencies of the {what} build: not copied, so the first one here takes some minutes")
    print(f"Ready: {new}")


if __name__ == "__main__":
    main(sys.argv[1]) if len(sys.argv) == 2 else sys.exit(__doc__)
