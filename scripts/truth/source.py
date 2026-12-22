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
        head = re.split(r"[;{}]", t[:i])[-1].strip()
        # (`if x == (P { .. })` and a match in an argument are cut at the last bracket.)
        if re.search(r"\bmatch\b(?!.*=>)", head, re.S) and not re.search(r"=>\s*$", head): return "match"
        if re.search(r"\|\s*(->[^{]*)?$", head) and "|" in head: return "closure"
        if re.search(r"\bfn\b", head): return "fn"
        if re.search(r"(^|\s)(struct|enum|impl|trait|union|mod|extern)\b", head): return "item"
        if re.search(r"(^|[\s=(])(if|else|while|for|loop|unsafe|async|const)\b", head) or head.endswith("=>") or not head or head.endswith(":") or re.search(r"[=(,]\s*$", head): return "block"
        if re.search(r"[\w>]\s*$", head): return "literal"
        return "block"

    def offset(self, line, col=0): return self.starts[line - 1] + col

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

    def forks(self):
        """`match` and `if … else` as [(first row, last row, [(from, to) of each arm])]."""
        if hasattr(self, "_forks"): return self._forks
        t, out, row = self.clean, [], lambda o: self.clean.count("\n", 0, o) + 1
        ends = {a: (b, k) for a, b, k in self.blocks}
        for a, b, k in self.blocks:
            if k == "match":
                arms, i, start = [], a + 1, a + 1
                while i < b:
                    if t.startswith("=>", i):
                        j = i + 2
                        while j < b and t[j].isspace(): j += 1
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
            elif k == "block":
                head = re.split(r"[;{}]", t[:a])[-1]
                m = re.search(r"\bif\b", head)
                if not m or re.search(r"else\s+if\b", t[:a][-len(head) - 1:]) or t[:a - len(head)].endswith("}") and head.strip().startswith("else"): continue
                arms, e, closed = [(a, b + 1)], b + 1, False
                while True:
                    n = re.match(r"\s*else\b[^{;]*", t[e:])
                    if not n: break
                    o = e + n.end()
                    if o not in ends: break
                    arms.append((o, ends[o][0] + 1)); e = ends[o][0] + 1
                    if not re.search(r"\bif\b", n[0]): closed = True; break
                if not closed: arms.append(None)      # the way past it
                out.append((row(a - len(head) + m.start()), row(e - 1), arms))
        self._forks = out
        return out
