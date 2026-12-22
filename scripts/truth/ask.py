"""Asks rustc: puts `let _ = &x;` or `let _ = &mut x;` behind a line, compiles
with --emit=metadata and reads the error codes at that very line.

Many questions share one compile, but no two about the same variable: rustc
reports a moved value only once."""
import collections, json, os, subprocess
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
