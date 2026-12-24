"""Runs the app and watches its window from the outside. It opens real windows, so run it when that disturbs nobody.

    python benchmarks/app.py look FILE OUT.png [click:X,Y drag:X,Y,X,Y rdrag:... wheel:X,Y,N key:K size:W,H wait:S shot:OUT2.png ...]
    python benchmarks/app.py time FILE...       launch to window and to a complete model on screen; CPU when idle. Models must be in the cache

Nothing here moves the real mouse: input goes to the window as messages. X and Y count from the left top of the inside.
"""
import ctypes, json, os, statistics, struct, subprocess, sys, time, zlib
from ctypes import wintypes
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RESULTS = ROOT / "benchmarks/results"
APP = ROOT / "target/release/skimviewer.exe"
u32, g32, k32 = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32"), ctypes.WinDLL("kernel32")
u32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # real pixels
for function, result, *arguments in [
        (u32.PostMessageW, wintypes.BOOL, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM),
        (u32.GetDC, wintypes.HDC, wintypes.HWND), (u32.ReleaseDC, ctypes.c_int, wintypes.HWND, wintypes.HDC),
        (u32.PrintWindow, wintypes.BOOL, wintypes.HWND, wintypes.HDC, wintypes.UINT),
        (g32.CreateCompatibleDC, wintypes.HDC, wintypes.HDC), (g32.DeleteDC, wintypes.BOOL, wintypes.HDC),
        (g32.CreateCompatibleBitmap, wintypes.HBITMAP, wintypes.HDC, ctypes.c_int, ctypes.c_int),
        (g32.SelectObject, wintypes.HGDIOBJ, wintypes.HDC, wintypes.HGDIOBJ), (g32.DeleteObject, wintypes.BOOL, wintypes.HGDIOBJ),
        (g32.GetDIBits, ctypes.c_int, wintypes.HDC, wintypes.HBITMAP, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT)]:
    function.restype, function.argtypes = result, arguments
KEYS = {"left": 0x25, "right": 0x27, "escape": 0x1B}


def window_of(pid):
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(window, _):
        owner = wintypes.DWORD()
        u32.GetWindowThreadProcessId(window, ctypes.byref(owner))
        # The library for windows keeps an empty one without a title, only for messages.
        if owner.value == pid and u32.IsWindowVisible(window) and u32.GetWindowTextLengthW(window):
            found.append(window)
        return True

    u32.EnumWindows(each, 0)
    return found[0] if found else None


def start(file=None):
    environment = {**os.environ, "SKIMVIEW_CACHE": os.environ.get("SKIMVIEW_CACHE", str(RESULTS / "app/cache"))}
    began = time.perf_counter()
    process = subprocess.Popen([APP, *([file] if file else [])], env=environment)
    while not (window := window_of(process.pid)):
        assert process.poll() is None, f"the app ended with {process.returncode}"
        assert time.perf_counter() - began < 10, "no window"
        time.sleep(0.001)
    return process, window, began, time.perf_counter() - began


def picture(window):
    """The inside of the window as width, height and BGRA, also when other windows cover it."""
    box = wintypes.RECT()
    u32.GetClientRect(window, ctypes.byref(box))
    width, height = box.right, box.bottom
    screen = u32.GetDC(None)
    memory, bitmap = g32.CreateCompatibleDC(screen), g32.CreateCompatibleBitmap(screen, width, height)
    before = g32.SelectObject(memory, bitmap)
    for _ in range(20):
        if u32.PrintWindow(window, memory, 3):  # only the inside, with what the graphics card drew
            break
        time.sleep(0.02)  # Windows says no now and then, while it is busy with the window
    else:
        raise OSError("Windows does not give a picture of the window")
    g32.SelectObject(memory, before)
    pixels = ctypes.create_string_buffer(width * height * 4)
    header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
    g32.GetDIBits(memory, bitmap, 0, height, pixels, header, 0)
    g32.DeleteObject(bitmap), g32.DeleteDC(memory), u32.ReleaseDC(None, screen)
    return width, height, pixels.raw


def save(window, path):
    width, height, pixels = picture(window)
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = pixels[2::4], pixels[1::4], pixels[0::4]
    rows = b"".join(b"\0" + rgb[y * width * 3:(y + 1) * width * 3] for y in range(height))
    chunk = lambda name, data: struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))
    Path(path).write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                           + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b""))


def settle(window, quiet=0.7, limit=120):
    """Waits until the picture stops changing. Returns every new picture's time."""
    seen, last, began = [], None, time.perf_counter()
    while True:
        now, image = time.perf_counter(), picture(window)
        if image != last:
            seen, last = seen + [now], image
        if now - seen[-1] > quiet:
            return seen
        assert now - began < limit, "the picture keeps changing"
        time.sleep(0.002)


def act(window, action):
    name, _, value = action.partition(":")
    numbers = lambda: [int(v) for v in value.split(",")]
    point = lambda x, y: (y << 16) | (x & 0xFFFF)

    def post(*messages):
        """Together, because Windows sees that the real mouse is elsewhere, and tells the window so right after each move."""
        for message, held, where in messages:
            if message == move:  # first beside it, because a move to where the pointer already was does not count
                u32.PostMessageW(window, move, held, where ^ 1)
            u32.PostMessageW(window, message, held, where)
        time.sleep(0.04)

    move, buttons = 0x200, {"click": (0x201, 0x202, 1), "rclick": (0x204, 0x205, 2), "drag": (0x201, 0x202, 1), "rdrag": (0x204, 0x205, 2)}
    if name in buttons:
        down, up, held = buttons[name]
        x, y, *end = numbers()
        post((move, 0, point(x, y)), (down, held, point(x, y)))
        if end:
            for i in range(1, 11):
                post((move, held, point(x + (end[0] - x) * i // 10, y + (end[1] - y) * i // 10)))
            x, y = end
        post((move, held, point(x, y)), (up, 0, point(x, y)))
    elif name == "move":
        post((move, 0, point(*numbers())))
    elif name == "wheel":
        x, y, steps = numbers()
        corner = wintypes.POINT(x, y)
        u32.ClientToScreen(window, ctypes.byref(corner))
        post((move, 0, point(x, y)), (0x20A, (steps * 120 & 0xFFFF) << 16, point(corner.x, corner.y)))
    elif name == "key":
        code = KEYS.get(value) or ord(value.upper())
        scan = u32.MapVirtualKeyW(code, 0)
        post((0x100, code, 1 | scan << 16), (0x101, code, 0xC0000001 | scan << 16))
    elif name == "size":
        u32.SetWindowPos(window, None, 0, 0, *numbers(), 0x16)  # not moved, not raised, not activated
    elif name == "wait":
        time.sleep(float(value))
    elif name == "shot":
        settle(window), save(window, value)
    else:
        sys.exit(f"unknown action {action}")


def look(file, out, *actions):
    process, window, _, _ = start(None if file == "-" else file)
    try:
        settle(window)
        for action in actions:
            act(window, action)
        settle(window)
        save(window, out)
    finally:
        close(process, window)


def close(process, window):
    u32.PostMessageW(window, 0x10, 0, 0)
    try:
        assert process.wait(5) == 0, f"the app ended with {process.returncode}"
    except subprocess.TimeoutExpired:
        process.kill()
        raise


def named(window, file, limit=60):
    """Waits until the title names the file. The app does that after its first picture: all of a cached model, but only the tree of a new STEP file."""
    text, began = ctypes.create_unicode_buffer(300), time.perf_counter()
    while u32.GetWindowTextW(window, text, 300) and Path(file).name not in text.value:
        assert time.perf_counter() - began < limit, f"the title stays {text.value}"
        time.sleep(0.001)
    return time.perf_counter()


def cpu(process):
    times = [ctypes.c_uint64() for _ in range(4)]
    k32.GetProcessTimes(wintypes.HANDLE(int(process._handle)), *map(ctypes.byref, times))
    return (times[2].value + times[3].value) / 1e7


def measure(*files, runs=10):
    from bench import busy_seconds
    report = {}
    for file in [None, *files]:
        samples, others, elapsed = {"window": [], "shown": []}, 0, 0
        for i in range(runs + 1):
            busy, began = busy_seconds(), time.perf_counter()
            process, window, launched, shown = start(file)
            complete = named(window, file) - launched if file else shown
            others, elapsed = others + busy_seconds() - busy - cpu(process), elapsed + time.perf_counter() - began
            if i == runs:  # the last run also shows what the app does when nothing happens
                time.sleep(3)
                seconds = []
                for _ in range(7):
                    before = cpu(process)
                    time.sleep(1)
                    seconds.append((cpu(process) - before) * 100)
                # Not the mean: somebody may move the mouse over the window, and that is not idle.
                report.setdefault(str(file), {})["idle_cpu_percent"] = round(statistics.median(seconds), 2)
            close(process, window)
            if i:  # the first run fills the cache
                samples["window"].append(shown), samples["shown"].append(complete)
        report[str(file)] |= {k: [round(statistics.median(v) * 1000), round(max(v) * 1000)] for k, v in samples.items()}
        report[str(file)]["other_cores"] = round(others / elapsed, 1)
        print(file and Path(file).name, report[str(file)], flush=True)
    (RESULTS / "app.json").write_text(json.dumps(report, indent=1), encoding="utf-8")


if __name__ == "__main__":
    {"look": look, "time": measure}[sys.argv[1]](*sys.argv[2:])
