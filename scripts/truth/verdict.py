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
from . import closures, fork, loans, moves, paths, until
from .claims import Claim, Name, Names, names
from .mir import Body, norm, prefix, overlap, index_free, tup

OK, NO, OPEN = "confirmed", "contradicted", "undecided"
SUB = str.maketrans("₀₁₂₃₄₅₆₇₈₉", "0123456789")


class Answer:
    def __init__(self, v, why="", way="read", cause=None): self.v, self.why, self.way, self.cause = v, why, way, cause


def in_row(src, way, n):
    """The whole test with all its sides stands on line n."""
    row = lambda o: src.clean.count("\n", 0, o) + 1
    return all(row(a) == n == row(max(a, b - 1)) for a, b in (way.test, *way.yes, *way.no))


def fits(body, q, want):
    """The page numbers the fields, `facts.rs` has them by name, and the variants between them."""
    steps = [(e, body.numbers.get((q[0], q[1][:i + 1]))) for i, e in enumerate(q[1]) if not e.startswith("@")]
    # (The page has no name for an index on the way: `attempts[tries]` as Some.)
    if not any(e.startswith("[") for e in want): steps = [x for i, x in enumerate(steps) if not x[0].startswith("[") or i == len(steps) - 1]
    return len(steps) == len(want) and all(a == b or a[0] == b[0] == "." and (b == f".{n}" if n is not None else not a[1:].isdigit()) for (a, n), b in zip(steps, want))


class Program:
    def __init__(self, src, bodies):
        self.src, self.bodies = src, bodies
        self.fors = {(src.clean.count("\n", 0, x.at) + 1, src.clean.count("\n", 0, x.end - 1) + 1) for x in fork.tests(src) if x.kind == "for"}
        self.nested = {b.name for b in bodies if b.d["kind"].startswith(("Closure", "Coroutine"))}
        for b in bodies:
            # (`?` and `for` make names of their own: no line of the source has them.)
            text = lambda n, l: l <= len(src.rows) and re.search(rf"\b{re.escape(n)}\b", src.rows[l - 1])
            b.made = [x for x in b.names if not text(x[0], x[2])]
            b.names = [x for x in b.names if text(x[0], x[2])]
            b.lets, b.prog = src.lets(), self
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
        ps, why = self.find_by_words(body, label, line, decl)
        return (ps, why) if ps else (self.find_by_place(body, label), why)

    def find_by_place(self, body, label):
        """Words that name no variable of their own ("the value inside Some", "the
        temporary String", "the last element of v"): the place the page gives with
        them, if the variables they do name are the one it stands in."""
        at = getattr(label, "place", None)
        if not at or at[0] >= len(body.locals): return []
        root = {n[0] for n in body.names if n[1][0] == at[0]}
        said = {n[0] for n in body.names} & set(re.findall(r"[A-Za-z_]\w*", re.sub(r" from L\d+|\bfield \w+|\.\w+", "", label)))
        if said and not said & root or not said and re.match(r"\**[A-Za-z_]\w*[^ ]*( from L\d+)?$", label): return []
        want = [e for e in at[1] if e]
        plain = lambda q: [e for e in q if not e.startswith("@")]
        places = self.places(body, at[0])
        got = [q for q in places if fits(body, (at[0], q), want)]
        if got: return [(at[0], q) for q in got]
        # (Nothing in the code has just this place: the longest one it is in, and its own steps from there on.)
        near = max((q for q in places if len(plain(q)) < len(want) and fits(body, (at[0], q), want[:len(plain(q))])), key=len, default=())
        return [(at[0], near + tuple(want[len(plain(near)):]))]

    def places(self, body, local):
        """Every place rustc's code names in this variable: paths."""
        if "places" not in body._flow:
            out = body._flow["places"] = collections.defaultdict(set)
            for b in range(len(body.blocks)):
                for st in body.steps(b):
                    v = st.get("v") or {}
                    for p in [st.get("to"), st.get("p"), v.get("p"), *[o[1] for o in [*v.get("ops", ()), *st.get("ops", ())] if o[0] != "const"]]:
                        if p: out[p[0]] |= {tuple(p[1][:i]) for i in range(len(p[1]) + 1)}
            for l in body.loans: out[l["of"][0]] |= {l["of"][1][:i] for i in range(len(l["of"][1]) + 1)}
        return body._flow["places"].get(local, {()})

    def find_by_words(self, body, label, line, decl):
        at = getattr(label, "place", None)
        deep = at and re.match(r"\(([A-Za-z_][\w.]*(?: from L\d+)?) as \w+\)[\w.]*$", label)
        if at and at[1] and (deep or re.match(r"(?:what|the (?:value|field)|one of the values|the [\w:&<>]+ inside) ", label)):
            # ("the value inside o", "what r points to": the page's own steps, if its root has the name the words say)
            want = [e for e in at[1] if e]
            root = re.findall(r"[A-Za-z_]\w*", re.sub(r"\b(?:what|the|one|values?|field \w+|of|inside|points? to|from L\d+)\b", " ", deep[1] if deep else label))
            # ("what word points to" is one step from word, whatever the page itself has in mind.)
            one = re.match(r"what [A-Za-z_]\w*(?: from L\d+)? points? to$", label) and len(want) > 1 and set(want) == {"*"}
            got = [] if one else [q for qs in body.by_name.values() for q in qs if q[0] == at[0] and fits(body, q, want)]
            held = deep or re.match(r"the value inside ([A-Za-z_][\w.]*(?: from L\d+)?)$", label)
            if held and "." in held[1]:
                # (The page numbers the fields, rustc's code names them: the words say which.)
                base = self.find(body, held[1], line, decl)[0]
                got = [q for q in got if any(prefix(p, q) for p in base)]
            if got and root and any(n[0] == root[0] and n[1][0] == at[0] for n in body.names): return sorted(set(got)), None
            # ("the value inside Some": the words name the variant, not a variable: only the page's place says whose)
            if got and root and not any(n[0] == root[0] for n in body.names) and re.match(r"(?:the value|the field \w+|the [\w:&<>]+|one of the values) inside [A-Z]", label): return sorted(set(got)), None
        inner = re.match(r"the field (\w+) (?:inside|of) (.+)$", label.strip())
        lent = re.match(r"what ([A-Za-z_]\w*(?: from L\d+)?) points? to$", label.strip()) or re.match(r"what (.+) points? to$", label.strip())
        if lent:
            ps, why = self.find(body, lent[1], line, decl)
            return [q if q[1][-1:] == ("*",) else (q[0], q[1] + ("*",)) for q in ps], why
        if inner:
            ps, why = self.find(body, inner[2], line, decl)
            deep = sorted({q for qs in body.by_name.values() for q in qs for p in ps if prefix(p, q) and "." + inner[1] in q[1][len(p[1]):]}, key=lambda q: (len(q[1]), q))
            return [q for q in deep if len(q[1]) == len(deep[0][1])] or ps, why
        label = type(label)(label.replace("r#", "")) if "r#" in label else label      # (rustc's names have no `r#`)
        text = re.sub(r"^(the (?:value|values|rest|(?:temporary )?[\w:]+) (?:inside|of) |(?:an|any|the last|the first) element of |a slice of |one of the values inside |a value inside |a part of )", "", label.strip())
        if text != label.strip(): return self.find(body, text, line, decl)
        text = re.sub(r"^\w+((?:\.\w+)+) of (the (?:first|second|third|fourth) \w+)( from L\d+)$", r"\2\1\3", text)      # ("t.0 of the second t from L8")
        m = re.match(r"(.*) from L(\d+)$", text)
        if m: text, decl = m[1], int(m[2])
        nth = None
        m = there = decl and re.match(r"the (first|second|third|fourth) (.*)$", text)
        if m: text, nth = m[2], ["first", "second", "third", "fourth"].index(m[1]) + 1
        m = re.match(r"([^₀-₉]*[A-Za-z_\d])([₀-₉]+)(.*)$", text)
        if m: text, nth = m[1] + m[3], int(m[2].translate(SUB))
        m = re.match(r"\(parameter (\d+)\)$", text)
        if m: return [(int(m[1]), ())], None
        want = norm(text)
        stars, root = re.match(r"(\**)([A-Za-z_]\w*)", want).groups() if re.match(r"\**[A-Za-z_]\w*", want) else ("", "")
        twin = nth and decl      # ("t₂ from L8": of two on one line)
        mine = [x for x in body.names if x[0] == root]
        if not mine: return [], f"{root or label} is no variable of {body.name}"
        rows = sorted({(x[2], x[4]) for x in mine})
        # ("the second x from L3": of those born on that line)
        if there: rows = [r for r in rows if r[0] == decl]
        if twin and nth <= len(rows) and rows[nth - 1][0] == decl: mine = [x for x in mine if (x[2], x[4]) == rows[nth - 1]]
        elif decl: mine = [x for x in mine if x[2] == decl]
        elif nth: mine = [x for x in mine if (x[2], x[4]) == rows[nth - 1]] if nth <= len(rows) else []
        else:
            here = [x for x in mine if x[2] <= line and x[3][0] <= line <= x[3][1]] or [x for x in mine if x[2] <= line] or mine
            last = max((x[2], x[4]) for x in here)
            mine = [x for x in here if (x[2], x[4]) == last]
        # (Two variables of one name: the page says which it means, if its words fit it.)
        meant = getattr(label, "place", None)
        meant = meant and {(x[2], x[4]) for x in body.names if x[0] == root and x[1][0] == meant[0] and decl in (None, x[2])}
        # (Not if the one it means is out of scope here, and its words "b" say another.)
        if meant and not decl and any(x[2] <= line and x[3][0] <= line <= x[3][1] for x in mine) and not any(x[3][0] <= line <= x[3][1] for x in body.names if x[0] == root and (x[2], x[4]) in meant): meant = None
        if meant: mine = [x for x in body.names if x[0] == root and (x[2], x[4]) in meant]
        if not mine: return [], f"no {label} found"
        # (An or-pattern or a guard gives one name several places.)
        roots = {x[1] for x in mine}
        tail = want[len(stars) + len(root):]
        out = set()
        for q in body.by_name.get(want, ()):
            if any(prefix(r, q) for r in roots): out.add(q)
        # (`*best` in a guard is what `best` points to, not what rustc's reference to `best` does.)
        if stars: out = {(body.guards()[q[0]], q[1]) if q[0] in body.guards() else q for q in out}
        if not tail and not stars: out |= roots
        if not out and tail.startswith("."):
            for r in roots:
                steps = tuple("." + s for s in tail[1:].split("."))
                ref = (body.locals[r[0]]["ref"] or re.match(r"(\w+::)*Box<", body.locals[r[0]]["ety"])) and not r[1]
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
    def off(self, body, at): return src_off(self.src, body.steps(at[0])[at[1]])

    def jump(self, body, at):
        """This step belongs to a way that leaves by `return`, `?`, `break` or
        `continue`: where that way stops being a detour (-1: never)."""
        src, st, o = self.src, body.steps(at[0])[at[1]], self.off(body, at)
        if st["k"] == "call" and re.search("from_residual|residual_into_try_type", st["f"]):
            # (In a `try { … }` block a `?` leaves only that block.)
            inner = next((b for b in reversed(src.blocks) if b[0] < o < b[1] and (b[2] in ("fn", "closure") or re.search(r"\btry\s*$", src.clean[:b[0]]))), None)
            return inner[1] if inner and inner[2] not in ("fn", "closure") else -1
        r = body.row(st)
        word = re.search(r"\b(return|break|continue)\b[^;{}]*$", src.clean[src.offset(r[0]):o + 1]) if r else None
        at = word and src.offset(r[0]) + word.start(1)
        if not word: word, at = re.match(r"(return|break|continue)\b", src.clean[o:]), o
        if not word:
            inner = next((b for b in reversed(src.blocks) if b[0] < o <= b[1] and b[2] in ("block", "fn", "closure")), None)
            # (`loop { while … { … } break; }`: the inner loop goes round, it doesn't leave.)
            if inner and inner[2] == "block" and not any(x.kind in ("for", "while", "loop") and inner[0] < x.at <= o < x.end for x in fork.tests(src)):
                last = re.split(r"[;{}]", src.clean[inner[0] + 1:inner[1]].rstrip().rstrip(";"))[-1].strip()
                word, at = re.match(r"(return|break|continue)\b", last), src.clean.rfind(last, 0, inner[1])
                # (rustc has no step for a `continue;` of its own: its row)
                if word: self.word = src.clean.count("\n", 0, at) + 1
        if not word: return None
        if word[1] == "return": return -1
        name = re.match(r"\W*(?:break|continue)\s+('\w+)", src.clean[at:])
        loop = next((b for b in reversed(src.blocks) if b[0] < o < b[1] and b[2] == "block" and re.search(rf"{name[1]}\s*:" if name else r"\b(for|while|loop)\b", re.split(r"[;{}]", src.clean[:b[0]])[-1])), None)
        # (`return loop { break s; };`: the `break` leaves the function too.)
        if loop and any(m.start() < loop[0] and loop[1] < src.closes(m.end()) for m in re.finditer(r"\breturn\b", src.clean[:loop[0]])): return -1
        return loop[1] if loop else -1

    def exits(self, body):
        """Which line ends a scope: {step `dead` or `drop`: {(line, start)}}. A way
        that leaves by `return`, `?`, `break` or `continue` ends its scopes on the
        line it leaves from, every other way where the scope's text ends.
        `start` is the point behind the last step that did something else."""
        if "exits" in body._flow: return body._flow["exits"]
        src, out = self.src, collections.defaultdict(set)
        returns = [(m.start(), src.closes(m.end())) for m in re.finditer(r"\breturn\b", src.clean)]
        seen, todo = set(), [((0, 0), (None, None, (0, 0)))]
        while todo:
            x = at, away = todo.pop()      # away: (line it left from, end of the loop it left, start)
            if x in seen: continue
            seen.add(x)
            if at[1] >= len(body.steps(at[0])): todo += [((m, 0), away) for m in body.edges(at[0])]; continue
            st, k = body.steps(at[0])[at[1]], (at[0], at[1] + 1)
            leap = st["k"] == "goto" and self.src.leaps().get(self.off(body, at)) if st["s"][:2] != st["s"][2:4] else None
            if leap: away = (leap[0], leap[1], k)
            elif st["k"] == "drop" and st["replace"]: pass      # (an old value goes: no scope ends)
            elif st["k"] in ("dead", "drop"):
                end = src.offset(st["s"][2], st["s"][3])
                # (`loop { if c { … } break; }`: what the `if` ends, ends before the `break`.)
                out[at].add((away[0] if away[0] and st["s"][2] >= away[0] and (away[1] < 0 or end <= away[1] + 1) else st["s"][2], away[2]))
            elif st["k"] not in ("nop", "live", "fake", "switch", "assert", "return", "unreachable"):
                o, self.word = self.off(body, at), None
                word = re.match(r"(continue|break)\b", src.clean[o:])
                to = None if st["k"] == "goto" and not word else self.jump(body, at)
                if to is None and any(lo < o < hi for lo, hi in returns): to = -1
                if to is not None: away = (self.word or (st["fs"] if st["k"] == "call" else st["s"])[2], to, k)
                elif st["k"] == "goto" or st["k"] == "assign" and (st["to"][0] == 0 or not body.shown(tup(st["to"]))) and st["v"]["r"] in ("use", "agg", "cast") and away[0]: pass
                elif st["k"] == "call" and re.search("from_residual|residual_into_try_type", st["f"]): pass
                else: away = (None, None, k)
            elif st["k"] in ("switch", "assert"):
                todo += [((m, 0), (*self.silent(body, at, m), (m, 0))) for m in body.edges(at[0])]
                continue
            todo.append((k, away))
        body._flow["exits"] = out
        return out

    def silent(self, body, at, m): return self.jumps(body, at, m)[:2]

    def jumps(self, body, at, m):
        """`if c { continue; }`: rustc writes no step for the block, its way goes
        from the branch right to the ends of scopes. (line, end of the loop, the block)"""
        src, o = self.src, self.off(body, at)
        # `let … else`: hidden values are dropped before the `else` block, rustc writes this drop at the `;`.
        for x in fork.tests(src):
            if x.kind == "else" and x.at <= o < x.body[0] and x.body[0] <= self.first_off(body, m) < x.body[1]:
                return src.clean.count("\n", 0, x.ops[0][1] - len(src.clean[x.ops[0][0]:x.ops[0][1]]) + len(src.clean[x.ops[0][0]:x.ops[0][1]].rstrip())) + 1, x.end, x.body
        if not hasattr(src, "_silent"):
            src._silent = [(x, w, leg) for x in fork.tests(src) if x.kind == "if" for leg in (x.body, x.other) if leg for w in [re.fullmatch(r"\{\s*(return|break|continue)\b[^;{}]*;?\s*\}", src.clean[leg[0]:leg[1]])] if w]
        beside = [self.first_off(body, e) for e in body.edges(at[0]) if e != m]
        for x, w, leg in src._silent:
            if not x.at <= o < x.body[0]: continue
            # (`if c { break j; } else { continue; }`: which side this way is, if the other one has steps of its own.)
            if any(leg[0] <= b < leg[1] for b in beside): continue
            if x.other and leg == x.body and any((y, l) == (x, x.other) for y, _, l in src._silent) and not any(x.other[0] <= b < x.other[1] for b in beside) and body.edges(at[0])[0] == m: continue
            q, seen = (m, 0), set()
            while q not in seen:
                seen.add(q)
                if q[1] >= len(body.steps(q[0])):
                    e = body.edges(q[0])
                    if len(e) != 1: break
                    q = (e[0], 0); continue
                s = body.steps(q[0])[q[1]]
                if s["k"] == "assign" and s["s"][:2] == s["s"][2:4] and src.offset(*s["s"][:2]) == leg[1]: return None, None, None      # (the way past it)
                if s["k"] not in ("dead", "drop", "nop", "live", "goto", "fake"): return None, None, None
                if s["k"] in ("dead", "drop") and src.offset(*s["s"][2:4]) > x.end:
                    a = leg[0] + w.start(1)
                    row = src.clean.count("\n", 0, a) + 1
                    if w[1] == "return": return row, -1, leg
                    name = re.match(r"\w+\s+('\w+)", src.clean[a:])
                    loop = next((b for b in reversed(src.blocks) if b[0] < a < b[1] and b[2] == "block" and re.search(rf"{name[1]}\s*:" if name else r"\b(for|while|loop)\b", re.split(r"[;{}]", src.clean[:b[0]])[-1])), None)
                    return row, loop[1] if loop else -1, leg
                q = (q[0], q[1] + 1)
        # (`let … else { continue; }`: no step at all is left of the block.)
        for x in fork.tests(src):
            if x.kind != "else" or not x.at <= o < x.body[0] or not re.fullmatch(r"\{\s*(return|break|continue)\b[^;{}]*;?\s*\}", src.clean[x.body[0]:x.body[1]]): continue
            if any(x.at <= self.first_off(body, e) < x.body[1] for e in body.edges(at[0]) if e != m) and not x.at <= self.first_off(body, m) < x.body[1]:
                return None, None, x.body
        return None, None, None

    def first_off(self, body, b):
        """Where in the source the first step from block b on stands that isn't the end of a scope."""
        seen = set()
        while b not in seen:
            seen.add(b)
            st = next((st for st in body.steps(b) if st["k"] not in ("dead", "drop", "live", "nop", "goto", "fake")), None)
            if st: return src_off(self.src, st)
            to = body.edges(b)
            if len(to) != 1: break
            b = to[0]
        return -1

    def captures(self, body, loan):
        """The borrow is made for a closure to keep."""
        kept = {body.steps(b)[i]["to"][0] for b, i in body.spots[loan] if body.steps(b)[i].get("to") and not body.steps(b)[i]["to"][1]}
        return any(st["k"] == "assign" and st["v"]["r"] == "agg" and st["v"].get("what") == "closure" and any(o[0] != "const" and o[1][0] in kept for o in st["v"]["ops"]) for b in body.real for st in body.steps(b))

    def ends_on(self, body, at, line):
        """This `dead` or `drop` step is one of this line."""
        away = self.exits(body).get(at)
        if away: return any(l == line for l, _ in away)
        return body.steps(at[0])[at[1]]["s"][2] == line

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

    def way(self, body, a, b, n, exact=False, sides=False):
        """The points at the gap behind line n of the ways that go from row a to
        row b (one lane, beside others). One point for each way that differs."""
        key = ("way", a, b, exact)
        if key not in body._flow:
            by, out, seen = collections.defaultdict(list), [], set()
            def ends(x):
                # (`let r = match … { … };`: r gets its value where the statement ends.)
                s = body.steps(x[3][0])[x[3][1]]["s"]
                k = max([k for lo, hi, k in body.lets if (lo[0], lo[1]) <= (s[0], s[1]) and (s[2], s[3]) <= (hi[0], hi[1])], default=0)
                return (x[0], head(x[1]), *x[2:4], (x[4][0], max(head(x[4])[1], k)), *x[5:])
            # (What a `for` does itself stands at its head, not beside its body.)
            head = lambda r: (r[0], r[0]) if r in self.fors and r[0] != r[1] else r
            pairs = [ends(x) for x in self.pairs(body)]
            for x in pairs: by[x[0]].append(x)
            # From a step on row a itself, if there is one; else what crosses it.
            todo = [x for x in pairs if x[0] and x[1][0] <= a and (x[4][1] > a or x[6])]
            todo = [x for x in todo if x[1][1] == a and x[1][0] == a] or [x for x in todo if x[1][1] == a] or [x for x in todo if x[1][1] <= a or x[1][0] == a] or todo
            todo_ = list(todo)
            while todo:
                x = todo.pop()
                if x in seen: continue
                seen.add(x); out.append(x)
                if a <= x[4][1] < b and not x[6]: todo += by[x[3]]
            # Only what gets to b (or behind it), not what turns off before.
            good, more = {x for x in out if x[4][0] <= b <= x[4][1] or exact is not True and (x[4][1] >= b or x[6])}, True
            while more:
                more = {x for x in out if x not in good and any(y in good for y in by[x[3]])}
                good |= more
            if exact == "past":
                good = {x for x in todo_ if x[4][1] >= b or x[6]}
                good = {x for x in good if not x[5]} or good
            body._flow[key] = good
        got = [x for x in body._flow[key] if x[1][1] <= n and (n < x[4][1] or x[6])] or [x for x in body._flow[key] if x[1][0] <= n < x[4][1]]
        for x in got:
            if x[2] and x[4][0] >= b: body._flow.setdefault("arrive", {}).setdefault(x[2], set()).add(x[3])
        # (Behind a branch lies more than one way: with `sides`, this one is where the next step is.)
        open_ = lambda q: q and q[1] >= len(body.steps(q[0])) and len(body.edges(q[0])) > 1
        spot = lambda x: x[3] if not x[2] or sides and open_(x[2]) else x[2]
        return sorted({spot(x) for x in got if body.sees(spot(x))})

    def closing(self, body, n):
        """A dot on the row that closes a loop may tell of the end of a pass, or
        of what is behind the loop, ways out by a `break` too: the points of each."""
        for x in fork.tests(self.src) + self.src.labeled():
            if x.kind not in ("for", "while", "loop", "label") or not x.body or self.src.clean.count("\n", 0, x.body[1] - 1) + 1 != n: continue
            within = lambda at: at is not None and x.at <= self.off(body, at) < x.body[1]
            pairs = [p for p in self.pairs(body) if within(p[0])]
            last = {(p[2] or p[3]) for p in pairs if p[6] and x.body[0] <= self.off(body, p[0])}
            out = {(p[2] or p[3]) for p in pairs if not within(p[3]) and not (p[5] and self.jump(body, p[0]) == -1)}
            for got in (last, out):
                got = sorted(q for q in got if body.sees(q))
                if got: yield got

    def pruned(self, body):
        """The body without the ways a constant test shuts (`if false { … }`), or None."""
        if "pruned" not in body._flow:
            body._flow["pruned"] = None
            if moves.taken(body) != body.real:
                d = dict(body.d, blocks=[])
                for b, bl in enumerate(body.blocks):
                    go = moves.goes(body, b)
                    d["blocks"].append(bl if go == body.edges(b) else dict(bl, t=dict(bl["t"], next=go)))
                new = Body(d, body.crate)
                for f in ("names", "made", "by_name", "lets", "prog"): setattr(new, f, getattr(body, f))
                body._flow["pruned"] = new
        return body._flow["pruned"]

    def straight(self, body, a, b):
        """A way goes from row a to row b without a step between."""
        return any(x[0] and x[0][0] in moves.taken(body) and x[1][0] <= a <= x[1][1] and (x[4][1] >= b or x[6]) for x in self.pairs(body))

    def onward(self, body, n):
        """Where the ways stand right behind the steps of row n."""
        got = [x for x in self.pairs(body) if x[0] and x[1][0] <= n <= x[1][1] and not x[4] == x[1]]
        small = min((x[1][1] - x[1][0] for x in got), default=0)
        got = sorted({x[2] or x[3] for x in got if x[1][1] - x[1][0] == small})
        # (`let r = if c {`: r gets its value where the statement ends, not here.)
        ahead = {q: until.after(body, [q], False) for q in got} if len(got) > 1 else {}
        return [q for q in got if not any(o != q and q in ahead[o] for o in ahead)]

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
            if not any(within(p) or within(q) for p, r, a, q, *_ in pairs):
                # `None => continue`: the arm has no step of its own. It is the way
                # out of the test that leads into none of the other arms.
                arms = [l for l in fork[2] if l]
                at_arm = lambda o: next((l for l in arms if l[0] <= o < l[1]), None)
                bare = [l for l in arms if not any(at_arm(self.off(body, x)) == l for p, r, a, q, *_ in pairs for x in (p, q) if x)]
                top = self.src.offset(fork[0])
                ways = {m for b in body.real if body.blocks[b]["t"]["k"] == "switch" and top <= self.off(body, (b, len(body.blocks[b]["st"]))) < arms[0][0]
                        for m in body.edges(b) if body.blocks[m]["t"]["k"] != "unreachable" and not at_arm(self.first_off(body, m))}
                return sorted((m, 0) for m in ways) or None if len(bare) == 1 else None
            for p, r, a, q, s, w, k in pairs:
                if within(q) and not within(p): first[q[0]] = min(first.get(q[0], q), q)
            got = set(first.values())
            # (`} else { take(s); }`: where the arm begins, not what comes later on its row.)
            behind = {q: until.after(body, [q]) for q in got} if len(got) > 1 else {}
            return sorted(q for q in got if not any(o != q and q in behind[o] and o not in behind[q] for o in behind)) or None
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

    def in_leg(self, n, leg):
        """The gap behind line n lies inside this arm's own block."""
        row = lambda o: self.src.clean.count("\n", 0, o) + 1
        return any(a == leg[2] and len(l) == leg[1] and leg[0] < len(l) and l[leg[0]] and row(l[leg[0]][0]) <= n < row(l[leg[0]][1] - 1) for a, b, l in self.src.forks())

    def in_fork(self, n, leg):
        """Line n lies before or in this arm of the fork the lane belongs to."""
        for a, b, l in self.src.forks():
            if a == leg[2] and len(l) == leg[1] and a <= n <= b and leg[0] < len(l) and l[leg[0]]:
                return n < self.src.clean.count("\n", 0, l[leg[0]][0]) + 1
        return False

    def beside_dead(self, body, n):
        """The gap behind line n lies in an arm of the source that no way of the
        program enters: rustc checks this code all the same."""
        row = lambda o: self.src.clean.count("\n", 0, o) + 1
        legs = [leg for *_, l in self.src.forks() for leg in l if leg and row(leg[0]) <= n < row(leg[1] - 1)]
        if not legs: return False
        lo, hi = min(legs, key=lambda l: l[1] - l[0])
        return not any(at is not None and lo < self.off(body, at) < hi - 1 for p, r, a, q, *_ in self.pairs(body) for at in (p, q))

    def points(self, body, n):
        """Where the paths stand that run through the gap behind line n: a
        statement put there would run on exactly these. (points, the gap lies
        inside a longer statement)"""
        key = ("points", n, body.view)
        if key in body._flow: return body._flow[key]
        if body.view is not None:
            pts, split = self.all_points(body, n)
            sure = {p for p in pts if body.tags[p] in body.view}
            if not sure and (body.way.loop or in_row(self.src, body.way, n)):
                # The row of a loop's head: a way that ends the loop leaves from here.
                # (Or `if c { see(r); return; }`: a way that leaves on this very row.)
                on = {(b, i) for b in body.real for i, st in enumerate(body.steps(b)) for r in [body.row(st)] if r and r[0] <= n <= r[1]}
                if not body.way.loop: on = {q for q in on if body.tags[q] in body.view and body.row(body.steps(q[0])[q[1]])[0] == n}
                go = {q for b, i in on for q in ([(b, i + 1)] if i + 1 < len(body.steps(b)) else [(m, 0) for m in body.edges(b)])}
                sure = fork.first_seen(body, {q for q in go if body.tags[q] in body.view and not (any(body.tags[p] == body.tags[q] for p in on) if body.way.loop else q in on)})
            if not sure and body.way.count and body.view <= {"F", "L"} and n == self.src.clean.count("\n", 0, body.way.yes[0][1] - 1) + 1:
                # ("On a later pass", at the brace that ends the loop: before it goes round.)
                sure = {(b, len(body.steps(b)) - 1) for b, _ in body.back if body.tags[b, len(body.steps(b)) - 1] in body.view}
            still = set() if sure else {p for p in {*pts, *until.on_line(body, n)} if fork.still_open(body, p)}
            res = body._flow[key] = (sorted(sure | fork.first_seen(body, still)), split)
            return res
        return self.all_points(body, n)

    def all_points(self, body, n):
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
        head = next((x for x in reversed(fork.tests(src)) if x.kind in ("if", "while") and block[0] < x.at < gap < x.body[0]), None)
        if head:
            # Between two parts of a condition: only the way on to the next part comes here.
            got = {q for p, r, a, q, s, w, k in pairs if gap < off(q) < head.body[0] and (p is None or off(p) <= gap)}
        elif block[2] == "match":
            # (An arm with a guard: behind the row is behind the arm, not where the guard fails.)
            arrow = src.clean.find("=>", src.starts[n - 1], gap)
            leaves = {(p, a) for p, r, a, q, s, w, k in pairs if inside(p) and r[1] == n and not (s[0] == n and inside(q)) and not w and a}
            ran = {p for p, r, a, q, s, w, k in pairs if p and r[1] == n and inside(p) and off(p) > arrow and body.steps(p[0])[p[1]]["k"] not in ("dead", "drop")}
            while True:
                on = {q for p, r, a, q, s, w, k in pairs if p in ran and s[1] == n and q not in ran and inside(q)}
                if not on: break
                ran |= on
            ran = {p for p, _ in leaves if p in ran} if arrow > 0 else set()
            got = {a for p, r, a, q, s, w, k in pairs if inside(p) and r[1] == n and not (s[0] == n and inside(q)) and not w and a and (p in ran or not ran)
                   and not (off(q) < block[0] and (body.steps(q[0])[q[1]].get("v") or {}).get("kind") == "fake")}      # (a guard looks at the matched value again)
            if not got:
                # (`let y = match o { … }; return;`: the whole block counts as a way that leaves.)
                whole = next((b for b in around[1:] if b[0] < block[0]), None)
                got = {a for p, r, a, q, s, w, k in pairs if whole and w and a and not re.search(r"\b(return|break|continue)\b|\?|!", src.clean[src.starts[n - 1]:gap]) and inside(p) and r[1] == n and not inside(q) and whole[0] < off(q) < whole[1]}
            if not got and re.fullmatch(r"\s*\},?\s*", src.clean[src.starts[n - 1]:gap]):
                # (The brace that ends an arm: where that arm's ways stand.)
                arm = next((b for b in reversed(src.blocks) if b[2] == "block" and block[0] < b[0] and b[1] == src.starts[n - 1] + len(src.rows[n - 1]) - len(src.rows[n - 1].lstrip())), None)
                within = lambda x: x is not None and arm[0] < off(x) < arm[1]
                got = arm and {a or q for p, r, a, q, s, w, k in pairs if within(p) and not within(q) and not w}
            got = got or {q for p, r, a, q, s, w, k in pairs if s[0] == n + 1 and inside(q) and not inside(p)}
        elif src.clean[gap:block[1]].strip():
            got = {q for p, r, a, q, s, w, k in pairs if inside(q) and off(q) > gap and (p is None or off(p) <= gap)}
        else:
            head = src.clean[:block[0]].rsplit("\n", 1)[-1] if block[0] else ""
            loop = re.search(r"\b(for|while|loop)\b", head)
            got = {a for p, r, a, q, s, w, k in pairs if inside(p) and ((k and not inside(q) or off(q) in (block[1], block[1] + 1)) if loop else not inside(q)) and not w and a}
        # No step of its own (`{ continue; }`): all paths that pass, and no "no" from reading alone.
        tail = not src.clean[gap:block[1]].strip() and not src.clean[:gap].rstrip().endswith((";", "}", "{"))
        if not got: body.loose.add(n)
        if tail and block[2] != "match": body.tail.add(n)
        if not got:
            got = {q for p, r, a, q, s, w, k in pairs if (r or (body.lo, body.lo))[1] <= n < s[0]}
            # (`let v = list⏎ .iter()⏎ .collect();`: where the row is come to first, not where what is left of it ends.)
            ahead = {q: until.after(body, [q], False) for q in got} if 1 < len(got) < 9 else {}
            got = {q for q in got if not any(o != q and q in ahead[o] and o not in ahead[q] for o in ahead)}
        if not got:
            # (`v.retain(|x| {⏎ … });`: the rows of a closure, on the way into the call that gets it.)
            over = [((b, len(bl["st"])), bl["t"]["s"]) for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "call" and bl["t"]["s"][0] <= n < bl["t"]["s"][2]]
            small = min((s[2] - s[0] for _, s in over), default=0)
            got, split = {q for q, s in over if s[2] - s[0] == small}, split or bool(over)
        res = (sorted(got), split)
        body._flow[key] = res
        return res


def loans_of(body, places, how=None, quiet=True, guard=False):
    """The borrows of these places. `quiet`: also those behind a `&`, for which
    rustc keeps no loan because they forbid nothing. `guard`: only those by which a
    guard reads a pattern's variables."""
    places = places or []
    # (`match list { Cons(value, _) => … }` with list: &List: "value borrows list" is said of the List.)
    if places and all(not p[1] and body.locals[p[0]]["ref"] == "shared" for p in places) and not any(l["kind"] != "fake" and not body.for_guard(l) and body.lends(l, p) for l in body.loans for p in places): places = [(p[0], ("*",)) for p in places]
    k = {"immutably": "shared", "mutably": "mut"}.get(how)
    return {i for i, l in enumerate(body.loans) if l["kind"] != "fake" and body.for_guard(l) == guard and (not k or l["kind"] == k) and (quiet or not l.get("quiet")) and any(body.lends(l, p) for p in places)}


def behind_shared(body, places):
    """rustc keeps no loan for a borrow behind a `&`: nothing could conflict."""
    def shared(p):
        at = [i for i, x in enumerate(p[1]) if x == "*"]
        return bool(at) and body.locals[p[0]]["ref"] == "shared" and at[0] == 0
    return any(shared(p) for p in places) or not loans_of(body, places) and any(
        (st.get("v") or {}).get("r") == "ref" and overlap(tup(st["v"]["p"]), p) for bl in body.blocks for st in bl["st"] for p in places)


class Judge:
    who = staticmethod(lambda line, use: None)      # who rustc says uses the borrow later
    asked_all = staticmethod(lambda q: None)      # (line, use) -> (codes on the line, [(code, line)] elsewhere)

    def __init__(self, prog, asked):
        self.p, self.asked = prog, asked      # asked(line, root, use) -> codes or None
        self.moves = moves.Moves(self, (Answer, OK, NO, OPEN))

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
        out = []
        for x in names(by):
            if code(x): out.append((x, lambda n, h: n is None)); continue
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
        if any(map(code, names(by))): return False
        live = self.alive(body, at)
        return all(p[0] not in live for x in names(by) for p in self.p.find(body, x, line)[0])

    def by_rustc(self, body, c, line, a):
        """rustc names the use that keeps a borrow alive ("borrow later used
        here"): that must not be the holder the text names."""
        x = names(c.k["x"])[0]
        c2 = type(c)("state", "readonly" if c.k["how"] == "immutably" else "limit", c.sentence, (), x=x)
        qs = [q for q, want in self.questions(c2, body, x, line) if not want]
        if a.cause == "how":
            # Under a mutable borrow `&x` is refused, under an immutable one it isn't.
            qs = [q for q, want in self.questions(type(c)("state", "limit", c.sentence, (), x=x), body, x, line)]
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
        mine = {re.match(r"\**([A-Za-z_]\w*)", norm(n))[1] for n in names(c.k["by"]) if re.match(r"\**[A-Za-z_]", norm(n))} if not c.k["by"].startswith("the ") else set()
        # (It names one use. That another variable keeps the borrow as well is no contradiction.)
        if mine and mine <= said and a.cause != "left out": return Answer(OPEN, f"the two ways disagree: rustc names `{got[1]}` as the later use", "both")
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
        if any(map(code, names(by))): return False
        mine = {p[0] for x in names(by) for p in self.p.find(body, x, line)[0]}
        return any(st.get("to") and st["to"][0] in mine and st["s"][0] <= line <= st["s"][2] and st["s"][0] < st["s"][2] for bl in body.blocks for st in bl["st"] + [bl["t"]])

    def still_has(self, body, test, loans, at):
        """The variable still has a reference made by one of these borrows, read again or not."""
        held = body.held()
        return any(l in loans and test(body.shown(h), h) for q in at for h, l in held.get(q, ()))

    def perhaps(self, body, xs, how, by, line, at):
        """"perhaps also by t": on one way here t has the borrow, or rustc counts t in."""
        a = self.borrowed(body, xs, how, None, line, at)
        if a.v != OK: return a
        right = set().union(*[loans_of(body, self.p.find(body, x, line)[0], how) for x in xs]) & self.force(body, at)
        for t in names(by):
            tests = self.named(body, t, line)
            if tests is None: return Answer(OPEN, f"holder {t} not found")
            f = tests[0][1]
            if self.still_has(body, f, right, at) or any(f(n, (h, ())) for q in at for l in right if l in body.loans_before().get(q, ()) for n, h in until.keepers(body, l, q)): continue
            return Answer(NO, f"{t} has no borrow of {', '.join(xs)} on any path here", cause="holder")
        return Answer(OK)

    def left_out(self, body, xs, right, state, tests, at):
        """Variables of the source that keep the borrow here too, and that the text doesn't name."""
        roots = {p[0] for x in xs for p in self.p.find(body, x, 0)[0]}
        known = lambda n, h: any(f(n, h) for _, f in tests)
        out = set()
        for h, l in state:
            n = body.shown(h)
            if l not in right or n is None or h[0] in roots or known(n, h) or not any(h[0] == v for q in at if l in body.loans_before().get(q, ()) for _, v in until.keepers(body, l, q)): continue
            # (It has the borrow through one that is named: `s = &*r`, or r is a copy of the same reference.)
            through = {l2 for h2, l2 in state if h2 == h}
            if any(known(body.shown((body.loans[l2]["of"][0], ())), (body.loans[l2]["of"][0], ())) for l2 in through): continue
            # (`if let Ok(b) = b`: an empty shell, its value has moved out.)
            if all(s[1] or s[0] != "init" for q in at for s in body.status((h[0], ()), True).get(q, ())): continue
            if self.other_element(body, h, l): continue
            out.add(n)
        return out

    def other_element(self, body, h, l):
        """`let [first, second] = [&a, &b];`, also from a field: all elements have one
        region, but first never has the borrow of b. True only if every step of
        first's way back to its `&` is known."""
        if "puts whole" not in body._flow:
            puts = body._flow["puts whole"] = collections.defaultdict(list)
            for b in body.real:
                for st in body.steps(b):
                    if st.get("to"): puts[st["to"][0]].append(st)
        puts, p, seen, apart = body._flow["puts whole"], (h[0], tuple(h[1])), set(), False
        for _ in range(20):
            if not p[1]: seen.add(p[0])
            st = puts[p[0]]
            if len(st) != 1 or st[0]["k"] != "assign" or st[0]["to"][1]: return False
            v, rest = st[0]["v"], p[1]
            if v["r"] in ("use", "cast") and v["ops"][0][0] != "const": q = v["ops"][0][1]
            elif v["r"] == "agg" and rest and rest[0] in v.get("fields", ()) and v["ops"][v["fields"].index(rest[0])][0] != "const":
                q = v["ops"][v["fields"].index(rest[0])][1]
                apart |= v.get("what") == "array"; rest = rest[1:]
            elif v["r"] == "ref" and not rest and list(v["p"][1]) == ["*"]: q = [v["p"][0], []]
            else: return v["r"] == "ref" and not rest and apart and body.loans[l]["to"][0] not in seen
            p = (q[0], tuple(q[1]) + rest)
        return False

    def back(p):
            """The locals this value has passed through."""
            seen = set()
            while p[0] not in seen:
                seen.add(p[0])
                st = puts[p[0]]
                if len(st) != 1 or st[0]["k"] != "assign" or st[0]["to"][1]: break
                v = st[0]["v"]
                if v["r"] in ("use", "cast") and v["ops"][0][0] != "const": p = v["ops"][0][1]
                elif v["r"] == "ref" and list(v["p"][1]) == ["*"]: p = v["p"]
                else: break
            return seen
    def borrowed(self, body, xs, how, by, line, at, everyone=None):
        """`xs` are borrowed `how` (by `by`) at this point. `everyone`: all the text names."""
        if by and len(xs) > 1 and len(names(by)) > 1:
            # ("hero.health and hero.bag are borrowed by health and bag": each by one of them, and each of them has one.)
            has = {x: [h for h in names(by) if self.borrowed(body, [x], how, h, line, at, everyone).v == OK] for x in xs}
            if all(has.values()) and {h for hs in has.values() for h in hs} == set(names(by)): return Answer(OK)
        inforce = self.force(body, at)
        for x in xs:
            ps, why = self.p.find(body, x, line)
            if not ps: return Answer(OPEN, why)
            ls = loans_of(body, ps) & inforce
            if not ls and behind_shared(body, ps): return Answer(OPEN, "a borrow behind a shared reference: rustc keeps no loan for it")
            # (While a guard runs, rustc has the value borrowed for it.)
            if not ls and how != "mutably" and not by and loans_of(body, ps, guard=True) & inforce: continue
            if not ls: return Answer(NO, f"no borrow of {x} is in force here", cause="state")
            right = ls & loans_of(body, ps, how)
            # (`v.push(match o { … })`: rustc has the mutable borrow, but until `push` runs it counts as a shared one.)
            if how == "immutably": right |= {l for l in ls if self.reserved(body, l, at)}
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
            for t, f in tests:
                if t not in met and self.still_has(body, f, right, at): continue      # (it has it, though nothing reads it again: whoever is meant by it is named beside it)
                if t not in met and len(xs) > 1 and len(tests) > 1: continue      # ("a and b are borrowed by x and y")
                if t not in met: return Answer(NO, f"{t} isn't used any more on any path here", cause="ended") if self.over(body, t, line, at) else Answer(NO, f"{t} holds no borrow of {x} on any path here", cause="holder")
            if everyone:
                all_ = self.named(body, everyone, line)
                more = all_ and set().union(*[self.left_out(body, xs, right, s, all_, at) for s in carrying])
                if more: return Answer(NO, f"{', '.join(sorted(more))} keeps the borrow of {x} too, and isn't named", cause="left out")
        return Answer(OK)

    @staticmethod
    def reserved(body, l, ats):
        """A borrow of two phases that no point of `ats` has seen at work yet."""
        act = body.loans[l].get("active")
        if not act or body.loans[l]["kind"] != "mut": return False
        ats, act = [at for at in ats if l in body.loans_before().get(at, ())], tuple(act)
        return bool(ats) and all(at[0] == act[0] and at[1] <= act[1] or at[0] != act[0] and l in body.loans_before().get((act[0], 0), ()) for at in ats)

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
        # (`&RefCell<[i32]>` for a `RefCell<[i32; 3]>`: the same value, its length forgotten.)
        if re.sub(r"; [^\[\];]+\]", "]", of) == to: return None
        # (The whole seen as a slice, or through a box, is no part of it.)
        if of.startswith("[" + to): return f"it is a `{ty.replace("'{erased} ", "")}`, {of} is the whole"
        if to == of or re.match(r"str$|\[|dyn |impl ", to) or re.search(r"^(\w+::)*(Box|Rc|Arc|Ref|RefMut|Cow|MutexGuard|Pin)<|impl |^[A-Z]$", of): return None
        return f"it is a `{ty.replace("'{erased} ", "")}`, {of} is the whole"

    def handed_on(self, body, ps, qs):
        """x is given a copy of the reference that leads to this place."""
        roots = {q[0] for q in qs if q[1][:1] == ("*",)}
        kept = {q for at in body.spots for q in at}
        for b in body.real:
            for i, st in enumerate(body.steps(b)):
                v = st.get("v") or {}
                if v.get("r") == "ref" and (b, i) not in kept and v["p"][0] in roots and v["p"][1][:1] in (["*"], ("*",)) and any(d[0] == "var" and any(prefix(d[1], p) or prefix(p, d[1]) for p in ps) for d in moves.follow(body, (b, i))): return True
        # (`let (copy, last) = (r, r);`, `Holder { r: q }` with `q = r`: by way of others.)
        gives = [(tup(st["to"]), [tup(o[1]) for o in st["v"]["ops"] if o[0] != "const"]) for b in body.real for st in body.steps(b) if st["k"] == "assign" and st["v"]["r"] in ("use", "cast", "agg")]
        gives += [(tup(st["to"]), [(v["p"][0], tuple(v["p"][1][:list(v["p"][1]).index("*")]))]) for b in body.real for st in body.steps(b) if st["k"] == "assign" for v in [st["v"]] if v["r"] == "ref" and "*" in v["p"][1]]
        have, more = {(r, ()) for r in roots}, True
        while more:
            new = {to for to, ops in gives if to not in have and any(o == h or prefix(h, o) and h[0] not in roots for o in ops for h in have)}
            have |= new; more = bool(new)
        return any(h[0] not in roots and (prefix(h, p) or prefix(p, h)) for h in have for p in ps)

    def by_rules(self, body, ps, qs, at):
        """Rustc's rules let x hold a borrow of this place that no step here gives
        it: written by a closure (`change = || x = &t`)."""
        force, vs = body.loans_before(), {p[0] for p in ps}
        ls = {l for l in loans_of(body, qs or []) if self.p.captures(body, l)}
        return any(l in force.get(q, ()) and any(v in vs for _, v in until.keepers(body, l, q)) for l in ls for q in at)

    def by_region(self, body, ps, qs, at):
        """x is one of those that keep a borrow of this place in force, as rustc counts."""
        force, vs = body.loans_before(), {p[0] for p in ps}
        return any(l in force.get(q, ()) and any(v in vs for _, v in until.keepers(body, l, q)) for l in loans_of(body, qs or []) for q in at)

    def targets(self, body, x, ofs, how, line, at, both, may=False):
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
        if not any(r in self.alive(body, at) for r in root): return self.has(body, x, ps, ofs, sets, line, at)
        met, bare, full = set(), 0, True
        for s in states:
            mine = {l for h, l in s if any(prefix(index_free(p), h) or prefix(h, index_free(p)) for p in ps)}
            if not mine: bare += 1; continue
            hit = {o for o, ls in sets if ls & mine}
            # (`if let Some(n) = &o`: rustc's borrow is of o, n points into it.)
            if not hit: hit = {o for o in ofs if re.match("the value inside|one of the values inside|a value inside", o) and any(prefix(body.loans[l]["of"], q) for l in mine for q in self.p.find(body, o, line)[0])}
            # (`(Some(ref x), _) | (_, Some(ref x))`: the words fit what either pattern takes.)
            if not hit: hit = {o for o in ofs for m in [re.match(r"the value inside (?:\w+::)*([A-Z]\w*)$", o)] if m and any(re.fullmatch(r"\.\w+", p[-1]) and p[-2] == "@" + m[1] for l in mine for p in [("", "") + body.loans[l]["of"][1]])}
            # (`if let Some([from, to]) = deepest`: taken out from behind the reference in `deepest`, so it borrows what that one does.)
            if not hit: hit = {o for o, ls in sets if any(l in self.force(body, at) and any(not body.flows(body.loans[l]["region"]).isdisjoint(body.locals[r]["regions"]) for r in root) for l in ls)} if all("*" in body.loans[l]["of"][1] for l in mine) else set()
            if not hit:
                has = sorted({body.shown(body.loans[l]["of"]) or "a hidden value" for l in mine})
                if has == ["a hidden value"]:
                    if may: missed = Answer(OPEN, "borrows a value without a name"); continue
                    return Answer(OPEN, "borrows a value without a name")
                missed = Answer(NO, f"on every path here {x} borrows {', '.join(has)}, not {' or '.join(ofs)}", cause="place")
                if may: continue      # ("may borrow a": on some of the ways)
                some = any({l for h, l in o if h[0] in root} & set().union(*[l for _, l in sets]) for o in states)
                return Answer(NO, f"on a path here {x} borrows {', '.join(has)}, not {' or '.join(ofs)}", cause="holder" if some else "place")
            met |= hit; full &= len(hit) == len(ofs)
        if bare == len(states) or may and not met:
            a = self.has(body, x, ps, ofs, sets, line, at)
            return a if a.v == OK or bare == len(states) else missed
        for o in ofs:
            if how == "points" and not re.match(r"(the field \w+ (of|inside) )?((an|the \w+) element of|the value inside|one of the values inside|a value inside)", o) and self.part(body, ps, self.p.find(body, o, line)[0]): return Answer(NO, f"{x} points to a part of {o}: {self.part(body, ps, self.p.find(body, o, line)[0])}", cause="part")
            if o not in met and self.handed_on(body, ps, self.p.find(body, o, line)[0]): return Answer(OPEN, f"{x} gets a reference handed on: rustc keeps no loan for what it points to")
            if o not in met and at and self.by_rules(body, ps, self.p.find(body, o, line)[0], at): met.add(o)
            if o not in met and self.by_region(body, ps, self.p.find(body, o, line)[0], at):
                # (rustc's own reckoning: x's type holds this borrow, though no value on the way does.)
                if how == "points": return Answer(OPEN, f"by its type {x} may hold the borrow of {o}")
                met.add(o); full = True
            if o not in met: return Answer(NO, f"{x} borrows {o} on no path here", cause="holder" if len(ofs) > 1 else "place")
        # (On one way it is `None` or a constant, as far as steps tell: whether x counts as holding the borrow is for its type to say.)
        if bare and not may and not (at and all(any(l in body.loans_before().get(q, ()) and any(v in root for _, v in until.keepers(body, l, q)) for l in ls) for q in at for _, ls in sets)): return Answer(OPEN, f"on a path here {x} holds no borrow at all")
        if both and not full: return Answer(OPEN, "borrows them on different paths, not together")
        return Answer(OK)

    def has(self, body, x, ps, ofs, sets, line, at):
        """x has a borrow of `ofs`, though nothing reads x again."""
        points = {*at, *until.on_line(body, line)}
        mine = lambda h: any(prefix(index_free(p), h) or prefix(h, index_free(p)) for p in ps)
        got = {l for q in points for h, l in body.held().get(q, ()) if mine(h)}
        for o, ls in sets:
            if ls & got: continue
            # (`let mut at = head;` with head: &mut Node: the caller's own borrow goes on in it.)
            mine_ = {r for p in ps for r in body.locals[p[0]]["regions"]}
            if any("*" in q[1] and any(not body.flows(r).isdisjoint(mine_) for r in body.locals[q[0]]["regions"]) for q in self.p.find(body, o, line)[0]) and (not ls or not got): continue
            if any(not body.flows(body.loans[l]["region"]).isdisjoint(body.locals[p[0]]["regions"]) for l in ls for p in ps): return Answer(OPEN, f"by its type {x} may hold the borrow of {o}, but none is traced into it")
            if behind_shared(body, self.p.find(body, o, line)[0]): return Answer(OPEN, f"no borrow of {o} is traced into {x}")
            return Answer(NO, f"by its type {x} gets no borrow of {o}", cause="holder")
        return Answer(OK)

    # -- what may be done --------------------------------------------------
    def usable(self, body, ps, at):
        """(set of statuses on real ways, on all ways rustc counts, loans)"""
        real, never = set(), set()
        # (A guard behind `a | b` is there once for each: its variables too.)
        decl = {n[1][0]: (n[0], n[2], n[4]) for n in body.names}
        twin = len({p[0] for p in ps}) > 1 and len({decl.get(p[0]) for p in ps}) == 1
        for q in at:
            got = [(body.status(p).get(q, set()), body.status(p, True).get(q, set())) for p in ps]
            # (… and a guard reads its variable through a reference of its own: the value counts, once it is there.)
            value = [i for i, p in enumerate(ps) if not body.locals[p[0]]["ety"].startswith("&")] if twin else []
            if value and len(value) < len(ps) and any(s[0] != "none" for i in value for s in got[i][1]): got = [got[i] for i in value]
            if twin: got = [g for g in got if any(s[0] not in ("none", "gone") for s in g[1])] or got
            for r, n in got: real |= r; never |= n
        inforce = loans_of(body, ps, quiet=False) & self.force(body, at)
        return real, never, inforce

    def state(self, c, body, x, line, at):
        """The claim at one point, from MIR."""
        ps, why = self.p.find(body, x, line)
        if not ps: return Answer(OPEN, why)
        if c.form == "early":
            # "t isn't in scope until its let ends on L9": where its statement stands.
            ends = {(n[2], k) for n in body.names if n[1][0] == ps[0][0] for lo, hi, k in body.lets if lo[0] <= n[2] <= hi[0] and (n[2], n[4]) >= tuple(lo)}
            if not ends: return Answer(OPEN, "no `let` of it in rustc's code")
            if any(d <= line < k == c.k["l"] for d, k in ends): return Answer(OK)
            d, k = min(ends, key=lambda e: abs(e[1] - c.k["l"]))
            return Answer(NO, f"its let stands on L{d} to L{k}", cause="place")
        real, never, lent = self.usable(body, ps, at)
        if not never: return Answer(OPEN, "no way leads here")
        mut = {l for l in lent if body.loans[l]["kind"] == "mut"}
        has = lambda s: s[0] == "init" and not s[1]
        word = {"none": "has no value yet", "moved": "moved out", "gone": "was dropped"}
        def off(ss):
            return "; ".join(sorted({word.get(s[0]) or "is partly moved out" for s in ss if not has(s)}))
        f = c.form
        # (What moved out is told of the ways a program takes, not of those only rustc follows.)
        if f in ("partly", "gone", "moved", "none") and real: never = real
        bare = all(has(s) for s in never)
        if f == "value":
            if not bare and not c.k.get("beside"):
                return Answer(NO, f"{x} {off(never)}" + (" on a path here" if any(has(s) for s in never) else ""), cause="paths" if any(has(s) for s in never) else "state")
            if c.k.get("t") and self.moves.typed(body, ps, c.k["t"], line) is False:
                return Answer(NO, f"{x} is a `{moves.kind_of(moves.part_type(body.locals[ps[0][0]]['ety'], ps[0][1]) or '')}`, not a {c.k['t']}", cause="type")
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
            if mut: return self.during(c, body, x, at, mut, line)
            # (Since 23.12. the page says the same of what has moved, or may have, all of it or this part: rustc refuses any use.)
            if not all(has(t) for t in (never | real)): return Answer(OK)
            for p in ps:
                whole = [t for q in at for t in body.status((p[0], ()), True).get(q, set())]
                if any(t[0] != "init" or any(overlap(m[0], p) for m in t[1]) for t in whole): return Answer(OK)
            return Answer(NO, f"no mutable borrow of {x} is in force: it can be used", cause="state")
        if f in ("readonly", "pinned"):
            # (`v.push(match o { … })`: until `push` runs, v can still be read.)
            if any(not self.reserved(body, l, at) for l in mut): return Answer(NO, f"{x} is borrowed mutably: it can't be read", cause="state")
            if not bare: return Answer(NO, f"{x} {off(never)}", cause="paths" if any(has(s) for s in never) else "state")
            if not lent and loans_of(body, ps, guard=True) & self.force(body, at): return Answer(OK)
            if not lent: return Answer(NO, f"no borrow of {x} is in force: it can be changed", cause="state")
            return self.during(c, body, x, at, lent, line)
        if f == "some":
            if bare: return Answer(NO, f"{x} has a value on every way", cause="paths")
            if any(has(s) for s in never):
                if any(has(s) for s in real) and any(not has(s) for s in real): return Answer(OK)
                return Answer(NO, f"on the ways a program can take {x} {off(real) or 'has its value'}", cause="paths")
            return Answer(NO, f"{x} {off(never)} on every way", cause="paths")
        if f in ("none", "early"):
            if all(s[0] == "none" or c.k.get("here") and s[0] in ("moved", "gone") for s in never): return Answer(OK)
            return Answer(NO, f"{x} " + ("has a value" if bare else off(s for s in never if s[0] != "none") or "has a value") + " on a path here", cause="paths")
        if f in ("gone", "gonewhole") and mut: return Answer(OK)      # (someone else holds it: no use of it passes)
        if f == "gonewhole": return Answer(NO, f"{x} has its value", cause="state") if bare else Answer(OK) if not any(has(s) for s in real) else Answer(NO, f"{x} still has its value on a path here", cause="paths")
        if f == "mayhave" and "certain" in c.k and not bare:
            ls = {q for s in never if s[0] == "moved" for m in s[1] for q in self.lines(body, m[1])}
            if not any(has(s) for s in never): return Answer(NO, f"{x} {off(never)} on every way: no \"may\"", cause="paths")
            if c.k["ls"] and ls and not set(c.k["ls"]) & ls: return Answer(NO, "the move is on another line", cause="place")
        if f == "mayhave": return Answer(NO, f"{x} has its value", cause="state") if bare else Answer(OK) if any(s[0] == "moved" or s[1] or has(s) for s in never) else Answer(NO, f"{x} {off(never)}", cause="paths")
        if f == "gone" and c.k.get("refused") and any(not has(t) for t in never): return Answer(OK)      # ("You can't use s after this": moved on one way is enough for rustc)
        if f in ("moved", "gone"):
            if all(s[0] in ("moved", "gone") for s in never) or f == "gone" and all(not has(s) for s in never):
                l = c.k.get("l")
                if l and l not in {q for s in never if s[0] == "moved" for m in s[1] for q in self.lines(body, m[1])}: return Answer(NO, f"the move is on another line", cause="place")
                return Answer(OK)
            if bare and self.outlived(body, ps, at): return Answer(OPEN, f"{x} has its value, but what it may borrow is gone: rustc would refuse a use (E0597)")
            if bare: return Answer(NO, f"{x} has its value", cause="state")
            if f == "moved" and not any(has(s) for s in never):
                part = "part" in {self.moves.left(body, p, s) for p in ps for q in at for s in body.fates(p).get(q, ())}
                return Answer(NO, f"only a part of {x} moved out", cause="part") if part else Answer(OPEN, f"{x} is partly moved out")
            return Answer(NO, f"{x} still has its value on a path here", cause="paths")
        if f == "partly":
            if all(s[0] == "init" and not s[1] for s in never): return Answer(NO, f"nothing of {x} moved out", cause="state")
            if any(s[0] != "init" for s in never): return Answer(NO, f"{x} {off(s for s in never if s[0] != 'init')} on a path here", cause="paths")
            some = c.k.get("some")
            if some and "certain" in c.k and all(s[1] for s in never) and len({frozenset(m[0] for m in s[1]) for s in never}) == 1: return Answer(NO, f"on every way here the same of {x} moved out: no \"may\"", cause="paths")
            if not some and any(not s[1] for s in never): return Answer(NO, f"on a path here nothing of {x} moved out", cause="paths")
            if c.k.get("parts"):
                for part in names(c.k["parts"]):
                    qs, why = self.p.find(body, part, line)
                    if not qs: return Answer(OPEN, why)
                    gone = [any(overlap(m[0], q) for m in s[1] for q in qs) for s in never]
                    if not any(gone): return Answer(NO, f"{part} didn't move out", cause="part")
                    if not some and not all(gone): return Answer(NO, f"on a path here {part} didn't move out", cause="paths")      # (which part it is, no use of the whole says)
            return Answer(OK)
        if f == "still":
            if bare or not any(s[0] != "init" for s in never) and not any(prefix(m[0], q) or prefix(q, m[0]) for s in never for m in s[1] for q in ps):
                return Answer(NO, f"{x} is borrowed mutably", cause="state") if mut else Answer(OK)
            return Answer(NO, f"{x} {off(never)}", cause="paths" if any(has(s) for s in never) else "state")
        if f == "reserved":
            # "Until the call starts, you can still read v": every mutable borrow here only waits for its call.
            if not bare: return Answer(NO, f"{x} {off(never)}", cause="paths" if any(has(s) for s in never) else "state")
            if any(not self.reserved(body, l, at) for l in mut): return Answer(NO, f"{x} is borrowed mutably, and the call has it already", cause="state")
            return Answer(OK) if mut else Answer(NO, f"no mutable borrow of {x} is in force", cause="state")
        if f == "notmut":
            simple = [p for p in ps if not p[1]]
            if len(simple) == len(ps): return Answer(NO, f"{x} is declared mut", cause="state") if any(body.locals[p[0]]["mut"] for p in ps) else Answer(OK)
            return Answer(OPEN, "a part of a value: only asked")
        if f == "dead":
            return Answer(OK) if real and not all(has(s) for s in never) and all(has(s) for s in real) else Answer(OPEN, "not read")
        return Answer(OPEN, "form not read")

    def during(self, c, body, x, at, loans, line):
        """"Until L9, you can’t change s", "While r is used, …": where rustc's own table
        ends these borrows, on every way from here, and who keeps them."""
        how, l, by = c.k.get("during"), c.k.get("dl"), c.k.get("dby")
        if not (how == "Line" and l or how == "Used" and by): return Answer(OK)
        force = body.loans_before()
        seen, todo, ends = set(), [q for q in at if loans & force.get(q, frozenset())], set()
        while todo:
            q = todo.pop()
            if q in seen: continue
            seen.add(q)
            b, i = q
            on = [(b, i + 1)] if i < len(body.steps(b)) else [(m, 0) for m in body.edges(b)]
            for n in on:
                if loans & force.get(n, frozenset()): todo.append(n)
                elif i < len(body.steps(b)): ends.add(q)
        if how == "Used":
            tests = [self.p.find(body, h, line)[0] for h in names(by)]
            # (`match v.get(2) { Some(third) => …`: third keeps it once the arm is there.)
            keep = {k for q in seen for i in loans if i in force.get(q, ()) for k in until.keepers(body, i, q)}
            if not all(tests) or not keep or any(v in {p[0] for p in ps} for ps in tests for _, v in keep): return Answer(OK)
            if not any(n for n, _ in keep): return Answer(OPEN, "a hidden value keeps the borrow")
            return Answer(NO, f"{until.told(keep)} keeps the borrow of {x}, not {by}", cause="holder")
        if not ends: return Answer(OK)
        # (`h = if c {`: h's old value goes where the statement begins for rustc, where it ends for a reader.)
        for q in list(ends):
            t = body.steps(q[0])[q[1]]["s"]
            if any(lo[0] <= t[0] <= hi[0] and k == l for lo, hi, k in body.lets): return Answer(OK)
        rows = {r for q in ends for r in [*self.lines(body, q), body.steps(q[0])[q[1]]["s"][2]]}
        # (On a way that leaves by `break`, on its row: only for this answer, not for the reason.)
        if l in rows or any(l == n for q in ends for n, _ in self.p.exits(body).get(q, ())): return Answer(OK)
        return Answer(NO, f"this borrow of {x} ends on L{', L'.join(map(str, sorted(rows)))}, not on L{l}", cause="until")

    def apart(self, body, at, loans):
        states = self.states(body, at)
        return bool(states) and any(not any(l in loans for _, l in s) for s in states)

    def lines(self, body, at):
        st = body.steps(at[0])[at[1]]
        r = body.row(st)
        return range(r[0], r[1] + 1) if r else range(st["s"][0], st["s"][2] + 1)

    def outlived(self, body, ps, at):
        """By their types these may hold a borrow of a variable whose scope has ended on a way here."""
        own = {r for p in ps for r in body.locals[p[0]]["regions"]}
        for l in body.loans:
            root = l["of"][0]
            if "*" in l["of"][1] or root in {p[0] for p in ps} or body.flows(l["region"]).isdisjoint(own): continue
            seen, todo = set(), [(b, i + 1) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "dead" and st["l"] == root]
            while todo:
                b, i = todo.pop()
                if (b, i) in at: return True
                if (b, i) in seen: continue
                seen.add((b, i))
                steps = body.steps(b)
                if i >= len(steps): todo += [(n, 0) for n in body.edges(b)]
                elif not (steps[i]["k"] == "live" and steps[i].get("l") == root): todo.append((b, i + 1) if i + 1 < len(steps) else (b, i + 1))
        return False

    # -- asking ------------------------------------------------------------
    USES = {"value": [("read", True)], "change": [("read", True), ("write", True)], "onlyread": [("read", True), ("write", False)], "limit": [("read", False)],
            "readonly": [("read", True), ("write", False)], "pinned": [("read", True), ("move", False)], "some": [("read", False)], "none": [("read", False)],
            "moved": [("read", False)], "gone": [("read", False)], "partly": [("read", False)], "gonewhole": [("read", False)], "mayhave": [("read", False)], "still": [("read", True)], "reserved": [("read", True)], "notmut": [("write", False)], "dead": [("read", False)]}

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

    def spelled(self, body, x, line):
        """x as a use behind this line can write it, or None."""
        q = self.questions(Claim("state", "gone", "", (), x=x), body, x, line)
        return q[0][0][2][9:-1] if q else None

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
                if r and r[0] <= line <= r[1] and body.sees((b, i)) and any(l in ls and any(f(body.shown(h), h) for _, f in tests) for s in states.get((b, i), ()) for h, l in s): return True
        return False

    # -- under a condition --------------------------------------------------
    def under(self, c, body, line, tell, heads=None):
        """tell(bare claim, view): true on every way with the condition, and not
        on every way without it."""
        heads = heads or c.heads
        if len(heads) > 1: return Answer(OPEN, "two conditions in one sentence")
        if re.fullmatch(r"On (some of the paths here|this path|one of them)", heads[0], re.I):
            # (Which ways isn't said: true if one of them does it. "No" only if none does.)
            a = tell(c.bare(), body)
            if a.v == NO and a.cause == "paths": return Answer(OK, "", a.way)
            if a.v == NO and (c.form == "never" or a.cause not in ("act", "type", "how", "dest")): return Answer(OPEN, f"which way is meant isn't said: {a.why}")
            return a
        found = fork.ways(self.p, body, heads[0], line)
        # (Which way that is, the line itself shows; read from the rows it is only likely: no "no" from what isn't seen on it.)
        past = heads[0].startswith("On the path that skips")
        if (not found or found[0].loop) and past and "rows" in c.k and c.form in loans.FORMS:
            # (Past the rest of a loop's body, behind a `break`: no arm of its own, but the way from the line's first row to its last.
            # Past a whole loop: also after a pass, not only without one.)
            a, b = c.k["rows"]
            a = tell(c.bare(lane=(a, b, set(range(a, b)))), body)
            if a.v == OK: return a
        if not found: return Answer(OPEN, f"the source has no such test: {heads[0]}")
        best = None
        def ask(view, **k):
            """The answer, and the steps of the program it rests on."""
            self.moves.hit = set()
            a = tell(c.bare(**k), view)
            return a, {(view.orig[b], i) for b, i in self.moves.hit}
        for w in found:
            u = fork.unfold(self.p, body, w)
            a, mine = ask(fork.view(u, w.with_))
            if a.v != OK and w.count and w.with_ in ({"L"}, {"F"}) and self.leaves(c, w, line):
                # ("On a later pass", told of the way that leaves the loop: after at least one pass.)
                for side in (("S", "RS")[w.count != "loop":] if w.with_ == {"L"} else ("Z", "R")[w.count == "loop":][:1]):
                    b, theirs = ask(fork.view(u, side))
                    if b.v == OK: a, mine = b, theirs; break
            if a.v == NO and self.p.src.rows[line:] and re.match(r"\s*}", self.p.src.rows[line]):
                # (`break 'a &h; } &k };`: this way passes by the last row of the block; what holds there holds here.)
                by = sorted({q for p, r, _, q, s, *_ in self.p.pairs(u) if r and r[1] < line < s[0] and u.tags[p] in w.with_ and u.tags[q] in w.with_}) if not any(u.tags[p] in w.with_ for p in self.p.all_points(u, line)[0]) else []
                if by and ask(fork.view(u, w.with_), way=by)[0].v == OK: a = Answer(OPEN, f"true of the way that passes by L{line}")
            if a.v == OK and w.without:
                b, theirs = ask(fork.view(u, w.without), strict="1")
                # (`if c { f(a) } else { f(b) }`: the other side's call is another call.)
                # ("True without it too" is only said if the very same step, on ways with and without it, shows it.)
                here = lambda side: {(u.orig[p[0]], p[1]) for p in (until.entering(self.p, fork.view(u, side), line) if c.form == "ends" else self.p.points(fork.view(u, side), line)[0])}
                a.both = b.v == OK and b.why != until.JUMP and bool(mine & theirs if mine or theirs else here(w.with_) & here(w.without)) and not self.own_ends(c, u, w, line) and not w.count
                if c.kind in ("move", "drop") and not mine & theirs: a.both = False
                if a.both and not c.paired and not getattr(c, "told", False) and not self.goes_on(c, w, line) and c.form not in ("back", "late", "ends"): a.also = True      # (see `only`)
            elif a.v == NO:
                b = w.without and tell(c.bare(), fork.view(u, w.without))
                a = Answer(NO, a.why + ("; it is true the other way round" if b and b.v == OK else ""), a.way, "condition" if b and b.v == OK else a.cause)
            elif a.why.startswith("no way passes here") and any(u.tags[p] not in (None, "T", "-") for p in self.p.all_points(u, line)[0]):
                a = Answer(OPEN if past else NO, "no way with this condition comes here", cause="condition")
                if not past and c.kind == "state" and "x" in c.k:
                    # (A lane, or the row where two ways have met: rustc says whether the place can be used here.)
                    b = self.by_asking(c, body, c.k["x"], line)
                    # (Refused, but for a borrow and not for a move: "moved out" is no reason here.)
                    codes = {e for q, _ in self.questions(c, body, c.k["x"], line) for e in self.asked(q) or ()}
                    if b and b.v == OK and c.form in ("moved", "mayhave", "partly") and codes and not codes & {"E0381", "E0382"}: b = Answer(NO, f"rustc refuses {c.k['x']} here for another reason ({', '.join(sorted(codes))})")
                    if not b or b.v == OK: a.v = OPEN
                    else: a.why += f"; {b.why}"; a.way = "both"
                if c.said == "GivenBack": a.v = OPEN      # ("it has a value again only when c is true", told on the way without it)
                if c.form == "scope" and w.loop and any(self.p.src.clean.count("\n", 0, z - 1) + 1 == line for _, z in w.yes): return tell(c.bare(), body)      # (every pass goes on before)
            else:
                d = a.v == OPEN and loans.decide(self, (Answer, OK, NO, OPEN), loans_of, c.bare(), fork.view(u, w.with_), [line], "rows" in c.k)
                if d and d.v == OK: a = d      # (rustc's loans, on the ways with this condition)
                elif w.without and not c.paired and not past and not a.why.startswith(("several ways lead", "no program passes")) and c.form not in ("back", "rest") and tell(c.bare(strict="1"), fork.view(u, w.without)).v == OK:
                    # (Not to be seen with the condition, but true without it.)
                    a = Answer(NO, f"it is true the other way round; with the condition: {a.why}", cause="condition")
            if a.v == OK and not getattr(a, "also", False): return a
            # (Two tests on one line: the one the sentence fits is meant.)
            if best is None or best.v == OPEN and a.v == NO or best.v != OK and a.v == OK: best = a
        return best

    def leaves(self, c, w, line):
        """The head of this loop, its last row, or a line beside its whole body."""
        row = lambda o: self.p.src.clean.count("\n", 0, o) + 1
        head, end, lane = row(w.test[0]), row(w.yes[0][1] - 1), c.k.get("lane")
        return line in (head, end) or bool(lane) and lane[0] <= row(w.yes[0][0]) and lane[1] >= end

    def own_ends(self, c, u, w, line):
        """`if c { see(r); return; } see(r);` on one row: with and without the
        condition another step is the last one that reads r."""
        if c.form != "ends" or not c.k.get("h") or not in_row(self.p.src, w, line): return False
        ps = self.p.find(u, c.k["h"], line)[0]
        if not ps: return False
        def reads(view):
            b = fork.view(u, view)
            return {(u.orig[at[0]], at[1]) for at in until.on_line(b, line) if b.sees(at) and at[1] < len(b.steps(at[0])) and any(overlap(q, p) for q in until.places(b.steps(at[0])[at[1]]) for p in ps)}
        mine, theirs = reads(w.with_), reads(w.without)
        return bool(mine - theirs and theirs - mine)

    def goes_on(self, c, w, line):
        """`let Some(mut x) = v.first() else { … };`: here for the way out, and
        where the statement ends for the way on: both ways are told."""
        row = lambda o: self.p.src.clean.count("\n", 0, o) + 1
        return c.form == "ends" and not w.yes and len(w.no) == 1 and any(line < l <= row(w.no[0][1]) for l in getattr(c, "later", ()))

    def both(self, c, body, line, a):
        """"Either way, x …": also on each side of the condition named before."""
        if c.form in ("oldmaybe", "leftmaybe", "stillmaybe", "mayhave", "maybe") or c.form in ("lend", "newvalue") and " may " in c.sentence or c.form == "ends" and getattr(c, "may", False): return a      # ("If it still had …": left open by the words themselves)
        # (Two tests the words fit: the one that bears the sentence out is meant.)
        no = None
        for w in fork.ways(self.p, body, c.either, line):
            b = self.on_both(c, body, line, w)
            if b is None: return a
            no = no or b
        return no or a

    def on_both(self, c, body, line, w):
        """The answer that speaks against one of this test's two sides, or None."""
        u = fork.unfold(self.p, body, w)
        for side, word in ((w.with_, "with"), (w.without, "without")):
            b = side and self.event(c.bare(), fork.view(u, side), line)
            if b and b.v == NO and c.form == "now" and len(names(c.k.get("of"))) > 1:
                # ("Either way, a points to s1 or s2": on each side to one of them.)
                each = [self.event(c.bare(of=x), fork.view(u, side), line) for x in names(c.k["of"])]
                b = next((e for e in each if e.v == OK), None) or next((e for e in each if e.v == OPEN), None) or b
            if b and b.v == NO and c.form == "ended" and b.cause == "until": continue      # (over already on this side: "not borrowed any more" is true there)
            if b and (b.v == NO or "no way passes" in b.why): return Answer(NO, f"not {word} the condition: {b.why}", cause="condition")

    @staticmethod
    def only(parts):
        """The claims of one sentence: if each holds without the condition too, a
        note says so. (No contradiction: the sentence is true, and whether its
        condition adds something for a reader isn't rustc's to say.)"""
        if parts and all(a.v == OK and getattr(a, "also", False) for a in parts):
            parts[0].cause, parts[0].why = "only", "holds without this condition too"

    # -- a borrow told as an event ----------------------------------------
    def ends(self, c, body, line):
        a = until.ends(self, (Answer, OK, NO, OPEN), loans_of, behind_shared, c, body, line)
        if a.v == NO and a.cause == "kept" and body.view is None and any(l == line for l, _ in self.p.src.leaps().values()):
            # (`Some(x) if c => break,`: told of the way that leaves on this row.)
            return Answer(OPEN, f"a way leaves on L{line}, and the text doesn't say which way it means: {a.why}")
        if a.v == NO and a.cause in ("kept", "until") and not self.p.src.closure_at(line):
            # rustc itself: `&mut x` behind the line, and what it says is used later.
            x = names(c.k["x"])[0]
            c2 = type(c)("state", "readonly" if c.k["how"] == "immutably" else "limit", c.sentence, (), x=x)
            qs = [q for q, want in self.questions(c2, body, x, line) if not want]
            got = qs and self.who(line, qs[0][2])
            if got and a.cause == "kept" and "used again" not in a.why:
                if got[0] == "accepted": return Answer(OPEN, f"the two ways disagree: rustc accepts `{qs[0][2]}` behind L{line} ({a.why})", "both")
                a.why += f"; rustc: borrow later used by `{got[1]}`"; a.way = "both"
        return a

    def event(self, c, body, line):
        a = self.event_(c, body, line)
        # ("may": the same step, but only on some of the ways here.)
        if c.may and a.v == NO and (a.cause == "paths" or re.search(r"on a path|without the condition|still in force|still borrowed|not on every|goes on behind", a.why)): return Answer(OK)
        return a

    def event_(self, c, body, line):
        A = (Answer, OK, NO, OPEN)
        if c.line: return self.at_gap(c, body, c.line)      # ("From L7 on: …")
        if c.kind == "path": return paths.tell(self, A, c, body, line)
        if c.kind == "closure": return closures.tell(self, A, c, body, line)
        # ("The borrow ended on L5": judged there.)
        if c.form == "ends": return self.ends(c, body, c.k.get("l") or line)
        if c.form in ("borrowed", "maybe", "also", "points", "borrows", "oneof", "closure"): return self.at_gap(c, body, line)
        if c.kind in ("move", "drop", "reason"): return self.moves.tell(c, body, line)
        if c.kind == "state":
            a = self.after(c, body, line)
            # (Where the arms meet that give the caller `&mut p.l` or `&mut p.r`: each borrow is in force there, whatever way brought it.)
            if a.v == NO and c.form == "limit" and a.why.startswith("no mutable borrow") and self.borrowed(body, names(c.k["x"]), "mutably", None, line, self.p.points(body, line)[0]).v == OK: return Answer(OK)
            if a.v == NO and c.form == "mayhave" and body.view is None:
                # (`match n { 0 => loop { break d; }, _ => e }`: an arm whose way leaves past the closing row.)
                for x in fork.tests(self.p.src):
                    if x.kind == "match" and self.p.src.clean.count("\n", 0, x.end - 1) + 1 == line: a = self.passing(c, body, line, x.body) or a
            if a.v == NO or a.why.startswith("no way passes here"):
                for ways in self.p.closing(body, line):
                    if self.state(c, body, c.k["x"], line, ways).v == OK: return Answer(OK)
            return a
        if c.form in ("ended", "stretches", "keeps"): return getattr(until, c.form)(self, A, loans_of, behind_shared, c, body, line)
        if c.form in ("going", "back", "cankeep"): return getattr(self, c.form)(c, body, line)
        if any(b is not body and b.name in self.p.nested and n[0] == c.k.get("h") and n[2] == line for b in self.p.bodies_at(line) for n in b.names):
            return Answer(OPEN, f"{c.k['h']} is a variable of the closure on this line")
        a = self.event_at(c, body, line, self.p.points(body, line)[0])
        n = line
        if a.v != OK and c.k.get("end"):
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

    def after(self, c, body, line):
        """"You can’t use s after this": behind the step that takes it."""
        at, split = self.p.points(body, line)
        if not at: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
        ps = self.p.find(body, c.k["x"], line)[0] or []
        takes = [((b, i), st) for (b, i), st in moves.steps(body, line) for m, p in moves.operands(st) if m == "move" and any(overlap(p, q) for q in ps)]
        if c.said == "CantUseAfter" and takes and not split:
            # (`1 => break 'a x,`: told of the way that leaves here; the ways behind this row are others.)
            on = until.after(body, [(b, i + 1) for (b, i), _ in takes], False)
            if not on & set(at) and self.state(c, body, c.k["x"], line, [(b, i + 1) for (b, i), _ in takes]).v == OK: return Answer(OK)
        a = self.state(c, body, c.k["x"], line, at)
        # (`let g = move || {`: the statement that takes it goes on below.)
        split = split or bool(takes) and all(st["s"][0] <= line < st["s"][2] for _, st in takes)
        if a.v != OK and (split or line in body.loose or body.view is not None or c.form != "gone" or a.cause == "paths"):
            # On its way: right behind the step on this line that moves it.
            behind = [(b, i + 1) for (b, i), _ in takes]
            if behind:
                b = self.state(c, body, c.k["x"], line, behind)
                if b.v == OK and (split or line in body.loose or body.view is not None and a.cause != "paths"): return b
                if b.v == OK: a = Answer(NO, a.why, a.way, "paths") if a.v == NO else a
        if body.view is None and a.v != OPEN and not split and line not in body.loose and not (a.v == NO and a.cause == "part"):
            q = self.by_asking(c, body, c.k["x"], line)
            if q and q.v == a.v: a.way = "both"; a.why = q.why or a.why
            elif q: return Answer(OPEN, f"the two ways disagree: asked {q.v} ({q.why}), read {a.v} ({a.why})", "both")
        elif a.v == NO and (split or line in body.loose): return Answer(OPEN, f"no step of its own on this row: {a.why}")
        return a

    def going(self, c, body, line):
        """"This line borrows s mutably for the value that goes into t"."""
        found = False
        for x in names(c.k["x"]):
            ps, why = self.p.find(body, x, line)
            if not ps: return Answer(OPEN, why)
            here = {l for l in loans_of(body, ps) if any(body.sees(q) and self.spans(body, q, line) for q in body.spots[l])}
            if not here: return Answer(OPEN, "a borrow behind a shared reference: rustc keeps no loan for it") if behind_shared(body, ps) else Answer(NO, f"rustc makes no borrow of {x} on L{line}", cause="state")
            right = here & loans_of(body, ps, c.k["how"])
            if not right: return Answer(NO, f"{x} isn't borrowed {c.k['how']} on L{line}", cause="how")
            tests = self.named(body, c.k["by"], line)
            if tests is None or body.holders() is None or body.too_many: return Answer(OPEN, f"{c.k['by']} not found")
            if any(l in right and any(f(body.shown(h), h) for _, f in tests) for ss in body.holders().values() for s in ss for h, l in s): found = True
        return Answer(OK) if found else Answer(OPEN, f"no borrow is traced into {c.k['by']}")

    def cankeep(self, c, body, line):
        """"The for loop borrows v immutably. x can keep it longer": by the types, the
        loop's borrow may flow into x."""
        ps, why = self.p.find(body, names(c.k.get("x") or c.k["mark"][0])[0], line)
        if not ps: return Answer(OPEN, why)
        here = {l for l in loans_of(body, ps) if any(self.spans(body, q, line) for q in body.spots[l])}
        if not here: return Answer(OPEN, "rustc keeps no loan for this borrow")
        for h in names(c.k["h"]):
            hs = {q[0] for n, q, *_ in body.names if n == re.sub("[₀-₉]+| from L.*", "", h)} | {p[0] for p in self.p.find(body, h, line)[0]}
            if not hs: return Answer(OPEN, f"{h} is no variable here")
            if not any(not body.flows(body.loans[l]["region"]).isdisjoint(body.locals[v]["regions"]) for l in here for v in hs): return Answer(NO, f"by its type {h} gets nothing of this borrow", cause="holder")
        return Answer(OK)

    def back(self, c, body, line):
        """"The caller gets back a reference into s": it leaves in the result."""
        out = [(b, len(bl["st"])) for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "return" and body.sees((b, len(bl["st"])))]
        if not out: return Answer(OPEN, "no way returns here")
        ref = c.k.get("ref")
        t = moves.kind_of(body.locals[0]["ety"])
        if ref and not t.startswith("&") and "<" not in t and "impl" not in t and "(" not in t: return Answer(NO, f"the result is a `{t}`", cause="type")
        if ref == "immutable" and t.startswith("&mut ") or ref == "mutable" and re.match(r"&(?!mut )", t): return Answer(NO, f"the result is a `{t}`", cause="type")
        result = body.locals[0]["regions"]
        for x in names(c.k["x"]):
            ps, why = self.p.find(body, x, line)
            if not ps: return Answer(OPEN, why)
            flows = lambda r: not body.flows(r).isdisjoint(result)
            if any(flows(r) for p in ps for r in body.locals[p[0]]["regions"]): continue
            if any(flows(body.loans[l]["region"]) for l in loans_of(body, ps)): continue
            # `out.push(x)`, `h.r = Some(x)`: it leaves in what another parameter points to.
            mine = {p[0] for p in ps}
            others = {r for i in range(1, body.args + 1) if i not in mine and (body.locals[i]["ety"].startswith("&mut ") or "<" in body.locals[i]["ety"]) for r in body.locals[i]["regions"]}
            if not ref and c.said == "GoesOnInCaller" and any(not body.flows(r).isdisjoint(others) for r in {r for p in ps for r in body.locals[p[0]]["regions"]} | {body.loans[l]["region"] for l in loans_of(body, ps)}): continue
            return Answer(NO, f"by the types, nothing of {x} is in the result", cause="holder") if result or "impl" not in t else Answer(OPEN, "what the result holds isn't written in its type")
        return Answer(OK)

    def event_at(self, c, body, line, points):
        k = c.k
        f = c.form
        if f == "lend":
            xs, how = names(k["x"]), k["how"]
            by = k.get("keep") or (k["h"] if isinstance(k["h"], Name) else None)
            for x in xs:
                ps, why = self.p.find(body, x, line)
                if not ps: return Answer(OPEN, why)
                here = {l for l in loans_of(body, ps) if any(body.sees(q) and (line in self.lines(body, q) or self.spans(body, q, line)) for q in body.spots[l])}
                if not here and k.get("here") and re.match("what .* points? to$", x):
                    # (`word.len()` with word: &&str: "what word points to" is one step short of the str. Over
                    # when the call returns, nobody can go wrong by it: the page's own place counts.)
                    deep = self.p.find_by_place(body, x)
                    here = {l for l in loans_of(body, deep) if any(body.sees(q) and self.spans(body, q, line) for q in body.spots[l])}
                    if here: ps = deep
                    elif deep and self.given(body, deep, k["h"], line): continue
                elif not here and not by and not k.get("end") and re.match("what .* points? to$", x):
                    # (The same without the words: `println!("{}", **c)` is over with its line.)
                    deep = self.p.find_by_place(body, x)
                    here = {l for l in loans_of(body, deep) if any(body.sees(q) and self.spans(body, q, line) for q in body.spots[l]) and not any(l in body.loans_before().get(q, ()) for q in self.p.all_points(body, line)[0])}
                    if here: ps = deep
                    elif deep and k["h"] != "this line" and self.given(body, deep, k["h"], line, True): continue
                if not here and k.get("strict") and loans_of(body, ps, how): return Answer(NO, f"no borrow of {x} is made here", cause="state")
                if not here and by and self.held_on(body, x, by, line, how): continue       # (taken over from an earlier line)
                if not here:
                    # (`take(loop { break r; })`: borrowed where the argument stands, lent where the call ends.)
                    name = k["h"].split("::")[-1]
                    called = ("index", "index_mut") if name == "Indexing" else (name,)
                    calls = [bl["t"] for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "call" and re.sub(r"::<.*?>", "", bl["t"]["f"]).split("::")[-1] in called and bl["t"]["s"][0] < line == bl["t"]["s"][2]]
                    here = {l for l in loans_of(body, ps, how) if calls and (name == "Indexing" or self.gets(body, name, line, {l})) and all(any(t["s"][0] <= body.steps(q[0])[q[1]]["s"][0] <= line for t in calls) for q in body.spots[l])}
                    # (`&v⏎[0]`: rustc's step for the index stands at the brackets, the borrow of v above them.)
                    if not here and name == "Indexing":
                        got = {o[1][0] for bl in body.blocks for t in [bl["t"]] if t["k"] == "call" and re.search(r"(Index::index|IndexMut::index_mut)$", t["f"]) and t["s"][0] == line for o in t["ops"][:1] if o[0] != "const"}
                        here = {l for l in loans_of(body, ps, how) if body.loans[l]["to"][0] in got}
                if not here:
                    # (`Some(x) if {⏎ x.is_empty() } => …`: told where the arm begins.)
                    row = lambda o: self.p.src.clean.count("\n", 0, o) + 1
                    ends = [row(a[2][1] - 1) for t in fork.tests(self.p.src) for a in t.arms or () if a[2] and row(a[0]) == line < row(a[2][1] - 1)]
                    here = {l for l in loans_of(body, ps, how) for n in range(line + 1, max(ends, default=line) + 1) if self.gets(body, name, n, {l}) and any(body.sees(q) and self.spans(body, q, n) for q in body.spots[l])}
                if not here and by and loans_of(body, ps, how) & self.force(body, points):
                    a = self.borrowed(body, [x], how, by, line, points)      # (made on an earlier line, taken over here)
                    if a.v == NO: return a
                    continue
                if not here:
                    seen = self.reborrow(body, ps, k["h"], line)
                    if seen and how not in seen: return Answer(NO, f"{x} isn't borrowed {how} on L{line}", cause="state")
                    if seen and not k.get("end") and not k.get("keep"): continue
                    if seen: return Answer(OPEN, "a borrow behind a shared reference: rustc keeps no loan for it")
                if not here and self.given(body, ps, k["h"], line):
                    if not k.get("end") and not k.get("keep"): continue
                    return Answer(OPEN, "a reference is copied into the call: rustc makes no borrow of its own")
                raw = lambda p: "*" in p[1] and (moves.part_type(body.locals[p[0]]["ety"], p[1][:p[1].index("*")]) or "*").startswith("*")
                if not here and any(raw(p) for p in ps) and not loans_of(body, ps): return Answer(OPEN, "behind a raw pointer: rustc keeps no loan for it")
                # (`&self.labels[i]`, labels a slice behind `&`: rustc keeps no loan, but the step is there.)
                if not here and re.match(r"(an|the last|the first) element of", x) and any(st["k"] == "assign" and st["v"]["r"] == "ref" and st["v"]["kind"] == ("shared" if how == "immutably" else "mut") and st["v"]["p"][0] in {p[0] for p in ps} and any(e.startswith("[") for e in st["v"]["p"][1]) for _, st in moves.steps(body, line)): continue
                if not here: return Answer(NO, f"rustc makes no borrow of {x} on L{line}", cause="state")
                right = here & loans_of(body, ps, how)
                if not right: return Answer(NO, f"{x} isn't borrowed {how} on L{line}", cause="state")
                if self.uncalled(body, k["h"], line): return Answer(NO, f"{k['h']} isn't called on L{line}", cause="holder")
                if not any(body.locals[p[0]]["ref"] for p in ps) and not self.gets(body, k["h"], line, right): return Answer(NO, f"{k['h']} doesn't get this borrow of {x}: another step of L{line} makes it", cause="holder")
                # (`let a = &x; let b = &x;`: of two borrows on one line, the one this variable gets.)
                field = lambda p: {r for b in body.real for st in body.steps(b) if st["k"] == "assign" and st["v"]["r"] == "agg" and st["s"][0] <= line <= st["s"][2] and (st["to"][0], tuple(st["to"][1])) == (p[0], p[1][:-1])
                                   for f, o in zip(st["v"]["fields"], st["v"]["ops"]) if o[0] != "const" and p[1] and f == p[1][-1] for r in body.locals[o[1][0]]["regions"]}
                own = {r for p in (self.p.find(body, by, line)[0] or [] if by and not by.startswith("the ") else []) for r in field(p) or body.locals[p[0]]["regions"]}
                mine = {l for l in right if own and not body.flows(body.loans[l]["region"]).isdisjoint(own)}
                # ("r borrows s": rustc's types let nothing of it into r.)
                if isinstance(k["h"], Name) and re.fullmatch(r"\w+", k["h"]) and by == k["h"] and not mine and not k.get("keep") and self.p.find(body, by, line)[0] and not self.p.find(body, by, line)[0][0][1]: return Answer(NO, f"{by} gets no borrow of {x} by its type", cause="holder")
                right = mine or right
                if k.get("here") and not k.get("returns"):
                    a = self.kept_by_result(body, x, k["h"], line, right)
                    if a: return a
                if k.get("here"):
                    if points and right <= self.force(body, points):
                        return Answer(NO, f"the borrow of {x} goes on behind L{line}", cause="stretch")
                    # ("until it returns": nothing of it is left behind the call, in what the call gives back.)
                    if k.get("returns") and not k["h"].endswith("!"):
                        name = k["h"].split("::")[-1].lower()
                        a = self.indexed(body, x, k["h"], line, right) if name in ("indexing", "slicing") else None
                        if a: return a
                        for b, bl in enumerate(body.blocks):
                            t = bl["t"]
                            if b not in body.real or t["k"] != "call" or not t["s"][0] <= line <= t["s"][2] or re.sub(r"::<.*?>", "", t["f"]).split("::")[-1].lower() != name: continue
                            to = t.get("dest") or t.get("to")
                            if not to or re.search(r"Index(Mut)?::index", t["f"]): continue      # (`v[index(&v)]`: a function of that name is meant)
                            # (Only what flows into what this call gives back, not another borrow that goes on.)
                            mine = {l for l in right if not body.flows(body.loans[l]["region"]).isdisjoint(body.locals[to[0]]["regions"])}
                            for s in t["next"]:
                                if mine & body.loans_before().get((s, 0), frozenset()): return Answer(NO, f"what {k['h']} gives back keeps the borrow of {x}", cause="stretch")
                    continue
                if k.get("keep") == "the for loop" and not k.get("longer"):
                    a = self.past_loop(body, x, line, right)
                    if a: return a
                if not k.get("end") and not k.get("keep"): continue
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
                        # (`let f = first(&rows); rows.push(&row);`: rustc asks for as long a borrow as f's, whichever way it went.)
                        elif at and all(any(f(n, (h, ())) for l in right if l in body.loans_before().get(q, ()) for n, h in until.keepers(body, l, q) for _, f in tests) for q in at): ok = True
                        elif by == "the for loop" and all(n and any(d[0] == n.split(".")[0] and d[2] == line for d in body.names) for n, _ in hs): return Answer(OPEN, "the loop is never asked for its next element: only what it gave keeps the borrow")
                        elif all(n is None for n, _ in hs) and self.on_its_way(body, by, line): return Answer(OPEN, f"held by a value that {by} gets at the end of this statement")
                        elif all(n is None for n, _ in hs) and any(l in right and any(f(body.shown(h), h) for _, f in tests) for ss in body.holders().values() for s2 in ss for h, l in s2): return Answer(OPEN, f"{by} gets this borrow only later")
                        else: return Answer(NO, f"on a path behind L{line} {x}'s borrow is held by {', '.join(sorted({n or 'a hidden value' for n, _ in hs}))}, not by {by}", cause="holder")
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
            elif f == "from" and any(body.sees(q) and self.spans(body, q, line) for x in names(k["x"]) for l in loans_of(body, self.p.find(body, x, line)[0], k["how"]) for q in body.spots[l]): got.append(Answer(OK))
            elif f == "from": got.append(self.borrowed(body, names(k["x"]), k["how"], None, line, at))
            else: got.append(self.targets(body, k["h"], names(k["of"]), None, line, at, f == "it" and isinstance(k["of"], Names) and not k["of"].one, bool(k.get("may"))))
        no = [a for a in got if a.v == NO]
        return no[0] if no else next((a for a in got if a.v == OPEN), got[0])

    def given(self, body, ps, f, line, over=False):
        """`field.parse()` with field: &&str: the call gets a copy of the reference that
        leads to the place, no new one. `over`: and nothing it gives back can keep it."""
        for b, bl in enumerate(body.blocks):
            t = bl["t"]
            if b not in body.real or t["k"] != "call" or not t["s"][0] <= line <= t["s"][2] or moves.tail(t["f"]) != moves.tail(f): continue
            for o in t["ops"]:
                if o[0] == "const": continue
                q, _ = body.source_of(tup(o[1]))
                if over and any(not body.flows(r).isdisjoint(body.locals[t["to"][0]]["regions"]) for r in body.locals[o[1][0]]["regions"]): continue
                if any(p[1][-1:] == ("*",) and index_free(q) == index_free((p[0], p[1][:-1])) for p in ps): return True
        return False

    def indexed(self, body, x, f, line, right):
        """"Indexing borrows a until it returns": `a[i].len()` and `a[i][j]` go on with
        the reference it gives back. (A number copied out of it at once ends it there.)"""
        force = body.loans_before()
        for b, bl in enumerate(body.blocks):
            t = bl["t"]
            if b not in body.real or t["k"] != "call" or not re.search(r"(Index::index|IndexMut::index_mut)$", t["f"]) or not t["s"][0] <= line <= t["s"][2] or not body.locals[t["to"][0]]["regions"]: continue
            mine = right & force.get((b, len(bl["st"])), frozenset())
            seen, todo = set(), [(n, 0) for n in t["next"] if mine & force.get((n, 0), frozenset())]
            while todo:
                q = todo.pop()
                if q in seen or not mine & force.get(q, frozenset()): continue
                seen.add(q)
                if q[1] >= len(body.steps(q[0])): todo += [(n, 0) for n in body.edges(q[0])]; continue
                st = body.steps(q[0])[q[1]]
                if st["k"] == "call": return Answer(NO, f"what {f.lower()} gives back keeps the borrow of {x} until {moves.tail(st['f'])} on L{st['fs'][0]} has it", cause="stretch")
                todo.append((q[0], q[1] + 1))
        return None

    def kept_by_result(self, body, x, f, line, right):
        """"… and its result keeps this borrow until len returns": it is still in force behind the call."""
        name, force, seen = moves.tail(f).lower(), body.loans_before(), False
        for b, bl in enumerate(body.blocks):
            t = bl["t"]
            if b not in body.real or t["k"] != "call" or not t["s"][0] <= line <= t["s"][2]: continue
            if moves.tail(t["f"]).lower() != name and not (name in ("indexing", "slicing") and re.search(r"Index(Mut)?::index", t["f"])): continue
            mine = right & force.get((b, len(bl["st"])), frozenset())
            if any(mine & force.get((n, 0), frozenset()) for n in t["next"]): return None
            seen = seen or bool(mine)
        return Answer(NO, f"what {f} gives back doesn't keep the borrow of {x}: it ends when {f} returns", cause="stretch") if seen else None

    def past_loop(self, body, x, line, right):
        """"The for loop keeps this borrow until it ends": something else keeps it behind the loop."""
        src, force = self.p.src, body.loans_before()
        for t in fork.tests(src):
            if t.kind != "for" or not src.clean.count("\n", 0, t.at) + 1 <= line <= src.clean.count("\n", 0, t.body[0]) + 1: continue
            inside = lambda at: at is not None and t.at <= self.p.off(body, at) < t.end
            out = {q for p, r, a, q, *_ in self.p.pairs(body) if inside(p) and not inside(q)}
            has = lambda q, l, v: any(h[0] == v and m == l for h, m in body.held().get(q, ()))
            who = {n for q in out for l in right if l in force.get(q, ()) for n, v in until.keepers(body, l, q) if n and has(q, l, v)}
            if who: return Answer(NO, f"behind the loop {', '.join(sorted(who))} still keeps the borrow of {x}", cause="kept")
        return None

    def reborrow(self, body, ps, f, line):
        """How rustc's code borrows this place on this line for a call of f where it
        keeps no loan (behind a `&` nothing could conflict)."""
        kept = {q for at in body.spots for q in at}
        out = set()
        for b in body.real:
            steps = body.steps(b)
            for i, st in enumerate(steps):
                v = st.get("v") or {}
                if v.get("r") != "ref" or (b, i) in kept or not self.spans(body, (b, i), line) or not body.sees((b, i)) or not any(index_free(tup(v["p"])) == index_free(p) for p in ps): continue
                for d in moves.follow(body, (b, i)):
                    if d[0] == "call" and moves.tail(d[1]) == moves.tail(f): out.add({"shared": "immutably", "mut": "mutably"}.get(v["kind"]))
        return out

    def uncalled(self, body, f, line):
        """The text names a function, and rustc's code calls others on this line, not this one."""
        if isinstance(f, Name) or f.lower() in ("indexing", "slicing", "comparing") or not re.fullmatch(r"[a-z_][\w:]*|[A-Z]\w*::[\w:]+", f) or self.p.find(body, f, line)[0]: return False
        if self.moves.elsewhere(body, "", line) or re.search(rf"\b{re.escape(f.split('::')[-1])}\b", self.p.src.clean.split("\n")[line - 1]): return False
        calls = [bl["t"] for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "call" and bl["t"]["s"][0] <= line <= bl["t"]["s"][2] and not bl["t"]["s"][4]]
        return bool(calls) and not any(moves.tail(t["f"]) == moves.tail(f) for t in calls)

    def gets(self, body, f, line, loans):
        """If f is a function called on this line: an argument carries one of the loans."""
        calls = [((b, len(bl["st"])), bl["t"]) for b, bl in enumerate(body.blocks) if b in body.real and bl["t"]["k"] == "call"
                 and bl["t"]["fs"][0] <= line <= bl["t"]["fs"][2] and re.sub(r"::<.*?>", "", bl["t"]["f"]).split("::")[-1] == f.split("::")[-1]]
        if not calls or body.holders() is None or body.too_many: return True
        # (`&a` for a `*const T`: rustc doesn't follow a raw pointer.)
        if any(body.locals[o[1][0]]["ety"].startswith("*") for _, t in calls for o in t["ops"] if o[0] != "const"): return True
        for at, t in calls:
            for s in body.holders().get(at, ()):
                if any(l in loans for o in t["ops"] if o[0] != "const" for _, l in body._read(s, tup(o[1]))): return True
        # (`h.r.push({ h.r = &mut f; … })`: h.r's new value ends rustc's record of the borrow; the reference made before still goes in.)
        return any(d[0] == "call" and moves.tail(d[1]) == moves.tail(f) for l in loans for q in body.spots[l] if body.sees(q) for d in moves.follow(body, q))

    def spans(self, body, at, line):
        s = body.steps(at[0])[at[1]]["s"]
        return s[0] <= line <= s[2]

    # -- one claim on one stretch ------------------------------------------
    def captured(self, body, c, line):
        ps = "x" in c.k and self.p.find(body, names(c.k["x"])[0], line)[0] or []
        return any(p[0] == 1 and p[1] for p in ps)

    def at_gap(self, c, body, line):
        a = self.beside(c, body, line)
        if a.v == NO and c.kind == "holder" and body.view is None and "way" not in c.k and not c.k.get("gray") and not c.k.get("uninit"):
            # (Between two arms: also told of the way that comes to the arm below.)
            src = self.p.src
            top = src.starts[line] if line < len(src.starts) else 0
            to = next((x for x in fork.tests(src) if x.kind == "match" and any(top <= y[0] < top + len(src.rows[line]) for y in x.arms[1:])), None)
            if to:
                own = next(y for y in to.arms if top <= y[0] < top + len(src.rows[line]))
                c.k["way"] = sorted({q for p, r, _, q, s, _, again in self.p.pairs(body) if p and not again and own[0] <= self.p.off(body, q) < own[3][1] and not own[0] <= self.p.off(body, p) < own[3][1]})
                b = self.at_points(c, body, line) if c.k["way"] else a
                del c.k["way"]
                if b.v == OK: return Answer(OPEN, f"true of the way to the arm below: {a.why}")
        # (`break; } }`: a line drawn as "no value here", with the ways that pass by this row on their way out.)
        return self.passing(c, body, line) or a if a.v == NO and c.form == "mayhave" and c.k.get("uninit") and body.view is None and "way" not in c.k else a

    def passing(self, c, body, line, within=(0, 10 ** 9)):
        by = [q for p, r, _, q, s, _, again in self.p.pairs(body) if r and r[1] <= line < s[0] and not again and within[0] < self.p.off(body, p) < within[1]]
        c.k["way"] = sorted({*self.p.points(body, line)[0], *by})
        a = self.at_points(c, body, line)
        del c.k["way"]
        return Answer(OPEN, "true with the ways that pass by this row") if by and a.v == OK else None

    def beside(self, c, body, line):
        if c.line and line < c.line: return Answer(OPEN, f"told of the rows from L{c.line} on")
        if c.said == "GivenBack" and c.form == "value" and self.p.src.clean.count("\n", 0, getattr(body, "way").test[0] if body.view is not None else 0) + 1 == line:
            c.said = "GivenBack here"
            a = self.beside(c, body, line)
            c.said = "GivenBack"
            return a if a.v != NO else Answer(OPEN, "told of what comes further down")
        if c.kind == "path": return paths.tell(self, (Answer, OK, NO, OPEN), c, body, line)
        if c.kind == "closure": return closures.tell(self, (Answer, OK, NO, OPEN), c, body, line)
        if c.form == "closure":
            # (Beside a closure's body: the closures around this row, the innermost last.)
            got = [closures.tell(self, (Answer, OK, NO, OPEN), c, b, line) for b in self.p.bodies for m in closures.made(self, b) if m[1]["s"][0] <= line <= m[1]["s"][2]]
            if got: return next((a for a in got if a.v == OK), next((a for a in got if a.v == OPEN), got[0]))
        if c.kind == "until" or c.form in ("lend", "from", "going", "back", "cankeep"): return self.event(c, body, line)
        if c.kind in ("move", "drop"):
            # ("This is a temporary tuple", told beside its line.)
            a = self.moves.tell(c, body, line)
            return Answer(OPEN, f"no step of its own on this row: {a.why}") if a.v == NO and (line in body.loose or self.p.points(body, line)[1]) else a
        lane = c.k.get("lane")
        if lane and line in lane[2]:
            # Beside other lines of the same variable: one of the ways from a to b.
            def on(ways):
                out = []
                # ("may have moved out", "borrows a or b": told of all of them together)
                if c.form in ("mayhave", "some", "maybe", "oneof") or c.k.get("may") or getattr(c.k.get("of"), "one", False) and len(c.k["of"].items) > 1:
                    c.k["way"] = ways
                    a = ways and [self.at_points(c, body, line)]
                    del c.k["way"]
                    return a
                for p in ways:
                    c.k["way"] = [p]
                    a = self.at_points(c, body, line)
                    # (Past the arms of a `match`: this way may first look at the value once more.)
                    end = sorted(body._flow.get("arrive", {}).get(p, ())) if any(x.kind == "match" and self.p.src.clean.count("\n", 0, x.at) + 1 == lane[0] for x in fork.tests(self.p.src)) else ()
                    if a.v == NO and end and all(body.sees(q) for q in end):
                        c.k["way"] = end
                        b = self.at_points(c, body, line)
                        if b.v == OK: a = b
                    del c.k["way"]
                    out.append(a)
                return out
            # Which of the ways isn't written on the page. Read one after the other: a gray
            # line as what passes by the rows between, the ways with a step on row b itself,
            # and all of them. "No" only if none of these ways, nor the row by itself, fits.
            past = c.k.get("gray") and on(self.p.way(body, lane[0], lane[1], line, "past"))
            if past and all(a.v == OK for a in past): return past[0]
            got = on(self.p.way(body, lane[0], lane[1], line))
            if got and all(a.v == OK for a in got): return got[0]
            sure = got and on(self.p.way(body, lane[0], lane[1], line, True))
            if sure and all(a.v == OK for a in sure): return sure[0]
            if c.k.get("gray") and not past and not self.p.way(body, lane[0], lane[1], line, "past"): return Answer(OPEN, f"no program passes by the rows between L{lane[0]} and L{lane[1]}") if not got or any(a.v == NO for a in got) else got[0]
            a = self.at_points(c, body, line)
            if a.v == OK and c.k.get("leg"): return a
            if got and all(b.v == NO for b in [*got, *(past or []), a]):
                # (`if c && d {`: the ways that pass by leave from its two tests.)
                sides = c.k.get("gray") and on(self.p.way(body, lane[0], lane[1], line, "past", True))
                return sides[0] if sides and all(b.v == OK for b in sides) else (past or got)[0]
            return Answer(OPEN, f"several ways lead from L{lane[0]} to L{lane[1]}, and it isn't true of all" if got else f"rustc's code has no way of its own from L{lane[0]} to L{lane[1]}")
        a = self.at_points(c, body, line)
        row = c.k.get("rows")
        if not row and a.v == NO or a.why.startswith("no way passes here"):
            for ways in self.p.closing(body, line):
                c.k["way"] = ways
                b = self.at_points(c, body, line)
                del c.k["way"]
                if b.v == OK: return b
        if a.v == NO and row and c.kind not in ("path",) and c.form != "never":
            # (The line leads from its first row to its last: what turns off between isn't on it.)
            got = []
            for p in self.p.way(body, *row, line, True) or self.p.way(body, *row, line):
                c.k["way"] = [p]
                got.append(self.at_points(c, body, line))
                del c.k["way"]
            if got and all(b.v == OK for b in got): return got[0]
            if any(b.v == OK for b in got): return Answer(OPEN, f"true of one way from L{row[0]} to L{row[1]}, not of all: {a.why}")
        if a.v == NO and c.k.get("arm") and not (c.k.get("leg") and (self.p.leg(body, line, *c.k["leg"]) or c.k["leg"][1] and self.p.in_leg(line, c.k["leg"]))):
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
        if mine and body.view is not None: mine = [p for p in mine if body.tags[p] in body.view]; points = mine
        if c.k.get("way"): mine = c.k["way"]
        if mine: points = mine
        if not points: return Answer(OPEN, "no way passes here (code that never runs, or no code)")
        inner = self.p.bodies_at(line)
        if body.name in self.p.nested and self.captured(body, c, line):
            # The page tells the outer function's variable beside the closure's own code.
            a = self.by_asking(c, body, c.k["x"], line) if c.form in ("limit", "value") else None
            if a and a.v == NO: a.cause = "scope"
            return a or Answer(OPEN, "a captured variable beside the closure's own code")
        at = points
        if c.kind == "reason":
            a = self.moves.tell(c, body, line)
            return Answer(OPEN, f"no step of its own on this row: {a.why}") if a.v == NO and (line in body.loose or split) else a
        if c.kind == "holder":
            if c.form == "also":
                if not (c.k.get("a") or 0) <= line < (c.k.get("b") or 10 ** 9): return Answer(OPEN, "told of other rows")
                a = (self.perhaps if c.k.get("some") else self.borrowed)(body, names(c.k["x"]), c.k["how"], c.k["by"], line, at)
            elif c.form in ("maybe", "closure"): a = self.borrowed(body, names(c.k["x"]), c.k["how"], None, line, at)
            elif c.form == "borrowed": a = self.borrowed(body, names(c.k["x"]), c.k["how"], c.k.get("by"), line, at, c.k["all"] if c.k.get("by") else None)
            else: a = self.targets(body, c.k["x"], names(c.k["of"]), "points" if c.form == "points" and not c.k.get("into") else None, line, at, c.form == "borrows" and not c.k["of"].one, bool(c.k.get("may")))
        else:
            for x in names(c.k["x"]) if c.form in ("limit", "still") else [c.k["x"]]:
                a = self.state(c, body, x, line, at)
                # (A row without a step of its own: all ways that pass by must agree.)
                if a.v == OK and line in body.loose and len(at) > 1 and any(self.state(c, body, x, line, [p]).v == NO for p in at): a = Answer(OPEN, "no step of its own on this row")
                if a.v != OK: break
        if a.v == NO and split and inner and inner[0] is not body: return Answer(OPEN, "beside the body of a closure")
        if a.v == NO and c.k.get("leg") and not mine and c.k["leg"][1] is not None and self.p.in_fork(line, c.k["leg"]): return Answer(OPEN, "one arm's lane: which way is meant isn't clear")
        if a.v == NO and c.form == "borrowed" and (c.k.get("by") or a.cause == "how") and not mine and line not in body.loose and not split: a = self.by_rustc(body, c, line, a)
        if a.v == NO and line in body.loose and c.kind != "state": return Answer(OPEN, "no step of its own on this row")
        if split and a.v == NO and c.kind != "state": return Answer(OPEN, "the row is inside a statement")
        if c.kind == "state":
            xs = names(c.k["x"]) if c.form in ("limit", "still") else [c.k["x"]]
            if a.v == NO and a.cause in ("until", "holder") and line not in body.loose and not split: return a      # (`during`: which line, by whom)
            if a.v == NO and a.cause in ("type", "part"): return a      # (a use of x says nothing about that)
            asked = [self.by_asking(c, body, x, line) for x in xs] if c.form != "early" and not mine else [None]
            if c.form == "limit" and c.k.get("whole"): asked = asked[-1:]
            asked = [q for q in asked if q]
            if asked:
                q = next((q for q in asked if q.v == NO), asked[0])
                if NO in (a.v, q.v) and c.form in ("value", "change", "notmut", "onlyread", "still"):       # (true of every way there is)
                    if a.v == OPEN and a.why.startswith("no way passes here"): return a
                    if self.p.beside_dead(body, line): return Answer(OPEN, "beside code that never runs")
                if a.v == OPEN: q.cause = "state"; return q
                if c.form == "some" and a.v == NO and q.v == OK: return a     # (that it can't be used is the other half)
                if a.v == NO and line in body.loose: return q
                if q.v == a.v: a.way = "both"; a.why = q.why and f"{a.why}; {q.why}" or a.why; return a
                return Answer(OPEN, f"the two ways disagree: asked {q.v} ({q.why}), read {a.v} ({a.why})", "both")
            if split and a.v == NO: return Answer(OPEN, "the row is inside a statement")
            if a.v == NO and line in body.loose: return Answer(OPEN, "no step of its own on this row")
            if a.v == NO and line in body.tail and re.search("no value yet|was dropped", a.why): return Answer(OPEN, "behind the result of a block: its variables end there")
        return a


def src_off(src, st):
    s = st["fs"] if st["k"] == "call" else st["s"]
    return src.offset(s[0], s[1])


def code(x):
    """Not a variable: "the loop", "the match", "this call"."""
    return x in ("this call", "the caller") or re.match(r"the (for loop|loop|match|if let|while let|let else|closure)\b", x) is not None

