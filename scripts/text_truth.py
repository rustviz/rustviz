#!/usr/bin/env python3
"""text_truth.py [options] PROGRAM.rs... : a second opinion on RustViz's texts.

Every claim of a finished page (what the plugin prints with RV_CLAIMS=1: the
drawing with its texts, and beside it what each mark says as data) is confirmed,
contradicted (with rustc's answer) or undecided (with the reason). Nothing is shared with the code that makes the claims:
`scripts/truth/facts.rs` dumps rustc's own MIR and loans, `scripts/truth/`
reasons about them and asks rustc about inserted uses.

  --pages DIR   finished pages, DIR/book__x.json (or .json.gz) for tests/book/x.rs;
                those that aren't there are drawn and kept there
  --out FILE    all verdicts as a table (tab separated)
  --all         print confirmed and undecided sentences too
  --no-ask      only read, insert nothing
  --gate        for the tests: fail only on the kinds of claim that are hardly
                ever contradicted wrongly (who holds a borrow, what may be done
                with a variable, where paths part and lead, closures) and where
                rustc itself was asked. The rest (moves, drops, reasons, until
                when, conditions) is printed as "to look at" and doesn't fail.
  --stops FILE  with --gate: what makes it fail, one line each (form, program, mark,
                sentence, reason; form "unchecked": the program couldn't be checked)
  --jobs N      programs at the same time (default: STEVEDORE_THREADS or 4)

The programs are compiled, never run. Exit 1 if a claim is contradicted.
With --gate: 1 as above, else 2 if a program couldn't be checked."""
import argparse, collections, functools, gzip, hashlib, html, json, os, re, shutil, subprocess, sys, tempfile, time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
from truth import ask, claims, closures, fork, loans, verdict
from truth.mir import Body
from truth.source import Source, shown
ROOT = Path(__file__).resolve().parents[1]
STOPS = ("holder", "state", "path", "closure")      # (--gate; measured on programs never seen before)
KINDS = ("until", "holder", "state", "when", "move", "drop", "reason", "path", "closure", "unread")


@functools.lru_cache(None)
def driver():
    """The dumper, built once per version of its source and toolchain."""
    src = ROOT / "scripts/truth/facts.rs"
    exe = ROOT / "target/truth" / ("facts-" + hashlib.sha256(src.read_bytes() + str(ask.home()).encode()).hexdigest()[:16])
    if not exe.exists():
        exe.parent.mkdir(parents=True, exist_ok=True)
        # (Two runs may build it at the same time: each in a folder of its own.)
        with tempfile.TemporaryDirectory(dir=exe.parent) as d:
            subprocess.run([str(ask.home() / "bin/rustc"), "--edition=2024", "-O", str(src), "-o", f"{d}/facts"], check=True)
            os.replace(f"{d}/facts", exe)
    return exe


CACHE = ROOT / "target/truth/cache"


def dump(path, text):
    """What rustc knows of a program: depends on its source and the driver only."""
    key = hashlib.sha256(text.encode() + driver().name.encode()).hexdigest()[:32]
    kept = CACHE / key[:2] / (key + ".facts.gz")
    if kept.exists() and not os.environ.get("TRUTH_NO_CACHE"):
        return json.loads(gzip.decompress(kept.read_bytes())), ""
    out, err = dump_now(path, text)
    if out:
        kept.parent.mkdir(parents=True, exist_ok=True)
        new = kept.with_suffix(f".{os.getpid()}")
        new.write_bytes(gzip.compress(json.dumps(out).encode(), 1)); new.replace(kept)
    return out, err


def asked(text, questions, work, stats):
    """rustc's answers, kept by source: they don't depend on what the page says."""
    slow = os.environ.get("TRUTH_ONE_BY_ONE")
    key = hashlib.sha256((text + str(ask.home()) + "3").encode()).hexdigest()[:32]
    kept = CACHE / key[:2] / (key + ".asked.json")
    old = {}
    if kept.exists() and not slow and not os.environ.get("TRUTH_NO_CACHE"): old = {(n, use): a for n, use, a in json.loads(kept.read_text())}
    new = questions - set(old)
    if new:
        old.update(ask.answers(text, new, work, stats))
        if not slow:
            kept.parent.mkdir(parents=True, exist_ok=True)
            tmp = kept.with_suffix(f".{os.getpid()}")
            tmp.write_text(json.dumps([[*q, a] for q, a in sorted(old.items())])); tmp.replace(kept)
    return {q: old[q] for q in questions}


def dump_now(path, text):
    env = dict(os.environ, LD_LIBRARY_PATH=str(ask.home() / "lib"), DYLD_LIBRARY_PATH=str(ask.home() / "lib"))
    r = subprocess.run([str(driver()), str(path), *ask.args(text), "--sysroot", str(ask.home())], capture_output=True, text=True, env=env)
    return [json.loads(l) for l in r.stdout.split("\n") if l.startswith("{")], r.stderr


@functools.lru_cache(None)
def named(path):
    """A program's name: its path in the tests' folder without `.rs`, as the tests call it."""
    path, home = Path(path).resolve(), ROOT / "rustviz-plugin/tests"
    return path.relative_to(home).with_suffix("").as_posix() if path.is_relative_to(home) else path.stem


def plugin():
    """The plugin of this tree that was built last (RV_BIN: a folder with a copy of it, so that a build can run meanwhile)."""
    if os.environ.get("RV_BIN"): return Path(os.environ["RV_BIN"]) / "cargo-rv-plugin"
    built = [p for p in (ROOT / "target" / k / "cargo-rv-plugin" for k in ("debug", "release")) if p.exists()]
    if not built: sys.exit("text_truth.py: no plugin in target/: cargo build -p rustviz-plugin")
    return max(built, key=lambda p: p.stat().st_mtime)


def draw(path, work, keep=None):
    """The finished page: what the plugin prints."""
    d = work / "user-code"
    (d / "src").mkdir(parents=True)
    (d / "Cargo.toml").write_text('[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n')
    shutil.copy(ROOT / "rust-toolchain.toml", d)
    shutil.copy(path, d / "src/lib.rs")
    env = dict(os.environ, RV_CLAIMS="1", CARGO_INCREMENTAL="0", LD_LIBRARY_PATH=str(ask.home() / "lib"), DYLD_LIBRARY_PATH=str(ask.home() / "lib"))
    # (A cargo home of its own: cargo locks the shared one, and all programs would queue.)
    (work / "cargo-home").mkdir()
    env["CARGO_HOME"] = str(work / "cargo-home")
    exe = plugin()
    env["PATH"] = f"{exe.parent}:{env['PATH']}:{Path.home() / '.cargo/bin'}"
    r = subprocess.run([str(exe), "rv-plugin"], cwd=d, env=env, capture_output=True, text=True)
    try: page = json.loads(r.stdout)
    except ValueError: return None
    page = {k: page.get(k) for k in ("timeline_panel", "claims")}
    if keep:
        keep.parent.mkdir(parents=True, exist_ok=True)
        new = keep.with_suffix(f".{os.getpid()}")
        new.write_bytes(gzip.compress(json.dumps(page).encode(), 1)); new.replace(keep)
    return page


def stored(path, pages):
    """The page of a program as it stands in `pages`, or None."""
    kept = Path(pages) / (named(path).replace("/", "__") + ".json.gz")
    if kept.exists(): return gzip.decompress(kept.read_bytes())
    return kept.with_suffix("").read_bytes() if kept.with_suffix("").exists() else None


def load(path, pages, work):
    """The page of a program: from `pages` if it is there, else drawn."""
    page = pages and stored(path, pages)
    return json.loads(page) if page else draw(path, work, pages and Path(pages) / (named(path).replace("/", "__") + ".json.gz"))


MARKS = ("dot", "line", "branch_line", "arrow", "call", "fn", "bracket")


def marks(page):
    """(id, state, text, claims) of each mark, in the order of the drawing."""
    said, out = page["claims"] or {}, []
    for n in ElementTree.fromstring(page["timeline_panel"]).iter():
        i = n.get("data-rv-id")
        if i is None or n.get("data-rv-kind") not in MARKS: continue
        c = said.get(i)
        # (U+E000 keeps columns of one name apart; the drawn page drops it.)
        clean = lambda s: s.replace("\ue000", "")
        out.append((clean(i), n.get("data-rv-state") or "", html.unescape(clean(n.get("data-tooltip-text") or "")).replace("\n", " "), clean(json.dumps(c, ensure_ascii=False)) if c else None))
    return out


def moved_rows(j, to):
    """The claims with the file's line numbers for the page's."""
    n = lambda x: to.get(x, x)
    if isinstance(j, dict): return {k: n(v) if k in ("line", "from", "to", "Line", "LoopOn") and isinstance(v, int) else moved_rows(v, to) for k, v in j.items()}
    if isinstance(j, list): return [moved_rows(x, to) for x in j]
    return re.sub(r"\bL(\d+)", lambda m: f"L{n(int(m[1]))}", j) if isinstance(j, str) else j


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
    for i, *_ in page:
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


def check(path, pages=None, asking=True, text=None, extra=None):
    """All verdicts of one program: (id, sentence, kind, form, answer)."""
    path, t0 = Path(path), time.time()
    stats = collections.Counter()
    work = Path(tempfile.mkdtemp(prefix="truth-"))
    try:
        src = path.read_text()
        dumped, err = dump(path, src)
        text = src
        page = load(path, pages, work) if dumped else None
        if not page: return [], {"failed": 1, "why": "no page" if dumped else err[-300:]}
        found = marks(page)
        prog = verdict.Program(Source(src), [Body(d, path.stem) for d in dumped])
        # `// rustviz: hide` moves the page's line numbers: judged by the file's, told by the page's.
        at = shown(src) if re.search(r"rustviz\s*:\s*hide", src) else {}
        back = {b: a for a, b in at.items()}
        number = lambda s, to: re.sub(r"\bL(\d+)(?:-(\d+))?", lambda m: "L" + "-".join(str(to.get(int(g), int(g))) for g in m.groups() if g), s) if to else s
        items, wanted, legs = [], set(), {i: (n, k, at.get(l, l)) for i, (n, k, l) in lanes(found).items()}
        if any(t for *_, t, _ in found) and not any(said for *_, said in found): return [], {"failed": 1, "why": "the page lists no claims (it is older than they are)"}
        for i, st, text, said in found:
            w = where(i)
            if not w or not said or re.search(r"/(line|side\d|bevel\d|hit)$", i): continue
            w = (w[0], at.get(w[1], w[1]), at.get(w[2], w[2]), w[3])
            gray = "gray" in st or i.endswith("_gray")
            if at: text, said = number(text, at), json.dumps(moved_rows(json.loads(said), at))
            line_mark = w[3] in ("line", "branch_line", "bracket")
            for n, c in enumerate(claims.read(said, text)):
                if i in legs: c.k["leg"] = legs[i]
                if c.kind == "path": c.k["top"] = w[1]
                if w[3] == "branch_line": c.k["arm"] = 1
                if line_mark and w[3] != "bracket": c.k["rows"] = (w[1], w[2])
                if line_mark and i.endswith("_uninit"): c.k["uninit"] = 1
                if line_mark and gray: c.k["gray"] = 1      # (the line of a way that passes by the rows between)
                items.append((i, w if c.row is None else (w[0], c.row, c.row, w[3]), line_mark, c, n))
        if extra: items = extra(items)
        # ("When c is true, …" here, "When c is false, …" the same on another row, or in the
        # row's other mark of the same variable: both ways are told.)
        home = lambda w: prog.bodies_at(w[1])[0].name if prog.bodies_at(w[1]) else ""
        test = lambda c: (c.kind, c.form, c.k.get("h"), c.k.get("x"), c.k.get("how"), claims.test(c.heads[0]))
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
        # A line beside other lines of the same variable: only one of the ways there.
        drawn = collections.defaultdict(set)
        for i, w, lm, *_ in items:
            if lm and w[3] != "bracket": drawn[re.sub(r"@L\d.*", "", i)].add((i, w[1], w[2]))
        for i, w, lm, c, n in items:
            if lm and w[3] != "bracket":
                beside = {g for g in range(w[1], w[2]) for j, a, b in drawn[re.sub(r"@L\d.*", "", i)] if j != i and a <= g < b}
                # (Beside a line to an arm's row that ends there: from that row on it is that arm's, too.)
                beside |= {g for j, a, b in drawn[re.sub(r"@L\d.*", "", i)] if j != i and a == w[1] and b < w[2] and not any(a2 == b for _, a2, _ in drawn[re.sub(r"@L\d.*", "", i)]) for g in range(b, w[2])}
                if c.k.get("gray"): beside = set(range(w[1], w[2]))
                if beside: c.k["lane"] = (w[1], w[2], beside)
        rows = collections.Counter((w[0], w[1], w[3]) for i, w in {(i, w) for i, w, lm, *_ in items if lm})
        answers = {}
        judge = verdict.Judge(prog, None)
        plan = []
        others = {}
        for x in items:
            i, w, lm, c, n = x
            if c.kind == "unread": plan.append((x, None, [])); continue
            end, dst = c.k["mark"] = ends_of(i)
            # ("its value", "the old one": of the mark's own variable; an arrow's is where it leads)
            if c.kind == "drop" and "x" not in c.k and c.form not in ("before", "emptybox") and not c.form.startswith("temp"): c.k["x"] = dst or end
            if c.kind == "state" and "x" not in c.k: c.k["x"] = end
            if c.form == "back" and "x" not in c.k: c.k["x"] = end
            if lm and c.kind == "holder" and c.form in ("it", "has"): c.form, c.k["x"] = "borrows", c.k.get("h") or end      # ("It keeps a borrowed", beside a line: a state)
            if c.kind == "holder" and "h" not in c.k and c.form == "it": c.k["h"] = dst or end
            label = next((c.k[a] for a in ("x", "h", "y", "r") if isinstance(c.k.get(a), (claims.Name, claims.Names)) and c.k[a]), None) or c.k.get("x") or w[0]
            first = (claims.names(label) or [w[0]])[0]
            known = [b for b in prog.bodies_at(w[1]) if prog.find(b, first, w[1])[0]]
            if not known and c.kind in ("move", "drop", "reason"): known = [b for b in prog.bodies_at(w[1]) if prog.find(b, w[0], w[1])[0]] or prog.bodies_at(w[1])
            # (`spawn(move || part.iter().sum())`: "the closure's caller gets an i32": the innermost body of the row, whatever else is called `sum`.)
            if c.form == "callergets": known = prog.bodies_at(w[1])
            # (`let show = || println!("{x}");`: on this row stand a closure's x and the one outside. The body that knows all the names is meant.)
            if len(known) > 1 and c.kind in ("holder", "until"):
                said = [y for a in ("x", "h", "keep", "by", "of", "end_of", "f") if isinstance(c.k.get(a), (claims.Name, claims.Names)) for y in claims.names(c.k[a])]
                known.sort(key=lambda b: sum(not prog.find(b, y, c.k.get("end_line") or w[1])[0] for y in said))
            body = known[0] if known else None
            gaps = list(range(w[1], max(w[2], w[1] + 1))) if lm else [w[1]]
            plan.append((x, body, gaps))
            others[id(c)] = [b for b in known if b is not body]
            # (The bracket beside a reference says what it is, not what may be done with it.)
            if w[3] == "bracket" and c.form == "value": c.k["beside"] = "1"
            if body and asking and c.kind == "state" and not c.heads and not c.line:
                for g in gaps:
                    for y in claims.names(c.k["x"]) if c.form in ("limit", "still") else [c.k["x"]]:
                        wanted |= {q for q, _ in judge.questions(c, body, y, g)}
        stats["claims"] = [x[3] for x, *_ in plan]      # (one for each row of the result)
        said, more = {}, wanted
        def answer(q):
            if q not in said: missing.add(q)
            return said.get(q, [None, None, None])
        def codes(q):
            c, _, others = answer((q[0], q[2]))
            return c if c is None else set(c) or {o for o, _ in others}      # (refused is refused, also where the error stands further up)
        def who(line, use):
            w = answer((line, use))[1]
            return w and tuple(w)
        def everything(q):
            c, _, others = answer(q)
            return None if c is None else (c, [tuple(o) for o in others])
        judge.asked = codes
        if asking: judge.who, judge.asked_all = who, everything
        # Judged with what is known; what turns out to be missing is asked together.
        def live(c, body, tell):
            """A "no" that rests on code behind a constant test (`if false { … }`) is none."""
            a = tell(body)
            if a.v == "contradicted" and prog.pruned(body):
                b = tell(prog.pruned(body))
                if b.v != "contradicted": return verdict.Answer("undecided", f"only code behind a constant test says otherwise: {a.why}")
            return a
        while True:
            said.update(asked(src, {(q[0], q[-1]) for q in more}, work, stats) if asking and more else {})
            stats["questions"] += len(more)
            missing = set()
            out = []
            for (i, w, lm, c, n), body, gaps in plan:
                if c.kind == "unread": a = verdict.Answer("undecided", f"kind of claim not read: {c.k.get('t')}")
                elif c.form == "caller": a = closures.caller(judge, (verdict.Answer, verdict.OK, verdict.NO, verdict.OPEN), c, w[1])
                elif body is None: a = verdict.Answer("undecided", "no variable of that name on this line")
                elif not lm:
                    try:
                        tell = lambda c, b: judge.under(c, b, w[1], lambda c, b: judge.event(c, b, w[1])) if c.heads and c.form != "keeps" else judge.event(c, b, w[1])
                        a = live(c, body, lambda b: tell(c, b))
                        if getattr(c, "either", None) and a.v != "contradicted": a = judge.both(c, body, w[1], a)
                        if a.v != "confirmed" and ">" in i and (c.kind, c.form) in (("move", "newvalue"), ("holder", "now")):
                            # (`match load() { Ok(config) => …`: on the arrow from `load`; config gets it on the arm's row.)
                            who = c.k.get("y") or c.k.get("h")
                            root = getattr(who, "place", None) or (None,)
                            for l in sorted({d[2] for d in body.names if d[1][0] == root[0] and d[2] > w[1]}):
                                b = live(c, body, lambda b: judge.event(c, b, l))
                                if b.v == "confirmed": a = b
                        for b in others.get(id(c), ()):      # (a closure's capture: a borrow in the outer function)
                            if a.v == "contradicted" or a.v == "undecided" and (c.kind in ("move", "drop", "reason", "holder", "until") or "behind a shared reference" in a.why or a.why.startswith("no way passes here")):
                                n = tell(c, b)
                                if a.v == "contradicted" or n.v == "confirmed" or n.v == "contradicted" and body.name in prog.nested and judge.captured(body, c, w[1]): a = n
                    except RecursionError: a = verdict.Answer("undecided", "too deep")
                else:
                    got = [(g, live(c, body, lambda b: judge.under(c, b, g, lambda c, b, g=g: judge.at_gap(c, b, g)) if c.heads else judge.at_gap(c, b, g))) for g in gaps]
                    # (A closure's row: no way of the closure stands there, one of the function around it does.)
                    if all(a.why.startswith("no way passes here") for _, a in got):
                        for b in others.get(id(c), ()):
                            n = [(g, live(c, b, lambda b: judge.under(c, b, g, lambda c, b, g=g: judge.at_gap(c, b, g)) if c.heads else judge.at_gap(c, b, g))) for g in gaps]
                            if any(a.v == "confirmed" for _, a in n) and not any(a.v == "contradicted" for _, a in n): got = n; break
                    # ("On the path that skips L10 to L12", drawn from L8 to L13: beside L10 to L12 it says nothing.)
                    past = next((m for h in c.heads for m in [re.match(r"On the path that skips L(\d+)(?: to L(\d+))?$", h)] if m), None)
                    if past and any(not int(past[1]) <= g <= int(past[2] or past[1]) for g in gaps): got = [(g, a) for g, a in got if a.v == "confirmed" or not int(past[1]) <= g <= int(past[2] or past[1])]
                    no = [(g, a) for g, a in got if a.v == "contradicted"]
                    # (`x.map(|x| …)`: beside the closure's `x` runs the line of the outer one.)
                    if no and body.name in prog.nested and others.get(id(c)) and not judge.captured(body, c, no[0][0]) and w[1] < body.lo + 1 and all(judge.at_gap(c, b, g).v != "contradicted" for b in others[id(c)] for g, _ in no):
                        no, got = [], [(g, a if a.v != "contradicted" else verdict.Answer("undecided", "a variable of this name in the closure and one outside")) for g, a in got]
                    ok = [(g, a) for g, a in got if a.v == "confirmed"]
                    # (A line that leads past another arm's rows: beside them its own way isn't seen.)
                    if ok: no = [(g, a) for g, a in no if a.why != "no way with this condition comes here"]
                    if c.k.get("some") and c.form == "also" and len(no) < len(got): no = []      # ("on some of these lines also by t")
                    # (Right behind the head of a `match`, beside another arm: the arms haven't parted yet, and nothing can stand there.)
                    if no and w[3] == "branch_line" and all(g == w[1] for g, _ in no) and len(got) > 1 and any(x.kind == "match" and prog.src.clean.count("\n", 0, x.body[0]) + 1 == w[1] for x in fork.tests(prog.src)): a = verdict.Answer("undecided", f"only between the match's head and its first arm: {no[0][1].why}")
                    elif no:
                        g, a = no[0]
                        a.why = f"L{g}-{g + 1}: {a.why}"
                        if w[3] == "branch_line" and a.cause == "state": a.cause = "paths"      # (true before the arms part)
                        if ok and a.cause == "state": a.cause = "stretch"
                        twins = rows[w[0], w[1], w[3]] > 1 and not (c.k.get("leg") and prog.leg(body, g, *c.k["leg"]))
                        if twins and "lane" not in c.k and (ok or a.cause == "paths"): a = verdict.Answer("undecided", "two lanes on one row: which way is meant isn't written on the page")
                    elif ok:
                        a = next((x for _, x in ok if not getattr(x, "also", False)), ok[0][1])
                        if any(x.way in ("asked", "both") for _, x in ok): a.way = "both" if any(x.way == "both" for _, x in ok) else "asked"
                    else: a = got[0][1]
                if a.v == "undecided" and body is not None:
                    # (rustc's loans and regions on these rows, whichever way is meant.)
                    for b in [body, *others.get(id(c), ())]:
                        d = loans.decide(judge, (verdict.Answer, verdict.OK, verdict.NO, verdict.OPEN), verdict.loans_of, c, b, gaps, lm)
                        if d and (d.v == "confirmed" or b is body and not others.get(id(c))): a = d; break
                out.append((i, c.sentence, "when" if c.heads else c.kind, c.form, a))
            sentences = collections.defaultdict(list)
            for n, (i, s, _, _, a) in enumerate(out):
                if plan[n][0][3].heads: sentences[i, plan[n][0][3].heads].append(a)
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


def judges():
    """What a verdict depends on besides the program and its page."""
    files = [Path(__file__), *sorted((ROOT / "scripts/truth").glob("*.*"))]
    return hashlib.sha256(b"\0".join([str(ask.home()).encode(), *(f.read_bytes() for f in files if f.is_file())])).hexdigest()


def run(job):
    """The verdicts, kept from the last run if program, page and check are the same."""
    path, pages, asking, by = job
    try:
        page = asking and pages and not os.environ.get("TRUTH_NO_CACHE") and stored(path, pages)
        if not page: return path, *check(path, pages, asking)
        src = hashlib.sha256(Path(path).read_bytes()).hexdigest()
        key, kept = hashlib.sha256((src + by).encode() + page).hexdigest(), CACHE / src[:2] / (src[:32] + ".verdicts.gz")
        if kept.exists():
            was = json.loads(gzip.decompress(kept.read_bytes()))
            if was["key"] == key: return path, [(*r[:4], verdict.Answer(*r[4:])) for r in was["rows"]], was["stats"]
        rows, stats = check(path, pages, asking)
        if not stats.get("failed"):
            kept.parent.mkdir(parents=True, exist_ok=True)
            new = kept.with_suffix(f".{os.getpid()}")
            new.write_bytes(gzip.compress(json.dumps({"key": key, "stats": {k: v for k, v in stats.items() if isinstance(v, int)}, "rows": [(*r[:4], r[4].v, r[4].why, r[4].way, r[4].cause) for r in rows]}).encode(), 1)); new.replace(kept)
        return path, rows, stats
    except Exception as e:
        import traceback
        return path, [], {"failed": 1, "why": traceback.format_exc()[-600:]}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("programs", nargs="+"); ap.add_argument("--pages"); ap.add_argument("--out"); ap.add_argument("--all", action="store_true")
    ap.add_argument("--no-ask", action="store_true"); ap.add_argument("--gate", action="store_true"); ap.add_argument("--stops"); ap.add_argument("--jobs", type=int, default=int(os.environ.get("STEVEDORE_THREADS", 4)))
    a = ap.parse_args()
    if a.gate and a.no_ask: ap.error("--gate needs rustc's answers: not with --no-ask")
    driver()
    t0 = time.time()
    by = judges()
    jobs = [(p, a.pages, not a.no_ask, by) for p in a.programs]
    # (The longest first, so that none of them is left over at the end.)
    first = sorted(range(len(jobs)), key=lambda i: -os.path.getsize(jobs[i][0]))
    with ProcessPoolExecutor(a.jobs) as pool: done = dict(zip(first, pool.map(run, [jobs[i] for i in first])))
    res = [done[i] for i in range(len(jobs))]
    count, total, table, stops = collections.defaultdict(collections.Counter), collections.Counter(), [], []
    for path, rows, stats in res:
        if stats.get("failed"): print(f"{named(path)}: NOT CHECKED: {stats['why']}"); total["failed"] += 1; stops.append(("unchecked", named(path), "", "", stats["why"])); continue
        total.update({k: stats[k] for k in ("compiles", "questions", "ms") if k in stats})
        for i, s, kind, form, x in rows:
            count[kind][x.v] += 1
            table.append("\t".join((named(path), i, x.v, kind, form, x.way if x.v in ("confirmed", "contradicted") else "", x.cause or "" if x.v == "contradicted" else "", s, x.why)))
            look = a.gate and x.v == "contradicted" and kind not in STOPS and x.way not in ("asked", "both")
            total["stops" if x.v == "contradicted" and not look else "looks" if look else "fine"] += 1
            if x.v == "contradicted" and not look: stops.append((form, named(path), i, s, x.why))
            if x.v == "contradicted" or a.all: print(f"{named(path)} {i}\n    {'to look at' if look else x.v} [{x.cause or x.way}] {s}\n    {x.why}")
    if a.out: Path(a.out).write_text("program\tmark\tverdict\tkind\tform\tway\tcause\tsentence\treason\n" + "\n".join(table) + "\n")
    if a.stops: Path(a.stops).write_text("".join("\t".join(" ".join(f.split()) for f in s) + "\n" for s in stops))
    print(f"\n{len(jobs)} programs ({total['failed']} not checked), {total['questions']} questions in {total['compiles']} compiles, {time.time() - t0:.0f} s")
    for k in KINDS:
        c = count[k]; n = sum(c.values())
        if n: print(f"{k:7} {n:6}: " + ", ".join(f"{v} {c[v]} ({100 * c[v] / n:.1f} %)" for v in ("confirmed", "contradicted", "undecided") if c[v]))
    if a.gate:
        print(f"gate: {total['stops']} contradicted, {total['looks']} to look at, {total['failed']} programs not checked")
        sys.exit(1 if total["stops"] else 2 if total["failed"] else 0)
    sys.exit(any(c["contradicted"] for c in count.values()))


if __name__ == "__main__": main()
