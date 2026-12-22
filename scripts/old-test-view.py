#!/usr/bin/env python3
"""An old test's point, its program and today's figure, together.

    scripts/old-test-view.py DUMP_DIR PROGRAM...

For each program (path under rustviz-plugin/tests without .rs): the entries
and single tests of rustviz-lib/tests/corpus.rs that name it, the numbered
source, and every mark with its texts from DUMP_DIR, which
`RV_REGRESSIONS_PROGRAMS=a,b RV_REGRESSIONS_DUMP=DUMP_DIR cargo test -p
rustviz-lib --test regressions -- --ignored dump_programs` wrote. Of a long
test only its comment and the parts about the program are printed (FULL=1
prints all of it). Marks are printed as `NAME LINES KIND [STATE]: TEXT`, with
kinds | (line), \\\\ (branch line), o (dot), -> (arrow); the Brief text is printed (`~`) only with BRIEF=1. PNG=1 also writes
DUMP_DIR/<id>.png with chromium.
"""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
corpus = (ROOT / "rustviz-lib/tests/corpus.rs").read_text().split("\n")
dump = Path(sys.argv[1])


def items():
    """(first line, line of `fn`/entry, last line) of every fn and table entry."""
    out, i = [], 0
    while i < len(corpus):
        m = re.match(r"(    )?(fn |TooltipExpect \{)", corpus[i])
        if m:
            indent = m.group(1) or ""
            end = i
            while end + 1 < len(corpus) and not re.match(indent + r"\}", corpus[end]):
                end += 1
            start = i
            while start and re.match(r"\s*(//|#\[)", corpus[start - 1]):
                start -= 1
            out.append((start, i, end))
            i = end
        i += 1
    return out


ITEMS = items()


def excerpt(start, head, end, ident):
    body = range(start, end + 1)
    if end - head < 45 or os.environ.get("FULL"):
        return [corpus[i] for i in body]
    hits = [i for i in body if ident in corpus[i]]
    keep = set(range(start, head + 1))
    for h in hits:
        i = h
        # Up to the next program, but at least the statement with the name.
        while i <= end and (i == h or not re.search(r'"[\w/]*\d{3,}_\w+"|run_with|render\(', corpus[i])) and i < h + 14:
            keep.add(i)
            i += 1
        keep.update(range(max(head, h - 4), h))
    out, last = [], None
    for i in sorted(keep):
        if last is not None and i != last + 1:
            out.append("    ...")
        out.append(corpus[i])
        last = i
    return out


def png(prog):
    ident = prog.replace("/", "__")
    code, line = (dump / f"{ident}.code.svg"), (dump / f"{ident}.svg")
    if not line.exists():
        return
    size = lambda s: [float(x) for x in re.search(r'viewBox="[\d.-]+ [\d.-]+ ([\d.]+) ([\d.]+)"', s).groups()] \
        if "viewBox" in s[:600] else [float(re.search(rf'\b{a}="([\d.]+)', s).group(1)) for a in ("width", "height")]
    a, b = code.read_text(), line.read_text()
    (aw, ah), (bw, bh) = size(a), size(b)
    with tempfile.TemporaryDirectory(prefix="view", dir=dump) as tmp:
        page = Path(tmp) / "p.html"
        page.write_text(f'<body style="margin:0;background:#fff"><div style="display:flex;align-items:flex-start">'
                        f'<div style="width:{aw}px;flex:none">{a}</div><div style="width:{bw}px;flex:none">{b}</div></div>')
        subprocess.run(["chromium", "--headless", "--no-sandbox", "--disable-gpu", f"--user-data-dir={tmp}/u",
                        "--force-device-scale-factor=1.5", f"--window-size={int(aw + bw) + 20},{int(max(ah, bh)) + 20}",
                        f"--screenshot={dump / ident}.png", page.as_uri()], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


STATES = {"full_privilege": "=", "partial_privilege": "ro", "revoked_privilege": "lent", "full_privilege_uninit": "dashed",
          "full_privilege_gray": "skip"}


def today(lines):
    """The marks, one line each: a column's strokes that say the same are joined, headers and textless arrows left out."""
    marks, briefs = [], {}
    for l in lines:
        m = re.match(r"(.+?)@L(\d+)(?:-(\d+))?:(\w+) \[(\S*?)( ?(?:dashed-L\d+ ?)*)\] ?(.*)$", l)
        if m:
            name, a, b, kind, state, dash, tip = m.groups()
            marks.append([name, int(a), int(b or a), kind, state, tip])
        elif l.startswith("    brief: "):
            briefs[len(marks) - 1] = l[11:]
        elif l.strip():
            print(l)
    done = set()
    for i, (name, a, b, kind, state, tip) in enumerate(marks):
        if i in done or kind == "header" or (not tip and kind in ("arrow", "bracket", "call")) or (kind == "fn"):
            continue
        if kind == "bracket" and re.fullmatch(r".* is an? (im)?mutable reference\.", tip):
            continue
        spans = [f"L{a}" + (f"-{b}" if b != a else "")]
        if kind in ("line", "branch_line"):
            for j in range(i + 1, len(marks)):
                if marks[j][0] == name and marks[j][3:] == [kind, state, tip]:
                    done.add(j)
                    spans.append(f"L{marks[j][1]}-{marks[j][2]}")
        kind = {"line": "|", "branch_line": "\\", "dot": "o", "arrow": "->"}.get(kind, kind)
        print(f"{name} {' '.join(spans)} {kind}{' ' + STATES.get(state, state) if state else ''}: {tip}")
        if os.environ.get("BRIEF") and briefs.get(i) not in (None, "", tip):
            print("   ~ " + briefs[i])


progs = sys.argv[2:]
for prog in progs:
    base = prog.split("/")[-1]
    print(f"\n{'=' * 30} {prog} {'=' * 30}")
    for start, head, end in ITEMS:
        text = "\n".join(corpus[head:end + 1])
        if re.search(rf'["/]{re.escape(base)}"', text):
            print(f"--- corpus.rs:{head + 1}")
            print("\n".join(l[:230] for l in excerpt(start, head, end, base)))
    print("--- source")
    for n, l in enumerate((ROOT / f"rustviz-plugin/tests/{prog}.rs").read_text().split("\n"), 1):
        print(f"{n:3} {l}")
    print("--- today")
    path = dump / f"{prog.replace('/', '__')}.txt"
    today(path.read_text().split("\n") if path.exists() else ["not dumped"])
if os.environ.get("PNG"):
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(png, progs))
