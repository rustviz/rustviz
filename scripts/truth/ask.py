"""Asks rustc: puts `let _ = &x;` or `let _ = &mut x;` behind a line, compiles
with --emit=metadata and reads the error codes at that very line.

`answers`: many questions in one compile. Each gets a copy of the whole program
in a module of its own, with this one line in it, so no answer can touch another.
`alone` compiles one program for one question (TRUTH_ONE_BY_ONE=1: all of them):
slow, and there to prove that both ways say the same."""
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


MOST = 12000      # lines in one compile


def answers(text, questions, work, stats):
    """{(line, use): [codes, who, others]}, see `told`."""
    if os.environ.get("TRUTH_ONE_BY_ONE") or re.search(r"\bcrate::|#!\[(?!allow|warn)", text):      # (a path from the crate's root means something else in a module)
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


def at(s):
    """A span in this very file: for one inside a macro of the library, where the program calls it."""
    x = s
    while x and not x["file_name"].endswith(("/q.rs", "/w.rs")): x = (x.get("expansion") or {}).get("span")
    return dict(s, line_start=x["line_start"], text=s["text"]) if x and x is not s else s


def told(errors, row, top=0):
    """[codes, who, others] of the line `row` from the errors of its own program;
    others: [code, line of the program] of the errors this use brings about elsewhere
    (`v.push(1)` above it, if it still needs a borrow of v)."""
    if any(code(m) not in OWN for m in errors): return [None, None, None]
    errors = [dict(m, spans=[at(s) for s in m["spans"]]) for m in errors]
    others = sorted({(code(m), s["line_start"] - top - (s["line_start"] > row)) for m in errors for s in m["spans"] if s["is_primary"] and s["line_start"] != row})
    here = [m for m in errors if any(s["is_primary"] and s["line_start"] == row for s in m["spans"])]
    codes = sorted({code(m) for m in here})
    lent = [m for m in here if code(m) in LENT]
    for m in lent:
        for s in m["spans"]:
            if "later used" in (s["label"] or "") or "might be used here" in (s["label"] or ""):
                t = s["text"][0]
                return [codes, ["kept", t["text"][t["highlight_start"] - 1:t["highlight_end"] - 1]], others]
    return [codes, None if lent else ["accepted"], others]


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
            if n in early: out[q] = [None, None, None]
            elif not early: out[q] = told(by[n], starts[n] + 1 + q[0], starts[n])
        todo = [q for n, q in enumerate(todo) if early and n not in early]
    return out
