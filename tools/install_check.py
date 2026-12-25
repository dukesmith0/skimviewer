"""Installs, updates and removes SkimViewer for the signed-in user, and compares what Windows knows before and after.

    python tools/install_check.py SETUP.exe PACKAGE.msi OLDER.exe    tests the first one. The second must refuse to install over it.
                                                                     The third is what to update from: the last release
The same with PACKAGE.msi SETUP.exe OLDER.msi.
Puts nothing on the screen. Does not run while SkimViewer is installed already, because it removes it at the end."""
import ctypes, os, subprocess, sys, time, winreg
from pathlib import Path

LOCAL = Path(os.environ["LOCALAPPDATA"])
APP = LOCAL / "Programs/SkimViewer"
with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders") as shell:
    MENU, DESKTOP = (Path(winreg.QueryValueEx(shell, name)[0]) for name in ("Programs", "Desktop"))
PLACES = [r"Software\Classes\.step", r"Software\Classes\.stp", r"Software\Classes\.stl", r"Software\Classes\SkimViewer.step", r"Software\Classes\SkimViewer.stl",
          r"Software\Classes\SystemFileAssociations\.step", r"Software\Classes\SystemFileAssociations\.stp", r"Software\Classes\SystemFileAssociations\.stl",
          r"Software\Classes\CLSID\{56E19C19-E431-45F8-A846-761EAC2D0D19}", r"Software\SkimViewer", r"Software\SkimViewer setup", r"Software\RegisteredApplications", "Environment",
          r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.stl\UserChoice", r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.step\UserChoice"]
UNINSTALL = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"


def tree(key):
    out = {}
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as k:
            keys, values, _ = winreg.QueryInfoKey(k)
            out[key] = None
            for i in range(values):
                name, value, kind = winreg.EnumValue(k, i)
                out[f"{key} : {name}"] = (value, kind)
            names = [winreg.EnumKey(k, i) for i in range(keys)]
    except OSError:
        return out
    for name in names:
        out |= tree(rf"{key}\{name}")
    return out


def entries():
    """What is under Apps in Windows Settings."""
    out = []
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, UNINSTALL) as k:
        for i in range(winreg.QueryInfoKey(k)[0]):
            name = winreg.EnumKey(k, i)
            with winreg.OpenKey(k, name) as one:
                try:
                    if "SkimViewer" in winreg.QueryValueEx(one, "DisplayName")[0]:
                        out.append(name)
                except OSError:
                    pass
    code = ctypes.create_unicode_buffer(39)
    while ctypes.windll.msi.MsiEnumRelatedProductsW("{0BB6D5B5-0E9E-4C7B-9C1B-5B7E3F0C2A61}", 0, out.count("the .msi"), code) == 0:
        out.append("the .msi")
    return out


def now():
    state = {}
    for place in PLACES:
        state |= tree(place)
    for folder in (APP, MENU, DESKTOP):
        state |= {f"file {p}": None for p in folder.glob("**/*" if folder == APP else "SkimViewer*")}
    if APP.exists():
        state[f"file {APP}"] = None
    state |= {f"app {e}": None for e in entries()}
    return state


def differences(a, b):
    return [f"- {k}" for k in a if k not in b] + [f"+ {k}" for k in b if k not in a] + [f"~ {k}: {a[k]} -> {b[k]}" for k in a if k in b and a[k] != b[k]]


def run(command):
    """As one line, because msiexec wants its quotes inside: OPTIONS="step stp"."""
    start = time.time()
    code = subprocess.run(command).returncode
    print(f"  {command.replace(str(package.parent), '')[:120]}: exit {code}, {time.time() - start:.1f} s")
    return code


def opens(ending):
    """What Windows does with a double click, after all of its rules."""
    text, size = ctypes.create_unicode_buffer(260), ctypes.c_uint32(260)
    return text.value if ctypes.windll.shlwapi.AssocQueryStringW(0x400, 20, ending, None, text, ctypes.byref(size)) == 0 else "nobody"


def works():
    """The command, as a new terminal finds it."""
    path = tree("Environment").get("Environment : Path", ("", 0))[0]
    found = [e for e in path.split(";") if e.lower().rstrip("\\") == str(APP).lower()]
    answer = subprocess.run([APP / "skimview.exe", "--version"], capture_output=True, encoding="utf-8").stdout.strip()
    return f"{answer}, {len(found)} times in the PATH"


package, other, older = (Path(a).resolve() for a in sys.argv[1:4])
if APP.exists() or entries():
    sys.exit("SkimViewer is installed already")
wrong = []


def check(what, right):
    print(f"  {'ok   ' if right else 'WRONG'} {what}")
    if not right:
        wrong.append(what)


def install(options=None, desktop=False, package=package):
    if package.suffix == ".msi":
        return run(f'msiexec /i "{package}" /qn /norestart' + (f' OPTIONS="{options}"' if options else "") + (" DESKTOP=1" if desktop else ""))
    return run(f'"{package}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART' + (f' /TASKS="{options}{",desktop" if desktop else ""}"' if options else ""))


def remove():
    if package.suffix == ".msi":
        return run(f'msiexec /x "{package}" /qn /norestart')
    code = run(f'"{APP / "unins000.exe"}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART')
    for _ in range(100):  # it goes on in a copy of itself
        if not APP.exists():
            break
        time.sleep(0.1)
    return code


def switches(state):
    types = [t for t in (".step", ".stp", ".stl") if rf"Software\SkimViewer\Capabilities\FileAssociations : {t}" in state]
    return [f"{t} opens with {opens(t)}" for t in types], "thumbnails:", r"Software\Classes\CLSID\{56E19C19-E431-45F8-A846-761EAC2D0D19}" in state, [k.split("\\")[-2] for k in state if k.startswith("file") and k.endswith(".lnk")]


def gone():
    left = differences(before, now())
    check(f"nothing left behind {left or ''}", not left)


if package.suffix == ".msi":  # looked up and not tried, because trying it once restarted the computer
    check("never restarts the computer", b"ReallySuppress" in package.read_bytes())
before = now()
programs = {t: opens(t) for t in (".step", ".stp", ".stl")}
print("1. everything as it is preset")
check("installs", install() == 0)
print("  on:", *switches(now()), "|", works(), "|", entries())
taken = [t for t, program in programs.items() if program != "nobody" and opens(t) != program]
check(f"takes no type from another program {taken or ''}", not taken)
check("removes", remove() == 0)
gone()

ALL = "step,stp,stl,thumbnails,command"
print("2. everything on, then an update that asks nothing, while an assistant is connected, and with the .exe also while Explorer has the DLL")
check("installs", install(ALL, desktop=True, package=older) == 0)
first = now()
print("  on:", *switches(first), "|", works())
check("opens all three types", all(opens(t).startswith("SkimViewer.") for t in programs))
assistant = subprocess.Popen([APP / "skimview.exe", "mcp"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL)
load = f"import ctypes, time; ctypes.WinDLL(r'{APP / 'skimview_thumbnail.dll'}'); " if package.suffix == ".exe" else "import time; "
explorer = subprocess.Popen([sys.executable, "-c", load + "print(flush=True); time.sleep(120)"], stdout=subprocess.PIPE)
explorer.stdout.readline()
check("refuses while an assistant is connected", install() != 0)
changed = differences(first, now())
check(f"changes nothing {changed or ''}", not changed)
assistant.kill()
assistant.wait()
check("updates", install() in (0, 3010))  # 3010: Windows deletes the old files at the next start
changed = differences(first, now())
check(f"keeps what was on {changed or ''}", not changed)
check(f"is there once {entries()}", len(entries()) == 1 and works().endswith(", 1 times in the PATH"))
explorer.kill()
explorer.wait()

print("3. the other installer over it")
check("refuses", install(package=other) != 0)
changed = differences(first, now())
check(f"changes nothing {changed or ''}", not changed)
check("removes", remove() == 0)
gone()

print("4. an update that switches most of it off")
check("installs", install(ALL, desktop=True, package=older) == 0)
check("updates", install("stl") == 0)
print("  on:", *switches(now()), "|", works())
check("only .stl is on", switches(now())[0] == [".stl opens with SkimViewer.stl"] and works().endswith(", 0 times in the PATH"))
check("removes", remove() == 0)
gone()
if package.suffix == ".exe":
    print("5. into a folder that somebody uses, with a shortcut of their own on the desktop")
    folder, shortcut = Path(os.environ["TEMP"]) / "SkimViewer check", DESKTOP / "SkimViewer.lnk"
    theirs = [folder / "kernel/mine.txt", folder / "mine.txt"] + ([] if shortcut.exists() else [shortcut])
    (folder / "kernel").mkdir(parents=True)
    for file in theirs:
        file.write_text("mine")
    check("installs", run(f'"{package}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS="stl" /DIR="{folder}"') == 0)
    check("removes", run(f'"{folder / "unins000.exe"}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART') == 0)
    for _ in range(100):
        if not (folder / "unins000.exe").exists():
            break
        time.sleep(0.1)
    check("their files are still there, and only those", all(f.exists() for f in theirs) and sum(f.is_file() for f in folder.rglob("*")) == 2)
    for file in theirs:
        file.unlink(missing_ok=True)
    (folder / "kernel").rmdir()
    folder.rmdir()
    gone()
sys.exit(f"{len(wrong)} wrong" if wrong else 0)
