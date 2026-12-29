"""Runs the fast tests and holds them to their limits: 5 s together, 400 ms each, not counting compile time.
With less power, such as on battery, the slowest test takes 285 ms.

    python tools/test.py
"""
import json, os, subprocess, sys, time

build = subprocess.run(["cargo", "test", "--offline", "--no-run", "--message-format=json"], stdout=subprocess.PIPE)
if build.returncode:
    sys.exit(build.returncode)
messages = [json.loads(line) for line in build.stdout.splitlines() if line.startswith(b"{")]
programs = [(m["executable"], os.path.dirname(m["manifest_path"])) for m in messages if m.get("executable") and m["profile"]["test"]]

# Only the test harness sees this variable. It allows --report-time, which is not yet stable.
environment = os.environ | {"RUSTC_BOOTSTRAP": "1", "RUST_TEST_TIME_UNIT": "200,400", "RUST_TEST_TIME_INTEGRATION": "200,400"}
# Windows scans a new program file for viruses on its first start, which takes half a second. That is not the test's time.
for program in [m["executable"] for m in messages if m.get("executable")] + ["target/kernel/skimview-kernel.exe"]:
    subprocess.run([os.path.abspath(program), "--list"], capture_output=True)

began = time.perf_counter()
failed = False
for program, folder in programs:
    # Windows starts processes one at a time, so tests that do so would only measure waiting for each other.
    # The app's tests draw without the graphics card, which takes several cores for each. With 8 at once, all of them together are as fast as with 16.
    most = {"cli": 1, "skimviewer": 8}.get(os.path.basename(program).rsplit("-", 1)[0])
    threads = [f"--test-threads={most}"] if most else []
    run = subprocess.run([program, "-Zunstable-options", "--report-time", "--ensure-time", *threads], cwd=folder, env=environment, capture_output=True, text=True, encoding="utf-8")
    if run.returncode:
        failed = True
        print(run.stdout, run.stderr)
    else:
        print(os.path.basename(program), next(line for line in run.stdout.splitlines() if line.startswith("test result")))
seconds = time.perf_counter() - began
print(f"{seconds:.2f} s of 5 s")
sys.exit(failed or seconds > 5)
