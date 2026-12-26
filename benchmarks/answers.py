"""How long the answers of our MCP server are, and how long they take: the same requests every time, without an AI. Shorter
and faster answers are what an AI needs, but only if they still say the same. Two programs take turns, to compare them.

    python benchmarks/answers.py NEW.exe [OLD.exe] [--runs 20]

It only asks about files in this repository. For each request: the length of the answer in bytes, which is the same in every
run, and in ms the median of all runs after the first, and the slowest. The first is slower, because it opens the model. With
two programs it also says which answers differ: read those before calling a shorter one better.
"""
import argparse, json, os, statistics, subprocess, tempfile, time
from pathlib import Path

MODELS = Path(__file__).resolve().parent / "generated"
REQUESTS = [
    ("tools/list", {}),
    ("inspect", {"file": "features.step"}),
    ("inspect", {"file": "nested_assembly_colors.step"}),
    ("inspect", {"file": "screws_10000.step"}),
    ("inspect", {"file": "nested_assembly_colors.step", "expand": "bodies"}),
    ("inspect", {"file": "features.step", "expand": "features"}),
    ("find", {"file": "features.step", "feature": "hole"}),
    ("find", {"file": "nested_assembly_colors.step", "body": "b1"}),
    ("measure", {"file": "trimmed_distance.step", "item": "b1", "to": "b2"}),
    ("measure", {"file": "cylinder.step", "item": "b1.f1"}),
    ("section", {"file": "nested_boxes.step", "plane": [0, 0, 1, 5]}),
    ("check", {"file": "trimmed_distance.step", "item": "b1", "to": "b2", "value": "distance", "min": 1}),
    ("diff", {"old": "features.step", "new": "features_v2.step"}),
    ("render", {"file": "nested_assembly_colors.step"}),
    ("render", {"file": "screws_10000.step", "labels": "bodies"}),
]


class Server:
    def __init__(self, exe, cache):
        self.number = 0
        self.process = subprocess.Popen([exe, "mcp", "--allow", MODELS], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env={**os.environ, "SKIMVIEW_CACHE": cache})
        self.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "answers", "version": "1"}})
        self.process.stdin.write(b'{"jsonrpc": "2.0", "method": "notifications/initialized"}\n')

    def ask(self, method, parameters):
        """The answer as it was sent, and the ms it took."""
        if "/" not in method and method != "initialize":
            method, parameters = "tools/call", {"name": method, "arguments": parameters}
        self.number += 1
        began = time.perf_counter()
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.number, "method": method, "params": parameters}).encode() + b"\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        took = (time.perf_counter() - began) * 1000
        result = json.loads(line)["result"]
        assert not result.get("isError"), f"{method} {parameters}: {result}"
        return result, took


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("exe", nargs="+", type=lambda p: Path(p).resolve(strict=True))
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--out", type=Path, help="a JSON file for the results")
    args = parser.parse_args()
    rows = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as caches:
        servers = [Server(exe, str(Path(caches) / str(i))) for i, exe in enumerate(args.exe)]
        for name, parameters in REQUESTS:
            seen, times = [None] * len(servers), [[] for _ in servers]
            for _ in range(args.runs):
                for i, server in enumerate(servers):
                    result, took = server.ask(name, parameters)
                    assert seen[i] in (None, result), f"{name} {parameters}: not the same answer twice"
                    seen[i] = result
                    times[i].append(took)
            for i, result in enumerate(seen):
                pictures = [c for c in result.get("content", []) if c["type"] == "image"]
                text = len(json.dumps(result, ensure_ascii=False).encode()) - sum(len(c["data"]) for c in pictures)
                row = {"request": f"{name} {' '.join(str(v) for v in parameters.values())}".strip(), "program": i, "bytes": text, "first_ms": times[i][0], "ms": statistics.median(times[i][1:]), "slowest_ms": max(times[i][1:])}
                rows.append(row)
                print(f"{row['request'][:58]:58} {text:7} bytes{'  + picture' if pictures else '           '} {row['first_ms']:7.1f} ms, then {row['ms']:6.1f}, slowest {row['slowest_ms']:6.1f}"
                      + ("" if i == 0 or result == seen[0] else "   ANOTHER ANSWER"), flush=True)
        for server in servers:
            server.process.stdin.close()
            server.process.wait(10)
    for i, exe in enumerate(args.exe):
        print(f"{exe}: {sum(r['bytes'] for r in rows if r['program'] == i)} bytes and {sum(r['ms'] for r in rows if r['program'] == i):.0f} ms for all")
    if args.out:
        args.out.write_text(json.dumps(rows, indent=1), "utf-8")


if __name__ == "__main__":
    main()
