"""Decides claims about one program.

`confirmed`, `contradicted` (with what rustc says) or `undecided` (with why),
and by which way of knowing: `asked` (a use inserted and compiled), `read`
(MIR and loans), or both. If the two disagree nothing is claimed.

A contradiction also names the part of the texts' model that allows it:
  paths    a state is told without its paths: true on some way here, not on all
  holder   one holder (or target) is named where the ways have different ones
  stretch  true at another row of the same stretch, not on this one
  place    another place is meant than the one that is borrowed or moved
  part     a part is told as its whole
  ended    the named holder isn't used any more: another one keeps the borrow
  scope    the name is not in scope there, or means another variable
  how      mutably for immutably, or the other way round
  state    none of these: the state is false on every way"""
import collections, re
from . import until
from .mir import Body, norm, prefix, overlap, index_free, tup

NAMED = r"[A-Za-z_*(]"
OK, NO, OPEN = "confirmed", "contradicted", "undecided"
SUB = str.maketrans("₀₁₂₃₄₅₆₇₈₉", "0123456789")


class Answer:
    def __init__(self, v, why="", way="read", cause=None): self.v, self.why, self.way, self.cause = v, why, way, cause


class Program:
    def __init__(self, src, bodies):
        self.src, self.bodies = src, bodies
        self.nested = {b.name for b in bodies if b.d["kind"].startswith(("Closure", "Coroutine"))}
        for b in bodies:
            # (`?` and `for` make names of their own: no line of the source has them.)
            text = lambda n, l: l <= len(src.rows) and re.search(rf"\b{re.escape(n)}\b", src.rows[l - 1])
            b.made = [x for x in b.names if not text(x[0], x[2])]
            b.names = [x for x in b.names if text(x[0], x[2])]
            self._index(b)

    def _index(self, b):
        """Every place of the body by the name the source gives it."""
        b.by_name = collections.defaultdict(set)
        def add(p):
            p = tup(p)
            for i in range(len(p[1]) + 1):
                q = (p[0], p[1][:i])
                n = b.shown(q)
                if n: b.by_name[norm(n)].add(q)
        for bl in b.blocks:
            for st in bl["st"] + [bl["t"]]:
                for key in ("to", "p"):
                    if st.get(key): add(st[key])
                v = st.get("v") or {}
                if v.get("p"): add(v["p"])
                for o in list(v.get("ops", ())) + list(st.get("ops", ())):
                    if o[0] != "const": add(o[1])
        for n, p, *_ in b.names: add(p)

    # -- names -------------------------------------------------------------
    def bodies_at(self, line):
        """Innermost first."""
        return sorted((b for b in self.bodies if b.lo <= line <= b.hi), key=lambda b: (b.hi - b.lo, b.name not in self.nested))

    def find(self, body, label, line, decl=None):
        """The places a label means there: (places, reason if none)."""
        text = re.sub(r"^(the value inside |an element of )+", "", label.strip())
        m = re.match(r"(.*) from L(\d+)$", text)
        if m: text, decl = m[1], int(m[2])
        nth = None
        m = re.match(r"([^₀-₉]*[A-Za-z_\d])([₀-₉]+)(.*)$", text)
        if m: text, nth = m[1] + m[3], int(m[2].translate(SUB))
        m = re.match(r"\(parameter (\d+)\)$", text)
        if m: return [(int(m[1]), ())], None
        want = norm(text)
        stars, root = re.match(r"(\**)([A-Za-z_]\w*)", want).groups() if re.match(r"\**[A-Za-z_]\w*", want) else ("", "")
        mine = [x for x in body.names if x[0] == root]
        if not mine: return [], f"{root or label} is no variable of {body.name}"
        rows = sorted({(x[2], x[4]) for x in mine})
        if decl: mine = [x for x in mine if x[2] == decl]
        elif nth: mine = [x for x in mine if (x[2], x[4]) == rows[nth - 1]] if nth <= len(rows) else []
        else:
            here = [x for x in mine if x[2] <= line and x[3][0] <= line <= x[3][1]] or [x for x in mine if x[2] <= line] or mine
            last = max((x[2], x[4]) for x in here)
            mine = [x for x in here if (x[2], x[4]) == last]
        if not mine: return [], f"no {label} found"
        # (An or-pattern or a guard gives one name several places.)
        roots = {x[1] for x in mine}
        tail = want[len(stars) + len(root):]
        out = set()
        for q in body.by_name.get(want, ()):
            if any(prefix(r, q) for r in roots): out.add(q)
        if not tail and not stars: out |= roots
        if not out and tail.startswith("."):
            for r in roots:
                steps = tuple("." + s for s in tail[1:].split("."))
                ref = body.locals[r[0]]["ref"] and not r[1]
                out.add((r[0], r[1] + (("*",) if ref else ()) + steps))
        if out:
            short = {q for q in out if not any(o != q and prefix(o, q) and norm(body.shown(o)) == want for o in out)}
            told = re.findall(r"\[(\d+)\]", text)
            if told:      # (`values[0]` isn't the last element)
                same = {q for q in short if not any(re.fullmatch(r"\[-?\d+\]", e) and e[1:-1] not in told for e in q[1])}
                short = same or short
            return sorted(short), None
        return [], f"{label} is no place rustc's code names"

    # -- points ------------------------------------------------------------
    def off(self, body, at):
        st = body.steps(at[0])[at[1]]
        s = st["fs"] if st["k"] == "call" else st["s"]
        return self.src.offset(s[0], s[1])

    def jump(self, body, at):
        """This step belongs to a way that leaves by `return`, `?`, `break` or
        `continue`: where that way stops being a detour (-1: never)."""
        src, st, o = self.src, body.steps(at[0])[at[1]], self.off(body, at)
        if st["k"] == "call" and "from_residual" in st["f"]: return -1
        r = body.row(st)
        word = re.search(r"\b(return|break|continue)\b[^;{}]*$", src.clean[src.offset(r[0]):o + 1]) if r else None
        if not word:
            inner = next((b for b in reversed(src.blocks) if b[0] < o <= b[1] and b[2] == "block"), None)
            if inner:
                last = re.split(r"[;{}]", src.clean[inner[0] + 1:inner[1]].rstrip().rstrip(";"))[-1].strip()
                word = re.match(r"(return|break|continue)\b", last)
        if not word: return None
        if word[1] == "return": return -1
        loop = next((b for b in reversed(src.blocks) if b[0] < o < b[1] and b[2] == "block" and re.search(r"\b(for|while|loop)\b", src.clean[:b[0]].rsplit("\n", 1)[-1])), None)
        return loop[1] if loop else -1

    def pairs(self, body):
        """Consecutive steps that have a row of their own, on real edges:
        {(p, row of p, the point behind p, q, row of q, on a leaving way, next
        pass of a loop)}; p is None at the start. The point behind p moves on
        until something ends there or another path joins."""
        if "pairs" in body._flow: return body._flow["pairs"]
        out, seen, todo = set(), set(), [(0, 0, None)]
        while todo:
            x = todo.pop()
            if x in seen: continue
            seen.add(x)
            b, i, w = x                  # w: (p, row, behind, still moving, leaving until, next pass)
            steps = body.steps(b)
            st = steps[i]
            row = body.row(st) if st["k"] not in ("nop", "live", "goto", "unreachable") else None
            if row:
                p, pr, behind, _, away, again = w or (None, None, None, False, None, False)
                out.add((p, pr, behind, (b, i), row, away is not None, again))
                if away not in (None, -1) and (again or self.off(body, (b, i)) > away + 1): away = None
                j = None if st["k"] == "dead" else self.jump(body, (b, i))
                w = ((b, i), row, None, True, j if j is not None else away, False)
            elif w and (st["k"] == "drop" or st["k"] == "dead" and body.shown((st["l"], ()))): w = (*w[:3], w[2] is None, *w[4:])
            if i + 1 < len(steps):
                if w and w[3]: w = (*w[:2], (b, i + 1), *w[3:])
                todo.append((b, i + 1, w))
            else:
                for m in body.edges(b):
                    one = len(body.preds[m]) == 1
                    todo.append((m, 0, w and (*w[:2], (m, 0) if w[3] and one else (b, i + 1) if w[2] is None else w[2], w[3] and one, w[4], w[5] or (b, m) in body.back)))
        body._flow["pairs"] = out
        return out

    def leg(self, body, n, leg, legs, head=None):
        """The points of one arm's lane at this gap: the lane runs beside the
        whole fork, before the arm's own rows and after them. None: unclear."""
        fork = min((f for f in self.src.forks() if f[0] <= n <= f[1] and legs in (None, len(f[2])) and head in (None, f[0])), key=lambda f: f[1] - f[0], default=None)
        if not fork or leg >= len(fork[2]) or fork[2][leg] is None: return None
        lo, hi = fork[2][leg]
        row = lambda o: self.src.clean.count("\n", 0, o) + 1
        within = lambda at: at is not None and lo <= self.off(body, at) < hi
        pairs = self.pairs(body)
        if n < row(lo):
            first = {}
            for p, r, a, q, s, w, k in pairs:
                if within(q) and not within(p): first[q[0]] = min(first.get(q[0], q), q)
            return sorted(first.values()) or None
        if n >= row(hi - 1):
            # A guard that says no leaves its arm too, but on the way to the next one.
            arrow = self.src.clean.find("=>", lo, hi) if self.src.clean[lo] != "{" else -1
            # The way past an `if` has its step at the closing brace too: it isn't this arm's.
            own, more = {p for p, *_ in pairs if within(p) and arrow < self.off(body, p) < hi - 1}, True
            while more:
                more = {q for p, r, a, q, *_ in pairs if p in own and q not in own and within(q)}
                own |= more
            out = [(a, w) for p, r, a, q, s, w, k in pairs if p in own and not within(q) and a]
            # (An arm that ends in `break` has only its leaving way.)
            return sorted({a for a, w in out if not w} or {a for a, w in out}) or None
        return None

    def points(self, body, n):
        """Where the paths stand that run through the gap behind line n: a
        statement put there would run on exactly these. (points, the gap lies
        inside a longer statement)"""
        key = ("points", n)
        if key in body._flow: return body._flow[key]
        src, pairs = self.src, self.pairs(body)
        around = [b for b in src.around(n) if b[2] in ("fn", "block", "closure", "match")]
        block = around[0] if around else (0, len(src.clean), "fn")
        off = lambda at: self.off(body, at)
        inside = lambda at: at is not None and block[0] < off(at) < block[1]
        if not re.search(r"[;{},]\s*$|^\s*$", src.rows[n - 1]) and src.rows[n:] and not re.match(r"\s*}", src.rows[n]): body.loose.add(n)     # inside a longer expression
        gap = src.starts[n] - 1 if n < len(src.starts) else len(src.clean)
        # (A `for` spans its body: a row in that body is no row inside an expression.)
        split = any(r and r[0] <= n < r[1] and not (block[2] != "fn" and block[0] >= off(p) and block[0] < gap) for p, r, *_ in pairs)
        if block[2] == "match":
            got = {a for p, r, a, q, s, w, k in pairs if inside(p) and r[1] == n and not (s[0] == n and inside(q)) and not w and a
                   and not (off(q) < block[0] and (body.steps(q[0])[q[1]].get("v") or {}).get("kind") == "fake")}      # (a guard looks at the matched value again)
            got = got or {q for p, r, a, q, s, w, k in pairs if s[0] == n + 1 and inside(q) and not inside(p)}
        elif src.clean[gap:block[1]].strip():
            got = {q for p, r, a, q, s, w, k in pairs if inside(q) and off(q) > gap and (p is None or off(p) <= gap)}
        else:
            head = src.clean[:block[0]].rsplit("\n", 1)[-1] if block[0] else ""
            loop = re.search(r"\b(for|while|loop)\b", head)
            got = {a for p, r, a, q, s, w, k in pairs if inside(p) and ((k or off(q) in (block[1], block[1] + 1)) if loop else not inside(q)) and not w and a}
        # No step of its own (`{ continue; }`): all paths that pass, and no "no" from reading alone.
        tail = not src.clean[gap:block[1]].strip() and not src.clean[:gap].rstrip().endswith((";", "}", "{"))
        if not got: body.loose.add(n)
        if tail and block[2] != "match": body.tail.add(n)
        res = (sorted(got) or sorted({q for p, r, a, q, s, w, k in pairs if (r or (body.lo, body.lo))[1] <= n < s[0]}), split)
        body._flow[key] = res
        return res


def loans_of(body, places, how=None):
    k = {"immutably": "shared", "mutably": "mut"}.get(how)
    return {i for i, l in enumerate(body.loans) if l["kind"] != "fake" and (not k or l["kind"] == k) and any(overlap(l["of"], p) for p in places)}


def behind_shared(body, places):
    """rustc keeps no loan for a borrow behind a `&`: nothing could conflict."""
    def shared(p):
        at = [i for i, x in enumerate(p[1]) if x == "*"]
        return bool(at) and body.locals[p[0]]["ref"] == "shared" and at[0] == 0
    return any(shared(p) for p in places) or not loans_of(body, places) and any(
        (st.get("v") or {}).get("r") == "ref" and overlap(tup(st["v"]["p"]), p) for bl in body.blocks for st in bl["st"] for p in places)


class Judge:
    who = staticmethod(lambda line, use: None)      # who rustc says uses the borrow later

    def __init__(self, prog, asked):
        self.p, self.asked = prog, asked      # asked(line, root, use) -> codes or None

    # -- who holds ---------------------------------------------------------
    # `ats` are the points of one gap: rustc judges a use there by all of them.
    def states(self, body, ats):
        h = body.holders()
        return None if body.too_many else set().union(*[h.get(at, set()) for at in ats])

    @staticmethod
    def force(body, ats): return frozenset().union(*[body.loans_before().get(at, frozenset()) for at in ats])

    @staticmethod
    def alive(body, ats): return frozenset().union(*[body.live_before(True).get(at, frozenset()) for at in ats])

    def holder_names(self, body, state, loans):
        """[(name or None, (local, path))] of those that hold one of the loans."""
        return {(body.shown(h), h) for h, l in state if l in loans}

    def named(self, body, by, line):
        """A holder phrase as a test on (name, place)."""
        if by.startswith("the ") and not by.startswith("the value") or by == "this call":
            return [(by, lambda n, h: n is None)]
        out = []
        for x in names_of(by):
            ps, why = self.p.find(body, x, line)
            if not ps: return None
            same = None if " from L" in x or re.search("[₀-₉]", x) else norm(x)
            if x.startswith("*"):
                # `*w` is the variable w points to.
                w = {p[0] for p in ps}
                ps = ps + [body.loans[l]["of"] for ss in body.holders().values() for s in ss for h, l in s if h[0] in w and body.loans[l]["kind"] == "mut"]
            out.append((x, lambda n, h, ps=ps, same=same: n is not None and norm(n) == same or any(prefix(index_free(q), h) or prefix(h, index_free(q)) for q in ps)))
        return out

    def over(self, body, by, line, at):
        """None of these variables is read again."""
        if by.startswith("the ") or by == "this call": return False
        live = self.alive(body, at)
        return all(p[0] not in live for x in names_of(by) for p in self.p.find(body, x, line)[0])

    def by_rustc(self, body, c, line, a):
        """rustc names the use that keeps a borrow alive ("borrow later used
        here"): that must not be the holder the text names."""
        x = names_of(c.k["x"])[0]
        c2 = type(c)("state", "readonly" if c.k["how"] == "immutably" else "limit", c.sentence, None, x=x)
        qs = [q for q, want in self.questions(c2, body, x, line) if not want]
        if a.cause == "how":
            # Under a mutable borrow `&x` is refused, under an immutable one it isn't.
            qs = [q for q, want in self.questions(type(c)("state", "limit", c.sentence, None, x=x), body, x, line)]
            got = qs and self.who(line, qs[0][2])
            if not got: return a
            if (got[0] == "accepted") != (c.k["how"] == "mutably"): return Answer(OPEN, "the two ways disagree about the kind of borrow", "both")
            a.why += f"; rustc {'accepts' if got[0] == 'accepted' else 'rejects'} `{qs[0][2]}` behind L{line}"; a.way = "both"
            return a
        got = qs and self.who(line, qs[0][2])
        if not got: return a
        if got[0] == "accepted": a.why += f"; rustc accepts `{qs[0][2]}` behind L{line}"; a.way = "both"; return a
        if a.cause == "state": return Answer(OPEN, f"the two ways disagree: rustc rejects `{qs[0][2]}` behind L{line}", "both")
        said = {m for m in re.findall(r"[A-Za-z_]\w*", got[1])}
        mine = {re.match(r"\**([A-Za-z_]\w*)", norm(n))[1] for n in names_of(c.k["by"]) if re.match(r"\**[A-Za-z_]", norm(n))} if not c.k["by"].startswith("the ") else set()
        if mine and mine <= said: return Answer(OPEN, f"the two ways disagree: rustc names `{got[1]}` as the later use", "both")
        a.why += f"; rustc: borrow later used by `{got[1]}`"
        a.way = "both"
        return a

    def later(self, body, tests, loans, at):
        """`by` gets the borrow further down, and has not had it before."""
        def reach(starts, back):
            seen, todo = set(), list(starts)
            while todo:
                b = todo.pop()
                for m in (body.preds[b] if back else body.edges(b)):
                    if m not in seen: seen.add(m); todo.append(m)
            return seen
        has = {q for q, ss in body.holders().items() if any(l in loans and any(f(body.shown(h), h) for _, f in tests) for s in ss for h, l in s)}
        here = {q[0] for q in at}
        on, before = reach(here, False), reach(here, True)
        after = lambda q: q[0] in on or any(q[0] == h[0] and q[1] > h[1] for h in at)
        return any(after(q) for q in has) and not any(q[0] in before and not after(q) for q in has)

    def on_its_way(self, body, by, line):
        """The line lies inside a longer statement that gives `by` its value."""
        if by.startswith("the ") or by == "this call": return False
        mine = {p[0] for x in names_of(by) for p in self.p.find(body, x, line)[0]}
        return any(st.get("to") and st["to"][0] in mine and st["s"][0] <= line <= st["s"][2] and st["s"][0] < st["s"][2] for bl in body.blocks for st in bl["st"] + [bl["t"]])

    def borrowed(self, body, xs, how, by, line, at):
        """`xs` are borrowed `how` (by `by`) at this point."""
        inforce = self.force(body, at)
        for x in xs:
            ps, why = self.p.find(body, x, line)
            if not ps: return Answer(OPEN, why)
            ls = loans_of(body, ps) & inforce
            if not ls and behind_shared(body, ps): return Answer(OPEN, "a borrow behind a shared reference: rustc keeps no loan for it")
            if not ls: return Answer(NO, f"no borrow of {x} is in force here", cause="state")
            right = ls & loans_of(body, ps, how)
            if not right: return Answer(NO, f"{x} is borrowed {'mutably' if how == 'immutably' else 'immutably'}, not {how}", cause="how")
            if not by: continue
            tests = self.named(body, by, line)
            if tests is None: return Answer(OPEN, f"holder {by} not found")
            states = self.states(body, at)
            if states is None: return Answer(OPEN, "too many paths")
            carrying = [s for s in states if any(l in right for _, l in s)]
            if not carrying: return Answer(OPEN, "rustc counts the borrow, but no holder is found on a path")
            met = set()
            for s in carrying:
                hs = self.holder_names(body, s, right)
                hit = {t for t, f in tests if any(f(n, h) for n, h in hs)}
                met |= hit
                if not hit:
                    who = sorted({n or "a hidden value" for n, _ in hs})
                    if all(n is None for n, _ in hs) and line in body.loose | body.tail: return Answer(OPEN, "on its way out as the result")
                    if all(n is None for n, _ in hs) and self.on_its_way(body, by, line): return Answer(OPEN, f"held by a value that {by} gets at the end of this statement")
                    if all(n is None for n, _ in hs) and self.later(body, tests, right, at): return Answer(OPEN, f"{by} gets this borrow only later")
                    some = any(any(f(n, h) for _, f in tests for n, h in self.holder_names(body, o, right)) for o in carrying)
                    if not some and self.over(body, by, line, at): return Answer(NO, f"{by} isn't used any more; {', '.join(who)} keeps the borrow of {x}", cause="ended")
                    return Answer(NO, f"on a path here {x}'s borrow is held by {', '.join(who)}, not by {by}", cause="holder" if some else "place")
            for t, _ in tests:
                if t not in met and len(xs) > 1 and len(tests) > 1: continue      # ("a and b are borrowed by x and y")
                if t not in met: return Answer(NO, f"{t} isn't used any more on any path here", cause="ended") if self.over(body, t, line, at) else Answer(NO, f"{t} holds no borrow of {x} on any path here", cause="holder")
        return Answer(OK)

    def part(self, body, ps, qs):
        """The types tell a reference to a part: `&i32` isn't a reference to a Vec."""
        if len(ps) != 1 or ps[0][1] or len(qs) != 1: return None
        ty = body.locals[ps[0][0]]["ety"]
        m = re.match(r"&(?:'\S+ )?(?:mut )?(.+)$", ty)
        of = body.locals[qs[0][0]]["ety"] if not qs[0][1] else next((l["oty"] for l in body.loans if l["of"] == qs[0]), None)
        if not m or not of: return None
        bare = lambda t: re.sub(r"^(&('\S+ )?(mut )?)+", "", t)
        # (A reference to a reference: told by what the inner one points to, unless the whole is full of references.)
        to, of = bare(m[1]) if of.startswith("&") or "&" not in of else m[1], bare(of)
        # (The whole seen as a slice, or through a box, is no part of it.)
        if to == of or re.match(r"str$|\[|dyn |impl ", to) or re.search(r"^(\w+::)*(Box|Rc|Arc|Ref|RefMut|Cow|MutexGuard|Pin)<|impl |^[A-Z]$", of): return None
        return f"it is a `{ty.replace("'{erased} ", "")}`, {of} is the whole"

    def targets(self, body, x, ofs, how, line, at, both):
        """x points to / borrows `ofs`."""
        ps, why = self.p.find(body, x, line)
        if not ps: return Answer(OPEN, why)
        states = self.states(body, at)
        if states is None: return Answer(OPEN, "too many paths")
        sets = []
        for o in ofs:
            qs, why = self.p.find(body, o, line)
            if not qs: return Answer(OPEN, why)
            sets.append((o, loans_of(body, qs)))
        root = {p[0] for p in ps}
        if not any(r in self.alive(body, at) for r in root): return Answer(OPEN, f"{x} isn't used later: rustc keeps no borrow for it")
        met, bare, full = set(), 0, True
        for s in states:
            mine = {l for h, l in s if any(prefix(index_free(p), h) or prefix(h, index_free(p)) for p in ps)}
            if not mine: bare += 1; continue
            hit = {o for o, ls in sets if ls & mine}
            if not hit:
                has = sorted({body.shown(body.loans[l]["of"]) or "a hidden value" for l in mine})
                if has == ["a hidden value"]: return Answer(OPEN, "borrows a value without a name")
                some = any({l for h, l in o if h[0] in root} & set().union(*[l for _, l in sets]) for o in states)
                return Answer(NO, f"on a path here {x} borrows {', '.join(has)}, not {' or '.join(ofs)}", cause="holder" if some else "place")
            met |= hit; full &= len(hit) == len(ofs)
        if bare == len(states): return Answer(OPEN, f"no borrow is traced into {x}")
        for o in ofs:
            if how == "points" and not re.match("an element of|the value inside", o) and self.part(body, ps, self.p.find(body, o, line)[0]): return Answer(NO, f"{x} points to a part of {o}: {self.part(body, ps, self.p.find(body, o, line)[0])}", cause="part")
            if o not in met: return Answer(NO, f"{x} borrows {o} on no path here", cause="holder" if len(ofs) > 1 else "place")
        if bare: return Answer(OPEN, f"on a path here {x} holds no borrow at all")
        if both and not full: return Answer(OPEN, "borrows them on different paths, not together")
        return Answer(OK)

    # -- what may be done --------------------------------------------------
    def usable(self, body, ps, at):
        """(set of statuses on real ways, on all ways rustc counts, loans)"""
        real, never = set(), set()
        for p in ps:
            for q in at:
                real |= body.status(p).get(q, set())
                never |= body.status(p, True).get(q, set())
        inforce = loans_of(body, ps) & self.force(body, at)
        return real, never, inforce

    def state(self, c, body, x, line, at):
        """The claim at one point, from MIR."""
        ps, why = self.p.find(body, x, line)
        if not ps: return Answer(OPEN, why)
        real, never, lent = self.usable(body, ps, at)
        if not never: return Answer(OPEN, "no way leads here")
        mut = {l for l in lent if body.loans[l]["kind"] == "mut"}
        has = lambda s: s[0] == "init" and not s[1]
        word = {"none": "has no value yet", "moved": "moved out", "gone": "was dropped"}
        def off(ss):
            return "; ".join(sorted({word.get(s[0]) or "is partly moved out" for s in ss if not has(s)}))
        f = c.form
        bare = all(has(s) for s in never)
        if f == "value":
            if not bare:
                return Answer(NO, f"{x} {off(never)}" + (" on a path here" if any(has(s) for s in never) else ""), cause="paths" if any(has(s) for s in never) else "state")
            return Answer(OK)
        if f in ("change", "onlyread"):
            if not bare: return Answer(NO, f"{x} {off(never)}", cause="paths" if any(has(s) for s in never) else "state")
            if mut: return Answer(NO, f"{x} is borrowed mutably here", cause="paths" if self.apart(body, at, mut) else "state")
            if f == "change" and lent: return Answer(NO, f"{x} is borrowed immutably here", cause="paths" if self.apart(body, at, lent) else "state")
            own = [p for p in ps if not any(e == "*" for e in p[1]) and body.locals[p[0]]["user"]]
            if f == "change" and not c.k.get("r") and len(own) == len(ps) and not any(body.locals[p[0]]["mut"] for p in own):
                return Answer(NO, f"{x} isn't declared mut", cause="state")
            return Answer(OK)
        if f == "limit":
            if mut: return Answer(OK)
            if not bare: return Answer(OK if c.k.get("whole") else OPEN, "not usable for another reason")
            return Answer(NO, f"no mutable borrow of {x} is in force: it can be used", cause="state")
        if f in ("readonly", "pinned"):
            if mut: return Answer(NO, f"{x} is borrowed mutably: it can't be read", cause="state")
            if not bare: return Answer(NO, f"{x} {off(never)}", cause="paths" if any(has(s) for s in never) else "state")
            if not lent: return Answer(NO, f"no borrow of {x} is in force: it can be changed", cause="state")
            return Answer(OK)
        if f == "some":
            if bare: return Answer(NO, f"{x} has a value on every way", cause="paths")
            if any(has(s) for s in never):
                if any(has(s) for s in real) and any(not has(s) for s in real): return Answer(OK)
                return Answer(NO, f"on the ways a program can take {x} {off(real) or 'has its value'}", cause="paths")
            return Answer(NO, f"{x} {off(never)} on every way", cause="paths")
        if f in ("none", "early"):
            if all(s[0] == "none" for s in never): return Answer(OK)
            if f == "early": return Answer(OPEN, "rustc's code has the value already; the name is not in scope")
            return Answer(NO, f"{x} " + ("has a value" if bare else off(s for s in never if s[0] != "none") or "has a value") + " on a path here", cause="paths")
        if f in ("moved", "gone"):
            if all(s[0] in ("moved", "gone") for s in never) or f == "gone" and all(not has(s) for s in never):
                l = c.k.get("l")
                if l and l not in {str(q) for s in never if s[0] == "moved" for q in self.lines(body, s[1])}: return Answer(NO, f"the move is on another line", cause="place")
                return Answer(OK)
            if bare: return Answer(NO, f"{x} has its value", cause="state")
            return Answer(OPEN if f == "moved" and not any(has(s) for s in never) else NO, f"{x} still has its value on a path here", cause="paths")
        if f == "partly":
            if all(s[0] == "init" and not s[1] for s in never): return Answer(NO, f"nothing of {x} moved out", cause="state")
            if any(s[0] != "init" for s in never): return Answer(NO, f"{x} {off(s for s in never if s[0] != 'init')} on a path here", cause="paths")
            some = c.k.get("may") or c.sentence.count("may have")
            if not some and any(not s[1] for s in never): return Answer(NO, f"on a path here nothing of {x} moved out", cause="paths")
            if c.k.get("parts"):
                for part in names_of(c.k["parts"]):
                    qs, why = self.p.find(body, part, line)
                    if not qs: return Answer(OPEN, why)
                    gone = [any(overlap(m[0], q) for m in s[1] for q in qs) for s in never]
                    if not any(gone): return Answer(NO, f"{part} didn't move out", cause="place")
                    if not some and not all(gone): return Answer(NO, f"on a path here {part} didn't move out", cause="paths")
            return Answer(OK)
        if f == "still":
            if bare or not any(s[0] != "init" for s in never) and not any(prefix(m[0], q) or prefix(q, m[0]) for s in never for m in s[1] for q in ps):
                return Answer(NO, f"{x} is borrowed mutably", cause="state") if mut else Answer(OK)
            return Answer(NO, f"{x} {off(never)}", cause="paths" if any(has(s) for s in never) else "state")
        if f == "notmut":
            simple = [p for p in ps if not p[1]]
            if len(simple) == len(ps): return Answer(NO, f"{x} is declared mut", cause="state") if any(body.locals[p[0]]["mut"] for p in ps) else Answer(OK)
            return Answer(OPEN, "a part of a value: only asked")
        if f == "dead":
            return Answer(OK) if real and not all(has(s) for s in never) and all(has(s) for s in real) else Answer(OPEN, "not read")
        return Answer(OPEN, "form not read")

    def apart(self, body, at, loans):
        states = self.states(body, at)
        return bool(states) and any(not any(l in loans for _, l in s) for s in states)

    def lines(self, body, at):
        st = body.steps(at[0])[at[1]]
        r = body.row(st)
        return range(r[0], r[1] + 1) if r else range(st["s"][0], st["s"][2] + 1)

    # -- asking ------------------------------------------------------------
    USES = {"value": [("read", True)], "change": [("read", True), ("write", True)], "onlyread": [("read", True), ("write", False)], "limit": [("read", False)],
            "readonly": [("read", True), ("write", False)], "pinned": [("read", True), ("move", False)], "some": [("read", False)], "none": [("read", False)],
            "moved": [("read", False)], "gone": [("read", False)], "partly": [("read", False)], "still": [("read", True)], "notmut": [("write", False)], "dead": [("read", False)]}

    def questions(self, c, body, x, line):
        """What an inserted use can tell: [(question, accepted?)]"""
        if c.k.get("beside") or not self.p.src.stands(line) or self.p.src.closure_at(line) and body.name not in self.p.nested: return []
        text = x
        if re.search(r"^the value|^an element|\(parameter|\[|\*.*\.", text): return []
        root = re.match(r"\**([A-Za-z_]\w*)", re.sub(r"[₀-₉]+", "", text.split(" from L")[0]))
        if not root: return []
        ps, _ = self.p.find(body, x, line)
        plain, _ = self.p.find(body, root[1], line)
        if not ps or not plain or ps[0][0] != plain[0][0]: return []       # shadowed: the name means another one
        text = re.sub(r"[₀-₉]+", "", text.split(" from L")[0])
        use = {"read": f"let _ = &{text};", "write": f"let _ = &mut {text};", "move": f"let _ = &mut {text};"}
        return [((line, root[1], use[u]), want) for u, want in self.USES.get(c.form, ()) if self.p.src.stands(line)]

    def by_asking(self, c, body, x, line):
        got = []
        for q, want in self.questions(c, body, x, line):
            codes = self.asked(q)
            if codes is None: return None
            if not want and c.form in ("readonly", "pinned", "limit") and codes and set(codes) <= {"E0596", "E0594"}:
                got.append((False, f"rustc rejects `{q[2]}` behind L{line} only because {x} isn't mut, not for a borrow")); continue
            if c.form == "value" and codes and not set(codes) & {"E0381", "E0382"}: continue
            if want == (not codes): got.append((True, ""))
            else: got.append((False, f"rustc accepts `{q[2]}` behind L{line}" if not codes else f"rustc rejects `{q[2]}` behind L{line} ({', '.join(sorted(codes))})"))
        if not got: return None
        bad = [w for ok, w in got if not ok]
        return Answer(NO, "; ".join(bad), "asked") if bad else Answer(OK, "", "asked")

    def held_on(self, body, x, by, line, how=None):
        """Somewhere on this line `by` holds a borrow of x."""
        ps, _ = self.p.find(body, x, line)
        tests, states = self.named(body, by, line), body.holders()
        if not ps or not tests or body.too_many: return False
        ls = loans_of(body, ps, how)
        for b in body.real:
            for i, st in enumerate(body.steps(b)):
                r = body.row(st)
                if r and r[0] <= line <= r[1] and any(l in ls and any(f(body.shown(h), h) for _, f in tests) for s in states.get((b, i), ()) for h, l in s): return True
        return False

    # -- a borrow told as an event ----------------------------------------
    def ends(self, c, body, line):
        a = until.ends(self, (Answer, OK, NO, OPEN), loans_of, behind_shared, c, body, line)
        if a.v == NO and a.cause in ("kept", "until") and not self.p.src.closure_at(line):
            # rustc itself: `&mut x` behind the line, and what it says is used later.
            x = names_of(c.k["x"])[0]
            c2 = type(c)("state", "readonly" if c.k["how"] == "immutably" else "limit", c.sentence, None, x=x)
            qs = [q for q, want in self.questions(c2, body, x, line) if not want]
            got = qs and self.who(line, qs[0][2])
            if got and a.cause == "kept" and "used again" not in a.why:
                if got[0] == "accepted": return Answer(OPEN, f"the two ways disagree: rustc accepts `{qs[0][2]}` behind L{line} ({a.why})", "both")
                a.why += f"; rustc: borrow later used by `{got[1]}`"; a.way = "both"
        return a

    def event(self, c, body, line):
        if c.form == "ends": return self.ends(c, body, line)
        if any(b is not body and b.name in self.p.nested and n[0] == c.k.get("h") and n[2] == line for b in self.p.bodies_at(line) for n in b.names):
            return Answer(OPEN, f"{c.k['h']} is a variable of the closure on this line")
        a = self.event_at(c, body, line, self.p.points(body, line)[0])
        n = line
        if a.v != OK and "until" in c.k and "only on this line" not in c.k["until"]:
            # Told in the middle of a longer statement: who keeps the borrow shows behind it.
            for bl in body.blocks:
                t = bl["t"]
                if t["k"] == "call" and t["s"][0] <= line < t["s"][2]: n = max(n, t["s"][2])
            while n < body.hi and self.p.points(body, n)[1]: n += 1
            if n > line:
                b = self.event_at(c, body, line, self.p.points(body, n)[0])
                if b.v == OK: return b
                if a.v == NO and b.v != NO: return b
        return a

    def event_at(self, c, body, line, points):
        k = c.k
        f = c.form
        if f == "lend":
            xs, how = names_of(k["x"]), k["how"]
            by = k.get("keep") or (k["h"][0].lower() + k["h"][1:] if k["h"] == "The for loop" else k["h"] if re.match(NAMED, k["h"]) and not k["h"].startswith(("This", "The ")) else None)
            for x in xs:
                ps, why = self.p.find(body, x, line)
                if not ps: return Answer(OPEN, why)
                here = {l for l in loans_of(body, ps) if line in self.lines(body, body.loans[l]["at"]) or self.spans(body, body.loans[l]["at"], line)}
                if not here and by and self.held_on(body, x, by, line, how): continue       # (taken over from an earlier line)
                if not here and by and loans_of(body, ps, how) & self.force(body, points):
                    a = self.borrowed(body, [x], how, by, line, points)      # (made on an earlier line, taken over here)
                    if a.v == NO: return a
                    continue
                if not here and behind_shared(body, ps): return Answer(OPEN, "a borrow behind a shared reference: rustc keeps no loan for it")
                if not here: return Answer(NO, f"rustc makes no borrow of {x} on L{line}", cause="state")
                right = here & loans_of(body, ps, how)
                if not right: return Answer(NO, f"{x} isn't borrowed {how} on L{line}", cause="state")
                if not any(body.locals[p[0]]["ref"] for p in ps) and not self.gets(body, k["h"], line, right): return Answer(NO, f"{k['h']} doesn't get this borrow of {x}: another step of L{line} makes it", cause="holder")
                if "only on this line" in (k.get("until") or ""):
                    if points and right <= self.force(body, points):
                        return Answer(NO, f"the borrow of {x} goes on behind L{line}", cause="stretch")
                    continue
                if not k.get("until") and not k.get("keep"): continue
                a = until.lasts(self, (Answer, OK, NO, OPEN), c, body, line, right)
                if a.v != OK: return a
                ps2, _ = self.p.find(body, by, line) if by and not by.startswith("the ") else ([], "")
                if not by: continue
                ok = seen = False
                for at in [points]:
                    states = self.states(body, at)
                    if states is None: return Answer(OPEN, "too many paths")
                    tests = self.named(body, by, line)
                    if tests is None: return Answer(OPEN, f"holder {by} not found")
                    for s in states:
                        hs = self.holder_names(body, s, right)
                        if not hs: continue
                        seen = True
                        if any(f(n, h) for _, f in tests for n, h in hs): ok = True
                        elif all(n is None for n, _ in hs) and self.on_its_way(body, by, line): return Answer(OPEN, f"held by a value that {by} gets at the end of this statement")
                        elif all(n is None for n, _ in hs) and any(l in right and any(f(body.shown(h), h) for _, f in tests) for ss in body.holders().values() for s2 in ss for h, l in s2): return Answer(OPEN, f"{by} gets this borrow only later")
                        elif not c.head: return Answer(NO, f"on a path behind L{line} {x}'s borrow is held by {', '.join(sorted({n or 'a hidden value' for n, _ in hs}))}, not by {by}", cause="holder")
                if not seen: return Answer(OPEN, f"no borrow of {x} is held behind L{line}")
                if not ok: return Answer(NO, f"{by} holds no borrow of {x} behind L{line}", cause="holder")
            return Answer(OK)
        if not points: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
        got = []
        for at in [points]:
            if f == "stays":
                # Told on the line itself: on its way through, not only behind it.
                if self.held_on(body, k["x"], k["by"], line): got.append(Answer(OK)); continue
                lent = loans_of(body, self.p.find(body, k["x"], line)[0] or [])
                if not self.p.find(body, k["by"], line)[0] and any(lent & body.loans_before().get(q, frozenset()) for q in until.on_line(body, line)):
                    got.append(Answer(OPEN, f"{k['x']} is lent on L{line}; {k['by']} is no variable")); continue
                got.append(next((a for a in (self.borrowed(body, [k["x"]], h, k["by"], line, at) for h in ("mutably", "immutably")) if a.v != NO or "held by" in a.why or "on any path" in a.why), Answer(NO, f"no borrow of {k['x']} is in force behind L{line}", cause="state")))
            else: got.append(self.targets(body, k["h"], names_of(k["of"]), None, line, at, f == "it" and " and " in k["of"]))
        if c.head and any(a.v == OK for a in got): return Answer(OK)
        no = [a for a in got if a.v == NO]
        if no and c.head and all(a.cause == "holder" for a in no): return Answer(OPEN, "holds only under a condition (claims of kind 3)")
        if no and c.head and len(no) < len(got): return next(a for a in got if a.v != NO)
        return no[0] if no else next((a for a in got if a.v == OPEN), got[0])

    def gets(self, body, f, line, loans):
        """If f is a function called on this line: an argument carries one of the loans."""
        calls = [((b, len(bl["st"])), bl["t"]) for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "call"
                 and bl["t"]["fs"][0] <= line <= bl["t"]["fs"][2] and re.sub(r"::<.*?>", "", bl["t"]["f"]).split("::")[-1] == f.split("::")[-1]]
        if not calls or body.holders() is None or body.too_many: return True
        for at, t in calls:
            for s in body.holders().get(at, ()):
                if any(l in loans for o in t["ops"] if o[0] != "const" for _, l in body._read(s, tup(o[1]))): return True
        return False

    def spans(self, body, at, line):
        s = body.steps(at[0])[at[1]]["s"]
        return s[0] <= line <= s[2]

    # -- one claim on one stretch ------------------------------------------
    def captured(self, body, c, line):
        ps, _ = self.p.find(body, names_of(c.k["x"])[0], line)
        return any(p[0] == 1 and p[1] for p in ps)

    def at_gap(self, c, body, line):
        a = self.at_points(c, body, line)
        if a.v == NO and c.k.get("arm") and not (c.k.get("leg") and self.p.leg(body, line, *c.k["leg"])):
            # An arm's lane, and the page doesn't say whose: "no" only if no arm fits.
            for n in range(12):
                if self.p.leg(body, line, n, None):
                    c.k["leg"] = (n, None)
                    b = self.at_points(c, body, line)
                    del c.k["leg"]
                    if b.v != NO: return Answer(OPEN, "true in another arm: which arm's lane this is isn't written on the page")
        return a

    def at_points(self, c, body, line):
        points, split = self.p.points(body, line)
        mine = c.k.get("leg") and self.p.leg(body, line, *c.k["leg"])
        if mine: points = mine
        if not points: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
        inner = self.p.bodies_at(line)
        if body.name in self.p.nested and self.captured(body, c, line):
            # The page tells the outer function's variable beside the closure's own code.
            a = self.by_asking(c, body, c.k["x"], line) if c.form in ("limit", "value") else None
            if a and a.v == NO: a.cause = "scope"
            return a or Answer(OPEN, "a captured variable beside the closure's own code")
        if split and inner and inner[0] is not body: return Answer(OPEN, "beside the body of a closure")
        at = points
        if c.kind == "holder":
            if c.form == "borrowed": a = self.borrowed(body, names_of(c.k["x"]), c.k["how"], c.k.get("by"), line, at)
            else: a = self.targets(body, c.k["x"], names_of(c.k["of"]), "points" if c.form == "points" and "into" not in c.sentence else None, line, at, c.form == "borrows" and " and " in c.k["of"])
        else:
            for x in names_of(re.sub(r" or ", ", ", c.k["x"])) if c.form in ("limit", "still") else [c.k["x"]]:
                a = self.state(c, body, x, line, at)
                if a.v != OK: break
        if a.v == NO and c.form == "borrowed" and (c.k.get("by") or a.cause == "how") and not mine and line not in body.loose and not split: a = self.by_rustc(body, c, line, a)
        if a.v == NO and line in body.loose and c.kind != "state": return Answer(OPEN, "no step of its own on this row")
        if split and a.v == NO and c.kind != "state": return Answer(OPEN, "the row is inside a statement")
        if c.kind == "state":
            xs = names_of(re.sub(r" or ", ", ", c.k["x"])) if c.form in ("limit", "still") else [c.k["x"]]
            asked = [self.by_asking(c, body, x, line) for x in xs] if c.form != "early" and not mine else [None]
            if c.form == "limit" and " as a whole" in c.sentence: asked = asked[-1:]
            asked = [q for q in asked if q]
            if asked:
                q = next((q for q in asked if q.v == NO), asked[0])
                if a.v == OPEN: q.cause = "state"; return q
                if c.form == "some" and a.v == NO and q.v == OK: return a     # (that it can't be used is the other half)
                if a.v == NO and line in body.loose: return q
                if q.v == a.v: a.way = "both"; a.why = q.why and f"{a.why}; {q.why}" or a.why; return a
                return Answer(OPEN, f"the two ways disagree: asked {q.v} ({q.why}), read {a.v} ({a.why})", "both")
            if split and a.v == NO: return Answer(OPEN, "the row is inside a statement")
            if a.v == NO and line in body.loose: return Answer(OPEN, "no step of its own on this row")
            if a.v == NO and line in body.tail and re.search("no value yet|was dropped", a.why): return Answer(OPEN, "behind the result of a block: its variables end there")
        return a


def names_of(s):
    s = re.sub(r",? (and|or) ", ", ", s)
    return [x.strip() for x in s.split(", ") if x.strip()]
