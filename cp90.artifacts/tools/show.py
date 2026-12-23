#!/usr/bin/env python3
"""show.py NAME[:FROM-TO]... : draws test programs by name and prints the trial's page (those rows only)."""
import os, re, subprocess, sys, tempfile
from pathlib import Path
root = Path(__file__).resolve().parents[2]; tools = Path(__file__).parent
files = {p.stem: p for d in ("rustviz-plugin/tests", "cp90.artifacts") for p in sorted((root / d).rglob("*.rs"))}
want = [(a.split(":")[0], [int(x) for x in a.split(":")[1].split("-")] if ":" in a else [1, 9999]) for a in sys.argv[1:]]
out = tempfile.mkdtemp(prefix="show-"); env = dict(os.environ, RV3_ACCOUNT="1")
print(subprocess.run([sys.executable, tools / "render.py", out, *[str(files[n]) for n, _ in want]], env=env, capture_output=True, text=True).stdout.strip())
for n, (a, b) in want:
    row = 0
    for l in subprocess.run([sys.executable, tools / "read.py", "trial", out, str(files[n])], env=env, capture_output=True, text=True).stdout.splitlines():
        m = re.match(r"\s*(\d+)\|", l); row = int(m[1]) if m else row
        if l.startswith("=====") or a <= row <= b and not re.match(r"\s*\d+\|\s*}*;?$", l): print(l[:360])
