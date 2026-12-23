#!/usr/bin/env python3
"""sentence-forms.py BIN_DIR FOLDER...: which forms of sentence the pages of these programs use, and how often.

A form is the kind of claim with its variants and with the options that are filled in, "may", and the kind of words in front.
BIN_DIR has cargo-rv-plugin and rv-plugin-driver. FOLDER has *.rs (or programs/*.rs). Draws only, never runs a program.
"""
import json
import os
import re
import shutil
import subprocess
import sys
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

T = Path(__file__).resolve().parent.parent
WORK = T / "scratch/forms-draw"
NAMES = {"text", "var", "noun", "place", "of", "local", "projection", "what", "line", "name", "field"}


def shape(x, depth=0):
    """Variant names and filled options; names, places, nouns and numbers left out."""
    if isinstance(x, dict):
        parts = []
        for k, v in sorted(x.items()):
            if v in (None, [], "", False) or k in ("loan", "loans"):  # (which loan of rustc's it is)
                continue
            if k in ("noun", "text", "var", "of", "place", "local"):  # names and types are no form
                if v == "something else":
                    parts.append("something-else")
                continue
            inner = shape(v, depth + 1)
            if k in NAMES and not inner:
                continue
            parts.append(k + (f"({inner})" if inner else ""))
        return ",".join(parts)
    if isinstance(x, list):
        return "|".join(sorted({s for s in (shape(v, depth + 1) for v in x) if s})) + ("+" if len(x) > 1 else "")
    if isinstance(x, str) and x in ("something else", "the match", "the loop"):
        return x.replace(" ", "-")
    if isinstance(x, str) and re.fullmatch(r"[A-Z][A-Za-z]+", x) and depth:
        return x
    return ""


def front(when):
    if not when:
        return ""
    when = when if isinstance(when, str) else json.dumps(when)
    for k, rx in (("on L", r"^On L"), ("may", r"^(perhaps|may)"), ("loop", r"(each|last|first|every) pass|loop"), ("?", r"\?"), ("arm", r"arm"), ("when", r"^When")):
        if re.search(rx, when):
            return k
    return "other"


def draw(job):
    n, path, bin_dir, tool = job
    d = WORK / f"p{n}"
    (d / "src").mkdir(parents=True, exist_ok=True)
    (d / "Cargo.toml").write_text(f'[package]\nname = "p{n}"\nversion = "0.1.0"\nedition = "2021"\n\n[workspace]\n')
    shutil.copy(path, d / "src/main.rs")
    env = {**os.environ, "PATH": f"{bin_dir}:{Path.home()}/.cargo/bin:" + os.environ["PATH"], "RUSTUP_TOOLCHAIN": tool, "RV_CLAIMS": "1"}
    r = subprocess.run(["cargo", "rv-plugin"], cwd=d, env=env, capture_output=True, text=True, timeout=300)
    i = r.stdout.find("{")
    try:
        page = json.loads(r.stdout[i:])
    except ValueError:
        return path, None
    found = []

    def walk(x):
        if isinstance(x, dict):
            if isinstance(x.get("claims"), dict):
                found.append(x["claims"])
            for v in x.values():
                walk(v)
        elif isinstance(x, list):
            for v in x:
                walk(v)

    walk(page)
    return path, [(m, c) for claims in found for m, cs in claims.items() for c in cs]


def main():
    bin_dir, folders = sys.argv[1], [Path(a) for a in sys.argv[2:]]
    tool = re.search(r'channel\s*=\s*"([^"]+)"', (Path.home() / ".local/share/stevedore/worktrees/j5923-g1/rust-toolchain.toml").read_text())[1]
    files = [p for f in folders for p in sorted((f / "programs" if (f / "programs").is_dir() else f).glob("*.rs"))]
    count, programs, sample, failed = Counter(), defaultdict(set), {}, []
    with ThreadPoolExecutor(6) as pool:
        for path, claims in pool.map(draw, [(i, p, bin_dir, tool) for i, p in enumerate(files)]):
            if claims is None:
                failed.append(path.name)
                continue
            for mark, c in claims:
                form = " ".join(x for x in (front(c.get("when")) and f"[{front(c.get('when'))}]", shape(c["claim"])) if x)
                count[form] += 1
                programs[form].add(path.name)
                sample.setdefault(form, f"{path.stem} {mark}")
    total = sum(count.values())
    print(f"{len(files) - len(failed)} programs, {total} claims, {len(count)} forms; not drawn: {failed}")
    for limit in (1, 2, 3, 5, 10):
        rare = [f for f in count if len(programs[f]) <= limit]
        print(f"forms in at most {limit} programs: {len(rare)}, {sum(count[f] for f in rare)} claims ({100 * sum(count[f] for f in rare) / total:.1f} %), in {len(set().union(*(programs[f] for f in rare), set()))} programs")
    out = T / "scratch/sentence-forms.tsv"
    out.write_text("form\tclaims\tprograms\tfirst seen\n" + "".join(f"{f}\t{n}\t{len(programs[f])}\t{sample[f]}\n" for f, n in count.most_common()))
    print("table:", out)


if __name__ == "__main__":
    main()
