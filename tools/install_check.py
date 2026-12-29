"""Installs, updates and removes SkimViewer for the signed-in user, and compares what Windows knows before and after.

    python tools/install_check.py SETUP.exe PACKAGE.msi OLDER.exe    tests the first one. The second must refuse to install over it.
                                                                     The third is what to update from: a published one
The same with PACKAGE.msi SETUP.exe OLDER.msi. With --throwaway at the end instead: updates that can restart the computer, or leave
something that only an administrator can remove. Never on a PC that somebody uses.
Puts nothing on the screen. Does not run while SkimViewer is installed already, because it removes it at the end."""
import ctypes, hashlib, json, os, shutil, subprocess, sys, tempfile, time, winreg
from pathlib import Path

LOCAL = Path(os.environ["LOCALAPPDATA"])
APP = LOCAL / "Programs/SkimViewer"
with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders") as shell:
    MENU, DESKTOP = (Path(winreg.ExpandEnvironmentStrings(winreg.QueryValueEx(shell, name)[0])) for name in ("Programs", "Desktop"))
BLOCK = Path(__file__).resolve().parent.parent / "benchmarks/generated/block.step"
PLACES = [r"Software\Classes\.step", r"Software\Classes\.stp", r"Software\Classes\.stl", r"Software\Classes\SkimViewer.step", r"Software\Classes\SkimViewer.stl",
          r"Software\Classes\SystemFileAssociations\.step", r"Software\Classes\SystemFileAssociations\.stp", r"Software\Classes\SystemFileAssociations\.stl",
          r"Software\Classes\CLSID\{56E19C19-E431-45F8-A846-761EAC2D0D19}", r"Software\SkimViewer", r"Software\SkimViewer setup", r"Software\RegisteredApplications", "Environment",
          r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.stl\UserChoice", r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.step\UserChoice"]
WINDOWLESS = Path(sys.executable).with_name("pythonw.exe")
UPGRADE_CODE = "{0BB6D5B5-0E9E-4C7B-9C1B-5B7E3F0C2A61}"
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
    names = [k.removesuffix(" : DisplayName").rsplit("\\", 1)[-1] for k, v in tree(UNINSTALL).items() if k.endswith(" : DisplayName") and "SkimViewer" in v[0]]
    return names + ["the .msi"] * len(products())


def products():
    """The product code of every .msi of ours that Windows knows."""
    out, code = [], ctypes.create_unicode_buffer(39)
    while ctypes.windll.msi.MsiEnumRelatedProductsW(UPGRADE_CODE, 0, len(out), code) == 0:
        out.append(code.value)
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


def knock(process, environment):
    """Somebody who does not want to wait opens a file again and again. It ends at once, or the update could not go on."""
    for _ in range(6):
        if process.poll() is None:
            try:
                subprocess.run([APP / "skimviewer.exe", BLOCK], env=environment, timeout=20)
            except OSError:
                pass  # it is just being replaced
            time.sleep(0.5)


def update(damaged=False, meanwhile=None, program=None):
    """What happens after a click on Update, once the installer is downloaded: a copy of skimview-update.exe waits until SkimViewer
    is closed, installs what is beside it, and opens the app again. Returns its exit code, and why there was no update, as it told the app.
    `program` is the one that does it. Otherwise the new one, because nobody can repair it once it is published."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        own = Path(folder) / "SkimViewer update"
        own.mkdir()
        shutil.copy(program or UPDATER, own / "SkimViewer update.exe")
        shutil.copy(package, own / ("SkimViewer.msi" if package.suffix == ".msi" else "SkimViewer-setup.exe"))
        (own.parent / "settings.json").write_text(json.dumps({"reopen": {"files": [], "tab": 0, "version": [0, 0, 0]}}))
        checked = "0" * 64 if damaged else hashlib.sha256(package.read_bytes()).hexdigest()
        start = time.time()
        environment = os.environ | {"SKIMVIEW_CACHE": f"{folder}\\cache"}
        process = subprocess.Popen([own / "SkimViewer update.exe", "install", APP, checked], cwd=own, env=environment)
        if meanwhile:
            meanwhile(process, environment)
        code = process.wait()
        ask = f"@(Get-CimInstance Win32_Process -Filter \"Name='skimviewer.exe'\" | Where-Object ExecutablePath -eq '{APP / 'skimviewer.exe'}' | Select-Object ProcessId, CommandLine) | ConvertTo-Json"
        answer = json.loads(subprocess.run(["powershell", "-NoProfile", "-Command", ask], capture_output=True, encoding="utf-8").stdout or "[]")
        opened = answer if isinstance(answer, list) else [answer]  # one alone comes without a list
        for _ in range(400):  # the app deletes what the update needed, as soon as the message about it is gone
            if not own.exists():
                break
            time.sleep(0.1)
        check("opens the app again, once, and nothing is left of the update", len(opened) == 1 and not own.exists())
        for app in opened:
            subprocess.run(["powershell", "-NoProfile", "-Command", f"Stop-Process -Id {app['ProcessId']} -Force -PassThru | Wait-Process"], capture_output=True)
        why = opened[0]["CommandLine"].partition("--update-failed")[2].strip(' "') if opened else "?"
        print(f"  skimview-update.exe: exit {code}, {time.time() - start:.1f} s. {why}")
        return code, why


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


def remove(package=package):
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


def files():
    return {str(p.relative_to(APP)): hashlib.sha256(p.read_bytes()).hexdigest() for p in APP.rglob("*") if p.is_file()}


def other_than(wanted):
    """What differs from the files of one version, without what Inno Setup keeps for itself."""
    there = files()
    return [name for name in wanted.keys() | there.keys() if wanted.get(name) != there.get(name) and not name.startswith("unins000")]


def updated():
    """Everything in Windows is as it was before, and the program has the files of the new version and no other."""
    changed = [d for d in differences(first, now()) if not d[2:].startswith(f"file {APP}\\")]
    check(f"keeps what was on {changed or ''}", not changed)
    differ = other_than(new)
    check(f"has exactly the files of the new version {differ or ''}", not differ)


def once_and_removable(like, version):
    """The files of one version and nothing else, one entry, and Windows can remove it when the downloaded package was deleted since."""
    differ = other_than(like)
    check(f"has exactly the files of {version} {differ or ''}", not differ)
    check(f"is there once {entries()} {products()}", len(entries()) == 1 and works() == f"skimview {version}, 1 times in the PATH")
    read = subprocess.run([APP / "skimview.exe", "inspect", BLOCK, "--json"], capture_output=True, encoding="utf-8")
    check("opens a STEP file", read.returncode == 0 and json.loads(read.stdout)["bodies"] == 1)
    for file in (older, package):
        file.rename(f"{file}.away")
    for code in products():
        check("removes", run(f"msiexec /x {code} /qn /norestart") == 0)
    for file in (older, package):
        Path(f"{file}.away").rename(file)
    gone()


def explorer():
    """Something with the DLL for the thumbnails, as Explorer has it for a while after it showed one."""
    process = subprocess.Popen([WINDOWLESS, "-c", f"import ctypes, time; ctypes.WinDLL(r'{APP / 'skimview_thumbnail.dll'}'); print(flush=True); time.sleep(300)"], stdout=subprocess.PIPE)
    process.stdout.readline()
    return process


def mcp():
    """Windows Installer presses Ctrl+C in the console of whoever uses the files, so this has none. The script would stop too."""
    return subprocess.Popen([APP / "skimview.exe", "mcp"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, creationflags=subprocess.DETACHED_PROCESS)


def end(process):
    process.kill()
    process.wait()


kept = tempfile.TemporaryDirectory()
UPDATER = Path(kept.name) / "skimview-update.exe"


if package.suffix == ".msi":  # looked up and not tried, because trying it once restarted the computer
    check("never restarts the computer", b"ReallySuppress" in package.read_bytes())
before = now()
programs = {t: opens(t) for t in (".step", ".stp", ".stl")}
if sys.argv[4:] == ["--throwaway"]:
    print("administrator" if ctypes.windll.shell32.IsUserAnAdmin() else "not an administrator")
    older, package = (Path(shutil.copy(p, tempfile.mkdtemp())) for p in (older, package))
    clean = {}
    for version in (older, package):
        check("installs", install("command", package=version) == 0)
        clean[version] = files(), works().split(",")[0].split()[-1]
        shutil.copy(APP / "skimview-update.exe", UPDATER)  # the last one is the new one
        check("removes", remove(version) == 0)
        gone()
    print("A. an update while Explorer has the DLL")
    check("installs", install("step,stp,stl,thumbnails,command", package=older) == 0)
    first, product = now(), products()
    holder = explorer()
    code = install(package=package)
    print("  the process with the DLL is", "still there" if holder.poll() is None else "gone")
    end(holder)
    changed = differences(first, now())
    check(f"updates, or fails and changes nothing {changed or ''}", code in (0, 3010) or code == 1603 and not changed and products() == product)
    once_and_removable(*clean[older if code == 1603 else package])
    for inside in (False, True):
        print("B. an update that fails halfway: the last file cannot be replaced" + (", from inside the app and while Explorer has the DLL" if inside else ""))
        check("installs", install("step,stp,stl,thumbnails,command", package=older) == 0)
        first, product = now(), products()
        protected = {APP / "kernel": "(DC)", APP / "kernel/skimview-kernel.exe": "(DE,WD,AD)"}
        for path, rights in protected.items():
            subprocess.run(["icacls", path, "/deny", f"*S-1-1-0:{rights}"], check=True, stdout=subprocess.DEVNULL)
        if inside:
            holder = explorer()
            check("says so", update() == (1, "the installer did not finish"))
            end(holder)
        else:
            check("fails", install(package=package) == 1603)
        for path in protected:
            subprocess.run(["icacls", path, "/remove:d", "*S-1-1-0"], check=True, stdout=subprocess.DEVNULL)
        changed = differences(first, now())
        check(f"changes nothing {changed or ''}", not changed and products() == product)
        once_and_removable(*clean[older])
    sys.exit(f"{len(wrong)} wrong" if wrong else 0)

print("1. everything as it is preset")
check("installs", install() == 0)
print("  on:", *switches(now()), "|", works(), "|", entries())
new = {name: sum for name, sum in files().items() if not name.startswith("unins000")}
shutil.copy(APP / "skimview-update.exe", UPDATER)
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
assistant = mcp()
holder = explorer() if package.suffix == ".exe" else None
check("refuses while an assistant is connected", install() not in (0, 3010))  # 3010: installed, but Windows wants a restart
changed = differences(first, now())
check(f"changes nothing {changed or ''}", not changed)
end(assistant)
check("updates", install() in (0, 3010))  # 3010: Windows deletes the old files at the next start
updated()
check(f"is there once {entries()}", len(entries()) == 1 and works().endswith(", 1 times in the PATH"))
if holder:
    end(holder)

print("3. the other installer over it")
first = now()
check("refuses", install(package=other) not in (0, 3010))
changed = differences(first, now())
check(f"changes nothing {changed or ''}", not changed)
check("removes", remove() == 0)
gone()

print("4. an update that switches most of it off")
check("installs", install(ALL, desktop=True, package=older) == 0)
check("updates", install("stl") == 0)
print("  on:", *switches(now()), "|", works())
check("only .stl is on", switches(now())[0] == [".stl opens with SkimViewer.stl"] and works().endswith(", 0 times in the PATH"))
check("the shortcut on the desktop is gone", not (DESKTOP / "SkimViewer.lnk").exists())
check("removes", remove() == 0)
gone()

print("5. an update from inside the app, while Explorer has the DLL")
check("installs", install(ALL, desktop=True, package=older) == 0)
first, old, product = now(), files(), products()
assistant, holder = mcp(), explorer()


def unchanged():
    changed = differences(first, now()) + [name for name in old.keys() | files().keys() if old.get(name) != files().get(name)]
    check(f"changes nothing {changed or ''}", not changed and products() == product)


check("refuses while an assistant is connected", update(meanwhile=knock) == (1, "another window or an assistant is still using it"))
end(assistant)
unchanged()
check("refuses another file than the one that was checked", update(damaged=True) == (1, "the download is damaged"))
unchanged()
if package.suffix == ".exe":  # what an .msi does then is in --throwaway
    with open(APP / "step-file.ico", "rb"):  # by then other files are replaced
        check("says so when it fails halfway", update() == (1, "the installer did not finish"))
    unchanged()
check("updates", update() == (0, ""))
check("which Explorer did not have to end for", holder.poll() is None)
end(holder)
updated()
check(f"is there once {entries()}", len(entries()) == 1 and works().endswith(", 1 times in the PATH"))
check("removes", remove() == 0)
gone()
check("installs", install(ALL, desktop=True, package=older) == 0)
check("updates with the program that people have for it", update(program=APP / "skimview-update.exe") == (0, "") and not other_than(new))
check("removes", remove() == 0)
gone()
check("installs", install(ALL, desktop=True, package=older) == 0)
code, why = update(meanwhile=knock)
differ = other_than(new if code == 0 else old)
check(f"is one whole version if somebody opens files meanwhile, {'the new one' if code == 0 else 'the old one, because ' + why} {differ or ''}", not differ and len(entries()) == 1)
check("removes", remove() == 0)
gone()
if package.suffix == ".exe":
    print("6. into a folder that somebody uses, with a shortcut of their own on the desktop")
    folder, shortcut = Path(os.environ["TEMP"]) / "SkimViewer check", DESKTOP / "SkimViewer.lnk"
    theirs = [folder / "kernel/mine.txt", folder / "mine.txt"] + ([] if shortcut.exists() else [shortcut])
    (folder / "kernel").mkdir(parents=True)
    for file in theirs:
        file.write_text("mine")
    for updates in (False, True):
        check("installs", run(f'"{package}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS="stl" /DIR="{folder}"') == 0)
        if updates:
            (folder / "kernel/FreeImage.dll").write_text("what 0.1.0 had")
            check("updates", run(f'"{package}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS="stl" /DIR="{folder}"') == 0)
        check("removes", run(f'"{folder / "unins000.exe"}" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART') == 0)
        for _ in range(100):
            if not (folder / "unins000.exe").exists():
                break
            time.sleep(0.1)
        check("their files are still there, and only those", all(f.exists() for f in theirs) and sum(f.is_file() for f in folder.rglob("*")) == 2)
        if theirs[2:]:  # an update takes a shortcut with that name for its own
            theirs.pop().unlink(missing_ok=True)
        elif not updates:
            break
    for file in theirs:
        file.unlink(missing_ok=True)
    (folder / "kernel").rmdir()
    folder.rmdir()
    gone()
sys.exit(f"{len(wrong)} wrong" if wrong else 0)
