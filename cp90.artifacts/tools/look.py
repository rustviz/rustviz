"""look.py OUT.png DIR name...: new pages at normal size, put in rows up to 1800 px wide. DIR=a,b: each name from both, side by side."""
import json, subprocess, sys
from pathlib import Path
from shot import shell, size, page
out = Path(sys.argv[1]).resolve(); out.parent.mkdir(parents=True, exist_ok=True); dirs = [Path(d) for d in sys.argv[2].split(",")]; tmp = out.parent/(out.stem + "_f"); tmp.mkdir(exist_ok=True)
cells = []
for n in sys.argv[3:]:
    for i, D in enumerate(dirs):
        for d in sorted(x for x in D.iterdir() if x.name.startswith(n)):
            p = page(d); c, l = p["code_panel"], p["timeline_panel"]; (cw, ch), (tw, th) = size(c), size(l)
            f = tmp/f"{d.name}.{i}.html"; f.write_text(f"<meta charset=utf-8><body style='margin:0;display:flex;align-items:flex-start'>{c}{l}</body>")
            cells.append((int(cw+tw+8), int(max(ch, th)+8), f, f"{d.name} ({D})"))
rows = [[]]; w = 0
for c in cells:
    if w and w + c[0] > 1800: rows.append([]); w = 0
    rows[-1].append(c); w += c[0] + 12
W = max(sum(c[0]+12 for c in r) for r in rows); H = sum(max(c[1] for c in r)+26 for r in rows)
html = "".join("<div style='display:flex;gap:12px;align-items:flex-start'>" + "".join(f"<div>{t}<br><iframe src='{f}' width='{a}' height='{b}' style='border:0'></iframe></div>" for a, b, f, t in r) + "</div>" for r in rows)
h = out.with_suffix(".html"); h.write_text(f"<meta charset=utf-8><body style='margin:0;background:#fff;font:bold 13px Menlo'>{html}</body>")
subprocess.run([shell, "--headless", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--allow-file-access-from-files", f"--window-size={W},{H}", f"--screenshot={out}", f"file://{h}"], capture_output=True, timeout=60); print(out, W, H)
