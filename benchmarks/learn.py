"""How many tokens a whole file has, and how many the summary of it that `skimview inspect` gives. Needs the package tiktoken.
o200k_base belongs to another AI, so for Claude this is an estimate. Nothing is sent anywhere.

    python benchmarks/learn.py SKIMVIEW.exe OUT.json
"""
import json, subprocess, sys
from pathlib import Path

import tiktoken

HERE = Path(__file__).resolve().parent
FILES = {"generated/features.step": "STEP, one part, 0.1 MB", "speed/as1-oc-214.stp": "STEP, assembly of 18 parts, 0.4 MB", "generated/bodies_1000_unique.step": "STEP, assembly of 1,000 different parts, 24 MB"}
count = lambda text: len(tiktoken.get_encoding("o200k_base").encode(text, disallowed_special=()))
rows = []
for file, what in FILES.items():
    summary = subprocess.run([sys.argv[1], "inspect", HERE / file, "--json"], capture_output=True, encoding="utf-8", check=True).stdout
    rows.append({"what": what, "file": count((HERE / file).read_text("utf-8", errors="replace")), "summary": count(json.dumps(json.loads(summary), separators=(",", ":"), ensure_ascii=False))})
    print(rows[-1], flush=True)
Path(sys.argv[2]).write_text(json.dumps(rows, indent=1), "utf-8")
