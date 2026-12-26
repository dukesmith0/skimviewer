"""Fails if any of our programs opens a TCP or UDP endpoint, or is built to be able to. Only skimview-update.exe may, and
nothing may start that one unless somebody has switched that on. This check never lets it run. And while it installs a new
version, all others have to end at once.

    python tools/network_check.py
"""
import ctypes, json, os, shutil, struct, subprocess, sys, tempfile, threading, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RELEASE = ROOT / "target/release"
OURS = [RELEASE / "skimview.exe", RELEASE / "skimviewer.exe", RELEASE / "skimview_thumbnail.dll", ROOT / "target/kernel/skimview-kernel.exe"]
UPDATER = RELEASE / "skimview-update.exe"
LIBRARIES = ("ws2_32", "wsock32", "winhttp", "wininet", "mswsock", "webio", "websocket", "urlmon", "msquic")


def imports(program):
    """The names of the DLLs that a program loads, from its import table."""
    data = program.read_bytes().lower()
    return [name for name in LIBRARIES if name.encode() + b".dll" in data]


def endpoints(pids):
    lines = subprocess.run(["netstat", "-ano"], capture_output=True, text=True).stdout.splitlines()
    return [line for line in lines if line.split() and line.split()[-1] in pids]


def pids():
    lines = subprocess.run(["tasklist", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout.splitlines()
    rows = [line.strip('"').split('","') for line in lines]
    return {row[1] for row in rows if row[0].lower().startswith("skimview")}


def windows():
    """The processes of this very app, not of another copy that somebody uses."""
    ask = f"Get-Process skimviewer -ErrorAction SilentlyContinue | Where-Object Path -eq '{OURS[1]}' | ForEach-Object Id"
    return subprocess.run(["powershell", "-NoProfile", "-Command", ask], capture_output=True, text=True).stdout.split()


def watch(work):
    """Looks at every process of ours, again and again, while the work runs."""
    seen, found, done = set(), [], threading.Event()

    def look():
        while not done.is_set():
            now = pids()
            seen.update(now)
            found.extend(endpoints(now))

    watcher = threading.Thread(target=look)
    watcher.start()
    try:
        work()
    finally:
        done.set()
        watcher.join()
    return seen, found


def load_and_render():
    """Long enough to be looked at many times: no cache, so the kernel runs each time."""
    model = next((m for m in [ROOT / "benchmarks/generated/bodies_1000_unique.step"] if m.exists()), ROOT / "benchmarks/generated/nested_boxes.step")
    with tempfile.TemporaryDirectory() as folder:
        environment = os.environ | {"SKIMVIEW_CACHE": folder}
        subprocess.run([OURS[0], "render", model, "-o", Path(folder) / "a.png"], check=True, capture_output=True, env=environment)
    with tempfile.TemporaryDirectory() as folder:
        environment = os.environ | {"SKIMVIEW_CACHE": folder}
        start = {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "check", "version": "1"}}
        look = {"name": "render", "arguments": {"file": model.name}}
        lines = [
            {"id": 1, "method": "initialize", "params": start}, {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/call", "params": look}, {"id": 3, "method": "tools/call", "params": look},
        ]
        server = subprocess.Popen([OURS[0], "mcp", "--allow", model.parent], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=environment)
        for line in lines:
            server.stdin.write(json.dumps({"jsonrpc": "2.0"} | line).encode() + b"\n")
            server.stdin.flush()
            if "id" in line and b'"result"' not in server.stdout.readline():
                sys.exit(f"the MCP server did not answer {line}")
        server.stdin.close()
        server.wait(10)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        # Whoever reads the command's output must not have to wait until the window is closed.
        environment = os.environ | {"SKIMVIEW_CACHE": str(Path(folder) / "cache")}
        if windows():
            sys.exit("the release build is open already. Close its window first")
        subprocess.run([OURS[0], "open", model], capture_output=True, check=True, timeout=5, env=environment)
        time.sleep(8)  # time to load everything
        one = windows()
        # The second time, the window that is there takes the file, over a named pipe and not over a network.
        subprocess.run([OURS[0], "open", model.with_name("block.step"), model.with_name("cone.step")], capture_output=True, check=True, timeout=5, env=environment)
        time.sleep(3)
        both = windows()
        for app in both:
            subprocess.run(["taskkill", "/F", "/PID", app], check=True, capture_output=True)
        if len(one) != 1 or both != one:
            sys.exit(f"there should be one window for all files, not {one} and then {both}")


def started(cases):
    """How many programs the app starts with each of these settings. Windows counts them, so that none is over too soon to
    be seen. In place of the one that goes online there is one of Windows' own, which does not."""
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.CreateJobObjectW.restype = ctypes.c_void_p
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        apps = []
        for number, settings in enumerate(cases):
            here = Path(folder) / str(number)
            here.mkdir()
            shutil.copy(OURS[1], here)
            shutil.copy(Path(os.environ["SystemRoot"]) / "System32/hostname.exe", here / UPDATER.name)
            (here / "settings.json").write_text(json.dumps(settings))
            job = ctypes.c_void_p(kernel32.CreateJobObjectW(None, None))
            app = subprocess.Popen([here / OURS[1].name], env=os.environ | {"SKIMVIEW_CACHE": str(here / "cache")})
            if not kernel32.AssignProcessToJobObject(job, ctypes.c_void_p(int(app._handle))):
                sys.exit(f"Windows cannot count programs: {ctypes.WinError(ctypes.get_last_error())}")
            apps.append((app, job))
        time.sleep(8)  # the first start of a new file is slow
        counts = []
        for app, job in apps:
            about = ctypes.create_string_buffer(48)  # JOBOBJECT_BASIC_ACCOUNTING_INFORMATION
            if app.poll() is not None or not kernel32.QueryInformationJobObject(job, 1, about, len(about), None):
                sys.exit("the app ended by itself, so nothing was checked")
            counts.append(struct.unpack_from("<I", about, 36)[0] - 1)
            app.kill()
            app.wait()
    return counts


def during_an_update():
    """What goes wrong when somebody opens a file while the installer works. It cannot replace a program that runs, and what is
    in the folder may be all that is left of the old version. One of Windows' own programs stands in for the one that installs."""
    wrong = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        update = Path(folder) / "SkimViewer update"
        (update / "old").mkdir(parents=True)
        (update / "old/skimviewer.exe").write_text("the old version")
        (update.parent / "settings.json").write_text(json.dumps({"reopen": {"files": ["C:/a.step"], "tab": 0, "version": [0, 0, 1]}}))
        copy = shutil.copy(Path(os.environ["SystemRoot"]) / "System32/cmd.exe", update / "SkimViewer update.exe")
        installs = subprocess.Popen([copy, "/d"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL)  # until nobody can write to it any more
        before = {p: p.read_bytes() for p in update.parent.rglob("*") if p.is_file()}
        model = ROOT / "benchmarks/generated/block.step"
        for command, code, says in ([OURS[1], model], 0, b""), ([OURS[0], "inspect", model], 1, b"is being updated"):
            process = subprocess.Popen(command, env=os.environ | {"SKIMVIEW_CACHE": str(update.parent / "cache")}, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            try:
                said = process.communicate(timeout=10)[0]
                if process.returncode != code or says not in said:
                    wrong.append(f"{command[0].name} ends with {process.returncode} during an update, and says {said}")
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                wrong.append(f"{command[0].name} stays open during an update")
        if {p: p.read_bytes() for p in update.parent.rglob("*") if p.is_file()} != before:
            wrong.append("a start during an update changes the settings, or what the update needs")
        installs.stdin.close()
        installs.wait()
    return wrong


failed = False
for program in OURS:
    if names := imports(program):
        failed = True
        print(f"{program.name} can use the network: {', '.join(names)}")
    if program != OURS[1] and UPDATER.stem.encode() in program.read_bytes():
        failed = True
        print(f"{program.name} knows {UPDATER.name}. Only the app may start it")
if imports(UPDATER) != ["winhttp"]:
    failed = True
    print(f"{UPDATER.name} should go online with WinHTTP and nothing else, not with {imports(UPDATER)}")
preset, off, on = started([{}, {"check_for_updates": False}, {"check_for_updates": True}])
if preset or off or not on:
    failed = True
    print(f"The app may only start {UPDATER.name} if that is switched on. Programs started: {preset} with nothing changed, {off} switched off, {on} switched on")
for problem in during_an_update():
    failed = True
    print(problem)
seen, found = watch(load_and_render)
if not seen:
    sys.exit("none of our processes were seen, so nothing was checked")
for line in found:
    failed = True
    print("endpoint:", line)
print("network check", "FAILED" if failed else f"passed: {len(seen)} processes watched, no endpoints")
sys.exit(failed)
