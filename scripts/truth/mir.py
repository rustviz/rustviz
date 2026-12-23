"""What rustc knows of one function, asked in the words of the texts.

Reads the dump of `facts.rs` and answers, for a gap between two source lines:
which values are there on each path (`status`), which loans rustc counts as in
force (`Body.loans_at`), and who holds them on each path (`holders`).

A point is (block, index of the step it stands before); (block, number of
steps) is the way out of the block, before it joins another.

Paths are kept apart: a state is one path's facts, never a union. `real` edges
are those a program can take. `never` edges exist for the borrow checker only
(imaginary match edges): they decide what may be used, never who holds what.
"""
import collections, re

CAP = 400   # states kept per point; beyond it an answer is "not decidable"


def prefix(a, b):
    """Place a contains place b (or is it)."""
    return a[0] == b[0] and tuple(b[1][:len(a[1])]) == tuple(a[1])


def index_free(p):
    return (p[0], tuple("[]" if s.startswith("[") else s for s in p[1]))


def overlap(a, b):
    if a[0] != b[0]: return False
    for x, y in zip(a[1], b[1]):
        if x == y: continue
        # A constant index apart from another constant index is another element.
        if not (x.startswith("[") and y.startswith("[")) or re.fullmatch(r"\[-?\d+\]", x) and re.fullmatch(r"\[-?\d+\]", y): return False
    return True


def tup(p):
    return (p[0], tuple(p[1]))


class Body:
    def __init__(self, d, crate):
        self.d, self.crate = d, crate
        self.name, self.args = d["name"], d["args"]
        self.lo, self.hi = d["span"][0], d["span"][2]
        self.blocks, self.locals = d["blocks"], d["locals"]
        self.names = [(n["name"], tup(n["place"]), n["decl"][0], (n["scope"][0], n["scope"][2]), n["decl"][1]) for n in d["names"] if n["place"] and not n["decl"][4]]    # (`iter`, `args`: names inside macros)
        self.loans = d["loans"] = d["loans"] + d.pop("quiet", [])      # (`quiet`: rustc keeps none of these; see `_quiet`)
        self.through = {(l, tuple(p)) for l, p in d.get("through", ())}
        self.numbers = {(l, tuple(p)): n for l, p, n in d.get("numbers", ())}
        for l in self.loans:
            l["of"], l["to"], l["at"] = tup(l["of"]), tup(l["to"]), tuple(l["at"])
        self.loan_at = {l["at"]: i for i, l in enumerate(self.loans)}
        self.ends = {tuple(p): v for p, v in d["loan_ends"]}
        self.preds = collections.defaultdict(list)
        for b, bl in enumerate(self.blocks):
            for n in bl["t"]["next"]: self.preds[n].append(b)
        self.back = self._back()
        self.real = self._reach(False)
        self.counted = self._reach(True)
        self.sub_all, self.sub_at = collections.defaultdict(set), collections.defaultdict(lambda: collections.defaultdict(set))
        everywhere = collections.defaultdict(set)
        for a, c, at in d["subset"]:
            self.sub_all[a].add(c)
            if at is None: everywhere[a].add(c)
            else:
                for p in at: self.sub_at[tuple(p)][a].add(c)
        self.everywhere = everywhere
        self._flow = {}
        self.loose, self.tail = set(), set()      # gaps without a step of their own; behind a block's result
        self._live = {}
        self._hold = None
        self.spots = [[l["at"]] for l in self.loans]      # (where a loan is made: once per copy of its block)
        self.view, self.tags, self.whole = None, None, self      # (see `fork.py`)
        if any(l.get("quiet") and "root" not in l for l in self.loans): self._quiet()

    def sees(self, at):
        """The view shows this point, or the test isn't decided there yet."""
        return self.view is None or self.tags.get(at) in self.view or self.tags.get(at) in (None, "T")

    # -- the graph ---------------------------------------------------------
    def _reach(self, never):
        seen, todo = {0}, [0]
        while todo:
            t = self.blocks[todo.pop()]["t"]
            for n in t["next"] + (t["never"] if never else []):
                if n not in seen: seen.add(n); todo.append(n)
        return seen

    def _back(self):
        """Edges that start the next pass of a loop."""
        out, state, todo = set(), {}, [(0, iter(self.blocks[0]["t"]["next"]))]
        state[0] = 1
        while todo:
            b, it = todo[-1]
            n = next(it, None)
            if n is None: state[b] = 2; todo.pop()
            elif state.get(n) == 1: out.add((b, n))
            elif n not in state: state[n] = 1; todo.append((n, iter(self.blocks[n]["t"]["next"])))
        return out

    def edges(self, b, never=False):
        t = self.blocks[b]["t"]
        return t["next"] + (t["never"] if never else [])

    def steps(self, b):
        """Statements and the terminator, by index."""
        bl = self.blocks[b]
        return bl["st"] + [bl["t"]]

    def flows(self, r):
        """Regions a loan in r may flow into."""
        if r not in self._flow:
            seen, todo = {r}, [r]
            while todo:
                for n in self.sub_all.get(todo.pop(), ()):
                    if n not in seen: seen.add(n); todo.append(n)
            self._flow[r] = seen
        return self._flow[r]

    def flows_at(self, r, p):
        seen, todo, here = {r}, [r], self.sub_at.get(p, {})
        while todo:
            x = todo.pop()
            for n in list(here.get(x, ())) + list(self.everywhere.get(x, ())):
                if n not in seen: seen.add(n); todo.append(n)
        return seen

    # -- loans in force, as rustc counts them ------------------------------
    def loans_before(self, never=True):
        """(block, index) -> loans in force before that step."""
        key = ("loans", never)
        if key in self._flow: return self._flow[key]
        entry, out = {0: frozenset()}, {}
        todo = [0]
        while todo:
            b = todo.pop()
            s = set(entry[b])
            for i, st in enumerate(self.steps(b)):
                s -= set(self.ends.get((b, i), ()))
                out[b, i] = frozenset(s)
                s = self._after_loans(s, st, (b, i))
            on = self.edges(b, never)
            out[b, len(self.steps(b))] = frozenset(l for l in s if not on or any(l not in self.ends.get((n, 0), ()) for n in on))
            for n in on:
                x = frozenset(s) | entry.get(n, frozenset())
                if x != entry.get(n): entry[n] = x; todo.append(n)
        self._flow[key] = out
        return out

    # -- borrows rustc keeps no loan for -----------------------------------
    def _quiet(self):
        """Behind a `&` no use could conflict with a borrow, so rustc forgets it at
        once. Its region tells how long it lasts all the same: from here, as far as
        the region goes, the way rustc ends its own loans."""
        for i, l in enumerate(self.loans):
            if not l.get("quiet"): continue
            l["root"] = l["of"]
            l["of"], l["thru"] = self.source_of(l["of"])
            twin = self.guards().get(l["root"][0])
            if twin is not None and l["root"][1][:1] == ("*",):
                # (Read in a guard: by the pattern's name, and the place it stands for there.)
                l["also"] = (twin, l["root"][1][1:])
                if l["of"][0] == l["root"][0]: l["of"], l["thru"] = l["also"], self.thru(l["also"])
                # (`A(x, _) | B(_, x) if x.is_empty()`: one place for each pattern.)
                l["more"] = [(q, self.thru(q) | {i - 1 + len(p[1]) for i in self.thru(l["root"]) if i}) for st in self._flow["puts"].get(l["root"][0], ()) if st["k"] == "assign" and not st["to"][1] and st["v"]["r"] == "ref"
                             for p in [tup(st["v"]["p"])] for q in [(p[0], p[1] + l["root"][1][1:])]]
            for q in self.run_out(l["region"], l["at"]): self.ends[q] = [*self.ends.get(q, ()), i]
        self.d["loan_ends"] = [[p, v] for p, v in self.ends.items()]

    def source_of(self, p):
        """`*_7` with `_7 = copy *w` is `**w`: the place without rustc's own helpers,
        and which of its steps go through a `&` or a raw pointer."""
        thru = self.thru(p)
        if "puts" not in self._flow:
            puts = self._flow["puts"] = collections.defaultdict(list)
            for b in range(len(self.blocks)):
                for st in self.steps(b):
                    if st.get("to"): puts[st["to"][0]].append(st)
            self._flow["user"] = {q[0] for _, q, *_ in self.names}
        for _ in range(12):
            got = self._flow["puts"].get(p[0], ())
            if p[0] <= self.args or len(got) != 1 or got[0]["k"] != "assign" or got[0]["to"][1]: break
            v = got[0]["v"]
            if p[0] in self._flow["user"] and p[0] not in self.guards(): break
            if v["r"] in ("use", "cast") and v["ops"][0][0] != "const": q, rest = tup(v["ops"][0][1]), p[1]
            elif v["r"] == "ref" and p[1][:1] == ("*",): q, rest = tup(v["p"]), p[1][1:]
            else: break
            n = len(p[1]) - len(rest)
            thru = self.thru(q) | {i - n + len(q[1]) for i in thru if i >= n}
            p = (q[0], q[1] + rest)
        return p, thru

    def thru(self, p):
        """Which steps of this place go through a `&` or a raw pointer."""
        return {i for i, e in enumerate(p[1]) if e == "*" and (p[0], p[1][:i]) in self.through}

    def for_guard(self, l):
        """A guard reads a pattern's variable through a reference rustc makes for it,
        under the variable's own name: nothing the program borrows."""
        return not l["to"][1] and l["to"][0] in self.guards()

    def guards(self):
        """{such a reference: the variable it reads}: of two of one name and place, the one that points to the other's type."""
        if "guards" not in self._flow:
            by = collections.defaultdict(set)
            for n, q, line, _, col in self.names:
                if not q[1]: by[n, line, col].add(q[0])
            ty = lambda v: re.sub(r"'\{erased\} ", "", self.locals[v]["ety"])
            self._flow["guards"] = {g: v for vs in by.values() for g in vs for v in vs if v != g and ty(g) == "&" + ty(v)}
        return self._flow["guards"]

    def lends(self, l, p):
        """This loan is one of place p: of the place, a part of it, or all it is in.
        `**w` is no part of `*w` where the step between goes through a `&`: the
        borrow is of something `*w` only leads to."""
        for q, thru in [(l["also"], self.thru(l["also"])), *l.get("more", ())] if "also" in l else ():
            if overlap(q, p) and not any(i >= len(p[1]) for i in thru) and not any(i >= len(q[1]) for i in self.thru(p)): return True
        if not overlap(l["of"], p): return False
        n, m = len(p[1]), len(l["of"][1])
        if n <= m: return not any(i >= n for i in l.get("thru", ()))
        return not any(i >= m for i in self.thru(p))

    def region_points(self, r):
        """The points in this region, as rustc finds them: where a variable is still
        read, or dropped, whose type has a region it flows into. None: all."""
        rs = self.flows(r)
        if not rs.isdisjoint(self.d.get("universal", ())): return None
        key = ("region", frozenset(rs))
        if key not in self._flow:
            read, needs = self.live_before(True, False), collections.defaultdict(set)
            for l, x in self.d.get("drops", ()): needs[l].add(x)
            mine = {v for v, l in enumerate(self.locals) if not rs.isdisjoint(l["regions"])}
            out = {q for q, vs in read.items() if not mine.isdisjoint(vs)}
            for v in needs:
                if not rs.isdisjoint(needs[v]): out |= self._until_dropped(v)
            self._flow[key] = out
        return self._flow[key]

    def _until_dropped(self, v):
        """Where v has a value that is dropped further down."""
        if ("dropped", v) in self._flow: return self._flow["dropped", v]
        has = {q for q, ss in self.status((v, ()), True).items() if any(s[0] == "init" for s in ss)}
        todo = [(b, i) for b in self.counted for i, st in enumerate(self.steps(b)) if st["k"] == "drop" and st["p"][0] == v]
        back, seen = collections.defaultdict(list), set()
        for b in self.counted:
            for n in self.edges(b, True): back[n].append(b)
        while todo:
            q = todo.pop()
            if q in seen or q not in has: continue
            seen.add(q)
            for p in [(q[0], q[1] - 1)] if q[1] else [(b, len(self.steps(b)) - 1) for b in back[q[0]]]:
                if v not in self._uses(self.steps(p[0])[p[1]])[1]: todo.append(p)
        self._flow["dropped", v] = seen
        return seen

    def run_out(self, r, at):
        """Where a borrow of this region, made at `at`, is over: the first points outside."""
        inside = self.region_points(r)
        if inside is None: return []
        out, seen, todo = set(), set(), [at]
        while todo:
            b, i = todo.pop()
            for q in [(b, i + 1)] if i + 1 < len(self.steps(b)) else [(n, 0) for n in self.edges(b, True)]:
                if q in seen or q in out: continue
                if q in inside: seen.add(q); todo.append(q)
                else: out.add(q)
        return sorted(out)

    def _after_loans(self, s, st, at):
        s = set(s)
        k = st["k"]
        if k == "dead": s = {l for l in s if self.loans[l]["of"][0] != st["l"]}
        to = tup(st["to"]) if st.get("to") else None
        if to is not None:
            s = {l for l in s if not (prefix(to, self.loans[l]["of"]) and not any(x.startswith("[") for x in to[1]))}
        if at in self.loan_at: s.add(self.loan_at[at])
        return s

    # -- liveness ----------------------------------------------------------
    def _uses(self, st):
        """(locals read or borrowed, locals wholly written)"""
        u, w = set(), set()
        def op(o):
            if o[0] != "const": u.add(o[1][0]); u.update(int(x[2:-1]) for x in o[1][1] if x.startswith("[_"))
        k = st["k"]
        v = st.get("v")
        if v:
            for o in v.get("ops", ()): op(o)
            if v.get("p"): u.add(v["p"][0])
        for o in st.get("ops", ()): op(o)
        for f in ("on", "fop"):
            if st.get(f): op(st[f])
        if k in ("drop", "fake"): u.add(st["p"][0])
        if k == "return": u.add(0)
        if st.get("to"):
            if st["to"][1]: u.add(st["to"][0]) if "*" in st["to"][1] else None
            else: w.add(st["to"][0])
        if k in ("dead", "live"): w.add(st["l"])
        return u, w

    def live_before(self, never=False, drops=True):
        """(block, index) -> locals that are read later on some path (or dropped)."""
        if (never, drops) in self._live: return self._live[never, drops]
        entry, out = collections.defaultdict(frozenset), {}
        back = collections.defaultdict(list)
        blocks = self.counted if never else self.real
        for b in blocks:
            for n in self.edges(b, never): back[n].append(b)
        todo = sorted(blocks)
        while todo:
            b = todo.pop()
            s = set()
            for n in self.edges(b, never): s |= entry[n]
            steps = self.steps(b)
            out[b, len(steps)] = frozenset(s)
            for i in range(len(steps) - 1, -1, -1):
                u, w = self._uses(steps[i])
                if not drops and steps[i]["k"] == "drop": u = set()
                s = (s - w) | u
                out[b, i] = frozenset(s)
            if frozenset(s) != entry[b] or b not in entry:
                entry[b] = frozenset(s); todo += back[b]
        self._live[never, drops] = out
        return out

    # -- who holds which loan, path by path --------------------------------
    def _allowed(self, loan, local):
        """rustc's region constraints let this loan sit in this variable."""
        rs = self.locals[local]["regions"]
        return bool(rs) and not self.flows(self.loans[loan]["region"]).isdisjoint(rs)

    def _read(self, s, place):
        """Loans that come with the value of `place`: {(rest of path, loan)}."""
        p = index_free(place)
        cut = p[1].index("*") if "*" in p[1] else None
        out = set()
        for (h, l) in s:
            if h[0] != p[0]: continue
            q = h[1]
            if cut is not None:
                if q[:cut] == p[1][:cut] or p[1][:len(q)] == q: out.add(((), l))
            elif q[:len(p[1])] == p[1]: out.add((q[len(p[1]):], l))
            elif p[1][:len(q)] == q: out.add(((), l))
        return out

    def _write(self, s, to, parts):
        """Store `parts` into `to`, on this path."""
        p = index_free(to)
        s = set(s)
        if "*" in p[1]:
            # Through a reference: what it points to gets the loans too.
            cut = p[1].index("*")
            ref = (p[0], p[1][:cut])
            for (h, l) in list(s):
                if h == ref or prefix(ref, h) or prefix(h, ref):
                    of = index_free(self.loans[l]["of"])
                    if "*" not in of[1]: s |= {((of[0], of[1] + p[1][cut + 1:] + r), x) for r, x in parts if self._allowed(x, of[0])}
            s |= {(ref, x) for r, x in parts if self._allowed(x, ref[0])}
            return s
        if "[]" not in p[1]: s = {(h, l) for h, l in s if not prefix(p, h)}
        s |= {((p[0], p[1] + r), x) for r, x in parts if self._allowed(x, p[0])}
        return s

    def _step(self, s, st, at):
        k = st["k"]
        if k in ("dead", "live"): return {(h, l) for h, l in s if h[0] != st["l"]}
        if k == "assign":
            v, to = st["v"], tup(st["to"])
            r = v["r"]
            parts = set()
            if r in ("use", "cast"):
                for o in v["ops"]:
                    if o[0] != "const": parts |= self._read(s, tup(o[1]))
            elif r == "repeat":
                for o in v["ops"]:
                    if o[0] != "const": parts |= {(("[]",) + q, l) for q, l in self._read(s, tup(o[1]))}
            elif r == "agg":
                head = (v["what"],) if v["what"].startswith("@") else ()
                for f, o in zip(v["fields"], v["ops"]):
                    if o[0] != "const":
                        f = "[]" if f.startswith("[") else f
                        parts |= {(head + (f,) + q, l) for q, l in self._read(s, tup(o[1]))}
            elif r in ("ref", "raw"):
                p = tup(v["p"])
                if at in self.loan_at: parts.add(((), self.loan_at[at]))
                if "*" in p[1]: parts |= {((), l) for _, l in self._read(s, p)}
                else: parts |= {((), l) for _, l in self._read(s, p)}
            s = self._moved_out(s, v.get("ops", ()))
            return self._write(s, to, parts)
        if k == "call":
            got, extra = set(), set()
            ops = [o for o in st["ops"] if o[0] != "const"]
            dest = set(self.locals[st["to"][0]]["regions"])
            held = [(o, {l for _, l in self._read(s, tup(o[1]))}) for o in ops]
            if st["fop"][0] != "const": held.append((st["fop"], {l for _, l in self._read(s, tup(st["fop"][1]))}))
            for o, ls in held:
                for l in ls:
                    mine = [r for r in o[2] if r in self.flows(self.loans[l]["region"])]
                    reach = set().union(*[self.flows_at(r, at) for r in mine]) if mine else set()
                    if reach & dest: got.add(((), l))
                    # `v.push(r)`: what a `&mut` argument points to may keep it.
                    for o2, ls2 in held:
                        if o2 is o or not self.locals[o2[1][0]]["ref"] == "mut": continue
                        if reach & set(o2[2]) and l not in ls2:
                            for l2 in ls2:
                                of = index_free(self.loans[l2]["of"])
                                if self.loans[l2]["kind"] == "mut":
                                    if "*" not in of[1]:
                                        if self._allowed(l, of[0]): extra.add((of, l))
                                    elif self._allowed(l, of[0]): extra.add(((of[0], of[1][:of[1].index("*")]), l))
            s = self._moved_out(s, st["ops"])
            s = self._write(s, tup(st["to"]), got)
            return s | extra
        return s

    def _moved_out(self, s, ops):
        for o in ops:
            if o[0] == "move":
                p = index_free(tup(o[1]))
                if "*" not in p[1] and "[]" not in p[1]: s = {(h, l) for h, l in s if not prefix(p, h)}
        return s

    def held(self):
        """(block, index) -> {((local, path), loan)}: the references a variable can
        have there, on one way or another, also if nothing reads it again."""
        if "held" in self._flow: return self._flow["held"]
        entry, out, todo = {0: frozenset()}, {}, [0]
        while todo:
            b = todo.pop()
            s = entry[b]
            for i, st in enumerate(self.steps(b)):
                out[b, i] = s
                s = frozenset(self._step(s, st, (b, i)))
            out[b, len(self.steps(b))] = s
            for n in self.edges(b):
                x = s | entry.get(n, frozenset())
                if x != entry.get(n): entry[n] = x; todo.append(n)
        self._flow["held"] = out
        return out

    def holders(self):
        """(block, index) -> set of states, one per kind of path; None: too many.
        A state is a frozenset of ((local, path), loan), loans in force only."""
        if self._hold is not None: return self._hold
        live, loans = self.live_before(True), self.loans_before()
        keep = lambda s, p: frozenset((h, l) for h, l in s if l in loans.get(p, ()) and h[0] in live.get(p, ()))
        entry = collections.defaultdict(set)
        entry[0] = {frozenset()}
        out, todo, full = collections.defaultdict(set), [(0, frozenset())], False
        while todo:
            b, s = todo.pop()
            steps = self.steps(b)
            for i, st in enumerate(steps):
                s = keep(s, (b, i))
                if s in out[b, i] and i: pass
                out[b, i].add(s)
                s = frozenset(self._step(s, st, (b, i)))
            out[b, len(steps)].add(keep(s, (b, len(steps))))
            for n in self.edges(b):
                x = keep(s, (n, 0))
                if x not in entry[n]:
                    entry[n].add(x); todo.append((n, x))
                    if len(entry[n]) > CAP: self._hold = {}; self.too_many = True; return self._hold
        self.too_many = False
        self._hold = out
        return out

    # -- does the place have its value -------------------------------------
    @staticmethod
    def _fate(s, st, at, x):
        """What this step does to the state of place x."""
        def moves(s, ops):
            for o in ops:
                if o[0] != "move": continue
                p = tup(o[1])
                if prefix(p, x): s = ("moved", frozenset({(p, at)}))
                elif prefix(x, p) and s[0] == "init": s = (s[0], s[1] | {(p, at)})
            return s
        def assign(s, to):
            if prefix(to, x): return ("init", frozenset())
            if prefix(x, to): return (s[0], frozenset(m for m in s[1] if not prefix(to, m[0])))
            return s
        k = st["k"]
        if k == "assign": return assign(moves(s, st["v"].get("ops", ())), tup(st["to"]))
        if k == "call": return assign(moves(s, st["ops"] + [st["fop"]]), tup(st["to"]))
        if k == "drop":
            if prefix(tup(st["p"]), x) and s[0] == "init": return ("gone", frozenset())
        elif k in ("dead", "live") and st["l"] == x[0]: return ("none", frozenset())
        return s

    def status(self, x, never=False):
        """(block, index) -> set of (base, parts moved out): base is "none"
        (no value yet), "init", "moved" or "gone"; each with the move's step."""
        x = tup(x)
        key = ("status", x, never)
        if key in self._flow: return self._flow[key]
        start = ("init", frozenset()) if 1 <= x[0] <= self.args or (x[0] in self.captured()) else ("none", frozenset())
        entry, out, todo = collections.defaultdict(set), collections.defaultdict(set), [(0, start)]
        entry[0].add(start)
        while todo:
            b, s = todo.pop()
            for i, st in enumerate(self.steps(b)):
                out[b, i].add(s)
                s = self._fate(s, st, (b, i), x)
            out[b, len(self.steps(b))].add(s)
            for n in self.edges(b, never):
                if s not in entry[n]: entry[n].add(s); todo.append((n, s))
        self._flow[key] = out
        return out

    def fates(self, x):
        """Like `status`, on the ways of the view, with the variant the value is
        or a part of it is known to have there: (base, parts moved out, {(path, variant)})."""
        x = tup(x)
        key = ("fates", x)
        if key in self._flow: return self._flow[key]
        plain = self.status(x)
        tests = {}      # block -> (path of the tested part, {successor: variant or None})
        for b, bl in enumerate(self.blocks):
            t = bl["t"]
            if t["k"] != "switch" or t["on"][0] == "const": continue
            on = tup(t["on"][1])
            read = next((st["v"] for st in reversed(bl["st"]) if st["k"] == "assign" and tup(st["to"]) == on and st["v"]["r"] == "read" and prefix(x, tup(st["v"]["p"]))), None)
            if not read: continue
            names, told = {str(a): n for a, n in read.get("variants", ())}, set()
            to = {}
            for v, n in t["vals"]: to[n] = names.get(v) if n not in to else None; told.add(v)
            rest = [n for v, n in names.items() if v not in told]
            if t["otherwise"] not in to: to[t["otherwise"]] = rest[0] if len(rest) == 1 else None
            tests[b] = (tup(read["p"])[1][len(x[1]):], to)
        # (`o = None;` is built aside and then put in: hidden values built once, as one variant.)
        puts = collections.defaultdict(list)
        for b in range(len(self.blocks)):
            for st in self.steps(b):
                if st["k"] == "assign": puts[st["to"][0]].append(st)
        built = {l: ss[0]["v"]["what"][1:] for l, ss in puts.items() if len(ss) == 1 and not ss[0]["to"][1] and ss[0]["v"]["r"] == "agg" and ss[0]["v"]["what"].startswith("@")}
        entry, out, start = collections.defaultdict(set), collections.defaultdict(set), None
        todo = [(0, s, frozenset()) for s in plain.get((0, 0), ())]
        entry[0] = {(s, v) for _, s, v in todo}
        shut, sure = [], None       # edges the known variant rules out; the points programs come to
        while todo or shut:
            if not todo:
                # (`let o = Some(s); let Some(x) = o else { return };`: what is told of the `else` is told as if a program came there.)
                if sure is None: sure = {at for at, ss in out.items() if ss}
                b, n, s, v, k = shut.pop()
                if not entry[n]: v = frozenset(e for e in v if e[0] != k[0]) | {k}; entry[n].add((s, v)); todo.append((n, s, v))
                continue
            b, s, v = todo.pop()
            for i, st in enumerate(self.steps(b)):
                if sure is None or (b, i) not in sure: out[b, i].add((*s, v))
                s2 = self._fate(s, st, (b, i), x)
                to = tup(st["to"]) if st.get("to") else None
                if to and prefix(to, x) or st["k"] in ("dead", "live") and st["l"] == x[0]: v = frozenset()
                elif to and prefix(x, to): v = frozenset(k for k in v if not prefix((0, to[1][len(x[1]):]), (0, k[0])))
                # (`let m = o.as_mut()`: through a mutable borrow it can become another variant.)
                if st["k"] == "assign" and st["v"]["r"] in ("ref", "raw") and st["v"].get("kind") == "mut" and overlap(tup(st["v"]["p"]), x): v = frozenset()
                if to and prefix(x, to) and st["k"] == "assign" and st["v"]["r"] == "agg" and st["v"]["what"].startswith("@"): v |= {(to[1][len(x[1]):], st["v"]["what"][1:])}
                if to and prefix(x, to) and st["k"] == "assign" and st["v"]["r"] == "use" and st["v"]["ops"][0][0] == "move" and not st["v"]["ops"][0][1][1] and st["v"]["ops"][0][1][0] in built: v |= {(to[1][len(x[1]):], built[st["v"]["ops"][0][1][0]])}
                if s2[0] == "init" and s2[1]:      # (what moved out of `@Some` says which variant it is)
                    v |= {(r[:i], e[1:]) for m in s2[1] for r in [m[0][1][len(x[1]):]] for i, e in enumerate(r) if e.startswith("@")}
                s = s2
            if sure is None or (b, len(self.steps(b))) not in sure: out[b, len(self.steps(b))].add((*s, v))
            for n in self.edges(b):
                w = v
                if b in tests and tests[b][1].get(n):
                    if any(k == tests[b][0] and n2 != tests[b][1][n] for k, n2 in v): shut.append((b, n, s, v, (tests[b][0], tests[b][1][n]))); continue      # (no program takes this edge on this way)
                    w = v | {(tests[b][0], tests[b][1][n])}
                if (s, w) not in entry[n]: entry[n].add((s, w)); todo.append((n, s, w))
        self._flow["never", x] = set() if sure is None else {at for at, ss in out.items() if ss} - sure
        self._flow[key] = out
        return out

    def captured(self):
        return {1} if self.d["kind"].startswith(("Closure", "Coroutine")) else set()

    # -- names -------------------------------------------------------------
    def shown(self, p):
        """The place as the source writes it, or None for a hidden value."""
        p = tup(p)
        best = None
        for n, q, *_ in self.names:
            if prefix(q, p) and (best is None or len(q[1]) > len(best[1][1])): best = (n, q)
        if best is None: return None
        s, star = best[0], ""
        for x in p[1][len(best[1][1]):]:
            if x == "*": star += "*"
            elif x.startswith("@"): continue
            elif x.startswith("["): s += "[]" if x.startswith(("[_", "[-")) or x == "[]" else x; star = ""
            else: s += x; star = ""
        return star + s

    def row(self, st):
        """(first, last) line of a step; None if its span says nothing."""
        s = st["s"]
        if st["k"] == "drop" and st["replace"]: return None     # (told at the target, done after the new value)
        if st["k"] == "call":
            f = st["fs"]
            return (f[0], max(f[2], f[0]))
        if s[0] == s[2]: return (s[0], s[0])
        if st["k"] == "assign" and st["v"]["r"] in ("agg", "ref", "use", "cast") and st["v"].get("ops", [1]) and not (st["v"]["r"] == "use" and st["v"]["ops"][0][0] == "const"):
            return (s[0], s[2])
        return None


def norm(name):
    """One spelling for `(*r).x`, `r.x` and `v[i]`."""
    n = name.replace("(", "").replace(")", "")
    m = re.match(r"(\**)(.*)", n)
    body = re.sub(r"\[[^\]]*\]", "[]", m[2])
    return m[1] + body
