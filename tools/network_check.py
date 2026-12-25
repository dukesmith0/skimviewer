"""Fails if any of our programs opens a TCP or UDP endpoint, or is built to be able to.

    python tools/network_check.py
"""
import json, os, subprocess, sys, tempfile, threading, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RELEASE = ROOT / "target/release"
OURS = [RELEASE / "skimview.exe", RELEASE / "skimviewer.exe", RELEASE / "skimview_thumbnail.dll", ROOT / "target/kernel/skimview-kernel.exe"]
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


failed = False
for program in OURS:
    if names := imports(program):
        failed = True
        print(f"{program.name} can use the network: {', '.join(names)}")
seen, found = watch(load_and_render)
if not seen:
    sys.exit("none of our processes were seen, so nothing was checked")
for line in found:
    failed = True
    print("endpoint:", line)
print("network check", "FAILED" if failed else f"passed: {len(seen)} processes watched, no endpoints")
sys.exit(failed)
