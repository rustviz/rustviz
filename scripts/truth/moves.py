"""Moves, copies, drops, and what a line does: read from the steps of rustc's
own code (MIR). Whether a value moves or is copied is written in every operand;
whether a drop runs is the value's state on the ways that come to it.

Causes, besides those of `verdict`:
  mode   moved for copied, or the other way round, or only borrowed
  dest   it goes somewhere else, or comes from somewhere else
  type   it is told as another type
  drop   dropped for not dropped, or the other way round
  act    the line does something else"""
import re
from . import fork, until
from .claims import names
from .mir import overlap, prefix, tup

OPS = r"::(add|sub|mul|div|rem|neg|not|bitand|bitor|bitxor|shl|shr|\w+_assign|eq|ne|lt|le|gt|ge|partial_cmp|cmp|index|index_mut|deref|deref_mut)$"


def tail(path):
    p = path
    while True:
        q = re.sub(r"<[^<>]*>", "", p.replace("->", ""))
        if q == p: break
        p = q
    return p.rstrip(":").removesuffix("()").split("::")[-1].rstrip("!")      # ("len() returns": a method that has a variable's name)


def kind_of(ty): return re.sub(r"'(?:\{erased\}|\w+) ?", "", ty)


def part_type(ety, path):
    """The type of a part of a value, as far as the type says it; else None."""
    t = kind_of(ety)
    for e in path:
        if e == "*" and t.startswith("&"): t = re.sub(r"^&(mut )?", "", t)
        elif e == "*" and re.match(r"(\w+::)*Box<", t): t = t[t.index("<") + 1:-1]
        elif re.fullmatch(r"\.\d+", e) and t.startswith("("):
            parts, depth, last = [], 0, ""
            for c in t[1:-1].replace("->", "\0"):
                depth += (c in "(<[{") - (c in ")>]}")
                if c == "," and not depth: parts.append(last.strip()); last = ""
                else: last += c
            parts.append(last.strip())
            if int(e[1:]) >= len(parts): return None
            t = parts[int(e[1:])].replace("\0", "->")
        else: return None
    return t


def is_type(src, ety, told):
    """`told` ("Vec", "immutable reference") names this type. None: can't say."""
    t = kind_of(ety)
    told = told.strip()
    if told in ("value", "result"): return True
    if told.endswith("mutable reference") or told == "reference":
        if not t.startswith("&"): return False if not re.match(r"impl |[A-Z]$|dyn ", t) else None
        return told == "reference" or t.startswith("&mut ") == (told == "mutable reference")
    if told.startswith("closure"): return "{closure" in t or "Fn" in t or None
    if told == "array": return t.startswith("[") and ";" in t
    if told == "tuple": return t.startswith("(")
    if told == "slice": return t.startswith("[") and ";" not in t
    if told == "function": return None
    head = lambda s: re.sub(r"^dyn |^impl ", "", re.match(r"(&(?:mut )?)*(?:dyn |impl )?(?:\w+::)*(\w+|\[|\(|$)?", s)[0]).split("::")[-1]
    if re.search(rf"\btype\s+{re.escape(re.sub(r'<.*', '', told))}\b", src.clean): return True
    a, b = head(kind_of(told)), head(t)
    if a.lstrip("&mut ").split("::")[-1] == b.lstrip("&mut ").split("::")[-1] and told.count("&") <= t.count("&"): return True
    if "impl " in t or re.search(r"\bas\b|Self|Output|Item", t) or "{async" in t: return None
    return False


def steps(body, line, wide=True, every=False):
    """[(point, step)] of this line, on real ways the view shows; `wide`: also a
    longer statement the line lies in. (The names of a `let` over several lines
    get their values where it ends.)"""
    key = ("steps", line, wide)
    if key not in body._flow:
        out = []
        heads = body.prog.src.heads().get(line, ())
        for b in sorted(body.real):
            for i, st in enumerate(body.steps(b)):
                s = st["s"]
                f = st.get("fs", s)
                if st["k"] == "dead" or st["k"] == "drop" and not st["replace"]:      # (a scope ends where its span ends, or where the way leaves)
                    if body.prog.ends_on(body, (b, i), line): out.append(((b, i), st))
                    continue
                if s[0] <= line <= s[2] if wide else f[0] <= line <= f[2] and s[0] <= line <= s[2] and (st["k"] in ("goto", "return", "switch") or body.row(st)): out.append(((b, i), st))
                # (A guard on the pattern's second row: the names get their values once it lets them through.)
                elif heads and st["k"] == "assign" and any(a <= body.prog.src.offset(s[0], s[1]) < z for a, z in heads): out.append(((b, i), st))
                elif any(k == line and (a[0], a[1]) <= (s[0], s[1]) and (s[2], s[3]) <= (z[0], z[1]) for a, z, k in body.lets): out.append(((b, i), st))
                # (`let r = loop { … break l.name; … };`)
                elif st["k"] == "assign" and st["to"][0] and any(k == line and (z[0], z[1]) <= (s[0], s[1]) and s[0] < k and body.shown(tup(st["to"])) and any(q[0] == st["to"][0] and a[0] == d for _, q, d, *_ in body.names) for a, z, k in body.lets): out.append(((b, i), st))
        body._flow[key] = out
    return [x for x in body._flow[key] if every or body.sees(x[0])]


def operands(st):
    """[(mode, place)] this step takes: "move", "copy", "shared", "mut" (borrowed)."""
    out = []
    v = st.get("v") or {}
    for o in list(v.get("ops", ())) + list(st.get("ops", ())) + [st[f] for f in ("on", "fop") if st.get(f)]:
        if o[0] != "const": out.append((o[0], tup(o[1])))
    if v.get("p"): out.append(({"mut": "mut", "shared": "shared", "fake": "fake", "copy": "copy"}.get(v.get("kind"), "copy" if v["r"] == "read" else "mut"), tup(v["p"])))
    return out


def follow(body, at, depth=0, via=None):
    """Where the value made or taken by this step goes: {("var", place), ("call",
    name, step), ("caller",), ("closure",), ("built", name), ("op",)}."""
    st = body.steps(at[0])[at[1]]
    if st["k"] == "call":
        # (A macro's own calls hand it on: `vec![a, b]`.)
        return {("call", st["f"], at)} | (onward(body, tup(st["to"]), at, depth + 1) if st["s"][4] and depth < 12 else set())
    if st["k"] != "assign": return {("op",)} if st["k"] == "switch" else set()
    v, to = st["v"], tup(st["to"])
    if v["r"] == "op": return {("op",)}
    out = set()
    if v["r"] == "agg":
        out.add(("closure",) if v["what"] == "closure" else ("built", v["what"].lstrip("@")))
        if v["what"] in ("", "array") and not body.shown(to) and to[0]:
            for f, o in zip(v["fields"] if v["what"] == "" and v["fields"] else [f"[{i}]" for i in range(len(v["ops"]))], v["ops"]):
                if o[0] != "const" and (via is None or tup(o[1])[0] == via): out |= onward(body, (to[0], to[1] + (f,)), at, depth)
            return out
        if via is not None and not v["what"].startswith("@") and v["what"] != "closure" and body.shown(to):
            # (Into a variable's own field: `t = (a, b)` puts a into t.0.)
            mine = [f for f, o in zip(v["fields"], v["ops"]) if o[0] != "const" and tup(o[1])[0] == via]
            if mine: return out | {("var", (to[0], to[1] + (f,))) for f in mine}
    return out | onward(body, to, at, depth)


def bare(p):
    """A place without its steps through references and boxes."""
    return (p[0], tuple(e for e in p[1] if e != "*" and not e.startswith("@")))


def onward(body, to, at, depth=0):
    if to[0] == 0: return {("caller",)}
    if body.shown(to): return {("var", to)}
    if depth > 12: return set()
    out, seen, todo = set(), set(), [(at[0], at[1] + 1)]
    while todo:
        x = todo.pop()
        if x in seen or len(seen) > 400: continue
        seen.add(x)
        if x[1] >= len(body.steps(x[0])): todo += [(m, 0) for m in body.edges(x[0])]; continue
        st = body.steps(x[0])[x[1]]
        if st["k"] in ("dead", "live") and st["l"] == to[0]: continue
        if any(overlap(p, to) and m in ("move", "copy") for m, p in operands(st)):
            out |= follow(body, x, depth + 1, to[0])
            if any(overlap(p, to) and m == "move" for m, p in operands(st)): continue
        elif any(p[0] == to[0] and "*" in p[1] for m, p in operands(st)): out |= follow(body, x, depth + 1, to[0])
        elif any(p[0] == to[0] for m, p in operands(st)): out.add(("lent",))
        if st.get("to") and tup(st["to"]) == to: continue
        todo.append((x[0], x[1] + 1))
    return out


def origin(body, at, depth=0, whole=False):
    """Where the value this step stores comes from. whole: also what `?` hands on,
    and the elements of an array or a tuple."""
    st = body.steps(at[0])[at[1]]
    if st["k"] == "call":
        out = {("call", st["f"], at)}
        if whole and tail(st["f"]) == "branch" and depth < 12: out |= set().union(*[behind(body, tup(o[1]), at, depth, True) for o in st["ops"] if o[0] != "const"])
        return out
    v = st["v"]
    if v["r"] == "agg":
        out = {("closure",) if v["what"] == "closure" else ("built", v["what"].lstrip("@"))}
        if whole and v["what"] in ("", "array", "tuple") and depth < 12: out |= set().union(*[behind(body, tup(o[1]), at, depth, True) for o in v["ops"] if o[0] != "const" and not body.shown(tup(o[1]))])
    elif v["r"] in ("use", "cast"):
        if v["ops"][0][0] == "const": return {("const", v["ops"][0][1])}
        out = set()
        for o in v["ops"]:
            p = tup(o[1])
            if body.shown(p): out.add(("var", p, o[0]))
            else: out |= behind(body, p, at, depth, whole)
    elif v["r"] == "ref":
        p = tup(v["p"])
        out = {("ref", p)}
        if not body.shown(p): out |= behind(body, p, at, depth, whole)
    else: out = {("op",)}
    return out


def behind(body, p, at, depth, whole=False):
    if depth > 12: return set()
    out = set()
    for b in body.real:
        for i, st in enumerate(body.steps(b)):
            if st.get("to") and st["to"][0] == p[0] and st["k"] in ("assign", "call") and (b, i) != at: out |= origin(body, (b, i), depth + 1, whole)
    return out


class Moves:
    """The judge's part for `move`, `drop` and `reason`. J is the judge."""
    def __init__(self, J, A): self.J, self.p, (self.Answer, self.OK, self.NO, self.OPEN) = J, J.p, A

    def yes(self, why=""): return self.Answer(self.OK, why)
    def no(self, why, cause): return self.Answer(self.NO, why, cause=cause)
    dests = set()    # where the last value looked at goes
    hit = set()      # the steps an answer rests on (see `Judge.under`)

    def open(self, why): return self.Answer(self.OPEN, why)

    def tell(self, c, body, line):
        f = getattr(self, c.kind + "_" + c.form, None)
        if not f: return self.open("no way to decide this yet")
        if body.view is not None:
            sure = {body.tags[at] for at, st in steps(body, line, False, True) if body.tags[at] not in (None, "T") and st["k"] not in (("nop", "goto") if c.kind == "drop" else ("dead", "drop", "nop", "goto", "fake"))}
            if sure and not sure & body.view and not ((body.way.loop or c.kind == "reason") and self.p.points(body, line)[0]) or not steps(body, line) and not self.p.points(body, line)[0]: return self.open("no way passes here")
        if c.kind == "drop" and not steps(body, line, False): return self.open("no step of its own on this line")
        if body.view is None and c.kind == "drop" and c.k.get("x"):
            # At the brace that ends an `if let`: its names were never bound on the other way.
            row = lambda o: self.p.src.clean.count("\n", 0, o) + 1
            name = re.match(r"\W*(\w+)", c.k["x"])
            ds = {n[2] for n in body.names if name and n[0] == name[1]}
            for x in fork.tests(self.p.src):
                if x.kind in ("if", "while") and row(x.end - 1) == line and any(o[2] and re.search(rf"\b{name and name[1]}\b", o[2]) and row(o[0]) <= d <= row(o[1]) for o in x.ops for d in ds):
                    way = fork.Way((x.at, x.body[0]), (x.body,), (x.other,) if x.other else (), "Y", "NO")
                    if len(x.ops) > 1 and c.form in ("stillmaybe", "leftmaybe"): continue      # (a later test may fail with the name bound)
                    a = f(c, fork.view(fork.unfold(self.p, body, way), "Y"), line)
                    if a.v != self.OPEN and a.cause != "scope": return a
        return f(c, body, line)

    # -- helpers -----------------------------------------------------------
    def find(self, body, label, line): return self.p.find(body, label, line)[0]

    def partial(self, body, line, goals):
        """The line has a test, and only one side of it takes these steps: true
        on some of its ways only. (Not the test the sentence itself names.)"""
        src = self.p.src
        row = lambda o: src.clean.count("\n", 0, o) + 1
        told = body.way.test if body.view is not None else None
        for x in fork.tests(src):
            if row(x.at) != line or x.kind in ("loop", "and", "or"): continue
            if x.kind == "if" and (re.fullmatch(r"true|false", src.clean[x.ops[0][0]:x.ops[-1][1]].strip()) or all(o[2] and re.fullmatch(r"(?:(?:ref|mut)\s+)*[a-z_]\w*", o[2]) for o in x.ops)): continue      # (no way of a program turns off here)
            if told and (x.at == told[0] or told[0] <= x.at < told[1] or x.at in body.way.past): continue
            sides = [x.body] if not x.arms else [a[3] for a in x.arms]
            if x.other: sides.append(x.other)
            hit = [any(a <= self.p.off(body, g) < b for g in goals) for a, b in sides]
            if any(hit) and not (all(hit) and (x.arms or x.other)) and all(any(a <= self.p.off(body, g) < b for a, b in sides) for g in goals): return True
        return False

    def writes(self, body, y, line, wide=True):
        """Steps of this line that give y (or what holds it, or a part of it) a value."""
        ps = self.find(body, y, line)
        out = []
        for at, st in steps(body, line, wide):
            if st["k"] not in ("assign", "call") or not st.get("to"): continue
            to = tup(st["to"])
            if any(prefix(to, p) or prefix(p, to) for p in ps): out.append((at, st))
        return ps, out

    def local(self, body, ps): return body.locals[ps[0][0]]

    def typed(self, body, ps, told, line):
        """The variable's type goes by this name; None if it can't be said."""
        if not told: return True
        got = []
        for p in ps:
            t = part_type(body.locals[p[0]]["ety"], p[1])
            got.append(t and is_type(self.p.src, t, told))
        return True if any(got) else None if None in got or not got else False

    def matches(self, body, dests, y, line, same=False):
        """One of these ends of the way is what the text names; None: can't say."""
        y = y.strip()
        kinds = {d[0] for d in dests}
        calls = [d for d in dests if d[0] == "call"]
        if y == "the caller": return "caller" in kinds
        if y == "the closure": return "closure" in kinds or any(re.search(r"::call(_mut|_once)?$", d[1]) for d in calls)
        if y in ("the for loop", "the loop"): return any("into_iter" in d[1] for d in calls) or ("var" in kinds and None)
        if y == "this call": return bool(calls)
        if y == "indexing": return kinds & {"op", "built"} != set() or any(re.search(r"::(index|index_mut|get_unchecked\w*|new)$", re.sub(r"::<.*?>", "", d[1])) for d in calls) or None
        if y == "the ?": return any(tail(d[1]) == "branch" for d in calls)
        if re.match(r"the \S+ operator$", y): return "op" in kinds or any(re.search(OPS, d[1]) for d in calls)
        ps = self.find(body, y, line) if re.match(r"[*(A-Za-z_]", y) and "::" not in y and not y.endswith("!") else []
        # ("key from L13": that one, and no other `key`.)
        if same and not (ps and " from L" in y): ps = sorted({q for n, q, *_ in body.names if n == re.sub("[₀-₉]+| from L.*", "", y)}) or ps
        if ps and any(d[0] == "var" and (prefix(p, d[1]) or prefix(d[1], p)) for d in dests for p in ps): return True
        # (`f(x)` where f is a variable: the closure is the first operand of the call.)
        for d in calls:
            st = body.steps(d[2][0])[d[2][1]]
            if ps and (st["fop"][0] != "const" or re.search(r"::call(_mut|_once)?$", d[1])): return True
        if y.endswith("!"): return any(body.steps(d[2][0])[d[2][1]]["s"][4] for d in calls) or "built" in kinds or None
        if any(tail(d[1]) == tail(y) for d in calls) or any(d[0] == "built" and d[1].split("::")[-1] == tail(y) for d in dests): return True
        if "built" in kinds and re.search(rf"\b{re.escape(tail(y))}\s*(?:::<[^;]*>)?[({{]", "\n".join(self.p.src.rows[min([st["s"][0] for _, st in steps(body, line)] or [line]) - 1:max([st["s"][2] for _, st in steps(body, line)] or [line])])) and not calls: return None
        return False

    def told(self, body, dests):
        w = {"caller": "to the caller", "closure": "into a closure", "op": "into an operator", "lent": "nowhere: it is only borrowed"}
        return ", ".join(sorted({w.get(d[0]) or (f"into {tail(d[1])}" if d[0] in ("call", "built") else f"to {body.shown(d[1]) or body.shown((d[1][0], ())) + ''.join(d[1][1])}") for d in dests})) or "nowhere"

    # -- moves and copies --------------------------------------------------
    def move_moves(self, c, body, line):
        k, x = c.k, c.k["x"]
        ps = self.find(body, x, line)
        if x == k["y"] and "." not in x: ps = sorted({q for n, q, *_ in body.names if n == x})      # (two variables of one name: `let s = s;`)
        if not ps: return self.open(f"{x} is no place rustc's code names")
        inside = re.match(r"(the value|one of|a value|an element|the field|a part)", x)
        want = {"moves": "move", "copied": "copy"}.get(k["how"])      # (None: "t gets s")
        got, others, parts = [], [], []
        for at, st in steps(body, line):
            for m, p in operands(st):
                if m == "fake": continue
                whole = any(p == q or index(p) == index(q) for q in ps)
                part = any(prefix(q, p) and p != q for q in ps)
                if m == "copy" and p[0] in body.guards() and p[1] == ("*",) and any(p[0] == q[0] and not q[1] for q in ps): whole = True      # (in a guard rustc reads `id` through a reference of its own)
                if m == "shared" and any(prefix(q, p) and "*" in p[1][len(q[1]):] and body.locals[q[0]]["ref"] for q in ps) and len(p[1]) == len(ps[0][1]) + 1: m, whole = "copy", True     # (`&*r` of a shared reference: r handed on)
                if whole or part and inside: (got if m == want or not want and m in ("move", "copy") else others).append((at, st, m, p))
                elif part: parts.append((at, st, m, p))
                elif m == "move" and any(prefix(p, q) for q in ps): others.append((at, st, m, p))
        if not got:
            if want == "copy" and any(m == "shared" for *_, m, _ in others + parts): return self.open(f"{x} is only borrowed on this line")
            hit = want and [o for o in others if o[2] in ("move", "copy")]
            if hit: return self.no(f"{x} is {'moved' if hit[0][2] == 'move' else 'copied'}, not {'moved' if want == 'move' else 'copied'}", "mode")
            if others: return self.no(f"{x} is only borrowed on L{line}", "mode")
            hit = want and [o for o in parts if o[2] == want]
            if hit: return self.no(f"only {body.shown(hit[0][3]) or 'a part'} {'moves' if want == 'move' else 'is copied'}, not {x} as a whole", "part")
            if parts: return self.open(f"only parts of {x} are used on this line")
            # (`let (t, n) = loop { … break (line, 1); … };`: told where t gets it.)
            if any(d[0] == "var" and any(overlap(d[1], p) for p in ps) and (not want or d[2] == want) for at, _ in self.writes(body, k["y"], line)[1] for d in origin(body, at, whole=True)): return self.yes()
            # (`take('blk: { if c { break 'blk f; } g })`: on f's arrow the page tells all that goes into the call.)
            src, dst = c.k.get("mark") or (None, None)
            if dst and src != x:
                for b in body.real:
                    t = body.blocks[b]["t"]
                    if t["k"] != "call" or tail(t["f"]) != tail(k["y"]) or not t["s"][0] <= line <= t["s"][2]: continue
                    if any(self.move_moves(c.bare(mark=None), body, l).v == self.OK for l in range(t["s"][0], t["s"][2] + 1) if l != line): return self.yes()
            return self.open(f"rustc's code does nothing with {x} on L{line}") if self.elsewhere(body, x, line) else self.no(f"nothing is done with {x} on L{line}", "act")
        seen = set()
        for at, _, _, p in got: seen |= follow(body, at, via=p[0]); self.hit.add(at)
        self.dests = seen
        # (`consume!(s)`, `pin!(s)`: what it does with s stands in the macro.)
        if k["y"] == "this call" and re.search(r"\b(?!vec|println|print|format|write|writeln|assert|eprintln|panic|matches|dbg)\w+!\s*[({\[]", self.p.src.clean.split("\n")[line - 1]): return self.yes()
        fit = self.matches(body, seen, k["y"], line, x == k["y"] or x.lstrip("*") == k["y"])
        if fit is None or not seen: return self.open(f"where {x} goes isn't clear from rustc's code")
        if not fit and k.get("inside") and any(d[0] in ("built", "closure") for d in seen): return self.open(f"{x} goes into a value that is built first")
        if not fit: return self.no(f"{x} goes {self.told(body, seen)}, not to {k['y']}", "dest")
        if self.partial(body, line, [g[0] for g in got]): return self.no(f"{x} {'is copied' if want == 'copy' else 'moves'} on only some of the ways over L{line}", "paths")
        return self.yes()

    def elsewhere(self, body, x, line):
        """A closure or a nested function on this line may do it (to x)."""
        name = re.match(r"(?:the \w+ (?:of|inside) )?\W*([A-Za-z_]\w*)", x) if x else None
        return any(b is not body and b.name in self.p.nested and b.lo <= line <= b.hi and (not name or any(n[0] == name[1] for n in b.names)) for b in self.p.bodies)

    def lent_out(self, body, ps, line):
        """A `&mut` handed on on this line may lead to one of these places."""
        return any(m == "move" and body.locals[q[0]]["ref"] == "mut" for _, st in steps(body, line) for m, q in operands(st)) and any(
            body.locals[p[0]]["ref"] == "mut" or "&mut" in body.locals[p[0]]["ety"] or any(l["kind"] == "mut" and overlap(tup(l["of"]), p) for l in body.loans) for p in ps)

    def move_building(self, c, body, line):
        a = self.move_moves(c.bare(y="?"), body, line)
        if a.v == self.NO and a.cause == "dest" and self.dests and not c.k.get("anywhere") and all(d[0] in ("call", "op", "caller") for d in self.dests): return self.no(f"{c.k['x']} goes {self.told(body, self.dests)}: no value is built from it", "dest")
        return self.yes() if a.v == self.NO and a.cause == "dest" or a.v == self.OPEN and "where" in a.why else a

    def move_dropcall(self, c, body, line): return self.move_moves(c.bare(y="drop", how="moves"), body, line)

    def move_inside(self, c, body, line):
        k, got, wrong = c.k, [], []
        v = "@" + k["v"].split("::")[-1]
        want = "move" if k["how"] == "moves" else "copy"
        for at, st in steps(body, line):
            for m, p in operands(st):
                if v not in p[1] and body.view is not None and body.way.steps and {"@Some", "@Ok"} & {v} and "@Continue" in p[1]: p = (p[0], p[1] + (v,))      # (`?` hands it on in a wrapper of its own)
                if v in p[1]: (got if m == want else wrong if m in ("move", "copy") else []).append((at, p))
                if v in p[1] and m == "shared" and want == "copy": got.append((at, p))
        if not got:
            if wrong: return self.no(f"it is {'moved' if want == 'copy' else 'copied'}", "mode")
            return self.open("rustc's code takes nothing out here")
        seen = set()
        for at, _ in got: seen |= follow(body, at); self.hit.add(at)
        fit = self.matches(body, seen, k["y"], line)
        ys = self.find(body, k["y"], line)
        if not fit: return self.open("where it goes isn't clear") if fit is None or not seen else self.no(f"it goes {self.told(body, seen)}, not to {k['y']}", "dest")
        if ys and self.typed(body, ys, k.get("t"), line) is False: return self.no(f"{k['y']} is a `{kind_of(self.local(body, ys)['ety'])}`", "type")
        return self.yes()

    def gets(self, c, body, line, f=None):
        """y gets a value of type t (from f) on this line."""
        k, y = c.k, c.k["y"]
        ps, ws = self.writes(body, y, line)
        if not ps: return self.open(f"{y} is no variable here")
        # (`let s = match … {` over several rows, told on the row of its `};`: the arms gave it its value.)
        if not ws and not f:
            for (row, col), _, end in self.p.src.lets():
                if end == line and row < line and any(self.writes(body, y, l)[1] for l in range(row, line)): return self.no(f"{y} is a `{kind_of(self.local(body, ps)['ety'])}`, not a {k['t']}", "type") if self.typed(body, ps, k.get("t"), line) is False else self.yes()
        if not ws:
            if self.p.src.closure_at(line) or self.elsewhere(body, y, line): return self.open("inside a closure")
            if f and all(1 <= p[0] <= body.args for p in ps): return self.no(f"{y} gets no value on L{line}", "act")
            if all(1 <= p[0] <= body.args for p in ps): return self.param(c, body, ps, line)
            return self.no(f"{y} gets no value on L{line}", "act")
        self.hit |= {w[0] for w in ws}
        if self.typed(body, ps, k.get("t"), line) is False: return self.no(f"{y} is a `{kind_of(self.local(body, ps)['ety'])}`, not a {k['t']}", "type")
        if f:
            seen = set()
            for at, _ in ws: seen |= origin(body, at, whole=True)
            calls = {tail(d[1]) for d in seen if d[0] == "call"}
            if f.startswith("(|") and any(re.match(r"call(_mut|_once)?$", x) for x in calls): return self.yes()      # (a closure called where it is written)
            if self.find(body, f, line):
                who = [self.callee(body, d[2], body.steps(d[2][0])[d[2][1]]) for d in seen if d[0] == "call"]
                if who and not any(who): return self.no(f"it comes from {', '.join(sorted(calls))}, not from {f}", "dest") if tail(f) not in calls else self.yes()
            if f.endswith("!") or f == "the closure" or self.find(body, f, line): return self.yes() if calls or f.endswith("!") else self.open("where it comes from isn't clear")
            if re.match(r"the \S+ operator$|\W+$", f): return self.yes() if "op" in {d[0] for d in seen} or any(re.search(OPS, d[1]) for d in seen if d[0] == "call") else self.no("no operator gives it", "dest")
            if tail(f) in calls or ("built", tail(f)) in seen: return self.yes()
            if not seen or not calls and any(d[0] in ("const", "op") for d in seen): return self.open("where it comes from isn't clear")
            return self.no(f"it comes from {', '.join(sorted(calls)) or 'no call'}, not from {f}", "dest")
        # (`if c { let r = f(); }` on one row: where r isn't declared, nothing is said of it.)
        if all(n[2] == line for n in body.names if n[1][0] == ps[0][0]): return self.yes()
        if self.partial(body, line, [w[0] for w in ws]): return self.no(f"{y} gets it on only some of the ways over L{line}", "paths")
        return self.yes()

    def move_result(self, c, body, line):
        k = c.k
        if k["why"] == "to" and k["y"] != "the caller" and self.find(body, k["y"], line) and "::" not in k["y"]: 
            a = self.gets(c, body, line, k["f"])
            if a.v != self.NO: return a
            # (`x = (|| String::new())();`: a closure that is called where it is written.)
            inline = k["f"] == "the inline closure" and any(st["k"] == "call" and re.search(r"::call(_mut|_once)?$", st["f"]) for _, st in steps(body, line))
            # (`match parse(s) { Ok(n) => …`: n gets it on another row.)
            # (`right: Some(Box::new(Node { … }))`: it is in what `Some` builds.)
            if not inline and not k.get("into") and (a.cause not in ("act", "dest") or not any(st["k"] == "call" and (tail(st["f"]) == tail(k["f"]) or re.match(r"the \S+ operator$|\W+$", k["f"]) and re.search(OPS, st["f"])) and self.matches(body, onward(body, tup(st["to"]), at), k["y"], line, True) for at, st in steps(body, line))): return a
        got = [(at, st) for at, st in steps(body, line) if st["k"] == "call" and (tail(st["f"]) == tail(k["f"]) or k["f"].endswith("!") and st["s"][4] or re.match(r"the \S+ operator$|\W+$", k["f"]) and re.search(OPS, st["f"]) or st["fop"][0] != "const" or re.search(r"::call(_mut|_once)?$", st["f"]))]
        if not got: return self.open(f"no call of {k['f']} in rustc's code") if k["f"].endswith("!") or re.match(r"\W|the ", k["f"]) or self.elsewhere(body, "", line) else self.no(f"{k['f']} isn't called on L{line}", "act")
        if k["why"] == "temporary":
            if any(not body.shown(tup(st["to"])) for _, st in got): return self.yes()
            return self.no(f"it goes to {body.shown(tup(got[0][1]['to']))}", "dest")
        seen = set()
        for at, st in got: seen |= onward(body, tup(st["to"]), at); self.hit.add(at)
        y = "the caller" if k["why"] == "caller" else k["y"]
        fit = self.matches(body, seen, y, line, k["why"] == "to")
        if fit and k["why"] == "to" and k.get("t"):
            made = [is_type(self.p.src, body.locals[st["to"][0]]["ety"], k["t"]) for _, st in got if not st["to"][1]]
            if made and all(m is False for m in made): return self.no(f"{k['f']} returns a `{kind_of(body.locals[got[0][1]['to'][0]]['ety'])}`, not a {k['t']}", "type")
        if fit: return self.yes()
        if fit is None or not seen or y == "the caller" and k.get("inside") and seen & {("closure",)} | {d for d in seen if d[0] == "built"}: return self.open("where it goes isn't clear from rustc's code")
        return self.no(f"it goes {self.told(body, seen)}, not to {y}", "dest")

    def move_now(self, c, body, line): return self.gets(c, body, line)
    def move_newvalue(self, c, body, line):
        a = self.gets(c, body, line)
        src, dst = c.k.get("mark") or (None, None)
        if a.v == self.NO and a.cause == "act" and dst and src and dst == c.k["y"]:
            # (`match load() { Ok(config) => …`: on load's own arrow into config, which gets it on the arm's row.)
            b = self.move_result(c.bare(f=str(src), why="to"), body, line)
            if b.v == self.OK: return b
        return a
    def move_owns(self, c, body, line):
        a = self.gets(c, body, line)
        ps = self.find(body, c.k["y"], line)
        if a.v == self.OK and ps and not ps[0][1] and self.local(body, ps)["ref"] == "shared": return self.no(f"{c.k['y']} is a reference: it owns nothing", "type")
        return a
    def move_next(self, c, body, line):
        a = self.gets(c, body, line)
        if a.v != self.OK: return a
        if not any(st["k"] == "call" and tail(st["f"]) == "next" for _, st in steps(body, line)): return self.no("no iterator is asked for its next element here", "act")
        ps = self.find(body, c.k["y"], line)
        l = ps and not ps[0][1] and self.local(body, ps)
        if l and l["copy"] is (c.k.get("how") != "copied") and "impl " not in l["ety"] and c.k.get("how") != "either": return self.no(f"a `{kind_of(l['ety'])}` is {'copied' if l['copy'] else 'moved'}", "mode")
        return a

    def move_field(self, c, body, line):
        k = c.k
        ys, zs = self.find(body, k["y"], int(k.get("l") or line)), self.find(body, k["z"], int(k.get("l") or line))
        if not zs: return self.open(f"{k['z']} is no variable here")
        if ys and not any(prefix(z, y) for z in zs for y in ys) and not self.behind_ref(body, ys, zs): return self.no(f"{k['y']} is no part of {k['z']}", "part")
        _, ws = self.writes(body, k["z"], int(k.get("l") or line))
        if not ws: return self.yes() if all(1 <= z[0] <= body.args for z in zs) and body.view is None else self.no(f"{k['z']} gets no value on L{k.get('l') or line}", "act")
        return self.yes()

    def behind_ref(self, body, ys, zs): return any(y[0] == z[0] for y in ys for z in zs)

    def move_taken(self, c, body, line):
        """"The match takes the value of x"."""
        ps = self.find(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no place rustc's code names")
        got = [(at, m) for at, st in steps(body, line) for m, p in operands(st) if m in ("move", "copy") and any(p == q for q in ps)]
        if any(m == "move" for _, m in got): self.hit |= {at for at, m in got}; return self.yes()
        if got: return self.no(f"{c.k['x']} is copied, not moved", "mode")
        return self.open("rustc matches the place itself")

    def move_camewith(self, c, body, line):
        ys, zs = self.find(body, c.k["y"], line), self.find(body, c.k["z"], line)
        if not ys or not zs: return self.open(f"{c.k['y']} is no place rustc's code names")
        if not any(prefix(z, y) for z in zs for y in ys) and not self.behind_ref(body, ys, zs): return self.no(f"{c.k['y']} is no part of {c.k['z']}", "part")
        return self.yes() if any(1 <= z[0] <= body.args for z in zs) else self.no(f"{c.k['z']} is no parameter", "act")

    def move_callergets(self, c, body, line):
        """"The caller gets a String from this line"."""
        got = [st for _, st in steps(body, line) if st.get("to") and st["to"][0] == 0]
        if not got: return self.open("rustc's code writes no result here")
        if c.k.get("t") and is_type(self.p.src, body.locals[0]["ety"], c.k["t"]) is False: return self.no(f"the result is a `{kind_of(body.locals[0]['ety'])}`", "type")
        return self.yes()

    def move_with(self, c, body, line):
        x, ps = c.k.get("it"), self.find(body, c.k["y"], line)
        qs = x and self.find(body, x, line)
        if not ps or not qs: return self.open("what it goes with isn't clear")
        if c.k.get("into"): qs = qs + self.find(body, c.k["into"], line)      # ("pair is copied to copy, and copy.1 with it")
        if not any(prefix(bare(q), bare(p)) for p in ps for q in qs): return self.no(f"{c.k['y']} is no part of {x}", "part")
        return self.yes()

    def param(self, c, body, ps, line):
        k = c.k
        p = ps[0]
        if line > body.locals[p[0]]["span"][2] and line != body.lo: return self.no(f"{k['y']} got its value from the caller, on L{body.locals[p[0]]['span'][0]}", "act")
        if self.typed(body, ps, k.get("t"), line) is False: return self.no(f"{k['y']} is a `{kind_of(self.local(body, ps)['ety'])}`, not a {k['t']}", "type")
        return self.yes()

    def move_param(self, c, body, line):
        k = c.k
        ps = self.find(body, k["y"], line)
        if not ps: return self.open(f"{k['y']} is no variable here")
        # (A pattern takes the argument apart: its names are locals of their own.)
        args = [p for p in ps if 1 <= p[0] <= body.args]
        l = self.local(body, args or ps)
        if not args and not any(self.writes(body, k["y"], line)[1]): return self.no(f"{k['y']} is no parameter", "act")
        if body.name not in self.p.nested and k.get("closure"): return self.no(f"{body.name} is no closure", "act")
        if args and self.typed(body, args, k["t"], line) is False: return self.no(f"{k['y']} is a `{kind_of(l['ety'])}`, not a {k['t']}", "type")
        if any(p[1] for p in ps) or "impl " in l["ety"]: return self.yes()
        if k["how"] == "moves" and l["copy"]: return self.no(f"`{kind_of(l['ety'])}` is Copy: it is copied, not moved", "mode")
        return self.yes()

    def move_late(self, c, body, line):
        l, y = int(c.k["l"]), c.k["y"]
        src = self.p.src
        name = re.match(r"\W*([A-Za-z_]\w*)", y)
        if not name: return self.open("no variable is named")
        row = lambda o: src.clean.count("\n", 0, o) + 1
        born = re.search(r" from L(\d+)$", y)
        lets = [m.start() for m in re.finditer(rf"\blet\b[^;=]*\b{name[1]}\b", src.clean) if row(m.start()) <= line and (not born or row(m.start()) == int(born[1]))]
        if not lets: return self.open(f"no `let {name[1]}` above")
        close = {x: b for x, b, _ in src.blocks}
        ends = []
        for i in lets:
            while i < len(src.clean) and src.clean[i] != ";": i = close[i] + 1 if i in close else i + 1
            ends.append(row(i))
        # (`let x = if c { let x = a; x } else { … };`: the lets this row lies in, not the last one above.)
        ends = [e for e in ends if e >= line] or ends[-1:]
        if l not in ends: return self.no(f"the let of {y} ends on L{ends[-1]}", "act")
        return self.yes()

    def move_neverset(self, c, body, line):
        ps = self.find(body, c.k["y"], line)
        if not ps: return self.open(f"{c.k['y']} is no variable here")
        # (Told where a way leaves before it: by what that way brings.)
        ends = [at for at, st in self.leaving(body, line) if st["k"] == "dead" and any(st["l"] == p[0] for p in ps) and st["s"][2] != line]
        pts = ends or self.p.points(body, line)[0]
        if not pts: return self.open("no way passes here")
        if any(s[0] != "none" for p in ps for s in self.states(body, p, pts, ends and line)): return self.no(f"{c.k['y']} has a value here", "act")
        return self.yes()

    def move_clone(self, c, body, line):
        a = self.gets(c, body, line)
        if a.v != self.OK: return a
        return a if any(st["k"] == "call" and tail(st["f"]) in ("clone", "upgrade", "downgrade") for _, st in steps(body, line)) else self.no("no clone is made here", "act")

    def move_noclone(self, c, body, line):
        for at, st in steps(body, line):
            if st["k"] == "call" and tail(st["f"]) in ("clone", "downgrade", "upgrade"):
                t = kind_of(body.locals[st["to"][0]]["ety"]) if not st["to"][1] else ""
                if re.search(r"(^|::)(Rc|Arc|Weak)<", t) or not t: return self.yes()
                return self.no(f"`{t}` is cloned as a whole", "act")
        return self.open("no clone in rustc's code here")

    # -- drops -------------------------------------------------------------
    def leaving(self, body, line):
        """The end of scopes on this line: steps `dead` and `drop` [(point, step)].
        A way that leaves by `return`, `?` or `break` ends them all at once."""
        key = ("leaving", line, body.view)
        if key not in body._flow:
            body._flow[key] = [((b, i), st) for b in sorted(body.real) for i, st in enumerate(body.steps(b))
                               if st["k"] in ("dead", "drop") and body.sees((b, i)) and self.p.ends_on(body, (b, i), line)]
        return body._flow[key]

    def ending(self, body, x, line):
        """(places of x, the points before x's scope ends on this line, its drops)"""
        ps = self.find(body, x, line)
        roots = {p[0] for p in ps}
        ending = {st["l"] if st["k"] == "dead" else st["p"][0] for _, st in self.leaving(body, line)}
        if ps and not roots & ending and re.fullmatch(r"\w+", x):
            # `} else if let Ok(x) = …`: of two variables of one name, the one that ends here is meant.
            same = sorted({q for n, q, *_ in body.names if n == x and q[0] in ending})
            if same: ps, roots = same, {q[0] for q in same}
        ends = [(at, st) for at, st in self.leaving(body, line) if (st["l"] if st["k"] == "dead" else st["p"][0]) in roots and not st.get("replace")]
        drops = [at for at, st in ends if st["k"] == "drop"]
        if not ends and roots and all(1 <= r <= body.args for r in roots):
            # Parameters end with the function: rustc writes no step for one that needs no drop.
            ends = [((b, len(body.blocks[b]["st"])), body.blocks[b]["t"]) for b in sorted(body.real) if body.blocks[b]["t"]["k"] == "return" and body.sees((b, len(body.blocks[b]["st"])))]
            if line != body.hi and not self.out_of(body, line): ends = []
        return ps, ends, drops

    def out_of(self, body, line):
        src = self.p.src
        if not re.search(r"\?", src.rows[line - 1]) and not any(src.clean.count("\n", 0, m.start()) < line <= src.clean.count("\n", 0, src.closes(m.end())) + 1 for m in re.finditer(r"\b(return|break|continue)\b", src.clean)): return False
        return any(self.p.jump(body, at) == -1 for at, st in steps(body, line, False) if st["k"] not in ("dead", "drop"))

    def states(self, body, p, ats, line=None):
        """States of p at these points; on a way that leaves, only those it brings from its own line."""
        out = set()
        for at in ats:
            away = {s for l, s in self.p.exits(body).get(at, ()) if l == line} if line else set()
            if not away: out |= body.fates(p).get(at, set()); continue
            body.fates(p)
            away = away - body._flow["never", tup(p)] or away      # (`let r = Ok(s)`: no program comes from its `Err` arm)
            seen, todo = set(), [(s, x) for s in away for x in body.fates(p).get(s, ())]
            while todo:
                x = q, s = todo.pop()
                if x in seen: continue
                seen.add(x)
                if q == at: out.add(s); continue
                if q[1] >= len(body.steps(q[0])): todo += [((m, 0), s) for m in body.edges(q[0])]; continue
                if body.steps(q[0])[q[1]]["k"] not in ("dead", "drop", "nop", "goto", "fake", "live", "assign", "call"): continue
                todo.append(((q[0], q[1] + 1), (*body._fate(s[:2], body.steps(q[0])[q[1]], q, p), s[2])))
        return out

    def stays(self, c, body, line, ps, ends):
        """`let n = look()?;`: wallet goes out of scope on this row only where `?`
        leaves; a way goes on from here with wallet still there."""
        if body.view is not None or c.may or c.k.get("when") or not ends: return False
        roots, over = {p[0] for p in ps}, {at for at, _ in ends}
        done = {(b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "dead" and st["l"] in roots} - over
        if body.steps(ends[0][0][0])[ends[0][0][1]]["k"] == "return":
            # (A parameter ends with the function: does a way go on to other rows first?)
            if line == body.hi: return False
            done = {(b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] not in ("dead", "drop", "return", "goto", "nop", "live", "fake") and st["s"][0] > line}
        # (The steps of this row itself, those before its own ends: from there past all of them to another end of x.)
        seen, todo = set(), [at for at, st in steps(body, line, False) if st["k"] not in ("dead", "drop", "nop", "goto", "live", "fake") and at not in over and st["s"][0] == st["s"][2] == line and not (st["k"] == "assign" and self.p.src.rows[line - 1][st["s"][1]:st["s"][3]].strip() in ("}", ";", "};"))]
        while todo:
            at = todo.pop()
            if at in seen or at in over: continue
            seen.add(at)
            if at in done: return True
            sts = body.steps(at[0])
            if at[1] >= len(sts): todo += [(m, 0) for m in body.edges(at[0])]; continue
            if sts[at[1]]["k"] == "live" and sts[at[1]]["l"] in roots: continue
            todo.append((at[0], at[1] + 1))
        return False

    def drop_scope(self, c, body, line, dropped=False):
        x = c.k["x"]
        ps, ends, _ = self.ending(body, x, line)
        if not ps: return self.open(f"{x} is no variable here")
        if c.k.get("z"):
            zs = self.find(body, c.k["z"], line)
            if zs and not any(prefix(z, p) or z[0] == p[0] for z in zs for p in ps): return self.no(f"{x} is no part of {c.k['z']}", "part")
        if self.stays(c, body, line, ps, ends): return self.no(f"on a way that goes on from L{line} {x} is still in scope", "paths")
        if ends or not dropped and any(st["k"] == "dead" and st["l"] in {p[0] for p in ps} and st["s"][2] == line for b, bl in enumerate(body.blocks) if b in body.real and body.sees((b, 0)) for st in bl["st"]): return self.yes()      # (also if every way leaves before: rustc's own end of the scope)
        if body.name in self.p.nested and any(p[0] == 1 for p in ps): return self.open("a captured variable")
        if any(st["k"] == "call" and not body.edges(at[0]) for at, st in steps(body, line)): return self.open("this line panics: what it drops isn't in rustc's code of the ways a program takes")
        if all(1 <= p[0] <= body.args for p in ps) and body.view is None and line != body.hi: return self.no(f"the parameter {x} ends with the function, on L{body.hi}", "scope")
        if not any(st["k"] == "dead" and st["l"] in {p[0] for p in ps} for bl in body.blocks for st in bl["st"]): return self.open(f"rustc's code has no end for {x}")
        if body.view is not None and any(l > line for _, l in self.ways_end(body, ps, line)): return self.open("on this way its scope ends further down")
        out = self.leaps_out(body, ps, line)
        if out: return self.yes()
        if out is None: return self.open("rustc's code has no step of this row: the way out begins on another one")
        rows = sorted({st["s"][2] for bl in body.blocks for st in bl["st"] if st["k"] == "dead" and st["l"] in {p[0] for p in ps}})
        return self.no(f"{x}'s scope ends on L{', L'.join(map(str, rows))}, not on L{line}", "scope")

    def leaps_out(self, body, ps, line):
        """`None => continue,`: from this row on, x's scope ends before any other row does something."""
        if not re.search(r"\b(continue|break|return)\b", self.p.src.rows[line - 1]): return False
        roots, todo, seen = {p[0] for p in ps}, [(b, 0) for b, bl in enumerate(body.blocks) if b in body.real and any(st["s"][0] == st["s"][2] == line for st in body.steps(b)[-1:])], set()
        if not todo and not any(st["s"][0] == line and st["k"] != "live" for b in body.real for st in body.steps(b)): return None
        over = bool(todo)
        while todo:
            at = todo.pop()
            if at in seen: continue
            seen.add(at); sts = body.steps(at[0])
            if at[1] >= len(sts):
                if not body.edges(at[0]): return False
                todo += [(m, 0) for m in body.edges(at[0])]; continue
            st = sts[at[1]]
            if st["k"] == "dead" and st["l"] in roots: continue
            if st["k"] in ("assign", "call", "switch") and not st["s"][0] <= line <= st["s"][2]: return False
            todo.append((at[0], at[1] + 1))
        return over

    def ways_end(self, body, ps, line):
        """[(step, row)]: where the scope of ps ends on the ways shown."""
        return [((b, i), l) for b in sorted(body.real) for i, st in enumerate(body.steps(b)) if st["k"] == "dead" and st["l"] in {p[0] for p in ps} and body.sees((b, i))
                for l in ({l for l, _ in self.p.exits(body).get((b, i), ())} or {st["s"][2]})]

    def left(self, body, p, state):
        """Of a value in this state (see `Body.fates`): "all", "none", "part"
        (something that needs a drop is left), "empty" (a `None`: nothing in it), None (can't tell)."""
        if state[0] != "init": return "none"
        fields = body.locals[p[0]].get("parts")
        if fields and p[1]: fields = [f[len(p[1]):] for f in fields if tuple(f[:len(p[1])]) == p[1]] or None
        known = dict(state[2])
        if fields: fields = [f for f in fields if not any(e.startswith("@") and known.get(tuple(f[:i]), e[1:]) != e[1:] for i, e in enumerate(f))]
        if not state[1]: return "empty" if known and fields == [] else "all"
        if fields is None: return None
        gone = [index(m[0])[1][len(p[1]):] for m in state[1]]
        rest = [f for f in fields if not any(tuple(f[:len(g)]) == tuple(g[:len(f)]) and len(g) <= len(f) for g in gone)]
        if any(len(g) > len(f) and tuple(g[:len(f)]) == tuple(f) for g in gone for f in rest): return None
        return "part" if rest else "none"

    def drop_dropped(self, c, body, line, x=None):
        x = x or c.k["x"]
        ps, ends, drops = self.ending(body, x, line)
        if not ps: return self.open(f"{x} is no variable here")
        if not ends: return self.drop_scope(c.bare(x=x, z=""), body, line, True)
        if self.stays(c, body, line, ps, ends): return self.no(f"on a way that goes on from L{line} {x} is still in scope", "paths")
        l = self.local(body, ps)
        if "impl " in l["ety"]: return self.open("what the hidden type holds isn't written")
        if not ps[0][1] and not l["drop"]: return self.no(f"a `{kind_of(l['ety'])}` needs no drop", "drop")
        if not drops: return self.open("rustc's code has no drop step here")
        want = c.k.get("parts")
        targets = [q for part in names(want) for q in self.find(body, part, line)] if want else ps
        if not targets: return self.open(f"{want} is no place rustc's code names")
        for p in targets:
            ss = {self.left(body, p, s) for s in self.states(body, p, drops, line)}
            if ss <= {"all", "empty"}: continue
            if ss == {"none"} or ss == {"none", "empty"}: return self.no(f"{x} moved out before: nothing is dropped", "drop")
            if "none" in ss and "all" in ss: return self.no(f"{x} moved out on a path here: it is dropped on only some of the ways", "paths")
            if "part" in ss and not want: return self.no(f"a part of {x} moved out before: only the rest is dropped", "part")
            return self.open("what is left of it isn't clear")
        if c.k.get("t") and self.typed(body, ps, c.k["t"], line) is False: return self.no(f"{x} is a `{kind_of(l['ety'])}`, not a {c.k['t']}", "type")
        return self.yes()

    def moved_before(self, c, body, line, x, ats, lineno, all_of=True):
        ps = self.find(body, x, line)
        if not ps: return self.open(f"{x} is no variable here")
        # (A guard sees `x` through a reference of its own: that isn't the value.)
        ps = [p for p in ps if body.locals[p[0]]["drop"]] or ps
        ss = set().union(*[self.states(body, p, ats, line) for p in ps]) if ats else set()
        if not ss: return self.open("no way passes here")
        left = {self.left(body, p, s) for p in ps for s in self.states(body, p, ats, line)} - {"empty"}
        if not left and c.form != "nothing": return self.no(f"{x} is empty here, not moved", "drop")
        if "impl " in self.local(body, ps)["ety"] and left == {"all"}: return self.open("what the hidden type holds isn't written")
        if left == {"all"}: return self.no(f"{x} still has its value: it is dropped here", "drop") if self.local(body, ps)["drop"] else self.open(f"{x} needs no drop")
        if "all" in left: return self.no(f"{x} still has its value on a path here", "paths")
        if "part" in left: return self.no(f"a part of {x} is left, and dropped", "part")
        if None in left: return self.open("what is left of it isn't clear")
        if lineno:
            at = {m[1] for s in ss for m in s[1]}
            if at and not any(int(lineno) in self.J.lines(body, a) or self.J.spans(body, a, int(lineno)) for a in at): return self.no(f"it moved out on L{', L'.join(sorted({str(body.steps(a[0])[a[1]]['s'][0]) for a in at}))}", "place")
        return self.yes()

    def drop_itsmoved(self, c, body, line):
        ps, ends, drops = self.ending(body, c.k["x"], line)
        if not ends: return self.old_state(c, body, line, c.k.get("l"))
        return self.moved_before(c, body, line, c.k["x"], drops or [at for at, _ in ends], c.k.get("l"))
    drop_nothing = drop_novalue = drop_itsmoved

    def drop_notdropped(self, c, body, line):
        ps, ends, drops = self.ending(body, c.k["x"], line)
        return self.moved_before(c, body, line, c.k["x"], drops or [at for at, _ in ends] or [at for at, _ in self.leaving(body, line)], c.k.get("l"))

    def drop_before(self, c, body, line):
        ats = [at for at, _ in self.leaving(body, line)] or self.p.points(body, line)[0]
        for part in names(c.k["parts"]):
            ps = self.find(body, part, line)
            if not ps: return self.open(f"{part} is no place rustc's code names")
            roots = {p[0] for p in ps}
            mine = [at for at in ats if (lambda st: (st.get("l") if st["k"] == "dead" else st["p"][0] if st["k"] == "drop" else None) in roots)(body.steps(at[0])[at[1]] if at[1] < len(body.steps(at[0])) else {"k": ""})] or ats
            ss = set().union(*[self.states(body, p, mine, line) for p in ps])
            if not ss: return self.open("no way passes here")
            if any(s[0] == "init" and not s[1] for s in ss): return self.no(f"{part} still has its value" + (" on a path here" if any(s[0] != "init" for s in ss) else ""), "drop")
        return self.yes()
    def drop_emptybox(self, c, body, line): return self.drop_before(c, body, line)

    def drop_rest(self, c, body, line):
        x = c.k["x"]
        ps, ends, drops = self.ending(body, x, line)
        if not ps or not drops: return self.open("rustc's code has no drop step here")
        left = {self.left(body, p, s) for p in ps for s in self.states(body, p, drops, line)}
        if left == {"part"}: return self.yes()
        if left == {"none"}: return self.no(f"nothing of {x} is left", "drop")
        if left == {"all"}: return self.no(f"all of {x} is there: it is dropped as a whole", "drop") if not c.k.get("when") and body.view is None else self.yes("all of it is left")
        return self.open("what is left of it isn't clear")

    def drop_always(self, c, body, line):
        """"Its String is dropped here, but when c is true only what was left of it"."""
        x = c.k["x"]
        ps, ends, drops = self.ending(body, x, line)
        if not ps or not drops: return self.open("rustc's code has no drop step here")
        left = {self.left(body, p, s) for p in ps for s in self.states(body, p, drops, line)} - {"empty"}
        if None in left: return self.open("what is left of it isn't clear")
        if "none" in left: return self.no(f"on a path here nothing of {x} is left", "paths")
        if left == {"all"}: return self.no(f"all of {x} is there on every way", "drop")
        if left == {"part"}: return self.no(f"on no way all of {x} is there", "drop")
        if c.k.get("t") and self.typed(body, ps, c.k["t"], line) is False: return self.no(f"{x} is a `{kind_of(self.local(body, ps)['ety'])}`, not a {c.k['t']}", "type")
        return self.yes()

    def old_state(self, c, body, line, lineno=None):
        """The value a line overwrites: `drop` with a new value behind it."""
        x = c.k["x"]
        ps, ws = self.writes(body, x, line)
        if not ps or not ws: return self.open(f"{x} gets no new value here and its scope doesn't end here")
        # (`(a, a) = (b, c);`: told of each of the values it gets.)
        for at in {at for at, _ in ws} if len({at for at, _ in ws}) > 1 else ():
            a = self.moved_before(c, body, line, x, [at], lineno)
            if a.v == self.OK: return a
        return self.moved_before(c, body, line, x, [at for at, _ in ws], lineno)

    def overwritten(self, body, x, line):
        ps = self.find(body, x, line)
        ats = [at for at, st in steps(body, line) if st["k"] == "drop" and st["replace"] and any(overlap(tup(st["p"]), p) for p in ps)]
        return ps, ats, {self.left(body, tup(body.steps(at[0])[at[1]]["p"]), s) for at in ats for s in self.states(body, tup(body.steps(at[0])[at[1]]["p"]), [at])}

    def drop_old(self, c, body, line):
        ps, ats, left = self.overwritten(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        if not ats:
            if any(st["k"] == "drop" for _, st in steps(body, line)): return self.open("rustc's code drops something else here")
            return self.no(f"no old value of {c.k['x']} is dropped on L{line}", "drop") if self.writes(body, c.k["x"], line)[1] else self.open(f"{c.k['x']} gets no new value here")
        if left <= {"all", "empty"}: return self.yes()
        if left == {"none"}: return self.no(f"{c.k['x']} moved out before: there is no old value", "drop")
        if "none" in left: return self.no(f"on a path here {c.k['x']} has no old value", "paths")
        return self.open("what is left of it isn't clear")

    def drop_oldbehind(self, c, body, line):
        """"This line changes *r through r. The old value is dropped"."""
        r = c.k.get("r")
        ps = self.find(body, r, line) if r else []
        put = [(at, st) for at, st in steps(body, line) if st.get("replace") and st["k"] == "drop" and "*" in st["p"][1]]
        mine = [x for x in put if any(prefix(p, tup(x[1]["p"])) for p in ps)] or put
        if mine:
            left = {self.left(body, tup(st["p"]), s) for at, st in mine for s in self.states(body, tup(st["p"]), [at])}
            self.hit |= {at for at, _ in mine}
            return self.no("what it points to moved out before: there is no old value", "drop") if left and left <= {"none"} else self.yes()
        wrote = [st for _, st in steps(body, line) if st["k"] in ("assign", "call") and st.get("to") and "*" in st["to"][1]]
        if wrote: return self.no(f"rustc's code drops no old value on L{line}", "drop")
        return self.open("no write through a reference in rustc's code here")

    def drop_oldmoved(self, c, body, line):
        ps, ats, left = self.overwritten(body, c.k["x"], line)
        for at in ats if len(ats) > 1 else ():
            a = self.moved_before(c, body, line, c.k["x"], [at], c.k.get("l"))
            if a.v == self.OK: return a
        if ats: return self.moved_before(c, body, line, c.k["x"], ats, c.k.get("l"))
        return self.old_state(c, body, line, c.k.get("l"))

    def drop_oldmaybe(self, c, body, line):
        ps, ats, left = self.overwritten(body, c.k["x"], line)
        return self.some(c, left, ats)

    def some(self, c, left, ats):
        if not ats: return self.open("rustc's code has no drop step here")
        # (A `None` is a value too, if on every other way there is none.)
        left = {"all" if x == "empty" else x for x in left} if left <= {"empty", "none"} else left - {"empty"}
        if left == {"all"}: return self.no(f"{c.k['x']} has its value on every way: it is always dropped", "drop")
        if left == {"none"}: return self.no(f"{c.k['x']} has no value on any way: nothing is dropped", "drop")
        return self.yes() if {"all", "none"} <= left else self.open("what is left of it isn't clear")

    def drop_stillmaybe(self, c, body, line):
        ps, ends, drops = self.ending(body, c.k["x"], line)
        # (`if let Some(w) = o && w.len() > 1 { drop(w); }`: the way that fails the second test drops w on the row of the `}` too.)
        drops = drops and sorted({*drops, *((b, i) for b in body.real for i, st in enumerate(body.steps(b)) if st["k"] == "drop" and st["s"][2] == line and st["p"][0] in {p[0] for p in ps} and not st.get("replace") and body.sees((b, i)))})
        a = self.some(c, {self.left(body, p, s) for p in ps for s in self.states(body, p, drops, line)}, drops)
        # (That a variant known here rules a way out isn't what "if it still has its value" speaks of.)
        plain = {s[0] == "init" and not s[1] for p in ps for at in drops for s in body.status(p).get(at, ())} if a.v == self.NO and body.view is None else set()
        return self.yes() if plain == {True, False} else a

    def drop_oldnone(self, c, body, line):
        """"There is nothing to drop": its type needs none, or it has no value."""
        ps, ats, left = self.overwritten(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        if not ats or left <= {"none", "empty"}: return self.yes()
        return self.no(f"the old value of {c.k['x']} is dropped on L{line}", "drop") if left <= {"all"} else self.open("what is left of it isn't clear")

    def drop_oldempty(self, c, body, line):
        """"The old one was empty": a variant without a value."""
        ps, ats, left = self.overwritten(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        if not ats or left <= {"none", "empty"}: return self.yes()
        return self.open("which variant it was isn't clear")

    def drop_oldrest(self, c, body, line):
        ps, ats, left = self.overwritten(body, c.k["x"], line)
        if not ps or not ats: return self.open("rustc's code has no drop step here")
        if left == {"part"}: return self.yes()
        if left == {"all"}: return self.no(f"all of {c.k['x']} is there: the old value is dropped as a whole", "drop")
        if left == {"none"}: return self.no(f"nothing of {c.k['x']} is left", "drop")
        return self.open("what is left of it isn't clear")

    def drop_oldparts(self, c, body, line):
        ats = [at for at, st in self.writes(body, c.k["x"], line)[1]]
        for x in names(c.k["parts"]):
            ps = self.find(body, x, line)
            if not ps or not ats: return self.open(f"{x} is no place rustc's code names here")
            ss = set().union(*[self.states(body, p, ats) for p in ps])
            if ss and all(s[0] == "init" and not s[1] for s in ss): return self.no(f"{x} still has its value", "drop")
        return self.yes()

    def drop_leftmaybe(self, c, body, line):
        """"If anything is left of it, that is dropped here"."""
        ps, ends, drops = self.ending(body, c.k["x"], line)
        left = {self.left(body, p, s) for p in ps for s in self.states(body, p, drops, line)}
        left = {"all" if x == "empty" else x for x in left} if left == {"empty", "none"} else left - {"empty"}
        if not drops: return self.open("rustc's code has no drop step here")
        if left == {"all"}: return self.no(f"{c.k['x']} has its value on every way: it is always dropped", "drop")
        if left == {"none"}: return self.no(f"{c.k['x']} has no value on any way: nothing is dropped", "drop")
        return self.yes() if len(left) > 1 and None not in left else self.open("what is left of it isn't clear")

    def drop_onlythis(self, c, body, line):
        ps = self.find(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        l = self.local(body, ps)
        return self.yes() if l["ref"] or not l["drop"] else self.no(f"{c.k['x']} owns a value: that ends too", "drop")

    def drop_generic(self, c, body, line):
        ps = self.find(body, c.k["x"], line)
        if not ps: return self.open("no variable is named")
        t = kind_of(self.local(body, ps)["ety"])
        if re.search(r"(^|[<( ,])(impl |[A-Z]\w{0,2}\b(?!::))|dyn |\bas\b", t): return self.yes()
        return self.no(f"`{t}` {'always' if self.local(body, ps)['drop'] else 'never'} needs a drop", "drop")

    def hidden(self, c, body, line):
        """Values without a name that end on this line: [(what is left of it, does its type fit)]."""
        out = []
        ends = {at: st for at, st in self.leaving(body, line) + [x for x in steps(body, line) if x[1]["k"] in ("dead", "drop")]}
        dropped = {st["p"][0] for st in ends.values() if st["k"] == "drop"}
        for at, st in ends.items():
            l = st["l"] if st["k"] == "dead" else st["p"][0]
            if body.shown((l, ())) or st["k"] == "dead" and l in dropped: continue
            fit = is_type(self.p.src, body.locals[l]["ety"], c.k["t"])
            if fit is not False: out.append(({self.left(body, (l, ()), s) for s in self.states(body, (l, ()), [at], line)} if st["k"] == "drop" else {"none"}, fit))
        return out

    def drop_tempempty(self, c, body, line):
        got = self.hidden(c, body, line)
        if any(left <= {"none", "empty"} for left, _ in got): return self.yes()
        if got and all(left == {"all"} and fit for left, fit in got): return self.no(f"the hidden {c.k['t']} still has its value: it is dropped here", "drop")
        return self.open("no hidden value of this type ends here in rustc's code")

    def drop_templeft(self, c, body, line):
        got = self.hidden(c, body, line)
        if any(len(left - {"empty"}) > 1 for left, _ in got): return self.yes()
        if got and all(left == {"all"} and fit for left, fit in got): return self.no(f"the hidden {c.k['t']} has its value on every way", "drop")
        return self.open("what is left of it isn't clear")

    def drop_temppart(self, c, body, line):
        got = self.hidden(c, body, line)
        if any("part" in left or "none" in left for left, _ in got): return self.yes()
        if got and all(left == {"all"} and fit for left, fit in got): return self.no(f"nothing of the hidden {c.k['t']} moved out", "drop")
        return self.open("what is left of it isn't clear")

    def temporary(self, c, body, line):
        """A value without a name of this type is there on this line."""
        fit = [is_type(self.p.src, body.locals[tup(st["to"])[0]]["ety"], c.k["t"]) for _, st in steps(body, line) if st.get("to") and not body.shown(tup(st["to"]))]
        fit += [f for _, f in self.hidden(c, body, line)]
        if any(fit): return self.yes()
        return self.open("no hidden value of this type in rustc's code here")
    drop_temphere = drop_tempmaybe = temporary

    def drop_temponly(self, c, body, line):
        """"This temporary String exists only when c is true": a hidden value that is there now."""
        pts = self.p.points(body, line)[0]
        ls = [n for n, l in enumerate(body.locals) if n and not body.shown((n, ())) and is_type(self.p.src, l["ety"], c.k["t"])]
        if not pts or not ls: return self.open("no hidden value of this type in rustc's code here")
        if any(all(any(s[0] == "init" for s in body.status((n, ())).get(q, ())) for q in pts) for n in ls): return self.yes()
        return self.open("no hidden value of this type is there on every way")

    def drop_temporary(self, c, body, line):
        t = c.k["t"]
        if c.k.get("rest"): return self.drop_temppart(c, body, line)
        ls = {(st["l"] if st["k"] == "dead" else st["p"][0], st["k"], at) for at, st in self.leaving(body, line) + [x for x in steps(body, line) if x[1]["k"] in ("dead", "drop")]}
        ls = [(l, k, at) for l, k, at in ls if not body.shown((l, ()))]
        fit, gone = [], False
        for l, k, at in ls:
            if k == "dead" and (body.locals[l]["drop"] or t in ("value", "result")): continue
            f = is_type(self.p.src, body.locals[l]["ety"], t)
            if f and k == "drop" and {self.left(body, (l, ()), s) for s in self.states(body, (l, ()), [at], line)} == {"none"}: gone = True; continue
            fit.append(f)
        if any(fit): return self.yes()
        if gone: return self.no(f"the {t} moved out before: nothing is dropped", "drop")
        if not ls or None in fit: return self.open("no hidden value ends here in rustc's code")
        return self.no(f"no hidden {t} is dropped on L{line}", "drop")

    # -- what a line does --------------------------------------------------
    def reason_reads(self, c, body, line):
        seen = written = False
        for x in names(c.k["x"]):
            ps = self.find(body, x, line)
            if not ps: return self.open(f"{x} is no variable here")
            for at, st in steps(body, line, False):
                for m, p in operands(st):
                    if not any(overlap(p, q) for q in ps): continue
                    if m == "mut" and "*" not in p[1] or m == "mut" and body.locals[p[0]]["ref"] != "shared": return self.no(f"{x} is lent mutably on L{line}", "act")
                    if m == "move" and any(prefix(q, p) for q in ps): return self.no(f"{x} moves on L{line}", "mode")
                    seen = True
                if st.get("to") and any((prefix(tup(st["to"]), q) and "*" not in q[1][len(st["to"][1]):] or prefix(q, tup(st["to"]))) and any(s[0] == "init" for s in body.status(q).get(at, ())) for q in ps) and st["k"] in ("assign", "call"):
                    # (`*self = Self { x: self.x + 1 }`: `self.x` is only read, what changes is the whole.)
                    if seen and all(len(st["to"][1]) < len(q[1]) for q in ps): continue
                    written = x
        if written and not (seen and c.k.get("also")): return self.no(f"{written} is written on L{line}", "act")
        return self.yes() if seen else self.open("rustc's code reads it nowhere on this line")

    def reason_calls(self, c, body, line):
        f = c.k["f"]
        # (What a macro calls is not what the line calls.)
        calls = [st for _, st in steps(body, line) if st["k"] == "call" and (not st["s"][4] or f.endswith("!"))]
        mine = self.find(body, f, line) if re.fullmatch(r"[A-Za-z_][\w.]*( from L\d+)?", f) else []
        by = [self.callee(body, at, st) for at, st in steps(body, line) if st["k"] == "call" and (st["fop"][0] != "const" or re.search(r"::call(_mut|_once)?$", st["f"]))]
        if mine and by and all(who and not any(overlap(p, q) for p in mine for q in who) for who in by): return self.no(f"L{line} calls {', '.join(sorted({body.shown(q) or '?' for who in by for q in who}))}, not {f}", "act")
        if any(tail(st["f"]) == tail(f) or (st["fop"][0] != "const" or re.search(r"::call(_mut|_once)?$", st["f"])) and (f == "the closure" or self.find(body, f, line)) or f.endswith("!") and st["s"][4] for st in calls): return self.yes()
        return self.open("inside a closure") if self.elsewhere(body, f, line) else self.no(f"L{line} calls {', '.join(tail(s['f']) for s in calls) or 'nothing'}, not {f}", "act")

    def callee(self, body, at, st):
        """The variable whose closure this step calls: {place}, empty if it isn't clear."""
        if st["fop"][0] != "const": o = tup(st["fop"][1])
        elif re.search(r"::call(_mut|_once)?$", st["f"]) and st["ops"] and st["ops"][0][0] != "const": o = tup(st["ops"][0][1])
        else: return set()
        if body.shown(o): return {o}
        return {d[1] for d in behind(body, o, at, 0) if d[0] in ("ref", "var") and body.shown(d[1])}

    def changed(self, body, ps, line):
        """Steps that write into one of these places, or lend it mutably."""
        out = []
        for at, st in steps(body, line):
            # (Its first value is no change.)
            if st["k"] in ("assign", "call") and st.get("to") and any(overlap(tup(st["to"]), p) and any(s[0] != "none" for s in body.status(p).get(at, ())) for p in ps): out.append(at)
            if any(m == "mut" and any(overlap(q, p) for p in ps) for m, q in operands(st)): out.append(at)
        return out

    def reason_mustmut(self, c, body, line):
        ps = self.find(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        if not self.changed(body, ps, line): return self.open("inside a closure") if self.elsewhere(body, c.k["x"], line) else self.no(f"nothing changes {c.k['x']} on L{line}", "act")
        qs = [p for p in self.find(body, c.k["y"], line) if not p[1]]
        if qs and not any(body.locals[p[0]]["mut"] for p in qs): return self.no(f"{c.k['y']} isn't declared mut, and rustc accepts it", "state")
        return self.yes()

    def through(self, body, r, line):
        ps = self.find(body, r, line)
        return ps, [at for at in self.changed(body, [(p[0], p[1] + (() if "*" in p[1] else ("*",))) for p in ps], line)]

    def reason_changesthat(self, c, body, line):
        ps, at = self.through(body, c.k["r"], line)
        if not ps: return self.open(f"{c.k['r']} is no variable here")
        if at: return self.yes()
        return self.open("done inside a call") if any(m == "move" and any(overlap(q, p) for p in ps) for _, st in steps(body, line) for m, q in operands(st)) or self.elsewhere(body, "", line) else self.no(f"nothing is written through {c.k['r']} on L{line}", "act")

    def reason_changes(self, c, body, line):
        if c.k.get("r"):
            a = self.reason_changesthat(c, body, line)
            if a.v != self.OK: return a
            here = [at for at in until.on_line(body, line)]
            xs = names(c.k["x"])
            # ("changes front[index] through front": its own part, whatever front borrows.)
            if all(re.search(rf"(?:^|of ){re.escape(c.k['r'])}(?=[.\[]|$)", x) for x in xs): return a
            b = self.J.targets(body, c.k["r"], xs, None, line, here, False)
            return a if b.v != self.NO else b
        ps = [p for x in names(c.k["x"]) for p in self.find(body, x, line)]
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        if self.changed(body, ps, line): return self.yes()
        # (A cell is changed through a shared borrow.)
        if any(m == "shared" and any(overlap(q, p) for p in ps) for _, st in steps(body, line) for m, q in operands(st)) and any(st["k"] == "call" and tail(st["f"]) in ("deref_mut", "set", "replace", "take", "swap", "store", "lock", "write", "borrow_mut", "get_or_insert_with", "fetch_add") for _, st in steps(body, line)): return self.yes()
        return self.open("not in rustc's code of this function") if self.elsewhere(body, c.k["x"], line) or self.lent_out(body, ps, line) else self.no(f"nothing changes {c.k['x']} on L{line}", "act")

    def reason_lazybody(self, c, body, line):
        ps = self.find(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no variable here")
        t = self.local(body, ps)["ety"]
        return self.yes() if "{closure" in t or "{async" in t or "Fn" in t else self.no(f"{c.k['x']} is a `{kind_of(t)}`: no closure", "type")

    def reason_unused(self, c, body, line):
        anew = bool(c.k.get("anew"))
        ps = self.find(body, c.k["x"], line)
        pts = c.k.get("way") or self.p.points(body, line)[0]
        # (Beside a `match`: behind an arm's own code, not on the way to the next pattern.)
        arms = [a[3] for x in fork.tests(self.p.src) for a in x.arms if self.p.src.clean.count("\n", 0, a[3][1]) + 1 == line]
        if arms: pts = [at for at in pts if any(p and at == a and any(lo <= self.p.off(body, p) < hi for lo, hi in arms) for p, r, a, *_ in self.p.pairs(body))] or pts
        if not ps or not pts: return self.open(f"{c.k['x']} is no variable here" if not ps else "no way passes here")
        if anew and until.written_on(body, ps, line):
            # ("with this value": the one it had before this line gives it another)
            first = until.coming(self.p, body, line)
            if first: pts = first
        again = [until.used_again(body, p, [at], anew) for at in pts for p in ps]
        again = [a for a in again if a]
        if not again: return self.yes()
        if not any(until.used_again(body, p, [at], anew, None, False) for at in pts for p in ps): return self.open("only `let _ = …` names it again, which reads nothing")
        return self.no(f"{c.k['x']} is used again on L{again[0]}" + ("" if len(again) == len(pts) * len(ps) else ", on one of the ways"), "state" if len(again) == len(pts) * len(ps) else "paths")

    # -- a sentence that names no change -------------------------------------
    def reason_onlyref(self, c, body, line):
        ps = self.find(body, c.k.get("x") or "?", line)
        if not ps: return self.open("which reference is meant isn't clear")
        l = self.local(body, ps)
        t = part_type(l["ety"], ps[0][1])
        if t is None or "impl " in t: return self.open("the type of the part isn't known")
        return self.yes() if t.startswith("&") else self.no(f"{c.k['x']} is a `{t}`, no reference", "type")

    def reason_behind(self, c, body, line):
        """"*r belongs to the value it points to"."""
        ps = self.find(body, c.k["x"], line)
        if not ps: return self.open(f"{c.k['x']} is no place rustc's code names")
        if any("*" in p[1] for p in ps): return self.yes()
        return self.no(f"{c.k['x']} is no value behind a reference", "part") if not any(body.locals[p[0]]["ref"] for p in ps) else self.open("the reference itself")

    def reason_loopitems(self, c, body, line):
        """"The loop takes its items from this iterator"."""
        end, _ = c.k["mark"]
        if end.startswith("(temporary"):
            # (The hidden iterator of a `for` this row belongs to.)
            row = lambda o: self.p.src.clean.count("\n", 0, o) + 1
            return self.yes() if any(x.kind == "for" and row(x.at) <= line <= row(x.end - 1) for x in fork.tests(self.p.src)) else self.no(f"L{line} belongs to no `for` loop", "act")
        ps = self.find(body, end, line)
        if not ps: return self.open(f"{end} is no variable here")
        for _, st in steps(body.whole, line, every=True):
            if st["k"] == "call" and tail(st["f"]) in ("into_iter", "next"): return self.yes()
        return self.open("no loop's iterator in rustc's code here")

    def reason_noname(self, c, body, line):
        rows = self.p.src.rows[body.lo - 1:body.hi]
        if any(re.search(r"[(,|]\s*(mut )?_\s*[:,|)]", r) for r in rows): return self.yes()
        # (`fn part((ref a, b): (String, i32))`: a pattern, only its parts have names.)
        if any(not any(q == (n, ()) for _, q, *_ in body.names) for n in range(1, body.args + 1)): return self.yes()
        return self.no("the function has no parameter called `_`", "scope")

    def reason_static(self, c, body, line):
        m = re.search(rf"\bstatic\s+(mut\s+)?{re.escape(c.k['x'])}\b", self.p.src.clean)
        if not m: return self.open(f"no `static {c.k['x']}` in the source")
        ext = any(re.search(r"\bextern\b[^;{}]*$", self.p.src.clean[:a]) and a < m.start() < b for a, b, _ in self.p.src.blocks)
        return self.yes() if ext == bool(c.k.get("outside")) else self.no(f"{c.k['x']} is {'' if ext else 'not '}from outside the program", "scope")

    def reason_never(self, c, body, line):
        b = body.whole
        # (The steps `for` stands for span its whole body: they are its head's.)
        head = lambda s: s[4] and s[0] < line and re.search(r"\b(for|while)\b", self.p.src.rows[s[0] - 1])
        on = [at for at, st in steps(b, line, False) if st["k"] not in ("nop", "goto", "live", "dead", "return") and not head(st["s"])]
        turn = re.search(r"\belse\b", self.p.src.rows[line - 1])
        if turn and re.match(r"\s*\}", self.p.src.rows[line - 1]):
            # (`} else {`: the brace belongs to the way before.)
            behind = self.p.src.offset(line, turn.start())
            on = [at for at in on if self.p.off(b, at) > behind and b.steps(at[0])[at[1]]["k"] != "drop"]
            if not on: return self.open("no step of its own on this row")
        a, z = (c.k.get("lane") or c.k.get("rows") or (line, line))[:2]
        if c.k.get("lane") or z > a + 1:
            # A lane: does any way of the program go from its first row to its last?
            return self.open("some way of the program goes from its first row to its last: maybe another lane's") if self.p.straight(b, a, z) else self.yes()
        if any(at[0] not in taken(b) for at in on): return self.yes("the test before it is a constant")
        return self.no("a program can come to this line", "act") if on else self.yes()


def goes(body, b):
    """Where a program goes on from this block: a test of a constant goes one way."""
    t, go = body.blocks[b]["t"], body.edges(b)
    if t["k"] == "switch":
        v = t["on"][1] if t["on"][0] == "const" else next((st["v"]["ops"][0][1] for st in reversed(body.blocks[b]["st"]) if st["k"] == "assign" and st["to"] == t["on"][1] and st["v"]["r"] == "use" and st["v"]["ops"][0][0] == "const"), None)
        if v in ("const true", "const false"):
            to = next((n for x, n in t["vals"] if str(x) == ("1" if v == "const true" else "0")), t.get("otherwise"))
            if to in go: return [to]
        # (Every variant told: the `otherwise` way is there for no value.)
        read = next((st["v"] for st in reversed(body.blocks[b]["st"]) if t["on"][0] != "const" and st["k"] == "assign" and st["to"] == t["on"][1] and st["v"]["r"] == "read"), None)
        rest = t.get("otherwise")
        if read and read.get("variants") and {str(x) for x, _ in read["variants"]} <= {str(x) for x, _ in t["vals"]} and rest not in [n for _, n in t["vals"]]: return [n for n in go if n != rest] or go
    return go


def taken(body):
    """The blocks a program can come to if a test of a constant (`if true`) goes
    only the one way. (rustc's borrow check follows both.)"""
    if "taken" not in body._flow:
        seen, todo = set(), [0]
        while todo:
            b = todo.pop()
            if b in seen: continue
            seen.add(b)
            todo += goes(body, b)
        body._flow["taken"] = seen
    return body._flow["taken"]


def index(p): return (p[0], tuple("[]" if s.startswith("[") else s for s in p[1]))
