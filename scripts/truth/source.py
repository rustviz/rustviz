"""The program's text: which block a gap between two lines lies in, and whether
a statement can stand there. (The gap n is behind line n.)"""
import re


def blank(src):
    """Strings, chars and comments blanked out, same length."""
    out = list(src)
    for m in re.finditer(r'//[^\n]*|/\*.*?\*/|b?r(#*)".*?"\1|b?"(?:\\.|[^"\\])*"|b?\'(?:\\.[^\']*|[^\'\\])\'', src, re.S):
        for i in range(*m.span()):
            if out[i] != "\n": out[i] = " "
    return "".join(out)


class Source:
    def __init__(self, text):
        self.text, self.lines = text, text.split("\n")
        t = self.clean = blank(text)
        self.rows = t.split("\n")
        self.starts = [0]
        for l in self.rows: self.starts.append(self.starts[-1] + len(l) + 1)
        self.blocks, stack = [], []   # (open, close, kind)
        for i, c in enumerate(t):
            if c in "{([": stack.append((i, c, self._kind(t, i) if c == "{" else "expr"))
            elif c in "})]" and stack:
                a, _, k = stack.pop()
                self.blocks.append((a, i, k))
        self.blocks.sort()

    def _kind(self, t, i):
        # (`if a && { …; b } && c {`: a block inside a condition doesn't end it.)
        cut, close = i, {b: a for a, b, _ in self.blocks}
        while True:
            m = re.search(r"[^;{}]*$", t[:cut])
            if not m.start() or t[m.start() - 1] != "}" or not re.match(r"\s*(&&|\|\||[<>=!]=|[<>+*/%&|^?.-])", t[m.start():i]): break
            cut = close.get(m.start() - 1, 0)
        head = t[m.start():i].strip()
        if cut != i: head = re.sub(r"\s+", " ", head) if re.match(r"(let .*=\s*)?(if|while|match)\b|else if\b", head) else re.split(r"[;{}]", t[:i])[-1].strip()
        # (`if x == (P { .. })` and a match in an argument are cut at the last bracket.)
        if re.search(r"\bmatch\b(?!.*=>)", head, re.S) and not re.search(r"=>\s*$", head): return "match"
        if re.search(r"\|\s*(->[^{]*)?$", head) and "|" in head: return "closure"
        if re.search(r"\bfn\b", head): return "fn"
        if re.search(r"(^|\s)(struct|enum|impl|trait|union|mod|extern)\b", head): return "item"
        if re.search(r"(^|[\s=(])(if|else|while|for|loop|unsafe|async|const|try)\b", head) or head.endswith("=>") or not head or head.endswith(":") or re.search(r"[=(,]\s*$", head): return "block"
        if re.search(r"[\w>]\s*$", head): return "literal"
        return "block"

    def offset(self, line, col=0): return self.starts[line - 1] + col

    def code_from(self, i):
        """From here past spaces and comments (a string, blanked in `clean`, is code)."""
        while i < len(self.text):
            if self.text[i].isspace(): i += 1
            elif self.clean[i].isspace() and self.text.startswith(("//", "/*"), i):
                while i < len(self.text) and self.clean[i].isspace() and not (self.text[i] == "\n"): i += 1
            else: break
        return i

    def around(self, n):
        """Blocks around the gap behind line n, innermost first."""
        at = self.starts[n] - 1 if n < len(self.starts) else len(self.clean)
        return [b for b in reversed(self.blocks) if b[0] < at <= b[1]]

    def closure_at(self, n):
        """The gap lies in a closure's body (innermost function-like block)."""
        for b in self.around(n):
            if b[2] in ("fn", "item"): return False
            if b[2] == "closure": return True
        return False

    def stands(self, n):
        """A statement can stand behind line n."""
        row = self.rows[n - 1].rstrip()
        inner = self.around(n)
        if not inner or inner[0][2] not in ("fn", "block", "closure"): return False
        if not row.strip():
            return n > 1 and self.stands(n - 1)
        if not row.endswith((";", "{", "}")): return False
        rest = next((l.strip() for l in self.rows[n:] if l.strip()), "")
        if re.match(r"(else\b|\.|\?|[+\-*/&|=<>,)\]])", rest): return False
        if re.match(r"\s*(return|break|continue|panic!|unreachable!|todo!)", row) : return False
        # `x => {}` and a struct literal's `}` end no statement.
        if row.endswith("}") and rest.startswith("}") and False: return False
        return True

    def closes(self, o):
        """Where the expression that starts at o ends."""
        depth = 0
        for i in range(o, len(self.clean)):
            c = self.clean[i]
            if c in "([{": depth += 1
            elif c in ")]}":
                if not depth: return i
                depth -= 1
            elif c in ";," and not depth: return i
        return len(self.clean)

    def lets(self):
        """What a `let` or an assignment over several lines gives a value: [((row, column) from, to, row where the let ends)]."""
        if hasattr(self, "_lets"): return self._lets
        t, close, out = self.clean, {a: b for a, b, _ in self.blocks}, []
        at = lambda o: (t.count("\n", 0, o) + 1, o - (t.rfind("\n", 0, o) + 1))
        for m in re.finditer(r"\blet\b", t):
            if re.search(r"(\b(if|while)|&&)\s*$", t[:m.start()]): continue
            i, eq = m.end(), None
            while i < len(t) and t[i] not in ";})]":
                if eq is None and t[i] == "=" and t[i + 1] not in "=>" and t[i - 1] not in "=!<>.": eq = i
                i = close[i] + 1 if i in close else i + 1
            if i < len(t) and at(i)[0] > at(m.start())[0]: out.append((at(m.start()), at(eq or i), at(i)[0]))
        for m in re.finditer(r"(?<=[;{}])\s*([*(\w][\w.*()\[\]]*|[A-Z]\w*(?:::\w+)*\s*\{[^;{}=]*\}|[(\[][^;{}=]*[)\]])\s*=(?![=>])", t):
            i = m.end()
            while i < len(t) and t[i] not in ";})]": i = close[i] + 1 if i in close else i + 1
            if i < len(t) and at(i)[0] > at(m.start(1))[0]: out.append((at(m.start(1)), at(m.end(1)), at(i)[0]))
        self._lets = out
        return out

    def labeled(self):
        """The blocks a `break` can leave with a value (`'a: { … }`)."""
        if not hasattr(self, "_labeled"):
            from .fork import Test
            self._labeled = [Test("label", b[0], [], (b[0], b[1] + 1), None, b[1] + 1) for b in self.blocks if b[2] == "block" and re.search(r"'\w+\s*:\s*$", self.clean[:b[0]])]
        return self._labeled

    def heads(self):
        """`Some(x)⏎ if c(x) =>`: {row of the arrow: [(from, to) of the pattern on a row before]}."""
        if not hasattr(self, "_heads"):
            from .fork import tests
            row, self._heads = lambda o: self.clean.count("\n", 0, o) + 1, {}
            for x in tests(self):
                for a in x.arms if x.kind == "match" else ():
                    if a[2] and row(a[0]) < row(a[2][1]): self._heads.setdefault(row(a[2][1]), []).append((a[0], a[2][0]))
        return self._heads

    def leaps(self):
        """Arms that only jump (`1 => continue,`): rustc's step for the way stands
        at the pattern. {offset of the pattern: (row of the jump, end of the loop it leaves; -1: the function)}"""
        if hasattr(self, "_leaps"): return self._leaps
        from .fork import tests
        self._leaps = {}
        for x in tests(self):
            for a in x.arms if x.kind == "match" else ():
                m = re.fullmatch(r"\{?\s*(return|break|continue)\b\s*('\w+)?\s*;?\s*\}?,?\s*", self.clean[a[3][0]:a[3][1]])
                if not m: continue
                at = a[3][0] + m.start(1)
                loop = next((b for b in reversed(self.blocks) if b[0] < at < b[1] and b[2] == "block" and re.search(rf"{m[2]}\s*:" if m[2] else r"\b(for|while|loop)\b", re.split(r"[;{}]", self.clean[:b[0]])[-1])), None)
                self._leaps[a[0]] = (self.clean.count("\n", 0, at) + 1, loop[1] if loop and m[1] != "return" else -1)
        return self._leaps

    def forks(self):
        """`match` and `if … else` as [(first row, last row, [(from, to) of each arm])]."""
        if hasattr(self, "_forks"): return self._forks
        from .fork import tests
        t, out, row = self.clean, [], lambda o: self.clean.count("\n", 0, o) + 1
        ends = {a: (b, k) for a, b, k in self.blocks}
        for a, b, k in self.blocks:
            if k == "match":
                arms, i, start = [], a + 1, a + 1
                while i < b:
                    if t.startswith("=>", i):
                        j = i + 2
                        j = min(self.code_from(j), b)
                        if j in ends and t[j] == "{": e = ends[j][0] + 1
                        else:
                            e = j
                            while e < b and t[e] != ",": e = ends[e][0] + 1 if e in ends else e + 1
                        first = start
                        while t[first].isspace() or t[first] == ",": first += 1
                        arms.append((first, e)); start = i = e
                    elif i in ends: i = ends[i][0] + 1
                    else: i += 1
                out.append((row(t.rfind("match", 0, a)), row(b), arms))
        # (An `if` by its whole head: `if let … && { …; true } {`.)
        ifs = {x.at: x for x in tests(self) if x.kind == "if"}
        later = {x.other[0] for x in ifs.values() if x.other}
        for x in ifs.values():
            if x.at in later: continue
            arms, y = [x.body], x
            while y.other and y.other[0] in ifs: y = ifs[y.other[0]]; arms.append(y.body)
            arms.append(y.other)      # (None: the way past it)
            out.append((row(x.at), row((y.other or y.body)[1] - 1), arms))
        self._forks = out
        return out


def shown(text):
    """{line on the page: line of the file}, where `// rustviz: hide` takes an
    item off the page: the whole item and one empty line above it (of a `struct`,
    `impl`, `use`, … also its attributes; a marker anywhere else hides nothing)."""
    src, gone = Source(text), set()
    lines = src.lines
    close = {a: b for a, b, _ in src.blocks}
    marks = {n for n, l in enumerate(lines, 1) if re.search(r"//\s*rustviz\s*:\s*hide(\s|$)", l) and src.rows[n - 1] != l}
    item = re.compile(r"^(?:pub(?:\([^)]*\))?\s+)?(?:default\s+)?(?:(?:const|async|unsafe|extern(?:\s*\"[^\"]*\")?)\s+)*(fn|struct|enum|union|impl|use|trait|type|const|static)\b")
    for n in range(1, len(lines) + 1):
        m = item.match(src.rows[n - 1].strip())
        if not m: continue
        first = n
        if m[1] != "fn":
            while first >= 2 and lines[first - 2].lstrip().startswith("#["): first -= 1
        if not marks & set(range(first, n + 1)): continue
        i = src.offset(n)
        while i < len(src.clean) and not (src.clean[i] == ";" or src.clean[i] == "{" and i in close): i = close[i] + 1 if i in close else i + 1
        if m[1] in ("use", "const", "static", "type"): i = src.clean.find(";", src.offset(n))
        end = close.get(i, i) if i >= 0 else src.offset(n)
        gone |= set(range(first, src.clean.count("\n", 0, end) + 2))
        if first >= 2 and not lines[first - 2].strip(): gone.add(first - 1)
    left = [n for n in range(1, len(lines) + 1) if n not in gone]
    return {k: n for k, n in enumerate(left, 1)}
