"""How long an AI waits for a picture: the first one of a model, and more of the same model. Models must be in the cache.

    python benchmarks/mcp_time.py FILE...
"""
import json, os, statistics, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VIEWS = ["iso", "front", "back", "left", "right", "top", "bottom"]


def main(*files):
    os.environ["SKIMVIEW_CACHE"] = str(ROOT / "benchmarks/results/cache")
    for file in map(Path, files):
        subprocess.run([ROOT / "target/release/skimview.exe", "inspect", file], check=True, capture_output=True)  # fills the cache
        server = subprocess.Popen([ROOT / "target/release/skimview.exe", "mcp", "--allow", file.resolve().parent], stdin=subprocess.PIPE, stdout=subprocess.PIPE)

        def ask(method, parameters, number):
            began = time.perf_counter()
            server.stdin.write(json.dumps({"jsonrpc": "2.0", "id": number, "method": method, "params": parameters}).encode() + b"\n")
            server.stdin.flush()
            answer = json.loads(server.stdout.readline())
            assert "result" in answer and not answer["result"].get("isError"), answer
            return (time.perf_counter() - began) * 1000

        ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "time", "version": "1"}}, 1)
        server.stdin.write(b'{"jsonrpc": "2.0", "method": "notifications/initialized"}\n')
        for labels in ("none", "faces"):
            times = [ask("tools/call", {"name": "render", "arguments": {"file": file.name, "view": VIEWS[i % 7], "labels": labels}}, i + 2) for i in range(21)]
            print(f"{file.name}, labels {labels}: first {times[0]:.0f} ms, then {statistics.median(times[1:]):.0f} ms, slowest {max(times[1:]):.0f} ms", flush=True)
        server.stdin.close()
        server.wait(10)


if __name__ == "__main__":
    main(*sys.argv[1:])
