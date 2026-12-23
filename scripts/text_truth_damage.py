#!/usr/bin/env python3
"""text_truth_damage.py --pages DIR PROGRAM.rs... : does the check notice a false claim?

Takes claims the check confirmed, makes each false by a hand-written rule and
counts how many of them it contradicts, by rule. What is put in is taken from
the page itself, from a claim that was confirmed too, so that the changed one is
really false: a holder that holds nothing there, a row where the variable is
free, a line where the ways don't part."""
import argparse, collections, os, random, re, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
import text_truth
from truth import claims, fork
from truth.source import Source

ASK = os.environ.get("TRUTH_NO_ASK") != "1"
PLAIN = re.compile(r"[a-z_]\w*")
OWNERS = {"String", "i32", "usize", "Vec", "bool", "u32", "char", "u8", "f64", "Box"}
FLIP = {"immutably": "mutably", "mutably": "immutably"}
TURN = {"is true": "is false", "is false": "is true", "doesn’t match": "matches", "matches": "doesn’t match", "succeeds": "returns early", "returns early": "succeeds"}


def plain(x): return isinstance(x, str) and PLAIN.fullmatch(x) is not None


def listed(v):
    n = claims.Names(v)
    n.items = (claims.Name(v),)
    return n


class Page:
    def __init__(self, items, good, both, rng, src):
        self.src, self.rng, self.out = src, rng, []
        self.items = [x for x in items if (x[0], x[3].sentence, x[3].form) in good]
        self.lines = [x for x in self.items if x[2] and ":line:" in x[0] and not x[3].heads and x[3].line is None]
        self.events = [x for x in self.items if not x[2] and x[3].line is None]
        self.bare = [x for x in self.events if not x[3].heads]
        self.both = both
        self.row = lambda o: src.clean.count("\n", 0, o) + 1
        self.tests = fork.tests(src)
        usable = {x[0] for x in self.lines if x[3].form in ("change", "notmut")}
        self.free = collections.defaultdict(set)      # row -> variables that own what they have, hold no borrow and are usable
        for i, w, lm, c, n in self.lines:
            if c.form == "value" and i in usable and plain(c.k["x"]) and c.k.get("t") in OWNERS:
                for r in range(w[1], max(w[2], w[1] + 1)): self.free[r].add(str(c.k["x"]))
        self.owned = {str(x[3].k["x"]) for x in self.lines if x[3].form in ("value", "points", "borrows") and plain(x[3].k.get("x"))}
        self.calls = sorted(set(re.findall(r"\b([a-z_]\w*)\(", src.clean)) - {"main"} - set(re.findall(r"\bfn (\w+)", src.clean)) | {"swap_remove"})

    def fn(self, n): return next((b for b in self.src.around(n) if b[2] == "fn"), None)

    def namesake(self, name, n):
        """Another variable of this function with that name: "key from L13" for "key from L21"."""
        m = re.fullmatch(r"([a-z_]\w*) from L(\d+)", name) if isinstance(name, str) else None
        rows = {int(l) for x in self.items for a in ("x", "y", "h", "by") if isinstance(x[3].k.get(a), str) and self.fn(x[1][1]) == self.fn(n) for l in re.findall(rf"\b{m[1]} from L(\d+)", x[3].k[a])} - {int(m[2])} if m else ()
        return claims.Name(f"{m[1]} from L{self.rng.choice(sorted(rows))}") if rows else None

    def around(self, n):
        """The variables of this function that have marks above this row."""
        f = self.fn(n)
        return sorted({x[1][0] for x in self.items if plain(x[1][0]) and x[1][0] in self.owned and x[1][1] < n and f and self.fn(x[1][1]) == f})

    def calm(self, n):
        """No way parts or meets on this row or before it in its function."""
        f = self.fn(n)
        if not f or "?" in self.src.clean[f[0]:self.src.offset(n) + len(self.src.rows[n - 1])]: return False
        return not any(f[0] < t.at < f[1] and self.row(t.at) <= n + 1 for t in self.tests)

    def put(self, item, rule, /, form=None, kind=None, heads=None, at=None, **k):
        """The claim of this item with these parts changed; `at`: another mark of the page to tell it on."""
        i, w, lm, c, n = at or item
        old = item[3]
        d = claims.Claim(kind or old.kind, form or old.form, "", old.heads if heads is None else heads, **{**{a: b for a, b in old.k.items() if a not in ("rows", "leg", "gray", "arm", "top")}, **{a: b for a, b in c.k.items() if a in ("rows", "leg", "gray", "arm", "top")}, **k})
        d.k = {a: b for a, b in d.k.items() if b is not None}
        told = ", ".join(f"{a}: {b}" for a, b in [("form", form), ("heads", heads), *k.items()] if b is not None)
        d.sentence, d.said, d.either, d.line = f"{old.sentence} [{told}]" + (f" [told on L{w[1]}]" if at else ""), old.said, None, old.line
        self.out.append(((i, w, lm, d, n), rule))

    def here(self, w, sentence):
        """Free variables all along this line, not named in the claim."""
        said = set(re.findall(r"\w+", sentence))
        return sorted(set.intersection(*[self.free[r] for r in range(w[1], max(w[2], w[1] + 1))]) - said)

    # -- lines ------------------------------------------------------------
    def on_lines(self):
        put, rng = self.put, self.rng
        for x in self.lines:
            i, w, lm, c, n = x
            k, f = c.k, c.form
            spare = self.here(w, c.sentence)
            if f == "borrowed":
                if plain(k.get("by")) and spare: put(x, "other holder", by=listed(rng.choice(spare)))
                put(x, "how", how=FLIP[k["how"]])
                all_ = claims.names(k.get("by") or "")
                if len(all_) > 1 and k.get("all") and len(claims.names(k["all"])) == len(all_) and all(map(plain, all_)): v = rng.choice(all_); put(x, "a holder left out", by=listed(v), all=listed(v))
            if f in ("points", "borrows") and k.get("of") and len(claims.names(k["of"])) == 1 and plain(k["of"]) and spare: put(x, "other target", of=listed(rng.choice(spare)), more=None)
            if f == "value" and plain(k["x"]) and all(k["x"] in self.free[r] for r in range(w[1], max(w[2], w[1] + 1))):
                put(x, "usable", kind="state", form=rng.choice(["moved", "gone", "none", "limit"]), t=None, owns=None)
                far = [y for y in self.lines if y[3].form in ("borrowed", "readonly", "limit") and y[3].k["x"] == k["x"] and y[1][0] == w[0]]
                if far: put(rng.choice(far), "other row", at=x)
                kinds = [t for t in ("String", "Vec", "bool", "i32", "HashMap", "char") if t != k.get("t")]
                put(x, "other type", t=rng.choice(kinds))
            if f in ("moved", "gone") and plain(k["x"]): put(x, "not usable", form=rng.choice(["value", "change", "still"]), l=None)
            if f == "limit" and plain(k["x"]) and not k.get("whole"): put(x, "not usable", form=rng.choice(["change", "readonly"]), during=None, dl=None, dby=None)
            if f == "readonly" and plain(k["x"]): put(x, "not usable", form="change", during=None, dl=None, dby=None)
            if f == "notmut": put(x, "mut", form="change")
            if f == "change" and plain(k.get("x")) and not k.get("r"): put(x, "mut", form="notmut")
            if f == "partly" and k.get("parts"): put(x, "still", form="still", x=listed(claims.names(k["parts"])[0]), parts=None)
            if f in ("limit", "readonly") and k.get("during") == "Line" and k.get("dl"):
                rows = [r for r in (k["dl"] + 1, k["dl"] + 2, k["dl"] - 1) if r > w[2] and self.fn(r) == self.fn(w[1]) and self.src.clean.split("\n")[r - 1].strip(" }),;")]
                if rows: put(x, "limit to another line", dl=rng.choice(rows))
            if f in ("limit", "readonly") and k.get("during") == "Used" and spare: put(x, "limit by another variable", dby=listed(rng.choice(spare)))
            if f == "early" and k.get("l"): put(x, "other let", l=k["l"] + 1)
            if plain(w[0]) and c.kind in ("state", "holder"):
                late = [y for y in self.bare if y[1][1] > w[2] and (y[3].form in ("moves", "reads", "lend") and any(v == w[0] for v in claims.names(y[3].k.get("x", "")))) and self.same_way(w[2], y[1][1])]
                if late: put(x, "still used", kind="reason", form="unused", x=claims.Name(w[0]), t=None)

    def same_way(self, a, b):
        """Row b is come to from row a whatever happens."""
        blocks = [x for x in self.src.around(b) if x[2] in ("fn", "block", "closure", "match")]
        lo, hi = self.src.offset(a), self.src.offset(b)
        return bool(blocks) and all(x[0] < lo for x in blocks) and not re.search(r"\b(return|break|continue|panic|loop|while|for)\b|\?", self.src.clean[lo:hi])

    # -- borrows ------------------------------------------------------------
    def on_borrows(self):
        put, rng = self.put, self.rng
        for x in self.bare:
            i, w, lm, c, n = x
            k, f = c.k, c.form
            if f == "lend":
                put(x, "how", how=FLIP[k["how"]])
                # (`let r = pick(&v);`: "pick borrows v until it returns".)
                if k.get("keep") and plain(k["keep"]) and k.get("h") and not isinstance(k["h"], claims.Name): put(x, "over when the call returns", keep=None, end=None, end_of=None, end_line=None, here=True, returns=True)
                if isinstance(k.get("h"), claims.Name) and plain(k["h"]):
                    spare = sorted(self.free[w[1]] - set(re.findall(r"\w+", c.sentence)))
                    if spare: v = rng.choice(spare); put(x, "other holder", h=claims.Name(v), keep=k.get("keep") and listed(v))
                elif isinstance(k.get("h"), str) and re.fullmatch(r"[\w:]+", k["h"]):
                    far = [g for g in self.calls if not re.search(rf"\b{g}\b", self.src.rows[w[1] - 1])]
                    if far and k["h"] not in ("this line", "this call"): put(x, "other call", h=rng.choice(far))
                if k.get("end") == "use" and k.get("end_line") and plain(k.get("end_of")) and k["end_line"] > w[1]:
                    l, h = k["end_line"], str(k["end_of"])
                    others = [v for v in self.around(w[1]) if v != h and v not in re.findall(r"\w+", c.sentence) and not re.search(rf"\b{v}\b", self.src.rows[l - 1])]
                    if others: put(x, "other last user", end_of=listed(rng.choice(others)), keep=None)
                    rows = [r for r in (l - 1, l + 1) if r > w[1] and not re.search(rf"\b{h}\b", self.src.rows[r - 1]) and self.src.rows[r - 1].strip()]
                    if rows: put(x, "other last line", end_line=rng.choice(rows))
                    if self.same_way(w[1], l):
                        put(x, "ends too early", kind="until", form="ends", h=claims.Name(h), why="used", keep=None, end=None)
                        put(x, "ends too early", kind="until", form="ended", keep=None, end=None, h=None, how=None)
                if not k.get("here") and k.get("end") == "use" and k.get("end_line", 0) > w[1] and self.same_way(w[1], k["end_line"]): put(x, "only here", here=True, end=None, keep=None)
            other = self.namesake(k.get("x") or "", w[1])
            if f == "lend" and other: put(x, "wrong one of two of a name", x=other)
            if f == "keeps" and k.get("all") and len(claims.names(k["all"])) > 1: v = claims.names(k["all"])[0]; put(x, "a holder left out", h=v, all=listed(v))
            if f == "ends":
                if k["why"] == "used": put(x, "new value", why="new")
                put(x, "how", how=FLIP[k["how"]])
                others = [v for v in self.around(w[1]) if v not in re.findall(r"\w+", c.sentence) and v in self.free[w[1]]]
                if others and k["why"] in ("used", "value", "gone") and plain(k.get("h")): put(x, "ends by another variable", h=claims.Name(rng.choice(others)))
            if f == "stays":
                spare = sorted(self.free[w[1]] - set(re.findall(r"\w+", c.sentence)))
                if spare: put(x, "other holder", by=listed(rng.choice(spare)))
            if c.kind == "holder" and f in ("now", "has", "it") and k.get("of"):
                spare = sorted(self.free[w[1]] - set(re.findall(r"\w+", c.sentence)))
                if spare and len(claims.names(k["of"])) == 1: put(x, "other target", of=listed(rng.choice(spare)), more=None)
            if f == "back" and not k.get("ref"):
                spare = sorted(self.free[w[1]] - set(re.findall(r"\w+", c.sentence)) - {str(k.get("x"))})
                if spare: put(x, "other target", x=claims.Name(rng.choice(spare)))

    # -- moves, drops, what a line does ---------------------------------------
    def on_acts(self):
        put, rng, src = self.put, self.rng, self.src
        ends = collections.defaultdict(set)
        for y in self.items:
            if y[3].kind == "drop" and y[3].k.get("x"): ends[str(y[3].k["x"])].add(y[1][1])
        for x in self.bare:
            i, w, lm, c, n = x
            k, f, said = c.k, c.form, set(re.findall(r"\w+", c.sentence))
            if c.kind == "move":
                other = self.namesake(k.get("y") or "", w[1])
                if other and f in ("moves", "result", "inside"): put(x, "wrong one of two of a name", y=other)
                # (`let m = n;` with numbers: "m borrows n".)
                if f == "moves" and k.get("how") == "copied" and plain(k.get("y")) and plain(k.get("x")): put(x, "borrows for copied", kind="holder", form="lend", how="immutably", h=claims.Name(k["y"]), y=None, t=None, why=None)
                if f in ("moves", "inside", "next", "building") and k.get("how") in ("moves", "copied"): put(x, "copied for moved" if k["how"] == "moves" else "moved for copied", how={"moves": "copied", "copied": "moves"}[k["how"]])
                if f in ("moves", "result", "inside") and plain(k.get("y")) and k.get("why", "to") == "to":
                    spare = [v for v in self.around(w[1]) if v not in said and v != k["y"] and not re.search(rf"\b{v}\b", src.rows[w[1] - 1])]
                    if spare: put(x, "other destination", y=claims.Name(rng.choice(spare)))
                if f == "moves" and plain(k.get("x")):
                    spare = [v for v in self.around(w[1]) if v not in said and not re.search(rf"\b{v}\b", src.rows[w[1] - 1])]
                    if spare: put(x, "other value", x=claims.Name(rng.choice(spare)))
                if f == "result" and re.fullmatch(r"[\w:]+", k.get("f") or ""):
                    far = [g for g in self.calls if not re.search(rf"\b{g}\b", src.rows[w[1] - 1])]
                    if far: put(x, "other call", f=rng.choice(far))
                if f in ("result", "owns", "now", "newvalue") and k.get("t") in OWNERS: put(x, "other type", t=rng.choice([t for t in ("String", "Vec", "bool", "i32", "HashMap", "char") if t != k["t"]]))
                if f == "late": put(x, "other let", l=k["l"] + 1)
            if c.kind == "drop" and plain(k.get("x") or w[0]):
                v = claims.Name(k.get("x") or w[0])
                if f == "dropped": put(x, "not dropped for dropped", form="nothing", x=v, t=None, parts=None)
                if f in ("itsmoved", "notdropped"): put(x, "dropped for not dropped", form="dropped", x=v, l=None)
                if f == "rest": put(x, "whole for part", form="dropped", x=v)
                if f == "old": put(x, "not dropped for dropped", form="oldmoved", x=v)
                if f == "oldmoved": put(x, "dropped for not dropped", form="old", x=v, l=None)
                if f in ("scope", "dropped") and not k.get("z"):
                    far = [y for y in self.bare if y[1][1] < w[1] and y[1][1] not in ends[str(v)] and self.fn(y[1][1]) == self.fn(w[1]) and re.search(rf"\b{v}\b", src.clean[self.fn(w[1])[0]:src.offset(y[1][1])])
                           and not re.search(r"\b(return|break|continue)\b|\?", src.clean.split("\n")[y[1][1] - 1])] if self.fn(w[1]) else []
                    if far: put(x, "other scope end", at=rng.choice(far), x=v)
            if c.kind == "reason" and plain(k.get("x")) and "inside" not in c.sentence:
                if f == "reads": put(x, "changes for reads", form="changes", only=None, also=None)
                if f == "changes" and "r" not in k: put(x, "reads for changes", form="reads", only=True)

    # -- conditions ---------------------------------------------------------
    def on_conditions(self):
        put, rng = self.put, self.rng
        for x in self.items:
            i, w, lm, c, n = x
            if c.kind == "closure" or c.line is not None: continue
            # (A scope ends, and what is in it is dropped, on the ways without the condition too.)
            if c.form == "scope" or c.k.get("does") == "Dropped" or c.form in ("now", "value", "newvalue", "field", "gone"): continue
            if len(c.heads) == 1 and (i, c.sentence, c.form) not in self.both and c.form not in ("back", "keeps"):
                h = c.heads[0]
                turned = re.sub(r" (is true|is false|doesn’t match|matches|succeeds|returns early)\b", lambda m: " " + TURN[m[1]], h)
                if turned != h and not re.match(r"In the", h): put(x, "condition turned round" + (", what comes next" if c.kind == "path" else ""), heads=[turned])
                m = re.match(r"In the (.+?) arm( on L(\d+))?$", h)
                same = lambda a, b: re.sub(r"\s+", "", a) == re.sub(r"\s+", "", b)
                if m:
                    arms = [t.arms for t in self.tests if any(same(m[1], a[1]) and (not m[3] or self.row(a[0]) == int(m[3]) or self.row(t.at) == int(m[3])) for a in t.arms)]
                    others = [a for a in (arms[0] if len(arms) == 1 else ()) if not same(m[1], a[1])]
                    # (Where the page says the same of that arm too, it is no damage.)
                    also = {re.sub(r"\s+", "", re.sub(r" on L\d+$", "", y[3].heads[0])) for y in self.items if y[0] == i and len(y[3].heads) == 1 and y[3].form == c.form and all(y[3].k.get(a) == c.k.get(a) for a in ("x", "does", "how", "y", "z"))}
                    others = [a for a in others if re.sub(r"\s+", "", f"In the {a[1]} arm") not in also]
                    if others: a = rng.choice(others); put(x, "other arm", heads=[f"In the {a[1]} arm on L{self.row(a[0])}"])
                if ":line:" in i and c.kind == "state": put(x, "condition left out", heads=())

    # -- where ways part and meet -------------------------------------------
    def on_paths(self):
        put, rng, src = self.put, self.rng, self.src
        calm = [y for y in self.bare if ":dot" in y[0] and self.calm(y[1][1]) and y[3].kind in ("move", "holder")]
        for x in self.events:
            i, w, lm, c, n = x
            k, f = c.k, c.form
            if c.kind != "path": continue
            mine = [y for y in calm if ":parameter" not in y[0] and self.fn(y[1][1]) == self.fn(w[1])]
            if f in ("meet", "part", "over", "tested", "guardreads") and mine: put(x, {"meet": "meet where nothing meets", "part": "part where nothing parts", "over": "never past this line", "tested": "tests nothing", "guardreads": "tests nothing"}[f], at=rng.choice(mine))
            if f == "next":
                put(x, "next: does another thing", does="Gets" if k["does"] != "Gets" else "Moves")
                rows = [r for r in range(w[1] + 1, self.row(self.fn(w[1])[1]) if self.fn(w[1]) else 0) if r != k.get("l") and src.rows[r - 1].strip(" })") and not re.search(rf"\b{re.escape(re.findall(r'[A-Za-z_]\w*', k['x'])[0])}\b", src.rows[r - 1])]
                if k.get("l") and rows: put(x, "next: on another line", l=rng.choice(rows))
        for x in self.items:
            i, w, lm, c, n = x
            k = c.k
            if c.kind != "path": continue
            if c.form == "skips":
                rows = sorted({y[1][1] for y in calm if self.fn(y[1][1]) == self.fn(w[1]) and ":parameter" not in y[0]})
                if rows: r = rng.choice(rows); put(x, "skips what no way skips", a=r, b=r)
            if c.form == "barred" and k.get("l"):
                root = re.findall(r"[A-Za-z_]\w*", k["lender"])
                rows = [r for r in range(1, len(src.rows) + 1) if self.fn(r) == self.fn(w[1]) and src.rows[r - 1].strip(" })") and r != k["l"] and not (root and re.search(rf"\b{root[0]}\b", src.rows[r - 1]))]
                if rows: put(x, "barred by another line", l=rng.choice(rows))
                put(x, "barred: does another thing", does="Moves" if k["does"] != "Moves" else "Gets")
                put(x, "how", how=FLIP[k["how"]]) if k.get("how") else None

    # -- closures -----------------------------------------------------------
    def on_closures(self):
        put, rng = self.put, self.rng
        for x in self.items:
            i, w, lm, c, n = x
            k, f = c.k, c.form
            if c.kind != "closure": continue
            if f == "owns": put(x, "closure: borrows for owns", form="borrows", how=rng.choice(["immutably", "mutably"]))
            if f == "borrows":
                put(x, "closure: owns for borrows", form="owns", how=None)
                put(x, "how", how=FLIP[k["how"]])
            if f in ("owns", "borrows"):
                spare = [v for v in sorted(self.free[w[1]]) if not re.search(rf"\b{v}\b", self.src.rows[w[1] - 1]) and v not in c.sentence]
                if spare and re.search(r"[;}]\s*$", self.src.clean.split("\n")[w[1] - 1]): put(x, "closure takes nothing of it", x=claims.Name(rng.choice(spare)))
            if f == "does":
                if k["does"] == "OnlyReads": put(x, "closure: does another thing", does="Changes")
                elif k["does"] in ("Changes", "CanChange", "Moves"): put(x, "closure: does another thing", does="OnlyReads")
                if k.get("when"):
                    turned = re.sub(r" (is true|is false|doesn’t match|matches)\b", lambda m: " " + TURN[m[1]], k["when"][0])
                    if turned != k["when"][0]: put(x, "closure: condition turned round", when=[turned])

    def all(self):
        for part in (self.on_lines, self.on_borrows, self.on_acts, self.on_conditions, self.on_paths, self.on_closures): part()
        return self.out


def run(job):
    path, page, seed = job
    rows, stats = text_truth.check(path, page, ASK)
    if stats.get("failed"): return []
    good = {(i, s, f) for i, s, k, f, a in rows if a.v == "confirmed"} - {(i, s, f) for i, s, k, f, a in rows if a.v != "confirmed"}
    both = {(i, s, f) for i, s, k, f, a in rows if getattr(a, "both", False) or getattr(a, "also", False)}
    rules, src = [], Source(Path(path).read_text())
    def extra(items):
        got = Page(items, good, both, random.Random(seed + Path(path).stem), src).all()
        rules.extend(got)
        return [x for x, _ in got]
    rows, stats = text_truth.check(path, page, ASK, extra=extra)
    if stats.get("failed"): return [(Path(path).stem, "FAILED", "", "", "failed", stats["why"][-200:].replace("\n", " "), "", "")]
    return [(Path(path).stem, r, x[0], x[3].sentence, a.v, a.why, a.way or "", kind) for (x, r), (*_, kind, _, a) in zip(rules, rows)]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("programs", nargs="+"); ap.add_argument("--pages", required=True); ap.add_argument("--out"); ap.add_argument("--per-rule", type=int, default=25)
    ap.add_argument("--seed", default="1"); ap.add_argument("--jobs", type=int, default=int(os.environ.get("STEVEDORE_THREADS", 4)))
    a = ap.parse_args()
    text_truth.driver()
    with ProcessPoolExecutor(a.jobs) as pool: res = [x for r in pool.map(run, [(p, a.pages, a.seed) for p in a.programs]) for x in r]
    rng, by = random.Random(a.seed), collections.defaultdict(list)
    for x in sorted(res): by[x[1]].append(x)
    lines, total = [], collections.Counter()
    print(f"{'rule':38} {'there':>6} {'tried':>6}  contradicted  stops the gate     undecided  confirmed")
    for rule, xs in sorted(by.items()):
        # (Few from one program, or one long program decides the number.)
        rng.shuffle(xs); per = collections.Counter(); pick = []
        for x in xs:
            if per[x[0]] < 2 and len(pick) < a.per_rule: per[x[0]] += 1; pick.append(x)
        c = collections.Counter(x[4] for x in pick); c["gate"] = sum(x[4] == "contradicted" and (x[6] in ("asked", "both") or x[7] in text_truth.STOPS) for x in pick); total += c
        print(f"{rule:38} {len(xs):6} {len(pick):6} {c['contradicted']:6} {100 * c['contradicted'] / len(pick):4.0f} %  {100 * c['gate'] / len(pick):15.0f} %  {c['undecided']:8} {c['confirmed']:10}")
        lines += ["\t".join(x) for x in pick]
    n = sum(total[v] for v in total if v != "gate")
    print(f"{'all':38} {len(res):6} {n:6} {total['contradicted']:6} {100 * total['contradicted'] / max(1, n):4.0f} %  {100 * total['gate'] / max(1, n):15.0f} %  {total['undecided']:8} {total['confirmed']:10}")
    if a.out: Path(a.out).write_text("program\trule\tmark\tfalse claim\tverdict\treason\tway\tkind\n" + "\n".join(lines) + "\n")


if __name__ == "__main__": main()
