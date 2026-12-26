"""Makes the owner's keys, and publishes the release that a tag has prepared. Only for the owner, in a terminal of their own,
because it asks for a password. Neither the keys nor their passwords ever belong on GitHub, or into this folder.

    python tools/release.py new-keys FOLDER         once: two keys, the one to use and a spare. Shows their public halves, which
                                                    go into crates/update/src/signature.rs
    python tools/release.py publish VERSION KEY     checks the draft, signs it, and publishes it after one more question
    python tools/release.py test                    signs something with a key that it makes and throws away
"""
import getpass, hashlib, json, os, re, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPOSITORY = "dukesmith0/skimviewer"
SUMS, SIGNATURE = "SHA256SUMS.txt", "SHA256SUMS.txt.sig"
FILES = {"SkimViewer-setup.exe", "SkimViewer.msi", "SkimViewer-portable.zip", SUMS}
KEYS = "crates/update/src/signature.rs"
# What stands before the two numbers of a public key for this curve
PUBLIC = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d03010703420004")


def openssl(*args, password=None, **more):
    tool = Path(os.environ.get("SKIMVIEW_ENV", Path.home() / "miniforge3/envs/skimviewer")) / "Library/bin/openssl.exe"
    done = subprocess.run([tool, *args], capture_output=True, env=os.environ | {"SKIMVIEW_PASSWORD": password or ""}, **more)
    if done.returncode:
        sys.exit(f"openssl {args[0]} fails. Is the password right? {done.stderr.decode(errors='replace')[:300]}")
    return done.stdout


def new_key(file, password):
    """The unprotected key never touches the disk."""
    key = openssl("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256")
    file.write_bytes(openssl("pkcs8", "-topk8", "-scrypt", "-v2", "aes-256-cbc", "-passout", "env:SKIMVIEW_PASSWORD", input=key, password=password))


def public(file, password):
    key = openssl("pkey", "-in", file, "-passin", "env:SKIMVIEW_PASSWORD", "-pubout", "-outform", "DER", password=password)
    assert key.startswith(PUBLIC) and len(key) == len(PUBLIC) + 64, "not a key for this curve"
    return key[len(PUBLIC):].hex()


def message(version, sums):
    """What is signed. crates/update/src/signature.rs puts the same together."""
    return f"SkimViewer {version}\n".encode() + sums


def sign(file, password, signed):
    der = openssl("dgst", "-sha256", "-sign", file, "-passin", "env:SKIMVIEW_PASSWORD", input=signed, password=password)
    at, out = 2, b""
    for _ in range(2):  # two numbers, each with its kind and its length before it
        assert der[at] == 2
        length = der[at + 1]
        out += int.from_bytes(der[at + 2:at + 2 + length], "big").to_bytes(32, "big")
        at += 2 + length
    return out.hex()


def right(key, signature, signed):
    """As the program will see it: from the public half and the two numbers alone."""
    def number(half):
        half = half.lstrip(b"\0")
        half = b"\0" + half if half[0] & 0x80 else half
        return bytes([2, len(half)]) + half
    raw = bytes.fromhex(signature)
    der = number(raw[:32]) + number(raw[32:])
    with tempfile.TemporaryDirectory() as folder:
        (Path(folder) / "key").write_bytes(PUBLIC + bytes.fromhex(key))
        (Path(folder) / "signature").write_bytes(bytes([0x30, len(der)]) + der)
        tool = Path(os.environ.get("SKIMVIEW_ENV", Path.home() / "miniforge3/envs/skimviewer")) / "Library/bin/openssl.exe"
        return subprocess.run([tool, "dgst", "-sha256", "-verify", "key", "-keyform", "DER", "-signature", "signature"], input=signed, capture_output=True, cwd=folder).returncode == 0


def gh(*args):
    tool = shutil.which("gh") or sys.exit("GitHub's program gh is not on the PATH")
    done = subprocess.run([tool, *args], capture_output=True, encoding="utf-8")
    if done.returncode:
        sys.exit(f"gh {' '.join(map(str, args[:3]))} fails: {done.stderr.strip()[:600]}")
    return done.stdout


def new_keys(folder):
    folder = Path(folder).resolve()
    if folder.is_relative_to(ROOT):
        sys.exit("Not in here: this folder goes to GitHub")
    folder.mkdir(parents=True, exist_ok=True)
    files = [folder / "skimviewer-release-key.pem", folder / "skimviewer-spare-key.pem"]
    for file in files:
        if file.exists():
            sys.exit(f"{file} is there already. Without it, nobody could update any more, so it stays")
    shown = []
    for file in files:
        password = getpass.getpass(f"Password for {file.name}, 12 letters or more: ")
        if len(password) < 12 or password != getpass.getpass("Once more: "):
            sys.exit("Too short, or not the same twice. Start again" + (f", after deleting {files[0]}" if shown else ""))
        new_key(file, password)
        shown.append(public(file, password))
    print(f"\nMade {files[0]}\n and {files[1]}\n\nTheir public halves, for {KEYS}. Everybody may see them:\n")
    print(*shown, sep="\n")
    print("\nNow copy the spare key to another place, such as a USB stick in a drawer, and delete it here. Write down both passwords."
          "\nWhoever has a key and its password can send an update to everybody. If both keys are lost, nobody gets updates any more.")


def keys_in(source):
    return re.findall(r'"([0-9a-f]{128})"', source.split("const KEYS")[1].split(";\n")[0])


def known(tag):
    """The keys that this version takes updates from. None if it takes every one."""
    if tag == "v0.1.0":
        return None
    done = subprocess.run([shutil.which("gh"), "api", f"repos/{REPOSITORY}/contents/{KEYS}?ref={tag}", "-H", "Accept: application/vnd.github.raw"], capture_output=True, encoding="utf-8")
    if done.returncode:
        sys.exit(f"GitHub does not show {KEYS} of {tag}: {done.stderr.strip()[:300]}")
    return keys_in(done.stdout)


def number(tag):
    return [int(n) for n in tag.removeprefix("v").split(".")]


def publish(version, key):
    tag, key = f"v{version}", Path(key).resolve()
    release = json.loads(gh("release", "view", tag, "--repo", REPOSITORY, "--json", "isDraft,assets"))
    if not release["isDraft"]:
        sys.exit(f"{tag} is published already, and nobody can change it")
    if (names := {a["name"] for a in release["assets"]} - {SIGNATURE}) != FILES:
        sys.exit(f"The draft must have exactly {sorted(FILES)}, and has {sorted(names)}")
    # The tag as this PC knows it. On GitHub, whoever gets into the account could move it to a commit of their own
    commit = subprocess.run(["git", "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}"], capture_output=True, text=True, cwd=ROOT).stdout.strip()
    if not commit:
        sys.exit(f"The tag {tag} was not made in this folder, so nothing here says which commit is the right one")
    with tempfile.TemporaryDirectory() as folder:
        folder = Path(folder)
        gh("release", "download", tag, "--repo", REPOSITORY, "--dir", str(folder))
        sums = (folder / SUMS).read_bytes()
        listed = dict(reversed(line.split("  ")) for line in sums.decode().splitlines())
        if listed != {name: hashlib.sha256((folder / name).read_bytes()).hexdigest() for name in FILES - {SUMS}}:
            sys.exit("The files are not those of the list")
        for name in sorted(FILES):
            gh("attestation", "verify", str(folder / name), "--repo", REPOSITORY, "--signer-workflow", f"{REPOSITORY}/.github/workflows/build.yml",
               "--source-ref", f"refs/tags/{tag}", "--source-digest", commit, "--deny-self-hosted-runners")
        print(f"All {len(FILES)} files were made by GitHub from the tag {tag}, commit {commit[:7]}, and are as they were then")

        password = getpass.getpass(f"Password for {key.name}: ")
        mine, signed = public(key, password), message(version, sums)
        last = json.loads(gh("release", "view", "--repo", REPOSITORY, "--json", "tagName"))["tagName"]
        for other in (tag, last):
            if (keys := known(other)) is not None and mine not in keys:
                sys.exit(f"{other} does not know this key, so it would refuse the update")
        signature = sign(key, password, signed)
        if not right(mine, signature, signed):
            sys.exit("The signature is wrong")
        # Asked before the signature leaves this PC: with it, whoever gets into the account could publish
        if input(f"Publish it for everybody? Nobody can change it afterwards. Type {version} for yes: ").strip() != version:
            sys.exit("Not published. The draft stays as it is")
        (folder / SIGNATURE).write_text(signature + "\n", newline="\n")
        gh("release", "upload", tag, str(folder / SIGNATURE), "--repo", REPOSITORY, "--clobber")
    # The app only looks at the latest. A patch for an old version must not hide a newer one
    gh("release", "edit", tag, "--repo", REPOSITORY, "--draft=false", f"--latest={str(number(tag) > number(last)).lower()}")
    print(f"Published: https://github.com/{REPOSITORY}/releases/tag/{tag}")


def test():
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "key.pem"
        new_key(file, "correct horse")
        assert b"ENCRYPTED" in file.read_bytes().splitlines()[0], "the key is not protected"
        key = public(file, "correct horse")
        for i in range(20):  # a number that starts with zeros or with a high bit is written in another way
            signed = message(f"1.2.{i}", b"a list")
            signature = sign(file, "correct horse", signed)
            assert len(signature) == 128 and right(key, signature, signed), signature
            assert not right(key, signature, message(f"1.3.{i}", b"a list")), "an old release that is sold as a new one"
    assert number("v0.10.0") > number("v0.9.1") > number("v0.9.0")
    assert len(keys_in((ROOT / KEYS).read_text(encoding="utf-8"))) == 2, "publish cannot read the keys of the program"
    print("ok")


if __name__ == "__main__":
    commands = {("new-keys", 1): new_keys, ("publish", 2): publish, ("test", 0): test}
    command = commands.get((sys.argv[1] if len(sys.argv) > 1 else "", len(sys.argv) - 2))
    command(*sys.argv[2:]) if command else sys.exit(__doc__)
