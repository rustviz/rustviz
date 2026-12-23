"""Conditions: "When c is true, …", "In the None arm on L4, …", "On each pass, …".

A condition of the text is looked up in the source (`tests`), which gives four
regions: where it is tested (T), where it holds (Y), where it doesn't (N), and
everything else (O: the way past, without a body of its own). `unfold` then
copies the control-flow graph so that every way keeps in mind how the test came
out the last time it was made. A `View` of that graph shows only the points
with (or without) the condition; the judge reads a view like any other body.

So "true on every way with the condition" is the plain claim on the view with
it, and "not also true without it" the plain claim on the view without it."""
import collections, copy, re
from .mir import Body

OPEN, SHUT = "([{", ")]}"


class Test:
    """One test in the source. ops: [(lo, hi, pattern or None, scrutinee or condition)]."""
    def __init__(self, kind, at, ops, body, other, end, arms=()):
        self.kind, self.at, self.ops, self.body, self.other, self.end, self.arms = kind, at, ops, body, other, end, arms


def squeeze(s): return re.sub(r",(?=[)}\]])", "", re.sub(r"\s+", "", re.sub(r"//[^\n]*", "", s)))


def tests(src):
    """Every `if`, `while`, `for`, `loop`, `match` and `let … else`, from the last to the first."""
    if hasattr(src, "_tests"): return src._tests
    t, close, out = src.clean, {a: b for a, b, _ in src.blocks}, {}
    text = src.text
    def skip(i): return close[i] + 1 if t[i] in OPEN and i in close else i + 1
    def eq(i): return t[i] == "=" and t[i + 1] not in "=>" and t[i - 1] not in "=!<>.+-*/%&|^"
    def head(i):
        """From behind the keyword to the body's brace: ([operands], brace)."""
        ops, lo, inside, pat, matches, eqat, either = [], i, False, None, 0, None, False
        def put(hi):
            if eqat: ops.append((lo, hi, text[pat:eqat].strip(), text[eqat + 1:hi].strip()))
            else: ops.append((lo, hi, None, text[lo:hi].strip()))
        while i < len(t):
            w = re.match(r"[A-Za-z_]\w*", t[i:]) if t[i].isalpha() and not (t[i - 1].isalnum() or t[i - 1] == "_") else None
            if w:
                if w[0] == "let": inside, pat = True, i + 3
                elif w[0] in ("match", "unsafe", "if"): matches += 1
                i += len(w[0]); continue
            c = t[i]
            if inside:
                if eq(i): inside, eqat = False, i; i += 1; continue
                i = skip(i); continue
            if c == "{":
                if matches: matches -= 1; i = skip(i); continue
                if not t[lo if eqat is None else eqat + 1:i].strip(): i = skip(i); continue        # (`a && { …; b } {`: an operand is still missing)
                if re.search(r"\|\s*$", t[:i]) and "|" in t[lo:i].strip()[:-1]: i = skip(i); continue     # a closure's body
                put(i)
                return (ops if not either else [(ops[0][0], i, None, text[ops[0][0]:i].strip())]), i
            if t.startswith("&&", i) and t[lo:i].strip(): put(i); lo, eqat, i = i + 2, None, i + 2; continue
            if t.startswith("||", i) and t[lo:i].strip(): either = True; i += 2; continue
            if c in ";" or c in SHUT: return None
            i = skip(i)
        return None
    for m in reversed(list(re.finditer(r"\b(if|while|for|loop|match|let)\b", t))):
        k, a = m[1], m.start()
        if k in ("if", "while"):
            if re.search(r"=>\s*$", t[:a]) is None and k == "if" and _guard(t, a, src): continue
            h = head(m.end())
            if not h or h[1] not in close: continue
            ops, b = h
            e, other = close[b] + 1, None
            n = re.match(r"\s*else\b\s*", t[e:]) if k == "if" else None
            if n:
                o = e + n.end()
                if o in out: other = (o, out[o].end)
                elif o in close: other = (o, close[o] + 1)
                if other: e = other[1]
            out[a] = Test(k, a, ops, (b, close[b] + 1), other, e)
        elif k == "loop":
            b = re.match(r"\s*\{", t[m.end():])
            if b and m.end() + b.end() - 1 in close: b = m.end() + b.end() - 1; out[a] = Test(k, a, [], (b, close[b] + 1), None, close[b] + 1)
        elif k == "for":
            g = re.compile(r"\bin\b").search(t, m.end())
            i = g.end() if g else None
            if not g or re.search(r"[;{]", re.sub(r"\{[^{}]*\}", "", t[m.end():g.start()])): continue       # (`impl T for U`, `for<'a>`)
            # (`for x in if c { a.iter() } else { b.iter() } {`: the braces of the list come first.)
            own = re.match(r"\s*(if\b|match\b|unsafe\b|\{)", t[i:])
            while i < len(t) and not (t[i] == "{" and not own and not re.search(r"\|\s*$", t[:i])):
                if t[i] == "{" and own and i in close:
                    n = re.match(r"\s*else\b(\s*if\b)?\s*", t[close[i] + 1:])
                    i = close[i] + 1 + (n.end() if n else 0)
                    if not n: own = None
                else: i = skip(i)
            if i in close: out[a] = Test(k, a, [(g.end(), i, text[m.end():g.start()].strip(), text[g.end():i].strip())], (i, close[i] + 1), None, close[i] + 1)
        elif k == "match":
            i = m.end()
            while i < len(t) and not (t[i] == "{" and not re.search(r"\b(unsafe|match\b[^{]*)\s*$", t[m.end():i])):
                if t[i] in ";" + SHUT: break
                i = skip(i)
            if i >= len(t) or t[i] != "{" or i not in close: continue
            arms, j, start, end = [], i + 1, i + 1, close[i]
            while j < end:
                if t.startswith("=>", j):
                    x = j + 2
                    x = src.code_from(x)
                    if t[x] == "{" and x in close: e = close[x] + 1
                    else:
                        e = x
                        while e < end and t[e] != ",": e = skip(e)
                    # (`"hi" => …`: a string is blank in `t`, but the pattern begins with it.)
                    start = src.code_from(start)
                    if t[start] == ",": start = src.code_from(start + 1)
                    p = text[start:j].strip()
                    g = _top_if(t, start, j, skip)
                    arms.append((start, text[start:g].strip() if g else p, (g + 2, j) if g else None, (x, e)))
                    start = j = e
                else: j = skip(j)
            out[a] = Test(k, a, [(m.end(), i, None, text[m.end():i].strip())], (i, end + 1), None, end + 1, arms)
        elif not re.search(r"\b(if|while)\s*$|&&\s*$", t[:a]):
            i, eqat = m.end(), None
            while i < len(t) and t[i] != ";" and t[i] not in SHUT:
                if eqat is None and eq(i): eqat = i
                n = re.match(r"else\b\s*", t[i:]) if eqat and t[i] == "e" and not (t[i - 1].isalnum() or t[i - 1] == "_") else None
                if n and i + n.end() in close:
                    o = i + n.end()
                    if t[a:i].count("if ") == 0 or not re.search(r"\}\s*$", t[:i]):
                        out[a] = Test("else", a, [(m.end(), i, text[m.end():eqat].strip(), text[eqat + 1:i].strip())], (o, close[o] + 1), None, close[o] + 1)
                    break
                i = skip(i)
    # `a && b`, `a || b` outside of an `if`: the right side runs on one of the ways only.
    heads = [(x.at, x.body[0]) for x in out.values() if x.kind in ("if", "while")]
    for m in re.finditer(r"(?<=[\s)\]\w])(&&|\|\|)(?=\s)", t):
        i, j = m.start(), m.end()
        if any(a < i < b for a, b in heads): continue
        def back(i):
            depth = 0
            while i > 0:
                c = t[i - 1]
                if c in SHUT: depth += 1
                elif c in OPEN:
                    if not depth: break
                    depth -= 1
                elif not depth and (c in ";," or t[i - 2:i] in ("||", "=>") or c == "=" and t[i - 2] not in "=!<>" and t[i] != "="): break
                i -= 1
            return i
        lo, hi = back(i), j
        lo += len(re.match(r"\s*(?:return\b|let\b)?\s*", t[lo:i])[0])
        while hi < len(t) and t[hi] not in ";," + SHUT and not t.startswith("||", hi) and not (m[1] == "&&" and t.startswith("&&", hi)): hi = skip(hi)
        out[i] = Test("and" if m[1] == "&&" else "or", i, [(lo, i, None, text[lo:i].strip())], (j, hi), None, hi)
    src._tests = [out[a] for a in sorted(out)]
    return src._tests


def _top_if(t, a, b, skip):
    while a < b:
        if re.match(r"if\b", t[a:b]) and not (t[a - 1].isalnum() or t[a - 1] == "_"): return a
        a = skip(a)
    return None


def _guard(t, a, src):
    """This `if` is a match arm's guard: `=>` comes before any brace of its own."""
    i = a
    close = {x: y for x, y, _ in src.blocks}
    while i < len(t):
        if t.startswith("=>", i): return True
        if t[i] in ";" or t[i] in SHUT: return False
        if t[i] == "{" and re.search(r"=>", t[i:close.get(i, i)]) is None and not re.match(r"\s*(=>|&&|if\b|==|\))", t[close.get(i, i) + 1:]): return False
        i = close[i] + 1 if t[i] in OPEN and i in close else i + 1
    return False


class Way:
    """What one condition means: regions and the outcomes with and without it.
    `without` None: "On each pass" has no other side."""
    def __init__(self, test, yes, no, with_, without, steps=None, loop=False):
        self.test, self.yes, self.no, self.with_, self.without, self.steps, self.loop = test, yes, no, frozenset(with_), without and frozenset(without), steps, loop
        self.count = None      # (the passes of a loop told apart: the loop's kind)
        self.guard = None      # (where a match arm's `if` stands, and which of its parts is meant: its answer is the branch itself)
        self.past = ()      # ("When a is true and b is true": where the tests before the last one stand)

    def key(self): return (self.test, tuple(self.yes), tuple(self.no), self.steps, self.loop, self.count, self.guard, self.past)

    def turned(self): w = Way(self.test, self.yes, self.no, self.without, self.with_, self.steps, self.loop); w.guard, w.count, w.past = self.guard, self.count, self.past; return w


def ways(prog, body, head, line, own=None):
    """All tests the words can mean, the likeliest first. [] if none is found."""
    src, out = prog.src, []
    lo, hi = src.offset(body.lo), src.offset(min(body.hi + 1, len(src.rows)))
    here = [x for x in tests(src) if lo <= x.at < hi]
    cond = [x for x in here if x.kind in ("if", "while")]
    row = lambda o: src.clean.count("\n", 0, o) + 1
    def same(a, b):
        a, b = squeeze(a), squeeze(b)
        if a == b: return True
        return ("…" in a or "..." in a) and re.fullmatch(".*".join(re.escape(x) for x in re.split(r"…|\.\.\.", a)), b, re.S) is not None
    def near(x):
        r, e = row(x.at), row(x.end - 1)
        return (0 if r == line or any(row(o[0]) <= line <= row(o[1] - 1) for o in x.ops) else 1 if r <= line <= e else 2 if e < line else 3, -r)
    def operand(x, k, yes):
        """Operand k of x says yes (or no)."""
        end = x.ops[k][1]
        if x.kind == "else": return Way((x.at, x.body[0]), (), (x.body,), "O", "N") if yes else Way((x.at, x.body[0]), (), (x.body,), "N", "O")
        w = Way((x.at, x.body[0] if k == len(x.ops) - 1 else end), ((x.body[0] if k == len(x.ops) - 1 else end, x.body[1]),), (x.other,) if x.other else (), "Y", "NO")
        return w if yes else w.turned()
    def whole(x, yes):
        w = Way((x.at, x.body[0]), (x.body,), (x.other,) if x.other else (), "Y", "NO")
        return w if yes else w.turned()
    def arm(x, picks, yes=True):
        w = Way((x.at, x.end), tuple(x.arms[i][3] for i in picks), tuple(a[3] for i, a in enumerate(x.arms) if i not in picks), "Y", "N" if len(picks) < len(x.arms) else None)
        return w if yes else w.turned()
    h = head[0].lower() + head[1:]
    # ("When the None arm on L4 ran", "When this condition was true": told behind the branch.)
    m = re.fullmatch(r"when the (.+?) (arms?(?: on L\d+)?) ran", h, re.S)
    if m: h = f"in the {m[1]} {m[2]}"
    h = re.sub(r" was (true|false)$", r" is \1", h)
    m = re.fullmatch(r"when this condition is (true|false)", h)
    if m:
        # The one that ends last above this row (or at it), or whose lane this is.
        near_ = [x for x in here if x.kind in ("if", "while") and row(x.at) <= line]
        near_.sort(key=lambda x: (row(x.at) <= line < row(x.end - 1), row(x.end - 1) if row(x.end - 1) <= line else 0, x.at), reverse=True)
        return [whole(x, m[1] == "true") for x in near_[:3]]
    m = re.fullmatch(r"on the (?:path|way) that skips L(\d+)(?: to L(\d+))?", h, re.I)
    if m: return _skips(src, here, int(m[1]), int(m[2] or m[1]), whole, operand, arm)
    m = re.fullmatch(r"when the guard lets it through", h)
    if m: return [_guarded(x, i, True) for x in here for i, a in enumerate(x.arms) if a[2] and row(a[0]) <= line <= row(a[2][1])]
    m = re.fullmatch(r"when the loop(?: on L(\d+))? (runs|doesn’t run)|on (the first|a later) pass|for the first time", h)
    if m:
        loops = [x for x in here if x.kind in ("for", "while", "loop") and (not m[1] or row(x.at) == int(m[1]))]
        loops.sort(key=lambda x: (not (row(x.at) <= line <= row(x.end - 1)), -x.at))
        a, b = {"runs": ("FLURS", "Z"), "doesn’t run": ("Z", "FLURS"), "the first": ("F", "L"), "a later": ("L", "F")}[m[2] or m[3] or "the first"]
        out = [Way((x.at, x.body[0]), (x.body,), (), a, b, loop=True) for x in loops][:1]
        for w in out: w.count = loops[0].kind
        return out
    m = re.fullmatch(r"after the loop on L(\d+)", h)
    if m: return [Way((x.at, x.body[0]), (x.body,), (), "OB", None, loop=True) for x in here if x.kind in ("for", "while", "loop") and row(x.at) == int(m[1])]
    m = re.fullmatch(r"when the (first|second|third|last) condition on L(\d+) (is true|is false)", h)
    if m:
        for x in cond:
            k = {"first": 0, "second": 1, "third": 2, "last": len(x.ops) - 1}[m[1]]
            if row(x.at) == int(m[2]) and k < len(x.ops): out.append(operand(x, k, m[3] == "is true"))
        return out
    m = re.fullmatch(r"when the left side on L(\d+) (is true|is false)", h)
    if m:
        for x in here:
            if x.kind in ("and", "or") and row(x.at) == int(m[1]):
                w = Way((x.ops[0][0], x.at), (x.body,), (), "Y", "O")
                out.append(w if (m[2] == "is true") == (x.kind == "and") else w.turned())
        return out
    h = re.sub(r"(the (?:condition|if let|while let|let else|let) on L\d+) to L\d+", r"\1", h)
    m = re.fullmatch(r"(when .+\? (?:succeeds|returns early)) on L(\d+)", h, re.S)
    if m: h, line = m[1], int(m[2])
    h = re.sub(r"(?<=\S) \(L(\d+)\)(?= |$)", "", h)
    if h.startswith("when ") and h.endswith((" is true", " is false")) and " matches " in h:
        # ("When it.next() matches Some(a) and a > 2 is true": several parts of one condition.)
        for x in sorted(cond, key=near):
            said = " and ".join(f"{o[3]} matches {o[2]}" if o[2] else o[3] for o in x.ops)
            # (Or its first parts only: told of what a later part does.)
            if row(x.at) > line and row(x.at) > (own or line): continue
            if len(x.ops) > 1 and same(re.sub(r" is (true|false)$", "", h[5:]), said): return [whole(x, h.endswith("true"))]
            for k in range(2, len(x.ops)):
                if same(re.sub(r" is (true|false)$", "", h[5:]), " and ".join(f"{o[3]} matches {o[2]}" if o[2] else o[3] for o in x.ops[:k])): return [operand(x, k - 1, h.endswith("true"))]
    m = re.fullmatch(r"(?:when )?the (condition|if let|while let|let else|let) on L(\d+) (is true|is false|matches|doesn’t match)", h)
    if m:
        for x in cond + [x for x in here if x.kind == "else"]:
            if row(x.at) == int(m[2]):
                out.append(whole(x, m[3] in ("is true", "matches")) if x.kind != "else" else operand(x, 0, m[3] == "matches"))
        if not out:
            for x in here:
                for i, a in enumerate(x.arms):
                    if a[2] and row(a[2][0]) == int(m[2]): out.append(_guarded(x, i, m[3] == "is true"))
        return out
    m = re.fullmatch(r"(?:when )?the (?:if|while) let (matches|doesn’t match)", h)
    if m: return [whole(x, m[1] == "matches") for x in sorted(cond, key=near) if any(o[2] for o in x.ops)][:1]
    m = re.fullmatch(r"in the (.+?) arms?(?: on L(\d+))?", h, re.S)
    if m:
        for x in sorted((x for x in here if x.arms), key=near):
            if m[2] and row(x.at) != int(m[2]) and not any(row(a[0]) == int(m[2]) for a in x.arms): continue
            picks = {i for i, a in enumerate(x.arms) if same(m[1], a[1]) or same(m[1], src.text[a[0]:a[3][0]].rsplit("=>", 1)[0])}
            if not picks:
                parts = re.split(r", (?:and |or )?| and | or ", m[1])
                got = [{i for i, a in enumerate(x.arms) if same(p, a[1])} for p in parts]
                if all(got): picks = set().union(*got)
            if m[2] and len(picks) > 1 and " and " not in m[1]: picks = {i for i in picks if row(x.arms[i][0]) == int(m[2])} or picks
            if picks: out.append(arm(x, picks))
        return out[:1] if out and near(here[0]) else out
    m = re.fullmatch(r"when (.+) (is true|is false)", h, re.S)
    if m:
        yes = m[2] == "is true"
        for x in sorted(cond, key=near):
            if row(x.at) > line and row(x.at) > (own or line): continue
            if same(m[1], src.text[x.ops[0][0]:x.ops[-1][1]]): out.append(whole(x, yes))
            else:
                out += [operand(x, k, yes) for k, o in enumerate(x.ops) if not o[2] and same(m[1], o[3])]
                # (`&& !task.is_empty()`: "when task.is_empty() is true")
                out += [operand(x, k, not yes) for k, o in enumerate(x.ops) if not o[2] and o[3].startswith("!") and same(m[1], o[3][1:])]
        for x in sorted((x for x in here if x.kind in ("and", "or")), key=near):
            w = Way((x.ops[0][0], x.at), (x.body,), (), "Y", "O")
            if same(m[1], x.ops[0][3]): out.append(w if yes == (x.kind == "and") else w.turned())
        for x in sorted((x for x in here if x.arms), key=near):
            for i, a in enumerate(x.arms):
                if a[2] and same(m[1], src.text[a[2][0]:a[2][1]]): out.append(_guarded(x, i, yes))
                elif a[2] and same("!" + m[1], src.text[a[2][0]:a[2][1]]): out.append(_guarded(x, i, not yes))
                else:
                    # (`Some(s) if a && !b`: "when b is false")
                    for k, (lo_, hi_) in enumerate(_parts(src, a[2])[1] if a[2] else ()):
                        if same(m[1], src.text[lo_:hi_]): out.append(_guarded(x, i, yes, k))
                        elif same("!" + m[1], src.text[lo_:hi_]): out.append(_guarded(x, i, not yes, k))
        # (`if r.is_empty() { … if r.is_empty() {`: the words fit both; the one that bears the sentence out is meant.)
        twice = [w for w in out[1:] if w.with_ == out[0].with_ and same(m[1], src.text[w.test[0]:w.test[1]].strip().removeprefix("if").strip())]
        return out[:1] + twice[:1] or _both(prog, body, h, line, own)
    m = re.fullmatch(r"when (.+?) (matches|doesn’t match)(?: (.+?))??(?: on L(\d+))?", h, re.S)
    if m:
        yes = m[2] == "matches"
        for x in sorted(cond + [x for x in here if x.kind == "else"], key=near):
            if m[4] and row(x.at) != int(m[4]): continue
            for k, o in enumerate(x.ops):
                if o[2] and (m[3] and same(m[3], o[2]) and same(m[1], o[3]) or not m[3] and same(m[1], o[2])): out.append(operand(x, k, yes))
                # ("When a > 2 is true and &o doesn’t match Some(x)": the second part is reached, and says no.)
                elif k and o[2] and m[3] and same(m[3], o[2]) and same(m[1], " and ".join([p[3] + " is true" if not p[2] else f"{p[3]} matches {p[2]}" for p in x.ops[:k]] + [o[3]])): out.append(operand(x, k, yes))
        return out[:1] or _both(prog, body, h, line, own)
    loops = [x for x in here if x.kind in ("for", "while", "loop")]
    if h == "on each pass":
        return [Way((x.at, x.body[0]), (x.body,), (), "Y", None, loop=True) for x in sorted(loops, key=lambda x: (not (row(x.at) <= line <= row(x.end - 1)), -x.at))][:1]
    if h in ("after the last pass", "after the loop"):
        def key(x):
            r, e = row(x.at), row(x.end - 1)
            return (0 if r == line else 1 if e == line else 2 if r <= line <= e else 3 if e < line else 4, -x.at)
        return [Way((x.at, x.body[0]), (x.body,), (), "O" if h == "after the last pass" else "OB", None, loop=True) for x in sorted(loops, key=key) if x.kind != "loop" or h == "after the loop"][:2]
    m = re.fullmatch(r"when (?:(.+))?\? (succeeds|returns early)", h, re.S)
    if m: return _question(prog, body, m[1], m[2] == "succeeds", line) or _both(prog, body, h, line, own)
    return []


def _skips(src, here, a, b, whole, operand, arm):
    """"On the path that skips L10 to L12": past the arms, or the body, that stand on these rows."""
    row = lambda o: src.clean.count("\n", 0, o) + 1
    def rows(leg):
        """The rows of its code, without those of its braces."""
        lo, hi = row(leg[0]), row(leg[1] - 1)
        # (`} else if … {`: that row is a way past the first body too.)
        if lo < hi: lo += 1; hi -= 1
        while lo < hi and not re.search(r"\w", src.clean.split("\n")[hi - 1]): hi -= 1
        return lo, hi
    for x in sorted(here, key=lambda x: x.end - x.at):
        if x.kind in ("and", "or") or not row(x.at) <= a <= b <= row(x.end - 1): continue
        if x.arms:
            picks = {i for i, y in enumerate(x.arms) if a <= rows(y[3])[0] and rows(y[3])[1] <= b}
            if picks and len(picks) < len(x.arms) and a in {row(x.arms[min(picks)][0]), rows(x.arms[min(picks)][3])[0]}: return [arm(x, picks, False)]
            continue
        lo, hi = rows(x.body)
        if a <= lo <= hi <= b and x.kind in ("for", "while", "loop"): return [Way((x.at, x.body[0]), (x.body,), (), "OB", None, loop=True)]      # (the way that leaves the loop)
        if a <= lo <= hi <= b and (x.other is None or not a <= rows(x.other)[0] <= b): return [operand(x, 0, True) if x.kind == "else" else whole(x, False)]
        if x.other and not a <= lo <= hi <= b and a <= rows(x.other)[0] and rows(x.other)[1] <= b: return [whole(x, True)]
    return []


def _both(prog, body, h, line, own):
    """"When c is true and n > 3 is false": the last test, which is only come to when
    the ones before it have come out as told."""
    said = r".+(?: is true| is false| succeeds|(?: matches| doesn’t match)(?: .+)?)"
    for m in reversed(list(re.finditer(" and ", h))):
        left, right = h[:m.start()], "when " + h[m.end():]
        if not re.fullmatch("when " + said, left, re.S) or not re.fullmatch("when " + said, right, re.S): continue
        first, last = ways(prog, body, left, line, own), ways(prog, body, right, line, own)
        if not first or not last or last[0].test[0] < first[0].test[0]: continue
        w = last[0].turned().turned()
        if w.with_ == {"N", "O"} and w.test[0] != first[0].test[0]:
            # (Not come to at all is no answer. Without an `else`, "no" goes on behind the inner test.)
            on = next((b for a, b in first[0].yes if a <= w.test[0] < b), None) if w.yes and not w.no else None
            if on and re.search(r"\w", prog.src.clean[w.yes[-1][1]:on - 1]): w.no = ((w.yes[-1][1], on - 1),)
            if w.no: w.with_, w.without = frozenset("N"), frozenset("YO")
        w.past = (*first[0].past, first[0].test[0])
        return [w]
    return []


def _parts(src, span):
    """The parts of a guard: ("&&" or "||" or None, [(from, to)])."""
    t, (i, hi) = src.clean, span[:2]
    close, lo, out, ops = {a: b for a, b, _ in src.blocks}, i, [], set()
    while i < hi:
        if t[i:i + 2] in ("&&", "||") and t[lo:i].strip(): out.append((lo, i)); ops.add(t[i:i + 2]); i += 2; lo = i
        else: i = close[i] + 1 if i in close else i + 1
    out = [(a + len(t[a:b]) - len(t[a:b].lstrip()), a + len(t[a:b].rstrip())) for a, b in out + [(lo, hi)]]
    # (`a && b || c`, `if let`: only as a whole)
    return (None, []) if len(ops) != 1 or any(re.match(r"let\b", t[a:b]) for a, b in out) else (ops.pop(), out)


def _guarded(x, i, yes, part=None):
    a = x.arms[i]
    w = Way((x.at, a[3][0]), (a[3],), tuple(b[3] for j, b in enumerate(x.arms) if j != i), "Y", "N")
    w.guard = (*a[2][:2], part)
    return w if yes else w.turned()


def _question(prog, body, what, yes, line):
    """The `?`s of this line: rustc calls `branch` and, on the way out, `from_residual`."""
    out, src = [], prog.src
    seen = set()
    for b in sorted(body.real):
        t = body.blocks[b]["t"]
        if t["k"] != "call" or "from_residual" not in t["f"]: continue
        s = tuple(t["s"][:4])
        if s in seen or not s[0] <= line <= s[2]: continue
        seen.add(s)
        lo, hi = src.offset(s[0], s[1]), src.offset(s[2], s[3])
        if what and squeeze(src.text[lo:hi - 1]) != squeeze(what) and squeeze(src.text[lo:hi - 1]).strip("()") != squeeze(what).strip("()"): continue
        # The last `?` of the line's rows first: what is told of a `let` is its own.
        out.append(((s[2] != line, -hi), Way((lo, hi), (), (), "O" if yes else "N", "N" if yes else "O", s)))
    return [w for _, w in sorted(out, key=lambda x: x[0])]


# Steps that say nothing about the way taken. (A guard that says no ends the names of
# its arm too, and rustc writes these steps at the arm's last character.)
STILL = ("nop", "goto", "live", "unreachable", "fake", "dead", "drop")


def unfold(prog, body, way):
    """The body with every block once per outcome of the test, as a Body."""
    if not hasattr(body, "_unfolded"): body._unfolded = {}
    key = way.key()
    if key in body._unfolded: return body._unfolded[key]
    inside = lambda o, rs: any(a <= o < b for a, b in rs)
    kinds = {}
    # (`1 => continue,`: an arm whose jump rustc writes at no place; the step that chooses the arm stands at its pattern.)
    jumps = {}
    for x in tests(prog.src):
        if x.kind != "match": continue
        for a in x.arms:
            side = next((k for k, rs in (("Y", way.yes), ("N", way.no)) if tuple(a[3]) in [tuple(r) for r in rs]), None)
            if side and re.fullmatch(r"\{?\s*(return|break|continue)\b[^;{}()]*;?\s*\}?,?\s*", prog.src.clean[a[3][0]:a[3][1]]): jumps[a[0]] = side
    def cls(at):
        st = body.steps(at[0])[at[1]]
        if st["k"] in STILL:
            # (`=> continue`: an arm with nothing but its jump.)
            o = prog.off(body, at)
            s = st["s"]
            # (A name of the pattern comes into being: the test is made anew.)
            if st["k"] == "live" and way.test[0] <= o < way.test[1] and prog.src.offset(s[2], s[3]) <= way.test[1]: return "T"
            if st["k"] != "goto" or way.steps or s[0] != s[2]: return None
            if o in jumps and s[:2] != s[2:4]: return jumps[o]
            return next((k for k, rs in (("Y", way.yes), ("N", way.no)) if any(a <= o and prog.src.offset(s[2], s[3]) <= b and (o, prog.src.offset(s[2], s[3])) != (b - 1, b) for a, b in rs)), None)
        if way.steps:
            if st["k"] == "call" and re.search("from_residual|residual_into_try_type", st["f"]) and tuple(st["s"][:4]) == way.steps: return "N"
            s = st["s"]
            a, b = prog.src.offset(s[0], s[1]), prog.src.offset(s[2], s[3])
            # (Its value being worked out, and what is done with the answer: `E?` itself.)
            return "T" if way.test[0] <= a and b <= way.test[1] else "O"
        o = prog.off(body, at)
        # (`for x in LIST`: a constant has no step of its own; the loop is asked for its next element from here on.)
        if way.loop and not way.count and o == way.test[0] and st["k"] == "call" and re.search(r"IntoIterator::into_iter$", st["f"]) and st["ops"][0][0] == "const": return "T"
        if st["k"] == "assign" and st["v"]["r"] == "use" and st["v"]["ops"][0][0] == "const" and st["s"][:2] != st["s"][2:4] and o == way.test[0]: return None     # (the `()` of an `if` without `else`)
        # (The brace that ends a body ends the whole `if` or `for` too: it says nothing.)
        if any(o == b - 1 and prog.src.clean[o] == "}" and a != o for a, b in way.yes + way.no): return None
        s = st["s"]
        end = prog.src.offset(s[2], s[3])
        if any(o <= a and b <= end and (a, b) != (o, end) for a, b in way.yes + way.no): return None      # (the whole `match` or `if`: its value)
        if inside(o, way.yes): return "Y"
        if inside(o, way.no): return "N"
        if way.test[0] <= o < way.test[1] or o == way.test[1]: return "T"
        return "O"
    if way.guard:
        said = prog.src.clean[way.guard[0]:way.guard[1]]
        ask = (way.guard[0] + len(said) - len(said.lstrip()), way.guard[0] + len(said.rstrip()))
    asked = {}      # block that asks the guard -> {next block: outcome}
    if way.guard:
        # {where a part of it stands: (outcome if true, if false)}; None: the next part is asked.
        op, parts = _parts(prog.src, way.guard)
        k = way.guard[2]
        if not parts: tells = {ask: ("Y", "N")}
        else:
            tells = {}
            for j, p in enumerate(parts):
                end = j == len(parts) - 1
                if k is None: tells[p] = ("Y" if end else None, "N") if op == "&&" else ("Y", "N" if end else None)
                elif j == k: tells[p] = ("Y", "N")
                elif j < k: tells[p] = (None, "O") if op == "&&" else ("O", None)
        # (`!b`: rustc asks b and changes the sides.)
        for (a, z), (y, n) in list(tells.items()):
            while prog.src.clean[a] == "!": a += 1; y, n = n, y; tells[a, z] = (y, n)
        for b in range(len(body.blocks)):
            t = body.blocks[b]["t"]
            said = t["k"] == "switch" and len(t["next"]) == 2 and [str(v) for v, _ in t["vals"]] == ["0"] and tells.get((prog.src.offset(*t["s"][:2]), prog.src.offset(*t["s"][2:4])))
            if said:
                no = t["vals"][0][1]
                asked[b] = {n: x for n in t["next"] for x in [said[n == no]] if x}
    if not way.steps and not way.guard:
        # (`if c { continue; }`: the way of a block without a step of its own.)
        for b in body.real:
            t = body.blocks[b]["t"]
            if t["k"] != "switch" or not way.test[0] <= prog.off(body, (b, len(body.steps(b)) - 1)) < way.test[1]: continue
            for n in body.edges(b):
                leg = prog.jumps(body, (b, len(body.steps(b)) - 1), n)[2]
                side = leg and next((k for k, rs in (("Y", way.yes), ("N", way.no)) if tuple(leg) in [tuple(r) for r in rs]), None)
                if side: asked.setdefault(b, {})[n] = side
    for b in range(len(body.blocks)):
        for i in range(len(body.steps(b))): kinds[b, i] = cls((b, i))
    will = {b: frozenset() for b in range(len(body.blocks))}
    def scan(b, i):
        for j in range(i, len(body.steps(b))):
            k = kinds[b, j]
            if k and k != "T": return frozenset(k)
        if b in asked: return frozenset(asked[b].values()).union(*[will[n] for n in body.edges(b) if n not in asked[b]])
        return frozenset().union(*[will[n] for n in body.edges(b)]) if body.edges(b) else frozenset("O")
    more = True
    while more:
        more = False
        for b in will:
            x = scan(b, 0)
            if x != will[b]: will[b] = x; more = True
    def run(b, state):
        """States before each step of b, and behind the last."""
        out = []
        for i in range(len(body.steps(b))):
            k = kinds[b, i]
            if k == "T":
                # (Known already, and nothing open any more: still the same outcome.)
                w = scan(b, i)
                if len(w) > 1: state = "T"
                elif state in (None, "T"): state = next(iter(w), state)
            elif state == "T":
                if k: state = k
                else:
                    w = scan(b, i)
                    if len(w) == 1: state = next(iter(w))
            elif state is None and k in ("Y", "N"): state = k
            elif state == "Y" and k == "O" and way.loop: state = "B"      # (left by a `break`)
            out.append(state)
        if b in asked: return out + ["T"]
        if state == "T":
            w = frozenset().union(*[will[n] for n in body.edges(b)]) if body.edges(b) else frozenset()
            if len(w) == 1: state = next(iter(w))
        return out + [state]
    nodes, order, todo = {(0, None): 0}, [(0, None)], [(0, None)]
    ran, once = {}, run
    label = re.search(r"'\w+\s*:\s*$", prog.src.clean[:way.test[0]])
    start = label.start() if label else way.test[0]
    rounds = {(b, n) for b, n in body.back if way.count and (lambda o: start <= o < way.yes[0][1] and not any(t.kind in ("for", "while", "loop") and way.test[0] < t.at <= o < t.end for t in tests(prog.src)))(first_off(prog, body, n))}
    if way.count:
        # The state is (outcome, passes begun: 0, 1 or more), told as one letter:
        # F first pass, L later one, U between two passes, Z out without one, R out after one, S after more.
        def run(b, state):
            state, n = state or (None, 0)
            out, was = [], state
            for s in once(b, state):
                if s == "Y" and was != "Y": n = min(2, n + 1)
                if s == "T" and was not in ("Y", "T"): n = 0
                was = s
                out.append((s, n))
            return out
        told = lambda x: x[0] if x[0] is None or x == ("T", 0) else "FL"[x[1] - 1] if x[0] == "Y" and x[1] else "U" if x[0] == "T" else "ZRS"[x[1]]
    def out_of(x, n, never):
        """The outcome so far, on the way from node x to block n. (An imaginary
        edge says "this arm may not match after all": the test is open again.)"""
        if way.count:
            s, k = ran[x][-1]
            if s == "T" and len(will[n]) == 1: s = next(iter(will[n])); k = min(2, k + 1) if s == "Y" else k
            elif s == "Y" and (x[0], n) in body.back and (x[0], n) in rounds: s = "T"
            return (s, k) if s else None
        s = ran[x][-1]
        if n in asked.get(x[0], ()) and not never: return asked[x[0]][n]
        if never and s and will[n] != {s}: s = "T"
        return next(iter(will[n])) if s == "T" and len(will[n]) == 1 else s
    while todo:
        x = todo.pop()
        ran[x] = run(*x)
        for n, never in [(n, False) for n in body.edges(x[0])] + [(n, True) for n in body.blocks[x[0]]["t"]["never"]]:
            y = (n, out_of(x, n, never))
            if y not in nodes: nodes[y] = len(order); order.append(y); todo.append(y)
    d = dict(body.d)
    d["blocks"] = []
    copies = collections.defaultdict(list)
    for x in order:
        b, bl = x[0], body.blocks[x[0]]
        copies[b].append(nodes[x])
        def to(n, never=False): return nodes[n, out_of(x, n, never)]
        new = dict(bl["t"], next=[to(n) for n in bl["t"]["next"]], never=[to(n, True) for n in bl["t"]["never"]])
        if new["k"] == "switch":
            real = set(bl["t"]["next"])
            new["vals"] = [[v, to(n) if n in real else -1] for v, n in bl["t"]["vals"]]
            if new.get("otherwise") is not None: new["otherwise"] = to(new["otherwise"]) if new["otherwise"] in real else -1
        d["blocks"].append({"st": bl["st"], "t": new})
    d["loans"] = [dict(l, at=(copies[l["at"][0]] or [0])[0:1] + [l["at"][1]]) for l in body.loans]
    d["loan_ends"] = [[(c, p[1]), v] for p, v in body.ends.items() for c in copies[p[0]]]
    d["subset"] = [(a, c, at and [(x, p[1]) for p in at for x in copies[p[0]]]) for a, c, at in body.d["subset"]]
    new = Body(d, body.crate)
    new.loan_at = {(c, l["at"][1]): i for i, l in enumerate(body.loans) for c in copies[l["at"][0]]}
    new.spots = [[(c, l["at"][1]) for c in copies[l["at"][0]]] for l in body.loans]
    for f in ("names", "made", "by_name", "lets", "prog"): setattr(new, f, getattr(body, f))
    new.tags = {(nodes[x], i): told(s) if way.count else s for x in order for i, s in enumerate(ran[x])}
    # (A way that never came to the test, and never will: with its outcome it has nothing to do.)
    if any(t not in (None, "T") for t in new.tags.values()):
        ahead = {nodes[x] for x in order if any(new.tags[nodes[x], i] is not None for i in range(len(ran[x])))}
        more = True
        while more:
            got = {i for i in range(len(order)) if i not in ahead and any(m in ahead for m in new.edges(i))}
            ahead |= got; more = bool(got)
        for (b, i), t in new.tags.items():
            if t is None and b not in ahead: new.tags[b, i] = "-"
    new.back = {(nodes[x], m) for x in order for m in new.edges(nodes[x]) if (x[0], order[m][0]) in body.back}      # (the loops of the source, not of the copies)
    new.way, new.view, new.whole, new.orig = way, None, body, [x[0] for x in order]
    body._unfolded[key] = new
    return new


def first_off(prog, body, b):
    return min((prog.off(body, (b, i)) for i, st in enumerate(body.steps(b)) if st["k"] not in STILL), default=prog.off(body, (b, 0)))


def view(body, tags):
    """Only the points whose way has one of these outcomes."""
    v = copy.copy(body)
    v.view = frozenset(tags)
    return v


def still_open(body, at):
    """No outcome yet (between two passes: none for the words "on a later pass")."""
    return body.tags.get(at) in (None, "T") or body.tags[at] == "U" and "U" not in body.view


def first_seen(body, starts):
    """From points where the test is still open: where its outcome is first known."""
    out, seen, todo = set(), set(), list(starts)
    while todo:
        at = todo.pop()
        if at in seen: continue
        seen.add(at)
        s = body.tags.get(at)
        if not still_open(body, at):
            if s in body.view:
                # On to the next step that does something: what ends, ends before it.
                while at[1] < len(body.steps(at[0])) and body.steps(at[0])[at[1]]["k"] in ("nop", "live", "fake", "dead", "goto"):
                    if at[1] + 1 < len(body.steps(at[0])): at = (at[0], at[1] + 1)
                    elif len(body.edges(at[0])) == 1 and body.tags[body.edges(at[0])[0], 0] == s and (body.edges(at[0])[0], 0) not in seen: at = (body.edges(at[0])[0], 0); seen.add(at)
                    else: break
                out.add(at)
            continue
        if at[1] < len(body.steps(at[0])): todo.append((at[0], at[1] + 1))
        else: todo += [(m, 0) for m in body.edges(at[0])]
    return out
