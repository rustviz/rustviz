"""fromround.py ROUNDDIR [-w]: known.tsv and pages_known.tsv brought to what a round's logs say: what is gone goes, what
is less gets its new number, what is new comes with a cause from CAUSES (`?`: look at it and write one)."""
import re, sys
from pathlib import Path
T = Path(__file__).resolve().parents[2]/"rustviz-lib/tests"; R = Path(sys.argv[1]); write = "-w" in sys.argv
CAUSES = {
 "arrow-along-line": "leaves or arrives steeply, close beside the line of its own column",
 "arrow-through-dot": "its ways around the dot are taken by other arrows",
 "arrows-on-one-shaft": "more arrows between the same columns on one row than there are free tracks",
 "arrow-end-loose": "its call sign stands steeply above, on the right",
 "sign-covered": "a call sign beside a lane or a bracket: there is no free place on the row",
 "texts-withheld": "a part of a temporary, or a dot where ways part, has no text (the texts' side)",
 "line-loose": "the whole moved away before, and its parts' lines go on to the brace",
 "way-broken": "two jumps share rustc's clean-up, and the line is drawn for one of them",
 "way-impossible": "two ways share a row, and the line shows them one after the other",
 "goes-unsaid": "a way ends on the row on which others go on, and the dot has no tick",
 "triangle-missing": "the field was emptied before (`take()`): nothing is dropped, which the rule doesn't see",
 "arms-on-one-line": "both ways run through this row, so there is no place for a fork above it",
 "drop": "the text isn't made from the dot's triangle yet (sentences 22 to 24 are)", "gap": "a part of a temporary has no text (the texts' side)",
}
def differs(log):
    out = {}
    for l in log.read_text().splitlines():
        m = re.match(r"(NEW |GONE|LESS) (.+)", l)
        if m: out.setdefault(m[1].strip(), []).append(re.split(r"  +", m[2].strip()))
    return out
def apply(path, logs, pages):
    text = path.read_text().splitlines(); head = [l for l in text if l.startswith("#")]; rows = [l.split("\t") for l in text if l and l[0] != "#"]
    d = {}
    for log in logs:
        for k, v in differs(log).items(): d.setdefault(k, []).extend(v)
    gone = {tuple((x + [""])[:3]) for x in d.get("GONE", [])}; less = {}
    for r, p, rest in (x[:3] for x in d.get("LESS", [])): m = re.match(r"(.*): (\d+) of them", rest); less[(r, p, m[1])] = m[2]
    kept = []
    for f in rows:
        k = tuple(f[:3])
        if k in gone: continue
        if k in less: f[3] = less[k]
        kept.append(f)
    new = []
    for x in d.get("NEW", []):
        if x[0].endswith(":"): continue
        c = CAUSES.get(x[0], "?")
        if len(x) > 2 and x[1] == "*": m = re.match(r"(.*): (\d+) of them", x[2]); kept = [f for f in kept if (f[0], f[1], f[2]) != (x[0], "*", m[1])]; new.append([x[0], "*", m[1], m[2], c]); continue
        x = x if x[0] != "gap" else [x[0], x[1], ""]
        new.append([x[0], x[1], x[2]] + ([] if pages else ["1"]) + [c])
    print(path.name, len(rows), "->", len(kept) + len(new), "| new", len(new), "without a cause", sum(n[-1] == "?" for n in new))
    if write: path.write_text("\n".join(head + sorted("\t".join(f) for f in kept + new)) + "\n")
logs = {p.name: p for p in R.rglob("*.log")}
apply(T/"page/known.tsv", [logs[n] for n in ("drawing.log", "drawing_routes.log") if n in logs], False)
if "pages.log" in logs: apply(T/"pages_known.tsv", [logs["pages.log"]], True)
