#!/usr/bin/env python3
"""An old test's point, its program and today's figure, together.

    scripts/old-test-view.py DUMP_DIR PROGRAM[:LINES[:COLUMN,...]]...

For each program (path under rustviz-plugin/tests without .rs): the tests that
name it, also through a constant, and then the figure: each source line with
the texts that stand on it, and each column's lines with their states.
`known_bugs/1637_drop_holder_return:27-38:value,guard` shows only a part.

DUMP_DIR is what `RV_REGRESSIONS_PROGRAMS=a,b RV_REGRESSIONS_DUMP=DUMP_DIR
cargo test -p rustviz-lib --test regressions -- --ignored dump_programs` wrote.

States:  =  usable, can be changed     ro    read only
         lent  can't be used           DASH  not usable on this path, or not there yet
         +skip  a lane that skips this branch
         ~L5-7  the rows of a line that are dashed although its state is another
A state after `b` belongs to a branch's lane. `*` after a dot is a notch.

TESTS=0 leaves the old tests out, FULL=1 prints long ones whole, LINES=0
leaves out the texts on the lines, BRIEF=1 adds the Brief texts. PNG=1 also
writes DUMP_DIR/<id>.png with chromium.
"""
import os, re, subprocess, sys, tempfile
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.dont_write_bytecode = True
import old_tests

STATES = {"full_privilege": "=", "partial_privilege": "ro", "revoked_privilege": "lent", "full_privilege_uninit": "DASH"}
on = lambda name, default="": os.environ.get(name, default) not in ("", "0")


def excerpt(item, names):
    file, start, head, end, *_ = item
    lines = old_tests.text(file)
    body = range(start, end + 1)
    if end - head < 45 or on("FULL"):
        return [lines[i] for i in body]
    hits = [i for i in body if any(n in lines[i] for n in names)]
    keep = set(range(start, head + 1))
    for h in hits:
        i = h
        # Up to the next program, but at least the statement with the name.
        while i <= end and (i == h or not re.search(r'"[\w/]*\d{3,}_\w+"|run_with|render\(', lines[i])) and i < h + 14:
            keep.add(i)
            i += 1
        keep.update(range(max(head, h - 4), h))
    out, last = [], None
    for i in sorted(keep):
        if last is not None and i != last + 1:
            out.append("    ...")
        out.append(lines[i])
        last = i
    return out


def state(field):
    """`full_privilege dashed-L3 dashed-L4` as `= ~L3-4`."""
    words = field.split()
    name = words[0] if words and not words[0].startswith("dashed-") else ""
    gray = name.endswith("_gray")
    short = STATES.get(name.removesuffix("_gray"), name) + ("+skip" if gray else "")
    rows = sorted(int(w[8:]) for w in words if w.startswith("dashed-L"))
    if rows:
        short += f" ~L{rows[0]}" + (f"-{rows[-1]}" if rows[-1] != rows[0] else "")
    return short


def marks(path):
    """(name, first, last, kind, state field, text, brief) of each mark of a dump."""
    out = []
    for l in path.read_text().split("\n"):
        m = re.match(r"(\S.*?)@L(\d+)(?:-(\d+))?:(\w+) \[(.*?)\] ?(.*)$", l)
        if m:
            name, a, b, kind, field, tip = m.groups()
            out.append([re.sub(r"@b\d+_p[\d.]+", "", name), int(a), int(b or a), kind, field, tip, tip])
        elif l.startswith("    brief: ") and out:
            out[-1][6] = l[11:]
    return out


def figure(prog, path, lo, hi, columns):
    source = (old_tests.PROGRAMS / f"{prog}.rs").read_text().split("\n")
    if not path.exists():
        print(f"not dumped: {path}")
        return
    events, lanes = defaultdict(list), {}
    for name, a, b, kind, field, tip, brief in marks(path):
        if b < lo or a > hi or kind == "header" or columns and not columns & set(name.split(">")):
            continue
        if kind in ("line", "branch_line"):
            lane = lanes.setdefault(name, {})
            side = "b" if kind == "branch_line" else ""
            # A hollow line is several marks that say the same.
            lane.setdefault((a, b, side + state(field)), tip)
        elif tip or kind == "arrow" or kind == "dot":
            short = {"dot": "o", "arrow": "->"}.get(kind, kind) + ("*" if "notch" in field else "")
            events[a].append(f"{name} {short}: {tip}" + (f"  ~ {brief}" if on("BRIEF") and brief != tip else ""))
    for n, l in enumerate(source, 1):
        if lo <= n <= hi:
            print(f"{n:3} {l}")
            for e in events[n]:
                print(f"        {e}")
    print("--- lines")
    for name, lane in lanes.items():
        print(f"{name}: " + "  ".join(f"L{a}-{b} {s}" for a, b, s in sorted(lane)))
        if on("LINES", "1"):
            said = defaultdict(list)
            for (a, b, _), tip in sorted(lane.items()):
                said[tip].append(f"L{a}-{b}")
            for tip, spans in said.items():
                if tip:
                    print(f"        {' '.join(dict.fromkeys(spans))}: {tip}")


def png(dump, prog):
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


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    dump, progs = Path(sys.argv[1]).resolve(), []
    for arg in sys.argv[2:]:
        prog, lines, columns = (arg.split(":") + ["", ""])[:3]
        progs.append(prog)
        lo, _, hi = lines.partition("-")
        print(f"\n{'=' * 30} {prog} {'=' * 30}")
        for item, constant in old_tests.naming(prog) if on("TESTS", "1") else []:
            print(f"--- {item[0].relative_to(old_tests.TESTS)}:{item[2] + 1}" + (f" through {constant}" if constant else ""))
            print("\n".join(l[:230] for l in excerpt(item, [prog.split("/")[-1]] + ([constant] if constant else []))))
        print("--- today")
        figure(prog, dump / f"{prog.replace('/', '__')}.txt", int(lo or 0), int(hi or lo or 9999), set(filter(None, columns.split(","))))
    if on("PNG"):
        with ThreadPoolExecutor(4) as pool:
            list(pool.map(lambda p: png(dump, p), progs))


if __name__ == "__main__":
    main()
