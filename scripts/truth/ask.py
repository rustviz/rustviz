"""Asks rustc: puts `let _ = &x;` or `let _ = &mut x;` behind a line, compiles
with --emit=metadata and reads the error codes at that very line.

`answers`: many questions in one compile. Each gets a copy of the whole program
in a module of its own, with this one line in it, so no answer can touch another.
`ask` and `who` do the same one program at a time (TRUTH_ONE_BY_ONE=1): slow,
and there to prove that both ways say the same."""
import bisect, collections, json, os, re, subprocess
from pathlib import Path

LENT = {"E0499", "E0502", "E0503", "E0505", "E0506"}
OWN = LENT | {"E0381", "E0382", "E0384", "E0594", "E0596", "E0713", "E0716", "E0597", "E0507"}


def home():
    r = os.environ.get("TRUTH_SYSROOT")
    if r: return Path(r)
    chan = next(l.split('"')[1] for l in (Path(__file__).parents[2] / "rust-toolchain.toml").read_text().split("\n") if l.startswith("channel"))
    base = Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup")) / "toolchains"
    return sorted(base.glob(chan + "-*"))[0]


def args(text):
    return ["--edition=2024", "-Awarnings", "--crate-name", "asked"] + ([] if has_main(text) else ["--crate-type=lib"])


def has_main(text):
    import re
    return re.search(r"^(pub )?(async )?fn main\b", text, re.M) is not None


def ask(text, questions, work, stats):
    """questions: {(line, root, use)}. Answers {question: set of codes, or None
    if it can't be asked there}. An empty set: rustc accepts the use.

    A shared compile can only add errors (a use of `r` further down keeps its
    borrow alive), so every "it is borrowed" is asked again on its own."""
    out = together(text, questions, work, stats, False)
    again = [q for q, c in out.items() if c and c & LENT]
    if len(questions) > 1: out.update(together(text, again, work, stats, True))
    return out


def together(text, questions, work, stats, alone):
    out, batches = {}, []
    for q in sorted(questions):
        for b in batches:
            if not alone and all(o[1] != q[1] for o in b): b.append(q); break
        else: batches.append([q])
    lines = text.split("\n")
    for b in batches:
        for _ in range(4):
            if not b: break
            at, new, n = {}, [], 0
            by = collections.defaultdict(list)
            for q in b: by[q[0]].append(q)
            for i, l in enumerate(lines, 1):
                new.append(l); n += 1
                for q in by.get(i, ()): new.append(q[2]); n += 1; at[n] = q
            f = work / "q.rs"
            f.write_text("\n".join(new))
            r = subprocess.run([str(home() / "bin/rustc"), *args(text), "--emit=metadata", "--error-format=json", "-o", str(work / "q.rmeta"), str(f)],
                               capture_output=True, text=True)
            stats["compiles"] += 1
            codes, early, stray = collections.defaultdict(set), set(), False
            for l in r.stderr.split("\n"):
                if not l.startswith("{"): continue
                m = json.loads(l)
                if m.get("level") != "error" or not m["spans"]: continue
                code = (m.get("code") or {}).get("code") or "syntax"
                rows = {s["line_start"] for s in m["spans"] if s["is_primary"]}
                if code in OWN:
                    for x in rows: codes[x].add(code)
                else:
                    hit = [at[x] for x in at if any(s["line_start"] <= x <= s["line_end"] for s in m["spans"])]
                    early |= set(hit); stray |= not hit
            if early or stray:
                # rustc stopped before it checked any borrow.
                drop = early if early else set(b)
                for q in drop: out[q] = None
                b = [q for q in b if q not in drop]
                continue
            for x, q in at.items(): out[q] = codes.get(x, set())
            break
        else:
            for q in b: out[q] = None
    return out


def who(text, line, use, work, stats):
    """The use that keeps a borrow alive, in rustc's words: ("accepted",),
    ("kept", source text of the later use), or None."""
    lines = text.split("\n")
    lines.insert(line, use)
    f = work / "w.rs"
    f.write_text("\n".join(lines))
    r = subprocess.run([str(home() / "bin/rustc"), *args(text), "--emit=metadata", "--error-format=json", "-o", str(work / "w.rmeta"), str(f)], capture_output=True, text=True)
    stats["compiles"] += 1
    ms = [json.loads(l) for l in r.stderr.split("\n") if l.startswith("{")]
    ms = [m for m in ms if m.get("level") == "error" and m["spans"]]
    here = [m for m in ms if any(s["is_primary"] and s["line_start"] == line + 1 for s in m["spans"]) and (m.get("code") or {}).get("code") in LENT]
    for m in here:
        for s in m["spans"]:
            if "later used" in (s["label"] or "") or "might be used here" in (s["label"] or ""):
                t = s["text"][0]
                return "kept", t["text"][t["highlight_start"] - 1:t["highlight_end"] - 1]
    return None if here or any((m.get("code") or {}).get("code") not in OWN for m in ms) else ("accepted",)


MOST = 12000      # lines in one compile


def answers(text, questions, work, stats):
    """{(line, use): [codes or None if it can't be asked there, who]}, `who` as
    from `who` below."""
    if re.search(r"\bcrate::|#!\[(?!allow|warn)", text):      # (a path from the crate's root means something else in a module)
        return {q: alone(text, *q, work, stats) for q in sorted(questions)}
    lines, out, todo = text.split("\n"), {}, sorted(questions)
    size = max(1, MOST // (len(lines) + 2))
    for n in range(0, len(todo), size): out.update(chunk(text, lines, todo[n:n + size], work, stats))
    return out


def compiled(source, name, work, stats, lib):
    f = work / (name + ".rs")
    f.write_text(source)
    r = subprocess.run([str(home() / "bin/rustc"), "--edition=2024", "-Awarnings", "--crate-name", "asked", *(["--crate-type=lib"] if lib else []),
                        "--emit=metadata", "--error-format=json", "-o", str(work / (name + ".rmeta")), str(f)], capture_output=True, text=True)
    stats["compiles"] += 1
    ms = [json.loads(l) for l in r.stderr.split("\n") if l.startswith("{")]
    return [m for m in ms if m.get("level") == "error" and m["spans"]]


def code(m): return (m.get("code") or {}).get("code") or "syntax"


def told(errors, row):
    """[codes, who] of the line `row` from the errors of its own program."""
    if any(code(m) not in OWN for m in errors): return [None, None]
    here = [m for m in errors if any(s["is_primary"] and s["line_start"] == row for s in m["spans"])]
    codes = sorted({code(m) for m in here})
    lent = [m for m in here if code(m) in LENT]
    for m in lent:
        for s in m["spans"]:
            if "later used" in (s["label"] or "") or "might be used here" in (s["label"] or ""):
                t = s["text"][0]
                return [codes, ["kept", t["text"][t["highlight_start"] - 1:t["highlight_end"] - 1]]]
    return [codes, None if lent else ["accepted"]]


def alone(text, line, use, work, stats):
    lines = text.split("\n")
    lines.insert(line, use)
    return told(compiled("\n".join(lines), "w", work, stats, not has_main(text)), line + 1)


def chunk(text, lines, todo, work, stats):
    out = {}
    while todo:
        new, starts = [], []
        for n, (line, use) in enumerate(todo):
            starts.append(len(new) + 1)
            new += [f"mod q{n} {{", *lines[:line], use, *lines[line:], "}"]
        by, stray = collections.defaultdict(list), False
        for m in compiled("\n".join(new), "q", work, stats, True):
            # (Of an error in a macro: where the program calls it.)
            hit = {bisect.bisect_right(starts, s["line_start"]) - 1 for s in m["spans"] if s["file_name"].endswith("q.rs")}
            if len(hit) != 1: stray = True; break
            by[hit.pop()].append(m)
        if stray: return {**out, **{q: alone(text, *q, work, stats) for q in todo}}
        early = {n for n, ms in by.items() if any(code(m) not in OWN for m in ms)}
        for n, q in enumerate(todo):
            # rustc may stop before it checks any borrow: then the others are asked again.
            if n in early: out[q] = [None, None]
            elif not early: out[q] = told(by[n], starts[n] + 1 + q[0])
        todo = [q for n, q in enumerate(todo) if early and n not in early]
    return out
