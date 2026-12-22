#!/usr/bin/env python3
"""text_truth.py [options] PROGRAM.rs... : a second opinion on RustViz's texts.

Every sentence of a finished page is confirmed, contradicted (with rustc's
answer) or undecided (with the reason). Nothing is shared with the code that
writes the texts: `scripts/truth/facts.rs` dumps rustc's own MIR and loans,
`scripts/truth/` reasons about them and asks rustc about inserted uses.

  --pages DIR   finished pages DIR/<program>.txt; without it they are drawn
  --out FILE    all verdicts as a table (tab separated)
  --all         print confirmed and undecided sentences too
  --no-ask      only read, insert nothing
  --jobs N      programs at the same time (default: STEVEDORE_THREADS or 4)

The programs are compiled, never run. Exit 1 if a sentence is contradicted."""
import argparse, collections, gzip, hashlib, json, os, re, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
from truth import ask, claims, verdict
from truth.mir import Body
from truth.source import Source, shown
ROOT = Path(__file__).resolve().parents[1]
KINDS = ("until", "holder", "state", "when", "move", "drop", "reason", "unread")


def driver():
    """The dumper, built once per version of its source."""
    src, exe = ROOT / "scripts/truth/facts.rs", ROOT / "target/truth/facts"
    if not exe.exists() or exe.stat().st_mtime < src.stat().st_mtime:
        exe.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([str(ask.home() / "bin/rustc"), "--edition=2024", "-O", str(src), "-o", str(exe)], check=True)
    return exe


CACHE = ROOT / "target/truth/cache"


def dump(path, text):
    """What rustc knows of a program: depends on its source and the driver only."""
    key = hashlib.sha256(text.encode() + str(driver().stat().st_mtime_ns).encode()).hexdigest()[:32]
    kept = CACHE / key[:2] / (key + ".facts.gz")
    if kept.exists() and not os.environ.get("TRUTH_NO_CACHE"):
        return json.loads(gzip.decompress(kept.read_bytes())), ""
    out, err = dump_now(path, text)
    if out:
        kept.parent.mkdir(parents=True, exist_ok=True)
        new = kept.with_suffix(f".{os.getpid()}")
        new.write_bytes(gzip.compress(json.dumps(out).encode(), 1)); new.replace(kept)
    return out, err


def asked(text, questions, work, stats, known={}):
    """rustc's answers, kept by source: they don't depend on what the page says."""
    if os.environ.get("TRUTH_ONE_BY_ONE"):
        three = {q for q in questions if len(q) == 3}
        got = ask.ask(text, three, work, stats) if three else {}
        return {(q[0], q[2]): [c if c is None else sorted(c), None] for q, c in got.items()} | {("who", *q): [None, ask.who(text, *q, work, stats)] for q in questions if len(q) == 2}
    questions = {(q[0], q[-1]) for q in questions}
    key = hashlib.sha256((text + str(ask.home()) + "1").encode()).hexdigest()[:32]
    kept = CACHE / key[:2] / (key + ".asked.json")
    old = {}
    if kept.exists() and not os.environ.get("TRUTH_NO_CACHE"): old = {(n, use): a for n, use, a in json.loads(kept.read_text())}
    new = questions - set(old)
    if new:
        old.update(ask.answers(text, new, work, stats))
        kept.parent.mkdir(parents=True, exist_ok=True)
        tmp = kept.with_suffix(f".{os.getpid()}")
        tmp.write_text(json.dumps([[*q, a] for q, a in sorted(old.items())])); tmp.replace(kept)
    return {q: old[q] for q in questions}


def dump_now(path, text):
    env = dict(os.environ, LD_LIBRARY_PATH=str(ask.home() / "lib"), DYLD_LIBRARY_PATH=str(ask.home() / "lib"))
    r = subprocess.run([str(driver()), str(path), *ask.args(text), "--sysroot", str(ask.home())], capture_output=True, text=True, env=env)
    return [json.loads(l) for l in r.stdout.split("\n") if l.startswith("{")], r.stderr


def draw(path, work):
    d = work / "user-code"
    (d / "src").mkdir(parents=True)
    (d / "Cargo.toml").write_text('[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n')
    shutil.copy(ROOT / "rust-toolchain.toml", d)
    shutil.copy(path, d / "src/lib.rs")
    env = dict(os.environ, RV3_ACCOUNT="1", RV3_ACCOUNT_OUT=str(work / "page.txt"), CARGO_INCREMENTAL="0", LD_LIBRARY_PATH=str(ask.home() / "lib"), DYLD_LIBRARY_PATH=str(ask.home() / "lib"))
    exe = ROOT / "target/debug/cargo-rv-plugin"
    env["PATH"] = f"{exe.parent}:{env['PATH']}:{Path.home() / '.cargo/bin'}"
    subprocess.run([str(exe), "rv-plugin"], cwd=d, env=env, capture_output=True)
    return work / "page.txt"


def marks(page):
    """(id, state, text) of each mark."""
    for b in page.read_text().split("## ")[1:]:
        l = b.split("\n")
        m = re.match(r"(.*) \[(.*)\]$", l[0])
        # (U+E000 keeps columns of one name apart; the drawn page drops it.)
        if m: yield m[1].replace("\ue000", ""), m[2], l[2][7:].replace("\ue000", "")


def where(i):
    """An id as (variable, first line, last line, kind)."""
    m = re.match(r"(.+?)@L(\d+)(?:-(\d+))?:(\w+)", i)
    if not m: return None
    return re.sub(r"@b\d+_p\d+", "", m[1].split(">")[0]), int(m[2]), int(m[3] or m[2]), m[4]


def ends_of(i):
    """The two ends of an arrow's id "a>b@L3:arrow:…", or (variable, None)."""
    m = re.match(r"(.+?)@L\d+(?:-\d+)?:\w+", i)
    a, _, b = re.sub(r"@b\d+_p\d+", "", m[1]).partition(">")
    return a, b or None


def lanes(page):
    """Which arm's lane a `branch_line` is: {id: (arm, number of arms)}. The page
    lists one arm's lane from top to bottom, then the next arm's."""
    out, groups, last = {}, [], {}
    for i, st, _ in marks(page):
        m = re.match(r"(.+?)@L(\d+)(?:-(\d+))?:branch_line", i)
        if not m or "/" in i.split(":branch_line")[1]: continue
        v, a, b = m[1], int(m[2]), int(m[3] or m[2])
        g = last.get(v)
        if g and a < g[-1][-1][1] and a == g[0][0][1]: g.append([])            # back at the top: the next arm
        elif not g or a < g[-1][-1][1] or a > g[-1][-1][2]: g = last[v] = [[]]; groups.append(g)
        g[-1].append((i, a, b))
    for g in groups:
        if len(g) > 1:
            for n, l in enumerate(g):
                for i, *_ in l: out[i] = (n, len(g), g[0][0][1])
    return out


def which(prog, body, c, end, dst):
    """Two variables of one name declared on one line (`let t = f(); let t = (t, 1);`):
    the page calls both "t from L8". The mark's own column says which is meant;
    an arrow has two ends."""
    of = lambda label: (re.match(r"\W*(\w*?)([₀-₉]*)(?!\w)", label or "") or [None, "", ""])
    def pick(two, label, skip=None):
        name, n = of(label)[1], of(label)[2]
        n = int(n.translate(verdict.SUB)) if n else 1
        return next((t for t in two if t[0] == n), None) if name and name == of(two[0][1])[1] else None
    chosen = {}
    for a in ("x", "y", "z", "h", "by", "keep", "of", "of_x", "it", "parts"):
        v = c.k.get(a)
        two = prog.twins(body, v) if isinstance(v, str) else []
        if not two: continue
        own = pick(two, end)
        got = pick(two, dst) if dst and a in ("y", "z", "h") else own
        if not dst and a == "y" and "x" in chosen and of(c.k["x"])[1] == of(v)[1]: got = next((t for t in two if t[0] != chosen["x"]), None)
        if a == "parts" and "x" in chosen: got = next((t for t in two if t[0] == chosen["x"]), None)
        if a == "z" and "y" in chosen: got = next((t for t in two if t[0] == chosen["y"]), None)
        if got: chosen[a] = got[0]; c.k[a] = got[1]
        else: c.k["twin"] = 1


def check(path, page=None, asking=True, text=None, extra=None):
    """All verdicts of one program: (id, sentence, kind, form, answer)."""
    path, t0 = Path(path), time.time()
    stats = collections.Counter()
    work = Path(tempfile.mkdtemp(prefix="truth-"))
    try:
        src = path.read_text()
        dumped, err = dump(path, src)
        text = src
        page = page or draw(path, work)
        if not dumped or not page.exists(): return [], {"failed": 1, "why": err[-300:] if not dumped else "no page"}
        prog = verdict.Program(Source(src), [Body(d, path.stem) for d in dumped])
        # `// rustviz: hide` moves the page's line numbers: judged by the file's, told by the page's.
        at = shown(src) if re.search(r"rustviz\s*:\s*hide", src) else {}
        back = {b: a for a, b in at.items()}
        number = lambda s, to: re.sub(r"\bL(\d+)(?:-(\d+))?", lambda m: "L" + "-".join(str(to.get(int(g), int(g))) for g in m.groups() if g), s) if to else s
        items, wanted, legs = [], set(), {i: (n, k, at.get(l, l)) for i, (n, k, l) in lanes(page).items()}
        for i, st, text in marks(page):
            w = where(i)
            if not w or not text or "_gray" in st or w[3] == "fn" or re.search(r"/(line|side\d|bevel\d|hit)$", i): continue
            w = (w[0], at.get(w[1], w[1]), at.get(w[2], w[2]), w[3])
            text = number(text, at)
            line_mark = w[3] in ("line", "branch_line", "bracket")
            for n, c in enumerate(claims.read(text, line_mark)):
                if i in legs: c.k["leg"] = legs[i]
                if w[3] == "branch_line": c.k["arm"] = 1
                items.append((i, w, line_mark, c, n))
        if extra: items = extra(items)
        # ("When c is true, …" here, "When c is false, …" the same on another row, or in the
        # row's other mark of the same variable: both ways are told.)
        home = lambda w: prog.bodies_at(w[1])[0].name if prog.bodies_at(w[1]) else ""
        test = lambda c: (c.kind, c.form, c.k.get("h"), c.k.get("x"), c.k.get("how"), claims._test(c.heads[0]))
        told, twin, plain = collections.defaultdict(set), collections.defaultdict(set), collections.defaultdict(set)
        for i, w, lm, c, n in items:
            if lm or c.kind == "unread": continue
            if not c.heads and c.form == "ends": plain[c.k.get("x"), c.k.get("how"), home(w)].add(w[1])
            if len(c.heads) != 1 or c.heads[0].startswith("In the"): continue
            told[test(c), home(w)].add((c.heads[0], w[1]))
            twin[test(c), w[1]].add((re.sub(r":.*", "", i), c.heads[0]))
        for i, w, lm, c, n in items:
            if lm or c.kind == "unread" or len(c.heads) != 1 or c.heads[0].startswith("In the"): continue
            c.told = c.form == "ends" and any(h != c.heads[0] and 0 < abs(l - w[1]) <= 60 for h, l in told[test(c), home(w)])
            marks_of = collections.defaultdict(set)
            for spot, h in twin[test(c), w[1]]: marks_of[spot].add(h)
            c.told = c.told or any(len(hs) > 1 for hs in marks_of.values())
            c.later = plain[c.k.get("x"), c.k.get("how"), home(w)]
        rows = collections.Counter((w[0], w[1], w[3]) for i, w in {(i, w) for i, w, lm, *_ in items if lm})
        answers = {}
        judge = verdict.Judge(prog, None)
        plan = []
        # Beside `s₂` a plain `s` is the first of that name.
        subscripted = {re.sub(r"[₀-₉]+.*", "", w[0]) for _, w, *_ in items if re.search(r"[₀-₉]", w[0])}
        others = {}
        for x in items:
            i, w, lm, c, n = x
            if c.kind == "unread": plan.append((x, None, [])); continue
            end, dst = c.k["mark"] = ends_of(i)
            # ("its value", "the old one": of the mark's own variable; an arrow's is where it leads)
            if c.kind == "drop" and "x" not in c.k and c.form not in ("temporary", "before", "emptybox"): c.k["x"] = dst or end
            if c.kind == "state" and "x" not in c.k: c.k["x"] = end
            label = c.k.get("x") or c.k.get("h") or c.k.get("y") or w[0]
            first = claims.names(label)[0]
            known = [b for b in prog.bodies_at(w[1]) if prog.find(b, first, w[1])[0]]
            if not known and c.kind in ("move", "drop", "reason"): known = [b for b in prog.bodies_at(w[1]) if prog.find(b, w[0], w[1])[0]] or prog.bodies_at(w[1])
            body = known[0] if known else None
            if first in subscripted: body = known[-1] if known else None; c.k = {a: (f"{b}₁" if b == first else b) for a, b in c.k.items()}
            if body: which(prog, body, c, end, dst)
            gaps = list(range(w[1], max(w[2], w[1] + 1))) if lm else [w[1]]
            plan.append((x, body, gaps))
            others[id(c)] = [b for b in known if b is not body]
            # (The bracket beside a reference says what it is, not what may be done with it.)
            if w[3] == "bracket" and c.form == "value": c.k["beside"] = "1"
            if body and asking and c.kind == "state" and not c.heads and c.form not in ("movedwhen", "partwhen"):
                for g in gaps:
                    for y in claims.names(c.k["x"].replace(" or ", ", ")) if c.form in ("limit", "still") else [c.k["x"]]:
                        wanted |= {q for q, _ in judge.questions(c, body, y, g)}
        stats["claims"] = [x[3] for x, *_ in plan]      # (one for each row of the result)
        said, more = {}, wanted
        slow = bool(os.environ.get("TRUTH_ONE_BY_ONE"))
        def codes(q):
            if (q[0], q[2]) not in said: missing.add(q)
            c = said.get((q[0], q[2]), [None])[0]
            return c if c is None else set(c)
        def who(line, use):
            q = ("who", line, use) if slow else (line, use)
            if q not in said: missing.add((line, use))
            w = said.get(q, [None, None])[1]
            return w and tuple(w)
        judge.asked = codes
        if asking: judge.who = who
        # Judged with what is known; what turns out to be missing is asked together.
        while True:
            said.update(asked(src, more, work, stats) if asking and more else {})
            stats["questions"] += len(more)
            missing = set()
            out = []
            for (i, w, lm, c, n), body, gaps in plan:
                if c.kind == "unread": a = verdict.Answer("undecided", "sentence form not read")
                elif body is None: a = verdict.Answer("undecided", "no variable of that name on this line")
                elif not lm:
                    try:
                        tell = lambda c, b: judge.under(c, b, w[1], lambda c, b: judge.event(c, b, w[1])) if c.heads and c.form != "keeps" else judge.event(c, b, w[1])
                        a = tell(c, body)
                        if getattr(c, "either", None) and a.v != "contradicted": a = judge.both(c, body, w[1], a)
                        for b in others.get(id(c), ()):      # (a closure's capture: a borrow in the outer function)
                            if a.v == "contradicted" or a.v == "undecided" and (c.kind in ("move", "drop", "reason") or "behind a shared reference" in a.why):
                                n = tell(c, b)
                                if a.v == "contradicted" or n.v == "confirmed" or n.v == "contradicted" and body.name in prog.nested and judge.captured(body, c, w[1]): a = n
                    except RecursionError: a = verdict.Answer("undecided", "too deep")
                else:
                    got = [(g, judge.under(c, body, g, lambda c, b, g=g: judge.at_gap(c, b, g)) if c.heads else judge.at_gap(c, body, g)) for g in gaps]
                    no = [(g, a) for g, a in got if a.v == "contradicted"]
                    ok = [(g, a) for g, a in got if a.v == "confirmed"]
                    if no:
                        g, a = no[0]
                        a.why = f"L{g}-{g + 1}: {a.why}"
                        if w[3] == "branch_line" and a.cause == "state": a.cause = "paths"      # (true before the arms part)
                        if ok and a.cause == "state": a.cause = "stretch"
                        twins = rows[w[0], w[1], w[3]] > 1 and not (c.k.get("leg") and prog.leg(body, g, *c.k["leg"]))
                        if twins and (ok or a.cause == "paths"): a = verdict.Answer("undecided", "two lanes on one row: which way is meant isn't written on the page")
                    elif ok:
                        a = next((x for _, x in ok if not getattr(x, "also", False)), ok[0][1])
                        if any(x.way in ("asked", "both") for _, x in ok): a.way = "both" if any(x.way == "both" for _, x in ok) else "asked"
                    else: a = got[0][1]
                if a.v == "contradicted" and c.k.get("twin"): a = verdict.Answer("undecided", "two variables of this name on one line: which is meant isn't written")
                out.append((i, c.sentence, "when" if c.heads or c.form in ("movedwhen", "partwhen", "itswhen") else c.kind, c.form, a))
            sentences = collections.defaultdict(list)
            for n, (i, s, _, _, a) in enumerate(out):
                if plan[n][0][3].heads: sentences[i, s].append(a)
            for parts in sentences.values(): judge.only(parts)
            more = missing
            if not more or not asking: break
        if at:
            for *_, a in out: a.why = number(a.why, back)
            out = [(i, number(s, back), *rest) for i, s, *rest in out]
        stats["ms"] = int(1000 * (time.time() - t0))
        return out, stats
    finally:
        shutil.rmtree(work, ignore_errors=True)


def run(job):
    path, page, asking = job
    try: return path, *check(path, page, asking)
    except Exception as e:
        import traceback
        return path, [], {"failed": 1, "why": traceback.format_exc()[-600:]}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("programs", nargs="+"); ap.add_argument("--pages"); ap.add_argument("--out"); ap.add_argument("--all", action="store_true")
    ap.add_argument("--no-ask", action="store_true"); ap.add_argument("--jobs", type=int, default=int(os.environ.get("STEVEDORE_THREADS", 4)))
    a = ap.parse_args()
    driver()
    t0 = time.time()
    jobs = [(p, Path(a.pages) / (Path(p).stem + ".txt") if a.pages else None, not a.no_ask) for p in a.programs]
    with ProcessPoolExecutor(a.jobs) as pool: res = list(pool.map(run, jobs))
    count, total, table = collections.defaultdict(collections.Counter), collections.Counter(), []
    for path, rows, stats in res:
        if stats.get("failed"): print(f"{Path(path).stem}: NOT CHECKED: {stats['why']}"); total["failed"] += 1; continue
        total.update({k: stats[k] for k in ("compiles", "questions", "ms") if k in stats})
        for i, s, kind, form, x in rows:
            count[kind][x.v] += 1
            table.append("\t".join((Path(path).stem, i, x.v, kind, form, x.way if x.v in ("confirmed", "contradicted") else "", x.cause or "" if x.v == "contradicted" else "", s, x.why)))
            if x.v == "contradicted" or a.all: print(f"{Path(path).stem} {i}\n    {x.v} [{x.cause or x.way}] {s}\n    {x.why}")
    if a.out: Path(a.out).write_text("program\tmark\tverdict\tkind\tform\tway\tcause\tsentence\treason\n" + "\n".join(table) + "\n")
    print(f"\n{len(jobs)} programs ({total['failed']} not checked), {total['questions']} questions in {total['compiles']} compiles, {time.time() - t0:.0f} s")
    for k in KINDS:
        c = count[k]; n = sum(c.values())
        if n: print(f"{k:7} {n:6}: " + ", ".join(f"{v} {c[v]} ({100 * c[v] / n:.1f} %)" for v in ("confirmed", "contradicted", "undecided") if c[v]))
    sys.exit(any(c["contradicted"] for c in count.values()))


if __name__ == "__main__": main()
