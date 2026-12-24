#!/usr/bin/env python3
"""
invariance.py - Round 5: Properties That Need No Judge (Metamorphic & Accounting).

Tests RustViz pages on:
  - All 4,706 corpus programs (written49b/sources.json)
  - 5,000 compiling generated programs from progen.py

Part A (Pairs of programs — metamorphic invariance):
  1. Body of a called function replaced (same signature) -> all other functions unchanged
  2. Renaming (locals, params, fields; different lengths, word-like names, raw idents)
  3. Layout (blank lines, comments, narrow & wide rustfmt)
  4. Swapped branches (if/else negation; disjoint match arm reordering)
  5. Same meaning, other spelling (UFCS, if-let/match, +=, explicit lifetimes, into_iter, block)
  6. Independent statement added (`let unused_probe = 0;`)
  7. `mut` added to a variable (only its header sentence about `mut` changes)

Part B (A page's own accounts — self-consistency, no second program, no rustc):
  8. Values balance (and tally of `v[0] = c;`-like overwrites)
  9. Loans balance
  10. Joins (certain iff incoming stretches agree, "may" iff they differ)

No exception lists: if a violation is not a page fault, the property itself is
restated in Rust/compiler semantic terms and re-run over everything.
Never executes any Rust program.
"""

import argparse
import gzip
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Dict, Iterable, List, Optional, Sequence, Set, Tuple

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import progen
import reader_check as rc
import shrink

FROZEN_DRIVER = "/tmp/rv-plugin-driver-r5"
CORPUS_SOURCES_JSON = "/home/cyrus/.local/share/stevedore/machine-20261222/runs/j7307-g1/written49b/sources.json"
DEFAULT_CACHE_DIR = "/tmp/r5_cache"
PAIRS_DIR = HERE / "generated" / "pairs"


# ---------------------------------------------------------------------------
# 1. Rust Lexer / Balanced-Structure Utilities (comment/string/raw-string safe)
# ---------------------------------------------------------------------------

RUST_KEYWORDS = {
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else",
    "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop",
    "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield", "gen",
    "raw", "safe", "union",
}


@dataclass
class Tok:
    kind: str  # 'ident', 'raw_ident', 'punct', 'str', 'char', 'num', 'lifetime', 'comment', 'ws'
    text: str
    start: int
    end: int
    line: int  # 1-based


def tokenize_rust(src: str) -> List[Tok]:
    """Lossless Rust lexer handling nested block comments, raw strings, lifetimes, raw idents."""
    toks: List[Tok] = []
    n = len(src)
    i = 0
    line = 1
    while i < n:
        ch = src[i]
        # Whitespace
        if ch in " \t\r\n":
            j = i
            start_line = line
            while j < n and src[j] in " \t\r\n":
                if src[j] == "\n":
                    line += 1
                j += 1
            toks.append(Tok("ws", src[i:j], i, j, start_line))
            i = j
            continue
        # Line comment
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            j = src.find("\n", i)
            if j == -1:
                j = n
            toks.append(Tok("comment", src[i:j], i, j, line))
            i = j
            continue
        # Nested block comment
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            j = i + 2
            depth = 1
            start_line = line
            while j < n and depth > 0:
                if src[j] == "\n":
                    line += 1
                    j += 1
                elif src[j] == "/" and j + 1 < n and src[j + 1] == "*":
                    depth += 1
                    j += 2
                elif src[j] == "*" and j + 1 < n and src[j + 1] == "/":
                    depth -= 1
                    j += 2
                else:
                    j += 1
            toks.append(Tok("comment", src[i:j], i, j, start_line))
            i = j
            continue
        # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        m_raw = None
        if ch in ("r", "b", "c"):
            k = i
            if src[k:k+2] in ("br", "cr"):
                k += 2
            elif ch == "r":
                k += 1
            else:
                k = -1
            if k != -1 and k < n:
                if src[k] == "#" and k + 1 < n and (src[k+1].isalpha() or src[k+1] == "_") and ch == "r":
                    # Raw identifier r#foo
                    j = k + 1
                    while j < n and (src[j].isalnum() or src[j] == "_"):
                        j += 1
                    toks.append(Tok("raw_ident", src[i:j], i, j, line))
                    i = j
                    continue
                hashes = 0
                kk = k
                while kk < n and src[kk] == "#":
                    hashes += 1
                    kk += 1
                if kk < n and src[kk] == '"':
                    end_delim = '"' + "#" * hashes
                    start_line = line
                    pos = src.find(end_delim, kk + 1)
                    j = (pos + len(end_delim)) if pos != -1 else n
                    line += src[i:j].count("\n")
                    toks.append(Tok("str", src[i:j], i, j, start_line))
                    i = j
                    continue
        # Byte / C string literal b"..." / c"..."
        if ch in ("b", "c") and i + 1 < n and src[i + 1] == '"':
            start_line = line
            j = i + 2
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == "\n":
                    line += 1
                if src[j] == '"':
                    j += 1
                    break
                j += 1
            toks.append(Tok("str", src[i:j], i, j, start_line))
            i = j
            continue
        # Byte char literal b'...'
        if ch == "b" and i + 1 < n and src[i + 1] == "'":
            j = i + 2
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == "'":
                    j += 1
                    break
                j += 1
            toks.append(Tok("char", src[i:j], i, j, line))
            i = j
            continue
        # Normal string literal
        if ch == '"':
            start_line = line
            j = i + 1
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == "\n":
                    line += 1
                if src[j] == '"':
                    j += 1
                    break
                j += 1
            toks.append(Tok("str", src[i:j], i, j, start_line))
            i = j
            continue
        # Char literal vs lifetime
        if ch == "'":
            if i + 2 < n and src[i + 1] == "\\":
                j = i + 3
                while j < n and src[j] != "'" and src[j] != "\n":
                    j += 1
                if j < n and src[j] == "'":
                    j += 1
                toks.append(Tok("char", src[i:j], i, j, line))
                i = j
                continue
            if i + 2 < n and src[i + 2] == "'" and src[i + 1] != "'":
                toks.append(Tok("char", src[i:i+3], i, i+3, line))
                i += 3
                continue
            # Lifetime / label
            j = i + 1
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            if j > i + 1:
                toks.append(Tok("lifetime", src[i:j], i, j, line))
                i = j
                continue
            toks.append(Tok("punct", ch, i, i + 1, line))
            i += 1
            continue
        # Identifier
        if ch.isalpha() or ch == "_":
            j = i + 1
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            toks.append(Tok("ident", src[i:j], i, j, line))
            i = j
            continue
        # Number
        if ch.isdigit():
            j = i + 1
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            toks.append(Tok("num", src[i:j], i, j, line))
            i = j
            continue
        # Multi-char punct
        if i + 1 < n and src[i:i+2] in ("::", "->", "=>", "..", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>"):
            if i + 2 < n and src[i:i+3] in ("..=", "<<=", ">>="):
                toks.append(Tok("punct", src[i:i+3], i, i+3, line))
                i += 3
                continue
            toks.append(Tok("punct", src[i:i+2], i, i+2, line))
            i += 2
            continue
        toks.append(Tok("punct", ch, i, i + 1, line))
        i += 1
    return toks


def code_tokens(toks: List[Tok]) -> List[Tok]:
    return [t for t in toks if t.kind not in ("ws", "comment")]


def find_matching_delim(ctoks: List[Tok], open_idx: int, open_ch: str, close_ch: str) -> Optional[int]:
    depth = 0
    for i in range(open_idx, len(ctoks)):
        t = ctoks[i].text
        if t == open_ch:
            depth += 1
        elif t == close_ch:
            depth -= 1
            if depth == 0:
                return i
    return None


@dataclass
class FnItem:
    name: str
    fn_tok_idx: int       # index in ctoks of `fn`
    sig_start: int        # char offset of `fn` (or preceding qualifiers)
    sig_end: int          # char offset of `{`
    body_open: int        # char offset of `{`
    body_close: int       # char offset of `}` (inclusive)
    body_open_idx: int    # index in ctoks of `{`
    body_close_idx: int   # index in ctoks of `}`
    start_line: int       # 1-based line of `fn`
    end_line: int         # 1-based line of `}`
    is_const: bool
    is_async: bool
    is_unsafe: bool
    in_impl: bool
    in_trait: bool
    depth: int            # brace depth where `fn` appears (0 = top-level, 1 = inside impl/mod/fn)
    ret_text: str         # return type text (empty if unit)
    params_text: str      # parameter list text inside (...)
    sig_text: str         # full signature text from `fn` to `{`


def find_fn_items(src: str) -> List[FnItem]:
    """Find all function definitions with bodies (`{ ... }`) in Rust source."""
    toks = tokenize_rust(src)
    ctoks = code_tokens(toks)
    out: List[FnItem] = []
    brace_stack: List[str] = []  # track enclosing block kind ('impl', 'trait', 'mod', 'fn', 'other')

    i = 0
    n = len(ctoks)
    while i < n:
        t = ctoks[i]
        # Skip `macro_rules! name { ... }` token trees: they are unexpanded macro templates, not AST fn items.
        if t.kind == "ident" and t.text == "macro_rules" and i + 1 < n and ctoks[i + 1].text == "!":
            j = i + 2
            if j < n and ctoks[j].kind in ("ident", "raw_ident"):
                j += 1
            if j < n and ctoks[j].text in ("{", "(", "["):
                oc = ctoks[j].text
                cc = {"{": "}", "(": ")", "[": "]"}[oc]
                end_m = find_matching_delim(ctoks, j, oc, cc)
                if end_m is not None:
                    i = end_m + 1
                    continue
        if t.text == "{":
            brace_stack.append("other")
            i += 1
            continue
        if t.text == "}":
            if brace_stack:
                brace_stack.pop()
            i += 1
            continue
        # Detect impl/trait/mod headers to label their brace
        if t.kind == "ident" and t.text in ("impl", "trait", "mod"):
            kind_kw = t.text
            # Check if this has a `{` before `;`
            j = i + 1
            ang = 0
            par = 0
            while j < n:
                tx = ctoks[j].text
                if tx == "<":
                    ang += 1
                elif tx == ">" and ang > 0:
                    ang -= 1
                elif tx == "(":
                    par += 1
                elif tx == ")" and par > 0:
                    par -= 1
                elif tx == "{" and ang == 0 and par == 0:
                    break
                elif tx == ";" and ang == 0 and par == 0:
                    j = -1
                    break
                j += 1
            if j != -1 and j < n and ctoks[j].text == "{":
                # We'll just tag when we hit that `{` by scanning normally — simpler: track brace_idx -> kind
                pass
        if t.kind == "ident" and t.text == "fn":
            # Exclude fn pointer types like `fn(i32) -> i32`: next token must be an ident/raw_ident
            if i + 1 < n and ctoks[i + 1].kind in ("ident", "raw_ident"):
                fn_name = ctoks[i + 1].text
                # Check qualifiers immediately preceding `fn`
                is_const = False
                is_async = False
                is_unsafe = False
                k = i - 1
                while k >= 0 and ctoks[k].text in ("const", "async", "unsafe", "extern", "pub") or (
                    k >= 0 and ctoks[k].kind == "str" and k >= 1 and ctoks[k - 1].text == "extern"
                ):
                    if ctoks[k].text == "const":
                        is_const = True
                    elif ctoks[k].text == "async":
                        is_async = True
                    elif ctoks[k].text == "unsafe":
                        is_unsafe = True
                    k -= 1
                # Find `(` of params (skipping optional generics <...>)
                j = i + 2
                if j < n and ctoks[j].text == "<":
                    ang = 0
                    while j < n:
                        if ctoks[j].text == "<":
                            ang += 1
                        elif ctoks[j].text == ">":
                            ang -= 1
                            if ang == 0:
                                j += 1
                                break
                        elif ctoks[j].text == ">>":
                            ang -= 2
                            if ang <= 0:
                                j += 1
                                break
                        j += 1
                if j < n and ctoks[j].text == "(":
                    p_close = find_matching_delim(ctoks, j, "(", ")")
                    if p_close is not None:
                        params_text = src[ctoks[j].end:ctoks[p_close].start]
                        # Scan from p_close+1 to `{` or `;`
                        m = p_close + 1
                        ret_start = None
                        ret_end = None
                        while m < n and ctoks[m].text not in ("{", ";"):
                            if ctoks[m].text == "->" and ret_start is None:
                                ret_start = ctoks[m].end
                            if ctoks[m].text == "where" and ret_start is not None and ret_end is None:
                                ret_end = ctoks[m].start
                            m += 1
                        if m < n and ctoks[m].text == "{":
                            b_close = find_matching_delim(ctoks, m, "{", "}")
                            if b_close is not None:
                                if ret_start is not None and ret_end is None:
                                    ret_end = ctoks[m].start
                                ret_text = src[ret_start:ret_end].strip() if ret_start is not None else ""
                                # Determine whether enclosed in impl / trait by looking backwards at open braces
                                # Compute enclosing context cleanly from brace stack
                                out.append(FnItem(
                                    name=fn_name,
                                    fn_tok_idx=i,
                                    sig_start=t.start,
                                    sig_end=ctoks[m].start,
                                    body_open=ctoks[m].start,
                                    body_close=ctoks[b_close].start,
                                    body_open_idx=m,
                                    body_close_idx=b_close,
                                    start_line=t.line,
                                    end_line=ctoks[b_close].line,
                                    is_const=is_const,
                                    is_async=is_async,
                                    is_unsafe=is_unsafe,
                                    in_impl=False,
                                    in_trait=False,
                                    depth=len(brace_stack),
                                    ret_text=ret_text,
                                    params_text=params_text,
                                    sig_text=src[t.start:ctoks[m].start].strip(),
                                ))
        i += 1

    # Annotate in_impl / in_trait by finding impl/trait brace spans
    impl_spans: List[Tuple[int, int]] = []
    trait_spans: List[Tuple[int, int]] = []
    for idx, tok in enumerate(ctoks):
        if tok.kind == "ident" and tok.text in ("impl", "trait"):
            j = idx + 1
            ang = par = 0
            while j < n:
                tx = ctoks[j].text
                if tx == "<":
                    ang += 1
                elif tx == ">" and ang > 0:
                    ang -= 1
                elif tx == "(":
                    par += 1
                elif tx == ")" and par > 0:
                    par -= 1
                elif tx == "{" and ang == 0 and par == 0:
                    bc = find_matching_delim(ctoks, j, "{", "}")
                    if bc is not None:
                        span = (ctoks[j].start, ctoks[bc].start)
                        if tok.text == "impl":
                            impl_spans.append(span)
                        else:
                            trait_spans.append(span)
                    break
                elif tx == ";" and ang == 0 and par == 0:
                    break
                j += 1
    for f in out:
        f.in_impl = any(a < f.sig_start < b for a, b in impl_spans)
        f.in_trait = any(a < f.sig_start < b for a, b in trait_spans)
    return out


# ---------------------------------------------------------------------------
# 2. Rendering, Caching, & rustc/MIR Judging
# ---------------------------------------------------------------------------

def render_with_fallback(src: str, td: str, driver: str = FROZEN_DRIVER, edition: str = "2024", timeout: int = 25) -> Tuple[dict, str]:
    r = shrink.render_page(src, td, driver=driver, edition=edition, timeout=timeout)
    if r["status"] == "compile_err" and edition == "2024":
        td2 = os.path.join(td, "ed2021")
        os.makedirs(td2, exist_ok=True)
        r2 = shrink.render_page(src, td2, driver=driver, edition="2021", timeout=timeout)
        if r2["status"] == "ok":
            return r2, "2021"
    return r, edition


def _cache_worker(args: Tuple[str, str, str, str, str]) -> Tuple[str, str, str, str, int]:
    prog_id, origin, src, cache_dir, driver = args
    svg_path = os.path.join(cache_dir, "pages", f"{prog_id}.svg.gz")
    src_path = os.path.join(cache_dir, "src", f"{prog_id}.rs")
    with tempfile.TemporaryDirectory() as td:
        r, ed = render_with_fallback(src, td, driver=driver, edition="2024")
        if r["status"] != "ok":
            return prog_id, origin, r["status"], ed, 0
        with open(src_path, "w", encoding="utf-8") as fp:
            fp.write(src)
        with gzip.open(svg_path, "wt", encoding="utf-8", compresslevel=3) as fp:
            fp.write(r["timeline_panel"])
        return prog_id, origin, "ok", ed, len(src.splitlines())


def build_cache(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, n_gen: int = 5000, jobs: int = 16) -> dict:
    """Render & cache all 4,706 corpus programs + n_gen compiling generated programs once."""
    os.makedirs(os.path.join(cache_dir, "pages"), exist_ok=True)
    os.makedirs(os.path.join(cache_dir, "src"), exist_ok=True)
    manifest_path = os.path.join(cache_dir, "manifest.json")

    t0 = time.time()
    corpus_map = json.load(open(CORPUS_SOURCES_JSON, encoding="utf-8"))
    work: List[Tuple[str, str, str, str, str]] = []
    for name, path in sorted(corpus_map.items()):
        try:
            src = open(path, encoding="utf-8").read()
        except Exception:
            continue
        work.append((f"corpus__{name}", "corpus", src, cache_dir, driver))

    manifest = {
        "driver": driver,
        "driver_sha256": hashlib.sha256(open(driver, "rb").read()).hexdigest(),
        "corpus_total": len(work),
        "corpus_ok": 0,
        "corpus_err": 0,
        "gen_seeds_tried": 0,
        "gen_ok": 0,
        "programs": {},  # prog_id -> {"origin": ..., "edition": ..., "lines": ...}
    }

    sys.stderr.write(f"[cache] Rendering {len(work)} corpus programs on {jobs} workers...\n")
    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for idx, (pid, origin, st, ed, nlines) in enumerate(ex.map(_cache_worker, work, chunksize=16), 1):
            if st == "ok":
                manifest["corpus_ok"] += 1
                manifest["programs"][pid] = {"origin": origin, "edition": ed, "lines": nlines}
            else:
                manifest["corpus_err"] += 1
            if idx % 1000 == 0 or idx == len(work):
                sys.stderr.write(f"  corpus {idx}/{len(work)} ok={manifest['corpus_ok']} err={manifest['corpus_err']} ({time.time()-t0:.1f}s)\n")

    # Now generate until we have n_gen compiling programs
    sys.stderr.write(f"[cache] Rendering {n_gen} compiling generated programs...\n")
    seed = 1
    gen_ok = 0
    batch_sz = 600
    with ProcessPoolExecutor(max_workers=jobs) as ex:
        while gen_ok < n_gen:
            need = n_gen - gen_ok
            n_try = max(batch_sz, int(need * 1.25))
            gwork = []
            for _ in range(n_try):
                src, _tags = progen.generate_program(seed)
                gwork.append((f"gen__{seed:06d}", "gen", src, cache_dir, driver))
                seed += 1
            for pid, origin, st, ed, nlines in ex.map(_cache_worker, gwork, chunksize=16):
                manifest["gen_seeds_tried"] += 1
                if st == "ok":
                    if gen_ok < n_gen:
                        gen_ok += 1
                        manifest["programs"][pid] = {"origin": origin, "edition": ed, "lines": nlines}
                    else:
                        # Clean up excess
                        for f in (os.path.join(cache_dir, "pages", f"{pid}.svg.gz"), os.path.join(cache_dir, "src", f"{pid}.rs")):
                            if os.path.exists(f):
                                os.unlink(f)
            sys.stderr.write(f"  gen {gen_ok}/{n_gen} (seeds tried={manifest['gen_seeds_tried']}, {time.time()-t0:.1f}s)\n")
    manifest["gen_ok"] = gen_ok
    manifest["elapsed_sec"] = round(time.time() - t0, 2)
    with open(manifest_path, "w", encoding="utf-8") as fp:
        json.dump(manifest, fp, indent=2)
    sys.stderr.write(f"[cache] Done: corpus={manifest['corpus_ok']}/{manifest['corpus_total']}, gen={gen_ok}/{manifest['gen_seeds_tried']} in {manifest['elapsed_sec']}s\n")
    return manifest


def load_cached(cache_dir: str, prog_id: str) -> Tuple[str, str]:
    src = open(os.path.join(cache_dir, "src", f"{prog_id}.rs"), encoding="utf-8").read()
    svg = gzip.open(os.path.join(cache_dir, "pages", f"{prog_id}.svg.gz"), "rt", encoding="utf-8").read()
    return src, svg


def dump_mir(src: str, edition: str = "2024") -> Tuple[int, str, str]:
    """Run rustc -Z mir-include-spans -Z mir-opt-level=0 --emit=mir (never executes)."""
    with tempfile.TemporaryDirectory() as td:
        p = os.path.join(td, "probe.rs")
        m = os.path.join(td, "probe.mir")
        with open(p, "w", encoding="utf-8") as fp:
            fp.write(src)
        r = subprocess.run(
            [
                f"{shrink.TOOLCHAIN}/bin/rustc", f"--edition={edition}", "--crate-type=lib",
                "-Z", "mir-include-spans", "-Z", "mir-opt-level=0",
                "--emit=mir", "--cap-lints=allow", "-o", m, p,
            ],
            capture_output=True, text=True, timeout=25,
        )
        mir_txt = open(m, encoding="utf-8").read() if os.path.exists(m) else ""
        return r.returncode, mir_txt, r.stderr


# ---------------------------------------------------------------------------
# 3. Structural Page Representation & Comparison
# ---------------------------------------------------------------------------

LINE_REF_RE = re.compile(r"\bL(\d+)\b")


def remap_line_refs(text: str, line_map: Callable[[int], Optional[int]]) -> str:
    def _sub(m: re.Match) -> str:
        old_ln = int(m.group(1))
        new_ln = line_map(old_ln)
        return f"L{new_ln}" if new_ln is not None else m.group(0)
    return LINE_REF_RE.sub(_sub, text)


def _body_var_canonical_map(pg: rc.Page) -> Tuple[Dict[str, Tuple[str, int]], Dict[str, List[Tuple[str, int, str]]]]:
    """
    Map every `var` ID on `pg` to a structural column key `(label, shadow_idx)`
    within its body, independent of opaque compiler DefId numbers like `b10_p0`.
    Also returns per-body ordered column headers `[(label, shadow_idx, header_text), ...]`.
    """
    hdrs_by_body: Dict[str, List[rc.Mark]] = defaultdict(list)
    for m in pg.marks:
        if m.kind == "header":
            hdrs_by_body[m.body].append(m)

    var_key: Dict[str, Tuple[str, int]] = {}
    body_cols: Dict[str, List[Tuple[str, int, str]]] = {}
    for body, hs in hdrs_by_body.items():
        hs_sorted = sorted(hs, key=lambda h: (h.x if h.x is not None else 1e9, h.label, h.var))
        counts: Counter = Counter()
        cols = []
        for h in hs_sorted:
            idx = counts[h.label]
            counts[h.label] += 1
            var_key[h.var] = (h.label, idx)
            cols.append((h.label, idx, h.header_text))
        body_cols[body] = cols

    # Fallback for non-header vars (calls, fn, closure_frame, temps)
    for m in pg.marks:
        if m.var and m.var not in var_key:
            var_key[m.var] = (m.label, 0)
        if m.to and m.to not in var_key:
            var_key[m.to] = (m.to_label, 0)
    return var_key, body_cols


def _body_line_spans(pg: rc.Page) -> Dict[str, Tuple[int, int]]:
    spans: Dict[str, List[int]] = defaultdict(list)
    for m in pg.marks:
        if m.line is not None:
            spans[m.body].append(m.line)
        if m.line_end is not None:
            spans[m.body].append(m.line_end)
    return {b: (min(ls), max(ls)) for b, ls in spans.items() if ls}


def canonical_mark_tuple(
    m: rc.Mark,
    var_key: Dict[str, Tuple[str, int]],
    line_map: Optional[Callable[[int], Optional[int]]] = None,
    text_map: Optional[Callable[[str], str]] = None,
    label_map: Optional[Callable[[str], str]] = None,
    ignore_lines: bool = False,
) -> tuple:
    """Convert a Mark into a canonical structural tuple for exact diffing."""
    lbl_fn = label_map or (lambda s: s)
    txt_fn = text_map or (lambda s: s)

    vk = var_key.get(m.var, (m.label, 0)) if m.var else ("", 0)
    col = (lbl_fn(vk[0]), vk[1]) if vk[0] else ("", 0)
    if m.to:
        tk = var_key.get(m.to, (m.to_label, 0))
        to_col = (lbl_fn(tk[0]), tk[1])
    else:
        to_col = ("", 0)

    if ignore_lines:
        ln, ln_end = None, None
    elif line_map is not None:
        ln = line_map(m.line) if m.line is not None else None
        ln_end = line_map(m.line_end) if m.line_end is not None else None
    else:
        ln, ln_end = m.line, m.line_end

    tt = m.tooltip
    if line_map is not None and not ignore_lines:
        tt = remap_line_refs(tt, line_map)
    elif ignore_lines:
        tt = LINE_REF_RE.sub("L*", tt)
    tt = txt_fn(tt)
    hdr_txt = lbl_fn(m.header_text) if m.header_text else ""

    return (
        m.kind,
        col,
        to_col,
        ln,
        ln_end,
        m.state,
        m.event,
        m.drop_attr or "",
        m.drop_shape,
        m.stroke_style,
        m.ref_class,
        m.pointer_none,
        hdr_txt,
        tt,
    )


def extract_structural_slice(
    pg: rc.Page,
    include_body: Optional[Callable[[str, Optional[Tuple[int, int]]], bool]] = None,
    include_mark: Optional[Callable[[rc.Mark], bool]] = None,
    line_map: Optional[Callable[[int], Optional[int]]] = None,
    text_map: Optional[Callable[[str], str]] = None,
    label_map: Optional[Callable[[str], str]] = None,
    ignore_lines: bool = False,
    check_rows: bool = True,
) -> dict:
    """
    Extract canonical structural representation of a page (or subset of bodies/marks):
      - n_rows (optional)
      - columns: sorted list of (body_line_key, [(label, shadow_idx, header_text), ...])
      - marks: Counter of canonical_mark_tuple
    """
    var_key, body_cols = _body_var_canonical_map(pg)
    b_spans = _body_line_spans(pg)
    lbl_fn = label_map or (lambda s: s)

    kept_bodies: Set[str] = set()
    for b in set(list(body_cols.keys()) + list(b_spans.keys()) + [m.body for m in pg.marks]):
        sp = b_spans.get(b)
        if include_body is None or include_body(b, sp):
            kept_bodies.add(b)

    cols_by_body_key = []
    for b in kept_bodies:
        cols = [(lbl_fn(l), idx, lbl_fn(ht)) for (l, idx, ht) in body_cols.get(b, [])]
        if not cols:
            continue
        sp = b_spans.get(b)
        if sp and not ignore_lines:
            s0 = line_map(sp[0]) if line_map else sp[0]
            s1 = line_map(sp[1]) if line_map else sp[1]
            bkey = (s0, s1)
        else:
            bkey = tuple(cols)
        cols_by_body_key.append((bkey, tuple(cols)))
    cols_by_body_key.sort(key=lambda x: str(x[0]))

    marks_counter: Counter = Counter()
    for m in pg.marks:
        if m.body not in kept_bodies:
            continue
        if include_mark is not None and not include_mark(m):
            continue
        tup = canonical_mark_tuple(
            m, var_key, line_map=line_map, text_map=text_map, label_map=label_map, ignore_lines=ignore_lines
        )
        marks_counter[tup] += 1

    return {
        "n_rows": pg.n_rows if check_rows else None,
        "columns": cols_by_body_key,
        "marks": marks_counter,
    }


def diff_structural(s1: dict, s2: dict) -> Optional[dict]:
    """Return None if two structural slices match exactly, else a structured diff summary."""
    diffs = {}
    if s1["n_rows"] is not None and s2["n_rows"] is not None and s1["n_rows"] != s2["n_rows"]:
        diffs["n_rows"] = (s1["n_rows"], s2["n_rows"])
    if s1["columns"] != s2["columns"]:
        diffs["columns"] = (s1["columns"], s2["columns"])
    only1 = s1["marks"] - s2["marks"]
    only2 = s2["marks"] - s1["marks"]
    if only1 or only2:
        diffs["only_orig"] = list(only1.elements())[:20]
        diffs["only_trans"] = list(only2.elements())[:20]
        diffs["n_only_orig"] = sum(only1.values())
        diffs["n_only_trans"] = sum(only2.values())
    if not diffs:
        return None
    # Classify primary cause tag for grouping
    diffs["cause"] = classify_structural_diff(diffs)
    return diffs


def classify_structural_diff(diffs: dict) -> str:
    if "n_rows" in diffs and "only_orig" not in diffs and "columns" not in diffs:
        return "row_count_changed"
    o1 = diffs.get("only_orig", [])
    o2 = diffs.get("only_trans", [])
    kinds1 = Counter(t[0] for t in o1)
    kinds2 = Counter(t[0] for t in o2)
    if "columns" in diffs and not o1 and not o2:
        return "column_order_or_set_changed"
    # Check if same (kind, col, line) changed tooltip / style / event / state
    by_slot1 = {(t[0], t[1], t[3], t[4]): t for t in o1}
    by_slot2 = {(t[0], t[1], t[3], t[4]): t for t in o2}
    shared = set(by_slot1) & set(by_slot2)
    if shared:
        k = next(iter(shared))
        t1, t2 = by_slot1[k], by_slot2[k]
        if t1[9] != t2[9]:
            return f"line_style_changed:{t1[9]}->{t2[9]}"
        if t1[5] != t2[5]:
            return f"state_changed:{t1[5]}->{t2[5]}"
        if t1[6] != t2[6] or t1[7] != t2[7] or t1[8] != t2[8]:
            return f"event_or_drop_changed:{t1[0]}:{t1[6]}->{t2[6]}"
        if t1[13] != t2[13]:
            return f"tooltip_changed:{t1[0]}"
        if t1[2] != t2[2]:
            return f"arrow_target_changed:{t1[0]}"
        return f"mark_attr_changed:{t1[0]}"
    if "columns" in diffs:
        return "columns_changed"
    # Check missing/extra mark kind
    all_k = sorted(set(kinds1) | set(kinds2))
    return "marks_diff:" + "+".join(f"{k}({kinds1[k]}/{kinds2[k]})" for k in all_k[:3])


# ---------------------------------------------------------------------------
# 4. Planted Fault Injector (proves each comparator & account checker catches faults)
# ---------------------------------------------------------------------------

def plant_svg_fault(svg_text: str, fault_kind: str) -> Optional[str]:
    """
    Mutate a valid SVG page in a controlled, reader-visible way:
      - 'extra_sentence': append an extra sentence to a tooltip
      - 'missing_drop': remove a drop dot element
      - 'wrong_line': increment data-rv-line by 1 on a mark
      - 'wrong_style': change stroke class/style on a timeline segment
      - 'missing_column': remove a header element
      - 'wrong_arrow': change arrow destination or drop an arrow
      - 'flip_certainty': flip 'may ' <-> definite in a segment tooltip
      - 'missing_borrow_end': remove a borrow-end dot
      - 'double_drop': duplicate a drop dot
    Returns mutated SVG string, or None if the SVG has no target for that fault.
    """
    root = ET.fromstring(svg_text)
    parent_map = {c: p for p in root.iter() for c in p}

    if fault_kind == "extra_sentence":
        for el in root.iter():
            tt = el.attrib.get("data-tooltip-text", "")
            if tt and el.attrib.get("data-rv-kind") in ("dot", "line", "arrow", "header"):
                el.attrib["data-tooltip-text"] = tt + " x is dropped."
                return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "missing_drop":
        for el in list(root.iter()):
            if el.attrib.get("data-rv-kind") == "dot" and (
                "drop" in el.attrib.get("data-rv-event", "")
                or el.attrib.get("data-rv-drop")
                or "dropped" in el.attrib.get("data-tooltip-text", "")
            ):
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
        # Fallback: remove any dot
        for el in list(root.iter()):
            if el.attrib.get("data-rv-kind") == "dot":
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "wrong_line":
        for el in root.iter():
            if el.attrib.get("data-rv-kind") in ("dot", "arrow", "call") and "data-rv-line" in el.attrib:
                ln = int(el.attrib["data-rv-line"])
                el.attrib["data-rv-line"] = str(ln + 1)
                return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "wrong_style":
        for el in root.iter():
            if el.attrib.get("data-rv-kind") == "line":
                for ch in el:
                    cls = ch.attrib.get("class", "")
                    if cls in ("solid", "hollow", "lent"):
                        ch.attrib["class"] = "hollow" if cls != "hollow" else "solid"
                        return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "missing_column":
        for el in list(root.iter()):
            if el.attrib.get("data-rv-kind") == "header":
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "wrong_arrow":
        for el in list(root.iter()):
            if el.attrib.get("data-rv-kind") == "arrow":
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "flip_certainty":
        for el in root.iter():
            if el.attrib.get("data-rv-kind") in ("line", "branch_line"):
                tt = el.attrib.get("data-tooltip-text", "")
                if " may " in tt:
                    el.attrib["data-tooltip-text"] = tt.replace(" may ", " ", 1)
                    return ET.tostring(root, encoding="unicode")
                if " is no longer usable" in tt:
                    el.attrib["data-tooltip-text"] = tt.replace(" is no longer usable", " may have been moved", 1)
                    return ET.tostring(root, encoding="unicode")
                if " can be read" in tt:
                    el.attrib["data-tooltip-text"] = tt.replace(" can be read", " may be read", 1)
                    return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "missing_borrow_end":
        for el in list(root.iter()):
            if el.attrib.get("data-rv-kind") == "dot" and (
                "borrow_end" in el.attrib.get("data-rv-event", "")
                or "borrow of" in el.attrib.get("data-tooltip-text", "").lower()
                or "no longer borrowed" in el.attrib.get("data-tooltip-text", "").lower()
                or "ends" in el.attrib.get("data-tooltip-text", "").lower()
            ):
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
        return None

    if fault_kind == "double_drop":
        import copy
        for el in list(root.iter()):
            if el.attrib.get("data-rv-kind") == "dot" and (
                "drop" in el.attrib.get("data-rv-event", "")
                or el.attrib.get("data-rv-drop")
            ):
                p = parent_map.get(el)
                if p is not None:
                    dup = copy.deepcopy(el)
                    ln = int(dup.attrib.get("data-rv-line", "1"))
                    dup.attrib["data-rv-line"] = str(max(1, ln - 1))
                    dup.attrib["data-rv-id"] = dup.attrib.get("data-rv-id", "") + "_dup"
                    # Strip scope-end `goes out of scope.` so it represents a spurious mid-block drop
                    tt = dup.attrib.get("data-tooltip-text", "")
                    tt = re.sub(r"[^.]*goes out of scope\.\s*", "", tt)
                    dup.attrib["data-tooltip-text"] = tt or "Its String is dropped here."
                    p.append(dup)
                    return ET.tostring(root, encoding="unicode")
        return None

    raise ValueError(f"Unknown fault_kind: {fault_kind}")


# ---------------------------------------------------------------------------
# 5. Property 1: Body of a called function
# ---------------------------------------------------------------------------

def _fn_called_in_other(f: FnItem, all_fns: List[FnItem], src: str) -> bool:
    """True if `f.name` is referenced as an identifier inside another non-overlapping function body."""
    pat = re.compile(r"\b" + re.escape(f.name) + r"\b")
    for g in all_fns:
        if g is f:
            continue
        # Skip nested/enclosing overlap
        if not (g.body_close < f.sig_start or f.body_close < g.sig_start):
            continue
        body_txt = src[g.body_open:g.body_close + 1]
        if pat.search(body_txt):
            return True
    return False


def transform_prop1(src: str) -> Optional[Tuple[str, dict]]:
    """
    Replace the body of one called, non-const, non-RPIT function F with `{ todo!() }`
    (padded with blank lines so all other functions keep identical line numbers).
    Returns (transformed_src, meta) or None if no eligible called function exists.
    """
    fns = find_fn_items(src)
    # Only functions not nested inside another function body (top-level or impl/trait/mod)
    top_fns = []
    for f in fns:
        nested_in_fn = any(
            g is not f and g.body_open < f.sig_start and f.body_close < g.body_close
            for g in fns
        )
        if not nested_in_fn:
            top_fns.append(f)
    if len(top_fns) < 2:
        return None

    # Prefer called non-const functions whose return type does not contain `impl `
    candidates = []
    for f in top_fns:
        if f.is_const:
            continue
        if re.search(r"\bimpl\b", f.ret_text):
            continue
        if f.name == "main":
            continue
        body_inner = src[f.body_open + 1:f.body_close].strip()
        if body_inner in ("todo!()", "todo!();"):
            continue
        if _fn_called_in_other(f, top_fns, src):
            candidates.append(f)

    if not candidates:
        return None

    # Prefer a called lifetime/ref-returning function when available, else first eligible called fn
    candidates.sort(key=lambda f: (0 if ("'" in f.sig_text or "&" in f.ret_text) else 1, f.start_line))
    target = candidates[0]
    orig_body = src[target.body_open:target.body_close + 1]
    n_newlines = orig_body.count("\n")

    # Choose replacement body: non-diverging valid body when straightforward, else todo!()
    body_expr = "todo!()"
    orig_inner = src[target.body_open + 1:target.body_close].strip()
    if not target.ret_text and not target.is_async:
        if orig_inner not in ("", "{}"):
            body_expr = ""  # empty unit body `{}` (valid non-diverging body)
    elif "&" in target.ret_text and not target.is_async:
        # Try picking a parameter whose declared type matches ret_text and differs from orig_inner
        for pchunk in target.params_text.split(","):
            if ":" in pchunk:
                pname, pty = pchunk.split(":", 1)
                pname = pname.strip().lstrip("mut ").strip()
                pty = pty.strip()
                if pty == target.ret_text and re.match(r"^[a-z_][a-zA-Z0-9_]*$", pname) and pname != orig_inner:
                    body_expr = pname
                    break

    if n_newlines == 0:
        new_body = "{ " + body_expr + " }" if body_expr else "{}"
    else:
        new_body = "{" + ((" " + body_expr) if body_expr else "") + ("\n" * n_newlines) + "}"
    new_src = src[:target.body_open] + new_body + src[target.body_close + 1:]
    if new_src == src:
        return None

    meta = {
        "target_fn": target.name,
        "target_sig": target.sig_text,
        "replacement": body_expr or "{}",
        "f_start_line": target.start_line,
        "f_end_line": target.end_line,
        "n_fns": len(top_fns),
    }
    return new_src, meta


def compare_prop1(svg_orig: str, svg_trans: str, meta: dict, prog_id: str = "p") -> Optional[dict]:
    """Compare all marks/columns/rows/styles/sentences of ALL OTHER functions (outside F's line span)."""
    pg1 = rc.parse_page(prog_id, svg_orig)
    pg2 = rc.parse_page(prog_id, svg_trans)
    f0, f1 = meta["f_start_line"], meta["f_end_line"]

    def outside_f(_body: str, span: Optional[Tuple[int, int]]) -> bool:
        if span is None:
            return False
        if span[0] >= f0 and span[1] <= f1:
            return False
        return True

    def mark_outside_f(m: rc.Mark) -> bool:
        if m.line is not None and f0 <= m.line <= f1 and (m.line_end is None or f0 <= m.line_end <= f1):
            return False
        return True

    s1 = extract_structural_slice(pg1, include_body=outside_f, include_mark=mark_outside_f, check_rows=False)
    s2 = extract_structural_slice(pg2, include_body=outside_f, include_mark=mark_outside_f, check_rows=False)
    return diff_structural(s1, s2)


def _prop1_worker(args: Tuple[str, str, str, str]) -> dict:
    prog_id, edition, cache_dir, driver = args
    src, svg1 = load_cached(cache_dir, prog_id)
    tr = transform_prop1(src)
    if tr is None:
        return {"prog_id": prog_id, "status": "not_applicable"}
    new_src, meta = tr
    with tempfile.TemporaryDirectory() as td:
        r = shrink.render_page(new_src, td, driver=driver, edition=edition)
        if r["status"] != "ok":
            return {"prog_id": prog_id, "status": "trans_compile_err", "err": r["stderr"][:160]}
        svg2 = r["timeline_panel"]
    diff = compare_prop1(svg1, svg2, meta, prog_id=prog_id)
    if diff is None:
        return {"prog_id": prog_id, "status": "pass", "meta": meta}
    return {"prog_id": prog_id, "status": "violation", "meta": meta, "diff": diff, "edition": edition}


def run_prop1(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, info["edition"], cache_dir, driver) for pid, info in sorted(manifest["programs"].items())]
    t0 = time.time()
    counts = Counter()
    by_origin = defaultdict(Counter)
    causes = Counter()
    violations = []
    sample_pass_id = None
    sample_pass_meta = None

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop1_worker, work, chunksize=24):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            st = res["status"]
            counts[st] += 1
            by_origin[orig][st] += 1
            if st == "pass" and sample_pass_id is None:
                sample_pass_id = pid
                sample_pass_meta = res["meta"]
            elif st == "violation":
                c = res["diff"]["cause"]
                causes[c] += 1
                violations.append(res)

    # Verify planted faults on a passing case
    planted = {}
    if sample_pass_id is not None:
        src1, svg1 = load_cached(cache_dir, sample_pass_id)
        tr = transform_prop1(src1)
        assert tr is not None
        new_src, meta = tr
        with tempfile.TemporaryDirectory() as td:
            r = shrink.render_page(new_src, td, driver=driver, edition=manifest["programs"][sample_pass_id]["edition"])
            svg2 = r["timeline_panel"]
        # Pick a passing program that has drops/arrows/lines OUTSIDE F for thorough fault planting
        for cand_pid in [sample_pass_id] + [p for p in manifest["programs"] if p.startswith("gen__")][:30]:
            s_c, g_c = load_cached(cache_dir, cand_pid)
            tr_c = transform_prop1(s_c)
            if not tr_c:
                continue
            ns_c, mt_c = tr_c
            with tempfile.TemporaryDirectory() as td:
                rc2 = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][cand_pid]["edition"])
                if rc2["status"] != "ok":
                    continue
                g2_c = rc2["timeline_panel"]
            if compare_prop1(g_c, g2_c, mt_c, cand_pid) is not None:
                continue
            # Try planting faults on marks outside F
            ok_all = True
            res_p = {}
            for fk in ("extra_sentence", "missing_drop", "wrong_line", "wrong_style", "missing_column", "wrong_arrow"):
                mut = plant_svg_fault_in_slice(g2_c, fk, exclude_span=(mt_c["f_start_line"], mt_c["f_end_line"]))
                if mut is None:
                    ok_all = False
                    break
                d = compare_prop1(g_c, mut, mt_c, cand_pid)
                res_p[fk] = (d is not None, d["cause"] if d else None)
            if ok_all:
                planted = {"prog_id": cand_pid, "results": res_p}
                break

    out = {
        "property": 1,
        "elapsed_sec": round(time.time() - t0, 2),
        "counts": dict(counts),
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "causes": dict(causes.most_common()),
        "planted_faults": planted,
        "violations": violations,
    }
    with open(os.path.join(cache_dir, "prop_1.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop1] Done in {out['elapsed_sec']}s: {dict(counts)} causes={dict(causes.most_common(10))}\n")
    sys.stderr.write(f"[prop1] Planted faults: {planted}\n")
    return out


def plant_svg_fault_in_slice(svg_text: str, fault_kind: str, exclude_span: Optional[Tuple[int, int]] = None) -> Optional[str]:
    """Plant a fault specifically on a mark outside `exclude_span`."""
    root = ET.fromstring(svg_text)
    parent_map = {c: p for p in root.iter() for c in p}

    def in_excluded(el: ET.Element) -> bool:
        if exclude_span is None:
            return False
        ln = el.attrib.get("data-rv-line")
        le = el.attrib.get("data-rv-line-end")
        if ln is not None:
            l1 = int(ln)
            l2 = int(le) if le is not None else l1
            if exclude_span[0] <= l1 <= exclude_span[1] and exclude_span[0] <= l2 <= exclude_span[1]:
                return True
        return False

    # Build body->in_excluded map for headers
    body_lines: Dict[str, List[int]] = defaultdict(list)
    for el in root.iter():
        b = el.attrib.get("data-rv-body")
        if b and "data-rv-line" in el.attrib:
            body_lines[b].append(int(el.attrib["data-rv-line"]))
        if b and "data-rv-line-end" in el.attrib:
            body_lines[b].append(int(el.attrib["data-rv-line-end"]))
    excluded_bodies = set()
    if exclude_span is not None:
        for b, ls in body_lines.items():
            if ls and min(ls) >= exclude_span[0] and max(ls) <= exclude_span[1]:
                excluded_bodies.add(b)

    def ok_el(el: ET.Element) -> bool:
        b = el.attrib.get("data-rv-body", "")
        if b in excluded_bodies:
            return False
        return not in_excluded(el)

    if fault_kind == "extra_sentence":
        for el in root.iter():
            if ok_el(el) and el.attrib.get("data-tooltip-text") and el.attrib.get("data-rv-kind") in ("dot", "line", "arrow"):
                el.attrib["data-tooltip-text"] += " x is dropped."
                return ET.tostring(root, encoding="unicode")
    elif fault_kind == "missing_drop":
        for el in list(root.iter()):
            if ok_el(el) and el.attrib.get("data-rv-kind") == "dot" and (
                "drop" in el.attrib.get("data-rv-event", "") or el.attrib.get("data-rv-drop")
            ):
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
    elif fault_kind == "wrong_line":
        for el in root.iter():
            if ok_el(el) and el.attrib.get("data-rv-kind") in ("dot", "arrow", "call") and "data-rv-line" in el.attrib:
                el.attrib["data-rv-line"] = str(int(el.attrib["data-rv-line"]) + 1)
                return ET.tostring(root, encoding="unicode")
    elif fault_kind == "wrong_style":
        for el in root.iter():
            if ok_el(el) and el.attrib.get("data-rv-kind") == "line":
                for ch in el:
                    cls = ch.attrib.get("class", "")
                    if cls in ("solid", "hollow", "lent"):
                        ch.attrib["class"] = "hollow" if cls != "hollow" else "solid"
                        return ET.tostring(root, encoding="unicode")
    elif fault_kind == "missing_column":
        for el in list(root.iter()):
            if ok_el(el) and el.attrib.get("data-rv-kind") == "header":
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
    elif fault_kind == "wrong_arrow":
        for el in list(root.iter()):
            if ok_el(el) and el.attrib.get("data-rv-kind") == "arrow":
                p = parent_map.get(el)
                if p is not None:
                    p.remove(el)
                    return ET.tostring(root, encoding="unicode")
    return None


# ---------------------------------------------------------------------------
# 6. Property 2: Renaming (locals, parameters, fields; lengths, words, raw idents)
# ---------------------------------------------------------------------------

WORD_LIKE_NAMES = ["the", "value", "it", "line", "call", "from", "into", "that", "holds", "until"]
RAW_IDENT_NAMES = ["r#type", "r#match", "r#move", "r#let", "r#ref", "r#fn", "r#in", "r#for", "r#loop", "r#struct"]
LONG_NAMES = [
    "renamed_longer_alpha", "renamed_longer_beta", "renamed_longer_gamma",
    "renamed_longer_delta", "renamed_longer_epsilon", "renamed_longer_zeta",
    "renamed_longer_eta", "renamed_longer_theta",
]
SHORT_NAMES = ["q0", "q1", "q2", "q3", "q4", "q5", "q6", "q7", "q8", "q9"]


def _collect_renameable_idents(src: str) -> Tuple[List[str], Set[str]]:
    """
    Collect local variable, parameter, and local struct-field names that can be
    cleanly renamed across the file without clashing with item/method/path/macro names.
    Returns (ordered_candidates, all_existing_idents).
    """
    toks = tokenize_rust(src)
    ctoks = code_tokens(toks)
    n = len(ctoks)

    all_idents: Set[str] = set()
    forbidden: Set[str] = set(RUST_KEYWORDS) | {"self", "Self", "_"}
    candidates: List[str] = []
    cand_set: Set[str] = set()

    for idx, t in enumerate(ctoks):
        if t.kind in ("ident", "raw_ident"):
            all_idents.add(t.text)
            if t.kind == "raw_ident":
                all_idents.add(t.text[2:])

    # Collect format-string interpolated idents like `"{x}"` or `"{x:?}"` so we don't break format macros
    fmt_re = re.compile(r"\{([a-zA-Z_][a-zA-Z0-9_]*)(?::[^}]*)?\}")
    for t in toks:
        if t.kind == "str":
            for m in fmt_re.finditer(t.text):
                forbidden.add(m.group(1))

    # Forbid item names, path segments, macro names, method calls, enum variants, type names
    for idx, t in enumerate(ctoks):
        if t.kind != "ident":
            continue
        prev_t = ctoks[idx - 1].text if idx > 0 else ""
        next_t = ctoks[idx + 1].text if idx + 1 < n else ""
        if prev_t in ("fn", "struct", "enum", "trait", "type", "mod", "const", "static", "use", "::", "extern", "union"):
            forbidden.add(t.text)
        if next_t in ("::", "!"):
            forbidden.add(t.text)
        if prev_t == "." and next_t in ("(", "::"):
            forbidden.add(t.text)
        # Skip PascalCase identifiers (types / enum variants)
        if t.text[0].isupper():
            forbidden.add(t.text)
        # Skip inside attributes #[...]
        if prev_t in ("#", "[") or (idx >= 2 and ctoks[idx - 2].text == "#" and prev_t == "["):
            forbidden.add(t.text)

    # Also forbid names inside `#[...]` attribute groups and `use ...;` statements and `macro_rules!`
    i = 0
    while i < n:
        if ctoks[i].text == "#" and i + 1 < n and ctoks[i + 1].text in ("[", "!"):
            j = i + 1
            if ctoks[j].text == "!":
                j += 1
            if j < n and ctoks[j].text == "[":
                end_a = find_matching_delim(ctoks, j, "[", "]")
                if end_a is not None:
                    for k in range(j, end_a + 1):
                        if ctoks[k].kind == "ident":
                            forbidden.add(ctoks[k].text)
                    i = end_a + 1
                    continue
        if ctoks[i].text == "use":
            j = i + 1
            while j < n and ctoks[j].text != ";":
                if ctoks[j].kind == "ident":
                    forbidden.add(ctoks[j].text)
                j += 1
            i = j + 1
            continue
        if ctoks[i].text == "macro_rules" and i + 1 < n and ctoks[i + 1].text == "!":
            j = i + 2
            if j < n:
                j += 1
            if j < n and ctoks[j].text in ("{", "(", "["):
                oc = ctoks[j].text
                cc = {"{": "}", "(": ")", "[": "]"}[oc]
                end_m = find_matching_delim(ctoks, j, oc, cc)
                if end_m is not None:
                    for k in range(i, end_m + 1):
                        if ctoks[k].kind == "ident":
                            forbidden.add(ctoks[k].text)
                    i = end_m + 1
                    continue
        i += 1

    def add_cand(name: str) -> None:
        if name not in forbidden and name not in cand_set and name[0].islower() or (name.startswith("_") and len(name) > 1 and name not in forbidden and name not in cand_set):
            if name not in forbidden and name not in cand_set:
                cand_set.add(name)
                candidates.append(name)

    # 1. Function parameters
    for f in find_fn_items(src):
        # Scan tokens inside fn parameter list
        j = f.fn_tok_idx + 2
        if j < n and ctoks[j].text == "<":
            ang = 0
            while j < n:
                if ctoks[j].text == "<":
                    ang += 1
                elif ctoks[j].text == ">":
                    ang -= 1
                    if ang == 0:
                        j += 1
                        break
                elif ctoks[j].text == ">>":
                    ang -= 2
                    if ang <= 0:
                        j += 1
                        break
                j += 1
        if j < n and ctoks[j].text == "(":
            pc = find_matching_delim(ctoks, j, "(", ")")
            if pc is not None:
                k = j + 1
                depth = 0
                while k < pc:
                    tx = ctoks[k].text
                    if tx in ("(", "[", "{", "<"):
                        depth += 1
                    elif tx in (")", "]", "}", ">"):
                        depth = max(0, depth - 1)
                    elif depth == 0 and ctoks[k].kind == "ident" and k + 1 < pc and ctoks[k + 1].text == ":":
                        add_cand(ctoks[k].text)
                    k += 1

    # 2. Local bindings: `let [mut] [ref] NAME` and `for NAME in`
    for idx, t in enumerate(ctoks):
        if t.kind == "ident" and t.text == "let":
            k = idx + 1
            while k < n and ctoks[k].text in ("mut", "ref"):
                k += 1
            if k < n and ctoks[k].kind == "ident" and (k + 1 >= n or ctoks[k + 1].text in (":", "=", ";")):
                add_cand(ctoks[k].text)
        elif t.kind == "ident" and t.text == "for":
            k = idx + 1
            while k < n and ctoks[k].text in ("mut", "ref"):
                k += 1
            if k < n and ctoks[k].kind == "ident" and k + 1 < n and ctoks[k + 1].text == "in":
                add_cand(ctoks[k].text)

    # 3. Local struct fields: `struct Name { [pub] field: Ty, ... }`
    i = 0
    while i < n:
        if ctoks[i].kind == "ident" and ctoks[i].text == "struct":
            j = i + 2
            # skip generics and where
            while j < n and ctoks[j].text not in ("{", ";", "("):
                j += 1
            if j < n and ctoks[j].text == "{":
                sc = find_matching_delim(ctoks, j, "{", "}")
                if sc is not None:
                    k = j + 1
                    depth = 0
                    while k < sc:
                        tx = ctoks[k].text
                        if tx in ("(", "[", "{", "<"):
                            depth += 1
                        elif tx in (")", "]", "}", ">"):
                            depth = max(0, depth - 1)
                        elif depth == 0 and ctoks[k].kind == "ident" and k + 1 < sc and ctoks[k + 1].text == ":":
                            add_cand(ctoks[k].text)
                        k += 1
                    i = sc + 1
                    continue
        i += 1

    return candidates, all_idents


def transform_prop2(src: str, seed_idx: int = 0) -> Optional[Tuple[str, dict]]:
    """
    Rename local variables, parameters, and local struct fields to fresh names of
    different lengths, including word-like names (`the`, `value`, `it`, `line`, `call`)
    and raw identifiers (`r#type`, `r#match`, ...).
    """
    cands, existing = _collect_renameable_idents(src)
    if not cands:
        return None

    # Build deterministic injective mapping: mix word-like, raw ident, and different-length names
    used = set(existing)
    rename_map: Dict[str, str] = {}
    w_pool = WORD_LIKE_NAMES[seed_idx % len(WORD_LIKE_NAMES):] + WORD_LIKE_NAMES[:seed_idx % len(WORD_LIKE_NAMES)]
    r_pool = RAW_IDENT_NAMES[seed_idx % len(RAW_IDENT_NAMES):] + RAW_IDENT_NAMES[:seed_idx % len(RAW_IDENT_NAMES)]
    l_pool = LONG_NAMES
    s_pool = SHORT_NAMES

    def pick_from(pool: List[str], old_len: int, need_diff_len: bool = True) -> Optional[str]:
        for name in pool:
            bare = name[2:] if name.startswith("r#") else name
            if name in used or bare in used:
                continue
            if need_diff_len and len(bare) == old_len and not name.startswith("r#"):
                continue
            used.add(name)
            used.add(bare)
            return name
        return None

    for idx, old in enumerate(cands):
        new = None
        if idx % 3 == 0:
            new = pick_from(w_pool, len(old), need_diff_len=True) or pick_from(w_pool, len(old), need_diff_len=False)
        elif idx % 3 == 1:
            new = pick_from(r_pool, len(old), need_diff_len=False)
        if new is None:
            if len(old) <= 4:
                new = pick_from(l_pool, len(old), need_diff_len=True)
            else:
                new = pick_from(s_pool, len(old), need_diff_len=True)
        if new is None:
            k = 0
            while True:
                cand_n = f"rv_ren_{k}_long" if len(old) < 10 else f"z{k}"
                if cand_n not in used:
                    used.add(cand_n)
                    new = cand_n
                    break
                k += 1
        rename_map[old] = new

    # Apply token-level replacement safely (never inside strings/comments/lifetimes/attributes/use/macro_rules)
    toks = tokenize_rust(src)
    out_parts: List[str] = []
    # Precompute protected token spans (attributes, `use ...;`, `macro_rules!`)
    ctoks = code_tokens(toks)
    protected_offsets: Set[int] = set()
    i = 0
    n = len(ctoks)
    while i < n:
        if ctoks[i].text == "#" and i + 1 < n and ctoks[i + 1].text in ("[", "!"):
            j = i + 1 + (1 if ctoks[i + 1].text == "!" else 0)
            if j < n and ctoks[j].text == "[":
                end_a = find_matching_delim(ctoks, j, "[", "]")
                if end_a is not None:
                    for k in range(i, end_a + 1):
                        protected_offsets.add(ctoks[k].start)
                    i = end_a + 1
                    continue
        if ctoks[i].text == "use":
            j = i + 1
            while j < n and ctoks[j].text != ";":
                protected_offsets.add(ctoks[j].start)
                j += 1
            i = j + 1
            continue
        if ctoks[i].text == "macro_rules" and i + 1 < n and ctoks[i + 1].text == "!":
            j = i + 2
            if j < n:
                j += 1
            if j < n and ctoks[j].text in ("{", "(", "["):
                oc = ctoks[j].text
                cc = {"{": "}", "(": ")", "[": "]"}[oc]
                end_m = find_matching_delim(ctoks, j, oc, cc)
                if end_m is not None:
                    for k in range(i, end_m + 1):
                        protected_offsets.add(ctoks[k].start)
                    i = end_m + 1
                    continue
        i += 1

    # Handle struct-init shorthand `Foo { x }` -> if `x` is a renamed field/var and NOT followed by `:`,
    # Rust allows `Foo { new_x }` if both field and var were renamed to `new_x`, which is true here since
    # both the field and the local have the exact same name `x` -> `rename_map[x]`!
    # Wait: what if `Foo { x }` has a struct field `x` from an EXTERNAL struct or an un-renamed field?
    # Since `x` was only added to `rename_map` if renamed uniformly across tokens, if `x` is renamed everywhere
    # in the file, `Foo { x }` -> `Foo { new_x }` stays valid iff `Foo` is local (otherwise `rustc` rejects and skips!).
    # Wait: for raw identifiers like `r#type`, `Foo { r#type }` is valid Rust shorthand too!
    for t in toks:
        if t.kind == "ident" and t.start not in protected_offsets and t.text in rename_map:
            out_parts.append(rename_map[t.text])
        else:
            out_parts.append(t.text)

    new_src = "".join(out_parts)
    if new_src == src:
        return None
    meta = {"rename_map": rename_map}
    return new_src, meta


FIXED_PLACE_PHRASES = {
    "the loop", "the closure", "the guard", "the call", "the caller",
    "the async block", "the match", "a temporary", "another value",
    "this line", "the temporary", "a closure", "the iterator",
}


def _map_place_forward(place: str, rmap: Dict[str, str]) -> str:
    """Map variable/field identifiers inside a place expression forward via `rmap`."""
    p = place.strip()
    if not p:
        return p
    pl = p.lower()
    if pl in FIXED_PLACE_PHRASES:
        return p
    # Split comma/`and`-separated holder/place lists FIRST (e.g. "the temporary Ref and l", "x and the loop")
    if " and " in p or ", " in p:
        # Don't split inside angle brackets `<...>`
        parts: List[str] = []
        buf: List[str] = []
        depth = 0
        i = 0
        while i < len(p):
            ch = p[i]
            if ch in "<([":
                depth += 1
                buf.append(ch)
                i += 1
            elif ch in ">)]":
                depth = max(0, depth - 1)
                buf.append(ch)
                i += 1
            elif depth == 0:
                m_sep = re.match(r"(,\s*and\s+|,\s*|\s+and\s+)", p[i:])
                if m_sep:
                    parts.append(_map_place_forward("".join(buf), rmap))
                    parts.append(m_sep.group(0))
                    buf = []
                    i += len(m_sep.group(0))
                    continue
                buf.append(ch)
                i += 1
            else:
                buf.append(ch)
                i += 1
        if parts:
            parts.append(_map_place_forward("".join(buf), rmap))
            return "".join(parts)
    # Case-preserving wrappers:
    m_w = re.match(r"^([Ww]hat )(.+)( points to)$", p)
    if m_w:
        return m_w.group(1) + _map_place_forward(m_w.group(2), rmap) + m_w.group(3)
    m_vi = re.match(r"^([Tt]he value inside )(.+)$", p)
    if m_vi:
        return m_vi.group(1) + _map_place_forward(m_vi.group(2), rmap)
    m_el = re.match(r"^([Aa]n element of |[Aa] slice of )(.+)$", p)
    if m_el:
        return m_el.group(1) + _map_place_forward(m_el.group(2), rmap)
    m_fld = re.match(r"^((?:[Tt]he )?[Ff]ield )([A-Za-z0-9_]+)( of )(.+)$", p)
    if m_fld:
        fname = m_fld.group(2)
        f_new = fname if fname.isdigit() else rmap.get(fname, fname)
        return m_fld.group(1) + f_new + m_fld.group(3) + _map_place_forward(m_fld.group(4), rmap)
    # "The closure <var>" / "the closure <var>" / "the async block <var>"
    m_cl = re.match(r"^((?:[Tt]he )?(?:closure|async block) )([A-Za-z_][A-Za-z0-9_]*.*)$", p)
    if m_cl and not m_cl.group(2).startswith("on L"):
        return m_cl.group(1) + _map_place_forward(m_cl.group(2), rmap)
    # "the temporary Type" or "the temporary Type.field.sub"
    m_tmp = re.match(r"^([Tt]he temporary [A-Za-z0-9_:<>, '&\[\]()]+?)(\.[A-Za-z_].*)?$", p)
    if m_tmp:
        rest = m_tmp.group(2) or ""
        if not rest:
            return p
        def _sub_fld(mm: re.Match) -> str:
            tok = mm.group(0)
            return rmap.get(tok, tok)
        return m_tmp.group(1) + re.sub(r"(?<=\.)[A-Za-z_][A-Za-z0-9_]*(?![A-Za-z0-9_])", _sub_fld, rest)
    # Handle English phrases like "the closure on L5" or "a temporary String"
    if re.match(r"^(?:[Tt]he|[Aa]|[Aa]n)\s+[a-z]", p):
        return p
    # Handle `[i]` literal index suffix in place expressions like `a[i]` (wording 15.5)
    m_idx = re.match(r"^(.+)(\[i\])$", p)
    if m_idx:
        return _map_place_forward(m_idx.group(1), rmap) + m_idx.group(2)
    # Otherwise `p` is a place like `x`, `x.f`, `p.a.b`, `v[i]`, `*r`, `&x`, `pair₂`
    # Exclude lifetimes ('a) and raw-ident prefixes (r#...) via negative lookbehind
    def _sub(m: re.Match) -> str:
        tok = m.group(0)
        return rmap.get(tok, tok)
    return re.sub(r"(?<![A-Za-z0-9_#'])[A-Za-z_][A-Za-z0-9_]*(?![A-Za-z0-9_])", _sub, p)


def _map_tooltip_forward(m: rc.Mark, rmap: Dict[str, str]) -> str:
    """
    Map `P`'s tooltip forward (`old -> new`) ONLY in variable/place slots of parsed sentences,
    so English words (`the`, `value`, `it`, `line`, `call`) in the template are NEVER touched!
    """
    if not m.tooltip:
        return ""
    if not m.sentences or m.unparsed:
        s = m.tooltip
        for old in sorted(rmap.keys(), key=len, reverse=True):
            s = re.sub(r"(?<![A-Za-z0-9_#'])" + re.escape(old) + r"(?![A-Za-z0-9_])", rmap[old], s)
        return s

    out_chunks: List[str] = []
    pos = 0
    tt = m.tooltip
    PLACE_FIELDS = {
        "f", "g", "i", "p", "place", "r", "r2", "s", "s2", "s2b",
        "sp", "v", "v2", "x", "y", "n", "n2", "ab", "both",
    }
    for sent in m.sentences:
        idx = tt.find(sent.text, pos)
        if idx == -1:
            out_chunks.append(tt[pos:])
            pos = len(tt)
            break
        out_chunks.append(tt[pos:idx])
        stext = sent.text
        mapped_sent = stext
        if sent.wid == "hdr_bare":
            mapped_sent = _map_place_forward(stext, rmap)
        else:
            for wid, pat in rc.COMPILED_WORDINGS:
                if wid != sent.wid:
                    continue
                mm = pat.match(stext)
                if mm:
                    reps = []
                    for gname, gidx in pat.groupindex.items():
                        if gname in PLACE_FIELDS and mm.group(gidx) is not None:
                            # In 15.5 (`x[i] can't be moved out of x`), group `i` is literal `[i]`, not a variable!
                            if sent.wid == "15.5" and gname == "i":
                                continue
                            a, b = mm.span(gidx)
                            orig_val = mm.group(gidx)
                            new_val = _map_place_forward(orig_val, rmap)
                            if new_val != orig_val:
                                reps.append((a, b, new_val))
                    reps.sort(key=lambda x: x[0], reverse=True)
                    buf = stext
                    for a, b, nv in reps:
                        buf = buf[:a] + nv + buf[b:]
                    mapped_sent = buf
                    break
        out_chunks.append(mapped_sent)
        pos = idx + len(sent.text)
    out_chunks.append(tt[pos:])
    return "".join(out_chunks)


def compare_prop2(svg_orig: str, svg_trans: str, meta: dict, prog_id: str = "p", strip_raw_prefix: bool = False) -> Optional[dict]:
    """
    Compare `P` (mapped forward by `rename_map`) against `P'`.
    If `strip_raw_prefix=True`, raw identifiers `r#kw` in `rename_map` are mapped to `kw`
    when comparing displayed names.
    """
    pg1 = rc.parse_page(prog_id, svg_orig)
    pg2 = rc.parse_page(prog_id, svg_trans)
    rmap = dict(meta["rename_map"])
    if strip_raw_prefix:
        rmap = {k: (v[2:] if v.startswith("r#") else v) for k, v in rmap.items()}

    def lbl_fwd(s: str) -> str:
        return _map_place_forward(s, rmap) if s else s

    # Build structural slice for pg1 with forward-mapped labels & tooltips
    var_key1, body_cols1 = _body_var_canonical_map(pg1)
    b_spans1 = _body_line_spans(pg1)
    cols1 = []
    for b, cols in body_cols1.items():
        mcols = tuple((lbl_fwd(l), idx, lbl_fwd(ht)) for (l, idx, ht) in cols)
        sp = b_spans1.get(b)
        bkey = sp if sp else mcols
        cols1.append((bkey, mcols))
    cols1.sort(key=lambda x: (str(x[0]), str(x[1])))

    marks1: Counter = Counter()
    for m in pg1.marks:
        vk = var_key1.get(m.var, (m.label, 0)) if m.var else ("", 0)
        if m.kind == "closure_frame" and vk[0] == "closure":
            col = vk
        else:
            col = (lbl_fwd(vk[0]), vk[1]) if vk[0] else ("", 0)
        if m.to:
            tk = var_key1.get(m.to, (m.to_label, 0))
            to_col = (lbl_fwd(tk[0]), tk[1])
        else:
            to_col = ("", 0)
        tt = _map_tooltip_forward(m, rmap)
        hdr_txt = lbl_fwd(m.header_text) if m.header_text else ""
        tup = (
            m.kind, col, to_col, m.line, m.line_end, m.state, m.event,
            m.drop_attr or "", m.drop_shape, m.stroke_style, m.ref_class,
            m.pointer_none, hdr_txt, tt,
        )
        marks1[tup] += 1

    s1 = {"n_rows": None, "columns": cols1, "marks": marks1}
    s2 = extract_structural_slice(pg2, check_rows=False)
    s2["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
    d = diff_structural(s1, s2)
    if d is None:
        return None
    # Distinguish raw_ident_field_stripped (`.r#kw` -> `.kw` or `field r#kw` -> `field kw`) from other causes
    def _strip_field_raw(s: str) -> str:
        s = re.sub(r"\.r#([A-Za-z_][A-Za-z0-9_]*)", r".\1", s)
        s = re.sub(r"\bfield r#([A-Za-z_][A-Za-z0-9_]*)", r"field \1", s)
        return s
    o1 = d.get("only_orig", [])
    o2 = d.get("only_trans", [])
    n1 = Counter(tuple(_strip_field_raw(str(x)) for x in t) for t in o1)
    n2 = Counter(tuple(_strip_field_raw(str(x)) for x in t) for t in o2)
    cols_match_after_strip = True
    if "columns" in d:
        cols_match_after_strip = _strip_field_raw(json.dumps(d["columns"][0])) == _strip_field_raw(json.dumps(d["columns"][1]))
    if n1 == n2 and cols_match_after_strip and d.get("n_only_orig", 0) == d.get("n_only_trans", 0):
        d["cause"] = "raw_ident_field_stripped"
    return d


def _prop2_worker(args: Tuple[str, str, int, str, str, bool]) -> dict:
    prog_id, edition, idx, cache_dir, driver, strip_raw = args
    src, svg1 = load_cached(cache_dir, prog_id)
    tr = transform_prop2(src, seed_idx=idx)
    if tr is None:
        return {"prog_id": prog_id, "status": "not_applicable"}
    new_src, meta = tr
    with tempfile.TemporaryDirectory() as td:
        r = shrink.render_page(new_src, td, driver=driver, edition=edition)
        if r["status"] != "ok":
            return {"prog_id": prog_id, "status": "trans_compile_err", "err": r["stderr"][:160]}
        svg2 = r["timeline_panel"]
    diff = compare_prop2(svg1, svg2, meta, prog_id=prog_id, strip_raw_prefix=strip_raw)
    if diff is None:
        return {"prog_id": prog_id, "status": "pass", "meta": meta}
    return {"prog_id": prog_id, "status": "violation", "meta": meta, "diff": diff, "edition": edition}


def run_prop2(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16, strip_raw: bool = False) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [
        (pid, info["edition"], i, cache_dir, driver, strip_raw)
        for i, (pid, info) in enumerate(sorted(manifest["programs"].items()))
    ]
    t0 = time.time()
    counts = Counter()
    by_origin = defaultdict(Counter)
    causes = Counter()
    violations = []
    pass_ids = []

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop2_worker, work, chunksize=24):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            st = res["status"]
            counts[st] += 1
            by_origin[orig][st] += 1
            if st == "pass" and len(pass_ids) < 20:
                pass_ids.append(pid)
            elif st == "violation":
                c = res["diff"]["cause"]
                causes[c] += 1
                violations.append(res)

    # Planted fault verification on a passing case
    planted = {}
    for cand_pid in pass_ids:
        s_c, g_c = load_cached(cache_dir, cand_pid)
        idx_c = sorted(manifest["programs"].keys()).index(cand_pid)
        tr_c = transform_prop2(s_c, seed_idx=idx_c)
        if not tr_c:
            continue
        ns_c, mt_c = tr_c
        with tempfile.TemporaryDirectory() as td:
            rc2 = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][cand_pid]["edition"])
            if rc2["status"] != "ok":
                continue
            g2_c = rc2["timeline_panel"]
        if compare_prop2(g_c, g2_c, mt_c, cand_pid, strip_raw_prefix=strip_raw) is not None:
            continue
        ok_all = True
        res_p = {}
        for fk in ("extra_sentence", "missing_drop", "wrong_line", "wrong_style", "missing_column", "wrong_arrow"):
            mut = plant_svg_fault(g2_c, fk)
            if mut is None:
                ok_all = False
                break
            d = compare_prop2(g_c, mut, mt_c, cand_pid, strip_raw_prefix=strip_raw)
            res_p[fk] = (d is not None, d["cause"] if d else None)
        if ok_all:
            planted = {"prog_id": cand_pid, "results": res_p}
            break

    samples_by_cause: Dict[str, List[dict]] = defaultdict(list)
    for v in violations:
        c = v["diff"]["cause"]
        if len(samples_by_cause[c]) < 8:
            samples_by_cause[c].append(v)

    out = {
        "property": 2,
        "strip_raw": strip_raw,
        "elapsed_sec": round(time.time() - t0, 2),
        "counts": dict(counts),
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "causes": dict(causes.most_common()),
        "planted_faults": planted,
        "samples_by_cause": dict(samples_by_cause),
        "total_violations": len(violations),
    }
    with open(os.path.join(cache_dir, "prop_2.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop2] Done in {out['elapsed_sec']}s: {dict(counts)} causes={dict(causes.most_common(10))}\n")
    sys.stderr.write(f"[prop2] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 7. Property 3: Layout (blank lines, comments, narrow & wide rustfmt)
# ---------------------------------------------------------------------------

def transform_prop3_blanks_comments(src: str) -> Optional[Tuple[str, dict]]:
    """
    Insert blank lines and `// comment` lines between lines of `src` (never inside
    multiline string literals or raw strings or multiline block comments), returning
    `(new_src, {"line_map": {old_disp_ln: new_disp_ln}})` in displayed-line coordinates
    (accounting for `rustviz: hide` presentation directives if present).
    """
    toks = tokenize_rust(src)
    unsafe_after_line: Set[int] = set()
    for t in toks:
        if t.kind in ("str", "comment") and "\n" in t.text:
            n_nl = t.text.count("\n")
            for ln in range(t.line, t.line + n_nl):
                unsafe_after_line.add(ln)

    lines = src.splitlines(keepends=True)
    if not lines:
        return None
    out_lines: List[str] = []
    raw_line_map: Dict[int, int] = {}
    inserted = 0
    for old_ln, raw in enumerate(lines, 1):
        if old_ln == 1 and not raw.lstrip().startswith("#!") and "rustviz:" not in raw:
            out_lines.append("// layout probe header comment\n")
            out_lines.append("\n")
            inserted += 2
        elif (
            old_ln > 1
            and (old_ln - 1) not in unsafe_after_line
            and (old_ln % 3 == 0)
            and not lines[old_ln - 2].lstrip().startswith("#")
            and "rustviz:" not in raw
            and "rustviz:" not in lines[old_ln - 2]
        ):
            out_lines.append("\n")
            out_lines.append("    // layout probe comment\n")
            inserted += 2
        new_ln = len(out_lines) + 1
        raw_line_map[old_ln] = new_ln
        out_lines.append(raw)

    if inserted == 0:
        return None

    # If the file contains `rustviz: hide` directives, the page numbers visible lines 1..M
    # skipping hidden lines. Map old visible line -> new visible line when hide directives exist.
    has_hide = any("rustviz: hide" in l or "rustviz:hide" in l for l in lines)
    if not has_hide:
        line_map = raw_line_map
    else:
        # In files with rustviz: hide, the raw line map doesn't account for multi-line hidden items;
        # we still check those files via up-to-lines comparison or skip exact-map if hidden block spans >1 line.
        old_vis: Dict[int, int] = {}
        v = 0
        for i, l in enumerate(lines, 1):
            if "rustviz: hide" not in l and "rustviz:hide" not in l:
                v += 1
                old_vis[i] = v
        new_vis: Dict[int, int] = {}
        v = 0
        for i, l in enumerate(out_lines, 1):
            if "rustviz: hide" not in l and "rustviz:hide" not in l:
                v += 1
                new_vis[i] = v
        line_map = {}
        for old_raw, new_raw in raw_line_map.items():
            if old_raw in old_vis and new_raw in new_vis:
                line_map[old_vis[old_raw]] = new_vis[new_raw]
    return "".join(out_lines), {"mode": "blanks_comments", "line_map": line_map, "has_hide": has_hide}


def _run_rustfmt(src: str, max_width: int, edition: str = "2024") -> Optional[str]:
    try:
        r = subprocess.run(
            ["rustfmt", f"--edition={edition}", "--config", f"max_width={max_width},use_small_heuristics=Off"],
            input=src, capture_output=True, text=True, timeout=10,
        )
        if r.returncode == 0 and r.stdout.strip():
            return r.stdout
    except Exception:
        pass
    return None


def compare_prop3_exact(svg_orig: str, svg_trans: str, line_map: Dict[int, int], prog_id: str = "p") -> Optional[dict]:
    """Compare pages with exact `line_map: old_line -> new_line`."""
    pg1 = rc.parse_page(prog_id, svg_orig)
    pg2 = rc.parse_page(prog_id, svg_trans)
    lm = lambda ln: line_map.get(ln, ln)
    s1 = extract_structural_slice(pg1, line_map=lm, check_rows=False)
    s2 = extract_structural_slice(pg2, check_rows=False)
    s1["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
    s2["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
    return diff_structural(s1, s2)


def _norm_sent_for_layout(stxt: str) -> str:
    """Normalize line refs `L<n>` -> `L*` and sentence-joining punctuation `;`/case for line-split invariance."""
    s = LINE_REF_RE.sub("L*", stxt.strip())
    if s.endswith(";"):
        s = s[:-1] + "."
    if s and s[0].islower() and s.startswith(("this line ", "after ", "on ", "when ", "if ")):
        s = s[0].upper() + s[1:]
    return s


def extract_layout_invariant(pg: rc.Page) -> dict:
    """
    Property 3b (Wording 2) structural summary for narrow vs wide statement wrapping:
      - Exact column sets & left-to-right order per body
      - Run-length-collapsed interactive state sequence per column (ignoring non-interactive
        `pointer_none=True` empty-tooltip continuation connectors inside wrapped statements)
      - Exact set/multiset of headers, arrows, calls, fn marks, drop shapes, and per-column
        distinct dot sentences (normalized for `L<n>` -> `L*` and `;`/`.` joining).
    """
    var_key, body_cols = _body_var_canonical_map(pg)
    cols = sorted(tuple(c) for c in body_cols.values() if c)
    body_tag = {b: tuple(body_cols.get(b, [])) for b in set(m.body for m in pg.marks)}

    seq_by_col: Dict[tuple, List[tuple]] = defaultdict(list)
    events: Counter = Counter()
    dot_sents: Set[tuple] = set()
    arrows: Counter = Counter()
    call_set: Set[tuple] = set()

    for m in pg.marks:
        if m.pointer_none and not m.tooltip and m.kind in ("line", "branch_line", "bracket"):
            continue
        bt = body_tag.get(m.body, ())
        vk = var_key.get(m.var, (m.label, 0)) if m.var else ("", 0)
        tk = var_key.get(m.to, (m.to_label, 0)) if m.to else ("", 0)
        tt = LINE_REF_RE.sub("L*", m.tooltip)
        if m.kind in ("line", "branch_line", "bracket"):
            item = (m.state, m.stroke_style, tt)
            seq_by_col[(bt, m.kind, vk)].append((m.line or 0, m.line_end or 0, item))
        elif m.kind == "dot":
            if m.sentences:
                for s in m.sentences:
                    dot_sents.add((bt, vk, _norm_sent_for_layout(s.text)))
            elif tt:
                dot_sents.add((bt, vk, _norm_sent_for_layout(tt)))
            if m.drop_shape != "none":
                events[(bt, "drop_shape", vk, m.drop_shape)] += 1
        elif m.kind == "header":
            events[(bt, "header", vk, tt)] += 1
        elif m.kind == "arrow":
            arrows[(bt, vk, tk, m.event, tt)] += 1
        elif m.kind == "call":
            call_set.add((bt, vk, m.event, tt))
        elif m.kind == "fn":
            events[(bt, "fn", vk, tk, m.event, tt)] += 1

    states: Counter = Counter()
    for (bt, kind, vk), items in seq_by_col.items():
        items.sort(key=lambda x: (x[0], x[1]))
        rle = []
        for _, _, it in items:
            if not rle or rle[-1] != it:
                rle.append(it)
        states[(bt, kind, vk, tuple(rle))] += 1

    return {
        "columns": cols,
        "states": states,
        "events": events,
        "arrows": arrows,
        "calls": call_set,
        "dot_sents": dot_sents,
    }


def compare_prop3_up_to_lines(svg_a: str, svg_b: str, prog_id: str = "p") -> Optional[dict]:
    """Compare narrow vs wide pages under Property 3b Wording 2."""
    s1 = extract_layout_invariant(rc.parse_page(prog_id, svg_a))
    s2 = extract_layout_invariant(rc.parse_page(prog_id, svg_b))
    if s1 == s2:
        return None
    diffs = {}
    if s1["columns"] != s2["columns"]:
        diffs["columns"] = (s1["columns"][:5], s2["columns"][:5])
    for k in ("states", "events", "arrows"):
        o1 = s1[k] - s2[k]
        o2 = s2[k] - s1[k]
        if o1 or o2:
            diffs[f"{k}_only_narrow"] = list(o1.elements())[:6]
            diffs[f"{k}_only_wide"] = list(o2.elements())[:6]
    for k in ("calls", "dot_sents"):
        o1 = sorted(s1[k] - s2[k])
        o2 = sorted(s2[k] - s1[k])
        if o1 or o2:
            diffs[f"{k}_only_narrow"] = o1[:6]
            diffs[f"{k}_only_wide"] = o2[:6]
    # Classify cause cleanly
    if "columns" in diffs:
        cause = "columns_changed"
    elif "calls_only_narrow" in diffs or "calls_only_wide" in diffs:
        # Check for "On each pass, " shift (multiline for-loop header bug!)
        cn = str(diffs.get("calls_only_narrow", ""))
        cw = str(diffs.get("calls_only_wide", ""))
        if ("On each pass," in cn) != ("On each pass," in cw):
            cause = "multiline_for_header_misplaces_body_calls"
        else:
            cause = "calls_changed"
    elif "states_only_narrow" in diffs or "states_only_wide" in diffs:
        sn_txt = str(diffs.get("states_only_narrow", ""))
        sw_txt = str(diffs.get("states_only_wide", ""))
        if ("Until L*" in sw_txt and "here." in sn_txt and "Until L*" not in sn_txt) or (
            "Until L*" in sn_txt and "here." in sw_txt and "Until L*" not in sw_txt
        ):
            cause = "multiline_borrow_end_drops_until_line"
        elif "bracket" in sn_txt or "bracket" in sw_txt:
            cause = "bracket_state_changed"
        else:
            cause = "line_state_changed"
    elif "arrows_only_narrow" in diffs or "arrows_only_wide" in diffs:
        cause = "arrows_changed"
    elif "events_only_narrow" in diffs or "events_only_wide" in diffs:
        cause = "events_or_drops_changed"
    else:
        cause = "dot_sentences_changed"
    diffs["cause"] = cause
    return diffs


def _prop3_worker(args: Tuple[str, str, str, str]) -> dict:
    prog_id, edition, cache_dir, driver = args
    src, svg1 = load_cached(cache_dir, prog_id)
    res = {"prog_id": prog_id, "edition": edition}

    # Sub-property 3a: Blank lines + comments with exact line_map
    tr_bc = transform_prop3_blanks_comments(src)
    if tr_bc is None:
        res["bc_status"] = "not_applicable"
    else:
        ns_bc, meta_bc = tr_bc
        with tempfile.TemporaryDirectory() as td:
            r = shrink.render_page(ns_bc, td, driver=driver, edition=edition)
            if r["status"] != "ok":
                res["bc_status"] = "trans_compile_err"
            else:
                d = compare_prop3_exact(svg1, r["timeline_panel"], meta_bc["line_map"], prog_id)
                if d is None:
                    res["bc_status"] = "pass"
                else:
                    res["bc_status"] = "violation"
                    res["bc_diff"] = d

    # Sub-property 3b: Narrow rustfmt (width=28) vs Wide rustfmt (width=240)
    # Skip files with `rustviz:` directives (line comments attached to specific lines) only? No — test ALL, see what happens!
    s_narrow = _run_rustfmt(src, 28, edition=edition)
    s_wide = _run_rustfmt(src, 240, edition=edition)
    if not s_narrow or not s_wide or s_narrow == s_wide:
        res["fmt_status"] = "not_applicable"
    else:
        with tempfile.TemporaryDirectory() as td:
            rn = shrink.render_page(s_narrow, os.path.join(td, "n"), driver=driver, edition=edition)
            rw = shrink.render_page(s_wide, os.path.join(td, "w"), driver=driver, edition=edition)
            if rn["status"] != "ok" or rw["status"] != "ok":
                res["fmt_status"] = "trans_compile_err"
            else:
                d = compare_prop3_up_to_lines(rn["timeline_panel"], rw["timeline_panel"], prog_id)
                if d is None:
                    res["fmt_status"] = "pass"
                else:
                    res["fmt_status"] = "violation"
                    res["fmt_diff"] = d
                    res["fmt_lines"] = (len(s_narrow.splitlines()), len(s_wide.splitlines()))
    return res


def run_prop3(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, info["edition"], cache_dir, driver) for pid, info in sorted(manifest["programs"].items())]
    t0 = time.time()
    bc_counts = Counter()
    fmt_counts = Counter()
    bc_by_origin = defaultdict(Counter)
    fmt_by_origin = defaultdict(Counter)
    bc_causes = Counter()
    fmt_causes = Counter()
    bc_samples: Dict[str, List[dict]] = defaultdict(list)
    fmt_samples: Dict[str, List[dict]] = defaultdict(list)
    pass_bc_id = None
    pass_fmt_id = None

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for r in ex.map(_prop3_worker, work, chunksize=24):
            pid = r["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            bs = r["bc_status"]
            fs = r["fmt_status"]
            bc_counts[bs] += 1
            fmt_counts[fs] += 1
            bc_by_origin[orig][bs] += 1
            fmt_by_origin[orig][fs] += 1
            if bs == "pass" and pass_bc_id is None:
                pass_bc_id = pid
            if fs == "pass" and pass_fmt_id is None:
                pass_fmt_id = pid
            if bs == "violation":
                c = r["bc_diff"]["cause"]
                bc_causes[c] += 1
                if len(bc_samples[c]) < 8:
                    bc_samples[c].append({"prog_id": pid, "edition": r["edition"], "diff": r["bc_diff"]})
            if fs == "violation":
                c = r["fmt_diff"]["cause"]
                fmt_causes[c] += 1
                if len(fmt_samples[c]) < 8:
                    fmt_samples[c].append({"prog_id": pid, "edition": r["edition"], "diff": r["fmt_diff"], "fmt_lines": r.get("fmt_lines")})

    # Planted fault verification on passing 3a & 3b cases
    planted = {}
    if pass_bc_id:
        s_c, g_c = load_cached(cache_dir, pass_bc_id)
        ns_c, mt_c = transform_prop3_blanks_comments(s_c)
        with tempfile.TemporaryDirectory() as td:
            g2_c = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][pass_bc_id]["edition"])["timeline_panel"]
        res_p = {}
        for fk in ("extra_sentence", "missing_drop", "wrong_line", "wrong_style", "missing_column", "wrong_arrow"):
            mut = plant_svg_fault(g2_c, fk)
            if mut is not None:
                d = compare_prop3_exact(g_c, mut, mt_c["line_map"], pass_bc_id)
                res_p[fk] = (d is not None, d["cause"] if d else None)
        planted["3a_blanks_comments"] = {"prog_id": pass_bc_id, "results": res_p}
    if pass_fmt_id:
        s_c, _ = load_cached(cache_dir, pass_fmt_id)
        ed_c = manifest["programs"][pass_fmt_id]["edition"]
        sn = _run_rustfmt(s_c, 28, edition=ed_c)
        sw = _run_rustfmt(s_c, 240, edition=ed_c)
        with tempfile.TemporaryDirectory() as td:
            gn = shrink.render_page(sn, os.path.join(td, "n"), driver=driver, edition=ed_c)["timeline_panel"]
            gw = shrink.render_page(sw, os.path.join(td, "w"), driver=driver, edition=ed_c)["timeline_panel"]
        res_p = {}
        for fk in ("extra_sentence", "missing_drop", "wrong_style", "missing_column", "wrong_arrow"):
            mut = plant_svg_fault(gw, fk)
            if mut is not None:
                d = compare_prop3_up_to_lines(gn, mut, pass_fmt_id)
                res_p[fk] = (d is not None, d["cause"] if d else None)
        planted["3b_rustfmt"] = {"prog_id": pass_fmt_id, "results": res_p}

    out = {
        "property": 3,
        "elapsed_sec": round(time.time() - t0, 2),
        "bc_counts": dict(bc_counts),
        "bc_by_origin": {k: dict(v) for k, v in bc_by_origin.items()},
        "bc_causes": dict(bc_causes.most_common()),
        "bc_samples": dict(bc_samples),
        "fmt_counts": dict(fmt_counts),
        "fmt_by_origin": {k: dict(v) for k, v in fmt_by_origin.items()},
        "fmt_causes": dict(fmt_causes.most_common()),
        "fmt_samples": dict(fmt_samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, "prop_3.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop3] Done in {out['elapsed_sec']}s:\n")
    sys.stderr.write(f"  3a blanks+comments: {dict(bc_counts)} causes={dict(bc_causes.most_common(10))}\n")
    sys.stderr.write(f"  3b narrow/wide fmt: {dict(fmt_counts)} causes={dict(fmt_causes.most_common(10))}\n")
    sys.stderr.write(f"  planted: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 8. Property 8 (Part B): Values balance — purely from the page's own statements
# ---------------------------------------------------------------------------

def check_prop8_page(pg: rc.Page, wording: int = 1) -> List[dict]:
    """
    Property 8 (Values balance — NO second program, NO rustc):
    Check that every non-Copy value that enters a tracked place leaves again
    exactly once (moved, dropped at scope end/overwrite/temporary, or returned),
    or needs no drop.

    Wording 1 (naive per-column):
      - For every column whose header says `23.1` (`T isn't Copy`) and whose page
        shows ownership (`1.1` `owns` or any drop `15.1/15.2/15.3/15.5/15.6/15.7`):
        1. `surplus_unclosed_live`: gets a value (`7.1`/`7.2`/`7.6`/incoming `8.1`),
           never has any exit (`8.1`/`8.2`/`8.3`/`8.4` out, `15.1`–`15.3`, `14.1`/`14.2`).
        2. `surplus_scope_end_no_drop`: reaches `14.1` (`goes out of scope`) while
           its incoming state is live (`1.1`/`5.x` without `3.x`/`2.x`/`4.x`), with
           no drop (`15.1`/`15.2`/`15.3`), no `15.4`, and no move out on that line.
        3. `surplus_overwrite_no_drop`: receives a new value (`7.1` / incoming `8.1`
           / `11.1`/`11.3` assigns) on line `L` while incoming state is definitely live
           (`1.1` `owns`), with NO overwrite-drop (`15.5`/`15.6`/`15.7`) on line `L`.
        4. `surplus_indexed_overwrite_no_drop` (`v[0] = c;`-like): a non-Copy value
           moves into `the new <T>` (`8.3`/`8.4`) on line `L` where another column is
           mutably borrowed by `[]` (`12.1`/`12.3`/`12.5`/`12.7` with `[]`) and NO
           overwrite-drop (`15.5`/`15.6`/`15.7`) is stated on line `L`!
        5. `lack_double_exit`: on a straight-line stretch (no `branch_line` and no
           intervening `IN`), two definite exits (`8.1`/`8.3` out or `15.1`) occur.
        6. `lack_exit_while_empty`: definite `15.1` drop or `8.1`/`8.3` move out on
           line `L` while the immediately preceding single segment says `2.1` (uninit)
           or `3.1`/`3.3` (definitely moved) and no `IN` occurs on `L`.
    """
    violations: List[dict] = []

    # Group marks by var
    marks_by_var: Dict[str, List[rc.Mark]] = defaultdict(list)
    dots_by_line_body: Dict[Tuple[str, int], List[rc.Mark]] = defaultdict(list)
    for m in pg.marks:
        if m.var:
            marks_by_var[m.var].append(m)
        if m.kind == "dot" and m.line is not None:
            dots_by_line_body[(m.body, m.line)].append(m)

    # Child field columns map (for Wording 2: per-place accounting when struct parts are tracked separately)
    child_vars_of: Dict[Tuple[str, str], List[str]] = defaultdict(list)
    for v, hdr in pg.headers_by_var.items():
        lbl = hdr.label
        if "." in lbl:
            parent_lbl = lbl.rsplit(".", 1)[0]
            child_vars_of[(hdr.body, parent_lbl)].append(v)

    # Check 4 (indexed overwrite `v[0] = c;`-like) per (body, line) across the page
    for (body, ln), dms in dots_by_line_body.items():
        has_index_mut_borrow = False
        has_move_into_new = []
        has_overwrite_drop = False
        index_col = ""
        for dm in dms:
            for s in dm.sentences:
                if s.wid in ("15.5", "15.6", "15.7"):
                    has_overwrite_drop = True
                if s.wid in ("12.1", "12.2", "12.3", "12.4", "12.5", "12.6", "12.7", "12.8"):
                    r_name = s.fields.get("r") or s.fields.get("f") or ""
                    if r_name == "[]" and s.fields.get("mut") == "mutably":
                        has_index_mut_borrow = True
                        index_col = dm.label
                if s.wid in ("8.3", "8.4"):
                    dst = s.fields.get("f", "")
                    if dst.startswith("the new ") or dst == "[]":
                        has_move_into_new.append((dm.label, s.text))
        if has_index_mut_borrow and has_move_into_new and not has_overwrite_drop:
            violations.append({
                "cause": "surplus_indexed_overwrite_no_drop",
                "var": index_col,
                "line": ln,
                "detail": f"indexed mutable borrow `[]` on `{index_col}` + `{has_move_into_new[0][1]}` on L{ln}, but no overwrite-drop (15.5/15.6/15.7) stated",
            })

    # Per-column balance checks
    for var, hdr in pg.headers_by_var.items():
        ms = marks_by_var.get(var, [])
        hdr_wids = {s.wid for s in hdr.sentences}
        if "23.1" not in hdr_wids:
            continue  # Copy (23.2), &mut ref (23.3), or untyped bare header

        # Check if page indicates this column owns a value needing drop
        has_owns_seg = any(
            m.kind in ("line", "branch_line") and any(s.wid == "1.1" for s in m.sentences)
            for m in ms
        )
        has_any_drop = any(
            m.kind == "dot" and any(s.wid in ("15.1", "15.2", "15.3", "15.5", "15.6", "15.7") for s in m.sentences)
            for m in ms
        )
        if not has_owns_seg and not has_any_drop:
            continue  # Non-Copy type that needs no drop (e.g. struct of i32 / Copy closure)

        # Index segments starting at / ending at line L
        segs_ending_at: Dict[int, List[rc.Mark]] = defaultdict(list)
        segs_starting_at: Dict[int, List[rc.Mark]] = defaultdict(list)
        has_branch_line = False
        branch_lines_span: List[Tuple[int, int]] = []
        max_seg_end = 0
        for m in ms:
            if m.kind in ("line", "branch_line") and m.line is not None and m.line_end is not None:
                if m.kind == "branch_line":
                    has_branch_line = True
                    branch_lines_span.append((m.line, m.line_end))
                if any(s.wid == "6.1" for s in m.sentences):
                    has_branch_line = True
                    branch_lines_span.append((m.line, m.line_end))
                if not m.pointer_none:
                    if m.line_end > max_seg_end:
                        max_seg_end = m.line_end
                    if not any(s.wid == "6.1" for s in m.sentences):
                        segs_ending_at[m.line_end].append(m)
                        segs_starting_at[m.line].append(m)

        # Collect per-line IN and OUT events on this column's dots/arrows
        in_events: Dict[int, List[str]] = defaultdict(list)
        dot_in_lines: Set[int] = set()
        out_events: Dict[int, List[str]] = defaultdict(list)
        scope_ends: Dict[int, List[str]] = defaultdict(list)
        has_15_4_at: Set[int] = set()
        has_ow_drop_at: Set[int] = set()
        has_drop_at: Set[int] = set()
        has_part_move_sent = False

        lbl_base = rc.strip_sub(hdr.label)
        for m in ms:
            if m.line is None:
                continue
            if m.kind == "dot":
                for s in m.sentences:
                    w = s.wid
                    is_cond_prefix = bool(s.prefix)
                    if w in ("7.1", "7.2", "7.6"):
                        x_f = rc.strip_sub(s.fields.get("x", ""))
                        if not x_f or x_f == lbl_base or x_f.lower() == lbl_base.lower():
                            in_events[m.line].append(f"{w}:{s.text}")
                            dot_in_lines.add(m.line)
                    elif w in ("11.1", "11.3"):
                        x_f = rc.strip_sub(s.fields.get("x", ""))
                        if x_f == lbl_base and "assigns to " in s.text:
                            in_events[m.line].append(f"{w}:{s.text}")
                            dot_in_lines.add(m.line)
                    elif w in ("8.1", "8.3"):
                        x_f = rc.strip_sub(s.fields.get("x", ""))
                        if x_f == lbl_base or x_f.lower() == lbl_base.lower():
                            tag = "move_may" if (wording >= 2 and is_cond_prefix) else "move_def"
                            out_events[m.line].append(f"{tag}:{s.text}")
                        elif "the value inside " in x_f.lower() or x_f.startswith(lbl_base + "."):
                            has_part_move_sent = True
                    elif w in ("8.2", "8.4"):
                        x_f = rc.strip_sub(s.fields.get("x", ""))
                        if x_f == lbl_base or x_f.lower() == lbl_base.lower():
                            out_events[m.line].append(f"move_may:{s.text}")
                        elif "the value inside " in x_f.lower() or x_f.startswith(lbl_base + "."):
                            has_part_move_sent = True
                    elif w == "15.1":
                        tag = "drop_may" if (wording >= 2 and is_cond_prefix) else "drop_def"
                        out_events[m.line].append(f"{tag}:{s.text}")
                        has_drop_at.add(m.line)
                    elif w in ("15.2", "15.3"):
                        out_events[m.line].append(f"drop_may:{s.text}")
                        has_drop_at.add(m.line)
                    elif w in ("15.5", "15.6", "15.7"):
                        has_ow_drop_at.add(m.line)
                        out_events[m.line].append(f"ow_drop:{s.text}")
                    elif w == "15.4":
                        has_15_4_at.add(m.line)
                    elif w in ("14.1", "14.2"):
                        scope_ends[m.line].append(f"{w}:{s.text}")
            elif m.kind == "arrow":
                if m.var == var and m.event == "move":
                    for s in m.sentences:
                        is_cond_prefix = bool(s.prefix)
                        if s.wid in ("8.1", "8.3"):
                            x_f = rc.strip_sub(s.fields.get("x", ""))
                            if x_f == lbl_base or x_f.lower() == lbl_base.lower():
                                tag = "move_may" if (wording >= 2 and is_cond_prefix) else "move_def"
                                if not any(e.startswith(f"{tag}:") for e in out_events[m.line]):
                                    out_events[m.line].append(f"{tag}:{s.text}")
                        elif s.wid in ("8.2", "8.4"):
                            x_f = rc.strip_sub(s.fields.get("x", ""))
                            if x_f == lbl_base or x_f.lower() == lbl_base.lower():
                                if not any(e.startswith("move_may:") for e in out_events[m.line]):
                                    out_events[m.line].append(f"move_may:{s.text}")

        # Also check incoming move arrows TO this var (Wording 1 only; in Wording 2, multi-line
        # block assignments place the arrow on the tail expression line and the `dot` + `15.5`
        # overwrite-drop on the closing `};` line, so we check dot-level IN events!)
        if wording == 1:
            for m in pg.marks:
                if m.kind == "arrow" and m.to == var and m.line is not None and m.event == "move":
                    if not in_events[m.line]:
                        in_events[m.line].append(f"arrow_in:{m.tooltip}")

        # Check 1: surplus_unclosed_live
        # In Wording 2: values balance on every path THAT REACHES THE END OF THE SCOPE;
        # a diverging path (panic!/loop{}/exit/! call) never reaches scope end, so only check
        # unclosed live values if the column didn't terminate early before the body's closing line
        # without any scope-end anywhere (or in Wording 1, check all).
        body_max_line = max((m.line_end or m.line or 0) for m in pg.marks if m.body == hdr.body)
        if in_events and not out_events and not scope_ends:
            has_children = bool(child_vars_of.get((hdr.body, hdr.label)))
            if wording == 1:
                violations.append({
                    "cause": "surplus_unclosed_live",
                    "var": hdr.label,
                    "line": max(in_events.keys()),
                    "detail": f"`{hdr.label}` gets value ({in_events[min(in_events)][0]}) but has no move, drop, or scope-end exit on the page",
                })
            elif not has_children and max_seg_end >= body_max_line:
                # Reached the end of the function body without scope-end, drop, or move!
                violations.append({
                    "cause": "surplus_unclosed_live",
                    "var": hdr.label,
                    "line": max_seg_end or max(in_events.keys()),
                    "detail": f"`{hdr.label}` reaches body end L{body_max_line} live ({in_events[min(in_events)][0]}) with no move, drop, or scope-end",
                })

        # Check 2: surplus_scope_end_no_drop
        for ln, se_list in sorted(scope_ends.items()):
            if ln in has_drop_at or ln in has_15_4_at or ln in has_ow_drop_at:
                continue
            if any(e.startswith(("move_def:", "move_may:")) for e in out_events.get(ln, [])):
                continue
            inc = segs_ending_at.get(ln, [])
            if len(inc) == 1:
                iwids = {s.wid for s in inc[0].sentences}
                if "1.1" in iwids and not (iwids & {"2.1", "2.2", "3.1", "3.2", "3.3", "3.4", "4.1", "4.2"}):
                    if any(x.startswith("14.1:") for x in se_list):
                        has_children = bool(child_vars_of.get((hdr.body, hdr.label)))
                        # In Wording 3: exclude variant-narrowed enum paths where `The value inside <Variant>` moved on another branch
                        if wording == 1 or (wording == 2 and not has_children) or (wording >= 3 and not has_children and not has_part_move_sent):
                            violations.append({
                                "cause": "surplus_scope_end_no_drop",
                                "var": hdr.label,
                                "line": ln,
                                "detail": f"`{hdr.label}` owns a value before L{ln} ({inc[0].tooltip}) and goes out of scope on L{ln}, but no drop (15.1–15.3) or move is stated",
                            })

        # Check 3: surplus_overwrite_no_drop
        for ln, ins in sorted(in_events.items()):
            if ln in has_ow_drop_at or ln in has_drop_at:
                continue
            if any(e.startswith(("move_def:", "move_may:")) for e in out_events.get(ln, [])):
                continue
            if wording >= 2 and ln not in dot_in_lines:
                continue
            inc = segs_ending_at.get(ln, [])
            if len(inc) == 1:
                iwids = {s.wid for s in inc[0].sentences}
                if "1.1" in iwids and not (iwids & {"2.1", "2.2", "3.1", "3.2", "3.3", "3.4", "4.1", "4.2"}):
                    if any(x.startswith(("7.1:", "11.1:", "11.3:", "arrow_in:")) for x in ins):
                        has_children = bool(child_vars_of.get((hdr.body, hdr.label)))
                        # In Wording 3: exclude parent struct/tuple when its child parts are tracked separately
                        # (e.g. `t = (t.1, t.0)` or `p = Pair { a: new, ..p }`), and enum places narrowed
                        # to a payload-free variant (e.g. `if let None = cup { cup = Some(...) }`).
                        if wording >= 3 and (has_children or has_part_move_sent):
                            continue
                        # Also in Wording 3: if any child column had a move/overwrite-drop on `ln`, parts handled it
                        if wording >= 3:
                            child_handled = any(
                                any(
                                    cm.line == ln and cm.kind == "dot"
                                    and any(cs.wid in ("8.1", "8.3", "15.5", "15.6", "15.7") for cs in cm.sentences)
                                    for cm in marks_by_var.get(cv, [])
                                )
                                for cv in child_vars_of.get((hdr.body, hdr.label), [])
                            )
                            if child_handled:
                                continue
                        violations.append({
                            "cause": "surplus_overwrite_no_drop",
                            "var": hdr.label,
                            "line": ln,
                            "detail": f"`{hdr.label}` already owns a value before L{ln} ({inc[0].tooltip}) and gets a new value on L{ln} ({ins[0]}), without overwrite-drop (15.5–15.7)",
                        })

        # Check 5 & 6: lack_exit_while_empty and lack_double_exit
        all_lines = sorted(set(in_events.keys()) | set(out_events.keys()))
        prev_def_exit: Optional[Tuple[int, str]] = None
        for ln in all_lines:
            inc = segs_ending_at.get(ln, [])
            has_in = ln in in_events
            def_outs = [e for e in out_events.get(ln, []) if e.startswith(("move_def:", "drop_def:"))]

            # Check 6: definite exit while preceding single segment is empty (2.1 or 3.1/3.3)
            if def_outs and not has_in and len(inc) == 1:
                iwids = {s.wid for s in inc[0].sentences}
                if iwids & {"2.1", "3.1", "3.3"}:
                    violations.append({
                        "cause": "lack_exit_while_empty",
                        "var": hdr.label,
                        "line": ln,
                        "detail": f"`{hdr.label}` has definite exit `{def_outs[0]}` on L{ln} while preceding state says `{inc[0].tooltip}`",
                    })

            # Check 5: doubled definite exit on straight-line stretch (no branch_line, no IN between)
            if wording >= 3:
                # If `ln` has BOTH move-out and IN (e.g. `x = f(x)` or `(a, b) = (b, a)`),
                # Rust evaluates RHS before LHS assignment, so `x` ends `ln` LIVE!
                if has_in:
                    prev_def_exit = None
                    continue
                if def_outs and not has_branch_line:
                    if prev_def_exit is not None and prev_def_exit[0] < ln:
                        # An early-return scope-end (14.1) on an inner branch has a continuing live
                        # segment after it; a bare mid-block drop (15.1 without 14.1) or move never does!
                        prev_is_branch_scope_end = (
                            prev_def_exit[0] in scope_ends
                            and any(
                                any(s.wid == "1.1" for s in sm.sentences)
                                for sm in segs_starting_at.get(prev_def_exit[0], [])
                            )
                        )
                        if not prev_is_branch_scope_end:
                            violations.append({
                                "cause": "lack_double_exit",
                                "var": hdr.label,
                                "line": ln,
                                "detail": f"`{hdr.label}` exits twice on a single path without re-entry: L{prev_def_exit[0]} ({prev_def_exit[1]}) and L{ln} ({def_outs[0]})",
                            })
                    prev_def_exit = (ln, def_outs[0])
            else:
                if has_in:
                    prev_def_exit = None
                if def_outs and not has_branch_line:
                    if prev_def_exit is not None and prev_def_exit[0] < ln:
                        violations.append({
                            "cause": "lack_double_exit",
                            "var": hdr.label,
                            "line": ln,
                            "detail": f"`{hdr.label}` exits twice on a straight-line stretch without re-entry: L{prev_def_exit[0]} ({prev_def_exit[1]}) and L{ln} ({def_outs[0]})",
                        })
                    prev_def_exit = (ln, def_outs[0])

    return violations


def _prop8_worker(args: Tuple[str, str, int]) -> dict:
    prog_id, cache_dir, wording = args
    _, svg = load_cached(cache_dir, prog_id)
    pg = rc.parse_page(prog_id, svg)
    vs = check_prop8_page(pg, wording=wording)
    return {"prog_id": prog_id, "violations": vs}


def run_prop8(cache_dir: str = DEFAULT_CACHE_DIR, jobs: int = 16, wording: int = 1) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, cache_dir, wording) for pid in sorted(manifest["programs"].keys())]
    t0 = time.time()
    n_pass = n_viol = 0
    by_origin = defaultdict(Counter)
    causes = Counter()
    prog_causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    pass_ids = []

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop8_worker, work, chunksize=40):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            vs = res["violations"]
            if not vs:
                n_pass += 1
                by_origin[orig]["pass"] += 1
                if len(pass_ids) < 30:
                    pass_ids.append(pid)
            else:
                n_viol += 1
                by_origin[orig]["violation"] += 1
                seen_c = set()
                for v in vs:
                    c = v["cause"]
                    causes[c] += 1
                    seen_c.add(c)
                    if len(samples[c]) < 12:
                        samples[c].append({"prog_id": pid, "edition": manifest["programs"][pid]["edition"], **v})
                for c in seen_c:
                    prog_causes[c] += 1

    # Planted fault verification on passing pages (missing_drop and double_drop)
    planted = {}
    for fk in ("missing_drop", "double_drop"):
        for pid in pass_ids:
            _, svg = load_cached(cache_dir, pid)
            mut = plant_svg_fault(svg, fk)
            if mut is None:
                continue
            pg_m = rc.parse_page(pid, mut)
            vs_m = check_prop8_page(pg_m, wording=wording)
            if vs_m:
                planted[fk] = {"prog_id": pid, "caught": True, "cause": vs_m[0]["cause"]}
                break
        if fk not in planted:
            planted[fk] = {"caught": False}

    out = {
        "property": 8,
        "wording": wording,
        "elapsed_sec": round(time.time() - t0, 2),
        "pages_checked": len(work),
        "pass": n_pass,
        "violation_pages": n_viol,
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "hit_causes": dict(causes.most_common()),
        "program_causes": dict(prog_causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, f"prop_8_w{wording}.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop8 w{wording}] Done in {out['elapsed_sec']}s: pass={n_pass} viol_pages={n_viol} hits={dict(causes.most_common())}\n")
    sys.stderr.write(f"[prop8 w{wording}] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 9. Property 4: Swapped branches (`if/else` negation & disjoint `match` arms)
# ---------------------------------------------------------------------------

def transform_prop4_if_else(src: str) -> Optional[Tuple[str, dict]]:
    """
    Find an `if <cond> { <A> } else { <B> }` (not `if let`, not `else if`) and swap
    to `if !(<cond>) { <B> } else { <A> }`, returning exact `line_map` (old_line -> new_line)
    for lines before, inside A, inside B, and after.
    """
    toks = tokenize_rust(src)
    ctoks = code_tokens(toks)
    n = len(ctoks)
    for i, t in enumerate(ctoks):
        if t.kind == "ident" and t.text == "if":
            # Exclude `else if` and `if let`
            if i > 0 and ctoks[i - 1].text == "else":
                continue
            if i + 1 < n and ctoks[i + 1].text == "let":
                continue
            # Find `{` of then-block at depth 0 (skipping parens/brackets)
            j = i + 1
            par = brk = 0
            while j < n:
                tx = ctoks[j].text
                if tx == "(":
                    par += 1
                elif tx == ")":
                    par = max(0, par - 1)
                elif tx == "[":
                    brk += 1
                elif tx == "]":
                    brk = max(0, brk - 1)
                elif tx == "{" and par == 0 and brk == 0:
                    break
                elif tx in (";", "}") and par == 0 and brk == 0:
                    j = -1
                    break
                j += 1
            if j == -1 or j >= n or ctoks[j].text != "{":
                continue
            a_close = find_matching_delim(ctoks, j, "{", "}")
            if a_close is None or a_close + 2 >= n:
                continue
            if ctoks[a_close + 1].text != "else" or ctoks[a_close + 2].text != "{":
                continue
            b_open = a_close + 2
            b_close = find_matching_delim(ctoks, b_open, "{", "}")
            if b_close is None:
                continue
            # Require A and B to be on separate lines (clean line-by-line swap)
            a_open_ln = ctoks[j].line
            a_close_ln = ctoks[a_close].line
            b_open_ln = ctoks[b_open].line
            b_close_ln = ctoks[b_close].line
            if not (t.line == a_open_ln and a_close_ln == b_open_ln and a_open_ln < a_close_ln and b_open_ln < b_close_ln):
                continue
            cond_txt = src[t.end:ctoks[j].start].strip()
            if not cond_txt or "let " in cond_txt or "{" in cond_txt:
                continue
            a_inner = src[ctoks[j].end:ctoks[a_close].start]
            b_inner = src[ctoks[b_open].end:ctoks[b_close].start]
            if a_inner.strip() == b_inner.strip():
                continue
            # Build swapped source preserving exact indentation/lines of A and B interiors
            new_src = (
                src[:t.end]
                + f" !({cond_txt}) "
                + "{" + b_inner + "}"
                + src[ctoks[a_close].end:ctoks[b_open].start]
                + "{" + a_inner + "}"
                + src[ctoks[b_close].end:]
            )
            # Build exact line_map:
            # In orig: A interior lines are (a_open_ln+1 .. a_close_ln-1), count nA = a_close_ln - a_open_ln - 1
            #          B interior lines are (b_open_ln+1 .. b_close_ln-1), count nB = b_close_ln - b_open_ln - 1
            # In trans: B interior lines move to (a_open_ln+1 .. a_open_ln + nB)
            #           `} else {` line moves from a_close_ln to (a_open_ln + nB + 1)
            #           A interior lines move to (a_open_ln + nB + 2 .. b_close_ln - 1)
            n_lines = len(src.splitlines())
            nA = a_close_ln - a_open_ln - 1
            nB = b_close_ln - b_open_ln - 1
            line_map: Dict[int, int] = {}
            for ln in range(1, n_lines + 1):
                if ln <= a_open_ln or ln >= b_close_ln:
                    line_map[ln] = ln
                elif a_open_ln < ln < a_close_ln:
                    line_map[ln] = (a_open_ln + nB + 1) + (ln - a_open_ln)
                elif ln == a_close_ln:
                    line_map[ln] = a_open_ln + nB + 1
                elif b_open_ln < ln < b_close_ln:
                    line_map[ln] = a_open_ln + (ln - b_open_ln)
            return new_src, {
                "kind": "if_else",
                "line_map": line_map,
                "if_span": (t.line, b_close_ln),
                "a_span": (a_open_ln + 1, a_close_ln - 1),
                "b_span": (b_open_ln + 1, b_close_ln - 1),
            }
    return None


def transform_prop4_match_arms(src: str) -> Optional[Tuple[str, dict]]:
    """
    Find a `match` expression with >=2 disjoint, non-wildcard, non-guarded arms on
    distinct lines (e.g. `Some(...) => ...` and `None => ...`, or `Ok`/`Err`, or `0`/`1`,
    or distinct enum variants `E::A`/`E::B`) and swap the two arms, with exact `line_map`.
    """
    toks = tokenize_rust(src)
    ctoks = code_tokens(toks)
    n = len(ctoks)
    for i, t in enumerate(ctoks):
        if t.kind == "ident" and t.text == "match":
            # Find `{` of match body
            j = i + 1
            par = brk = 0
            while j < n:
                tx = ctoks[j].text
                if tx == "(":
                    par += 1
                elif tx == ")":
                    par = max(0, par - 1)
                elif tx == "[":
                    brk += 1
                elif tx == "]":
                    brk = max(0, brk - 1)
                elif tx == "{" and par == 0 and brk == 0:
                    break
                elif tx in (";", "}") and par == 0 and brk == 0:
                    j = -1
                    break
                j += 1
            if j == -1 or j >= n or ctoks[j].text != "{":
                continue
            m_close = find_matching_delim(ctoks, j, "{", "}")
            if m_close is None:
                continue
            # Parse top-level arms inside `{ ... }`
            arms = []  # (pat_start_idx, arrow_idx, arm_end_idx_incl)
            k = j + 1
            while k < m_close:
                pat_start = k
                # Find `=>` at depth 0
                d = 0
                arr = -1
                while k < m_close:
                    tx = ctoks[k].text
                    if tx in ("(", "[", "{"):
                        d += 1
                    elif tx in (")", "]", "}"):
                        d -= 1
                    elif tx == "=>" and d == 0:
                        arr = k
                        break
                    k += 1
                if arr == -1:
                    break
                # Parse arm body until `,` at depth 0 OR block `}` followed by optional `,`
                b = arr + 1
                if b >= m_close:
                    break
                if ctoks[b].text == "{":
                    bc = find_matching_delim(ctoks, b, "{", "}")
                    if bc is None:
                        break
                    arm_end = bc
                    if bc + 1 < m_close and ctoks[bc + 1].text == ",":
                        arm_end = bc + 1
                    k = arm_end + 1
                else:
                    d = 0
                    arm_end = m_close - 1
                    while b < m_close:
                        tx = ctoks[b].text
                        if tx in ("(", "[", "{"):
                            d += 1
                        elif tx in (")", "]", "}"):
                            d -= 1
                        elif tx == "," and d == 0:
                            arm_end = b
                            break
                        b += 1
                    k = arm_end + 1
                arms.append((pat_start, arr, arm_end))
            if len(arms) < 2:
                continue
            # Find two adjacent arms that are disjoint, unguarded, non-wildcard, on disjoint full lines
            for idx_a in range(len(arms) - 1):
                p1, ar1, e1 = arms[idx_a]
                p2, ar2, e2 = arms[idx_a + 1]
                pat1_toks = [ctoks[q].text for q in range(p1, ar1)]
                pat2_toks = [ctoks[q].text for q in range(p2, ar2)]
                # No guard (`if`), no wildcard (`_`), no bare variable catch-all
                if "if" in pat1_toks or "if" in pat2_toks:
                    continue
                if pat1_toks == ["_"] or pat2_toks == ["_"]:
                    continue
                # Must start with distinct literal / constructor / variant (uppercase or digit or bool)
                def _pat_head(pt: List[str]) -> Optional[str]:
                    if not pt:
                        return None
                    if pt[0] in ("true", "false") or pt[0][0].isdigit():
                        return pt[0]
                    # Enum/variant path like `Some`, `None`, `Ok`, `Err`, `E::A`
                    if pt[0][0].isupper():
                        if len(pt) >= 3 and pt[1] == "::":
                            return pt[0] + "::" + pt[2]
                        return pt[0]
                    return None
                h1, h2 = _pat_head(pat1_toks), _pat_head(pat2_toks)
                if not h1 or not h2 or h1 == h2 or "|" in pat1_toks or "|" in pat2_toks:
                    continue
                # Require full distinct line ranges for arm1 and arm2
                l1a, l1b = ctoks[p1].line, ctoks[e1].line
                l2a, l2b = ctoks[p2].line, ctoks[e2].line
                if not (l1b < l2a and l1a > ctoks[j].line and l2b < ctoks[m_close].line):
                    continue
                # Swap full lines [l1a..l1b] and [l2a..l2b] (ensure both end with `,` or block `}`)
                lines = src.splitlines(keepends=True)
                arm1_lines = lines[l1a - 1:l1b]
                between_lines = lines[l1b:l2a - 1]
                arm2_lines = lines[l2a - 1:l2b]
                if between_lines:
                    continue
                # Ensure swapped arms keep valid comma separation if last arm omitted `,`
                if not arm2_lines[-1].rstrip().endswith((",", "}")):
                    arm2_lines[-1] = arm2_lines[-1].rstrip("\n") + ",\n"
                new_lines = lines[:l1a - 1] + arm2_lines + arm1_lines + lines[l2b:]
                new_src = "".join(new_lines)
                n1 = l1b - l1a + 1
                n2 = l2b - l2a + 1
                line_map: Dict[int, int] = {}
                for ln in range(1, len(lines) + 1):
                    if ln < l1a or ln > l2b:
                        line_map[ln] = ln
                    elif l1a <= ln <= l1b:
                        line_map[ln] = l1a + n2 + (ln - l1a)
                    else:
                        line_map[ln] = l1a + (ln - l2a)
                return new_src, {"kind": "match_arms", "line_map": line_map, "span": (l1a, l2b)}
    return None


def compare_prop4(svg_orig: str, svg_trans: str, meta: dict, prog_id: str = "p", relax_branch_cols: bool = False) -> Optional[dict]:
    """
    Wording 1 (`relax_branch_cols=False`): strict structural comparison of ALL marks & columns with `line_map`.
    Wording 2 (`relax_branch_cols=True`):
      - Column set per body (order-independent for branch-local declarations; subscripts normalized on shadowed vars)
      - Exact mapped per-line events (`dot`, `arrow`, `call`, `fn`) on EVERY line with `line_map`
      - Exact mapped `line`/`branch_line`/`bracket` segments OUTSIDE the swapped branch span `[s0, s1]`
      - Inside the swapped branch span `[s0, s1]`, exact multiset of non-`6.1` interactive states per column
        (since swapping branches flips which branch sits on the main spine vs side track and reverses span boundary endpoints).
    """
    pg1 = rc.parse_page(prog_id, svg_orig)
    pg2 = rc.parse_page(prog_id, svg_trans)
    lm = lambda ln: meta["line_map"].get(ln, ln)

    if not relax_branch_cols:
        s1 = extract_structural_slice(pg1, line_map=lm, check_rows=False)
        s2 = extract_structural_slice(pg2, check_rows=False)
        s1["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
        s2["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
        return diff_structural(s1, s2)

    s0, s1_ln = meta.get("if_span") or meta.get("span") or (0, 0)

    def _strip_sub_tt(tt: str) -> str:
        # Normalize Unicode subscripts ₂₃₄₅₆₇₈₉ -> '' when two branches shadow the same name
        return re.sub(r"[₀₁₂₃₄₅₆₇₈₉]+", "", tt)

    def _extract_p4_w2(pg: rc.Page, use_lm: bool) -> dict:
        var_key, body_cols = _body_var_canonical_map(pg)
        b_spans = _body_line_spans(pg)
        # Body column sets (order-independent, subscript-normalized)
        cols = []
        for b, cs in body_cols.items():
            if not cs:
                continue
            sp = b_spans.get(b)
            bkey = (lm(sp[0]), lm(sp[1])) if (sp and use_lm) else (sp or ())
            # Normalize bkey if span intersects swapped region
            if sp and not (sp[1] < s0 or sp[0] > s1_ln):
                bkey = (min(sp[0], s0), max(sp[1], s1_ln))
            cols.append((bkey, tuple(sorted((rc.strip_sub(l), rc.strip_sub(ht)) for (l, _, ht) in cs))))
        cols.sort(key=lambda x: (str(x[0]), str(x[1])))

        marks: Counter = Counter()
        for m in pg.marks:
            if m.pointer_none and not m.tooltip:
                continue
            if any(s.wid == "6.1" for s in m.sentences):
                continue
            vk = var_key.get(m.var, (m.label, 0)) if m.var else ("", 0)
            col = (rc.strip_sub(vk[0]), 0)
            tk = var_key.get(m.to, (m.to_label, 0)) if m.to else ("", 0)
            to_col = (rc.strip_sub(tk[0]), 0)
            tt = remap_line_refs(m.tooltip, lm) if use_lm else m.tooltip
            tt = _strip_sub_tt(tt)
            ln = lm(m.line) if (use_lm and m.line is not None) else m.line
            ln_end = lm(m.line_end) if (use_lm and m.line_end is not None) else m.line_end

            if m.kind in ("dot", "arrow", "call", "fn", "header"):
                tup = (m.kind, col, to_col, ln, None, m.state, m.event, m.drop_attr or "", m.drop_shape, "", "", False, rc.strip_sub(m.header_text), tt)
                marks[tup] += 1
            elif m.kind in ("line", "branch_line", "bracket"):
                # Outside the swapped span: keep exact (ln, ln_end)!
                orig_l1 = m.line or 0
                orig_l2 = m.line_end or orig_l1
                if orig_l2 <= s0 or orig_l1 >= s1_ln:
                    tup = ("seg_out", col, to_col, ln, ln_end, m.state, "", "", "none", m.stroke_style, "", False, "", tt)
                    marks[tup] += 1
                else:
                    # Inside swapped span: ignore segment endpoint ordering & spine/branch_line split, compare interactive state set
                    # (Normalize line refs inside swapped span only if they point to the swapped span? No, lm already remapped them!)
                    tup = ("seg_in", col, to_col, None, None, m.state, "", "", "none", m.stroke_style, "", False, "", tt)
                    marks[tup] += 1
        return {"n_rows": None, "columns": cols, "marks": marks}

    return diff_structural(_extract_p4_w2(pg1, True), _extract_p4_w2(pg2, False))


def _prop4_worker(args: Tuple[str, str, str, str, bool]) -> dict:
    prog_id, edition, cache_dir, driver, relax_cols = args
    src, svg1 = load_cached(cache_dir, prog_id)
    tr = transform_prop4_if_else(src) or transform_prop4_match_arms(src)
    if tr is None:
        return {"prog_id": prog_id, "status": "not_applicable"}
    ns, meta = tr
    with tempfile.TemporaryDirectory() as td:
        r = shrink.render_page(ns, td, driver=driver, edition=edition)
        if r["status"] != "ok":
            return {"prog_id": prog_id, "status": "trans_compile_err", "kind": meta["kind"]}
        svg2 = r["timeline_panel"]
    d = compare_prop4(svg1, svg2, meta, prog_id, relax_branch_cols=relax_cols)
    if d is None:
        return {"prog_id": prog_id, "status": "pass", "kind": meta["kind"]}
    return {"prog_id": prog_id, "status": "violation", "kind": meta["kind"], "diff": d, "edition": edition, "meta": {"kind": meta["kind"]}}


def run_prop4(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16, relax_cols: bool = False) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, info["edition"], cache_dir, driver, relax_cols) for pid, info in sorted(manifest["programs"].items())]
    t0 = time.time()
    counts = Counter()
    by_kind = defaultdict(Counter)
    by_origin = defaultdict(Counter)
    causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    pass_id = None

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop4_worker, work, chunksize=24):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            st = res["status"]
            counts[st] += 1
            by_origin[orig][st] += 1
            if "kind" in res:
                by_kind[res["kind"]][st] += 1
            if st == "pass" and pass_id is None:
                pass_id = pid
            elif st == "violation":
                c = res["kind"] + ":" + res["diff"]["cause"]
                causes[c] += 1
                if len(samples[c]) < 8:
                    samples[c].append(res)

    planted = {}
    if pass_id:
        s_c, g_c = load_cached(cache_dir, pass_id)
        tr_c = transform_prop4_if_else(s_c) or transform_prop4_match_arms(s_c)
        ns_c, mt_c = tr_c
        with tempfile.TemporaryDirectory() as td:
            g2_c = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][pass_id]["edition"])["timeline_panel"]
        res_p = {}
        for fk in ("extra_sentence", "missing_drop", "wrong_line", "wrong_style", "missing_column", "wrong_arrow"):
            mut = plant_svg_fault(g2_c, fk)
            if mut is not None:
                d = compare_prop4(g_c, mut, mt_c, pass_id, relax_branch_cols=relax_cols)
                res_p[fk] = (d is not None, d["cause"] if d else None)
        planted = {"prog_id": pass_id, "results": res_p}

    out = {
        "property": 4,
        "relax_cols": relax_cols,
        "elapsed_sec": round(time.time() - t0, 2),
        "counts": dict(counts),
        "by_kind": {k: dict(v) for k, v in by_kind.items()},
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "causes": dict(causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, "prop_4.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop4] Done in {out['elapsed_sec']}s: {dict(counts)} by_kind={out['by_kind']} causes={dict(causes.most_common(10))}\n")
    sys.stderr.write(f"[prop4] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 10. Property 5: Same meaning, other spelling (6 equivalences)
# ---------------------------------------------------------------------------

def transform_prop5(src: str) -> Optional[Tuple[str, dict]]:
    """
    Apply one semantics-preserving spelling rewrite:
      5a: `x.len()` -> `String::len(&x)`
      5b: `if let PAT = EXPR { A } else { B }` -> `match EXPR { PAT => { A } _ => { B } }`
      5c: `x += 1;` -> `x = x + 1;`
      5d: `fn f(x: &T) -> &U` -> `fn f<'rv_a>(x: &'rv_a T) -> &'rv_a U`
      5e: `for x in v {` -> `for x in v.into_iter() {`
      5f: wrap a non-declaring statement `stmt;` in `{ stmt; }`
    """
    # 5a: x.len() -> String::len(&x) (only when String appears in file)
    if "String" in src:
        m = re.search(r"\b([a-z_][a-zA-Z0-9_]*)\.len\(\)", src)
        if m:
            ns = src[:m.start()] + f"String::len(&{m.group(1)})" + src[m.end():]
            return ns, {"kind": "5a_ufcs_len"}

    # 5c: x += 1; -> x = x + 1;
    m = re.search(r"\b([a-z_][a-zA-Z0-9_]*)\s*\+=\s*(\d+)\s*;", src)
    if m:
        ns = src[:m.start()] + f"{m.group(1)} = {m.group(1)} + {m.group(2)};" + src[m.end():]
        return ns, {"kind": "5c_add_assign"}

    # 5e: `for x in v {` -> `for x in v.into_iter() {` (where v is a plain identifier)
    m = re.search(r"\bfor\s+([a-z_][a-zA-Z0-9_]*)\s+in\s+([a-z_][a-zA-Z0-9_]*)\s*\{", src)
    if m:
        ns = src[:m.start()] + f"for {m.group(1)} in {m.group(2)}.into_iter() {{" + src[m.end():]
        return ns, {"kind": "5e_into_iter"}

    # 5d: elided single ref lifetime `fn name(x: &T) -> &U` -> `fn name<'rv_a>(x: &'rv_a T) -> &'rv_a U`
    m = re.search(r"\bfn\s+([a-z_][a-zA-Z0-9_]*)\s*\(\s*([a-z_][a-zA-Z0-9_]*)\s*:\s*&(mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*->\s*&(mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*\{", src)
    if m:
        m1 = m.group(3) or ""
        m2 = m.group(5) or ""
        ns = src[:m.start()] + f"fn {m.group(1)}<'rv_a>({m.group(2)}: &'rv_a {m1}{m.group(4)}) -> &'rv_a {m2}{m.group(6)} {{" + src[m.end():]
        return ns, {"kind": "5d_explicit_lifetime"}

    # 5b: single-line or simple `if let PAT = EXPR { A } else { B }` -> `match EXPR { PAT => { A } _ => { B } }`
    m = re.search(r"\bif\s+let\s+([^\n{=]+?)\s*=\s*([^\n{&]+?)\s*\{([^{}]*)\}\s*else\s*\{([^{}]*)\}", src)
    if m and "&&" not in m.group(2):
        ns = src[:m.start()] + f"match {m.group(2).strip()} {{\n        {m.group(1).strip()} => {{{m.group(3)}}}\n        _ => {{{m.group(4)}}}\n    }}" + src[m.end():]
        return ns, {"kind": "5b_if_let_match"}

    # 5f: wrap a statement that declares nothing (`drop(...)`, `*.push(...)`, `println!(...)`, assignment) in `{ ... }`
    lines = src.splitlines(keepends=True)
    for idx, l in enumerate(lines):
        st = l.strip()
        if (
            st.endswith(";")
            and not st.startswith(("let ", "use ", "const ", "static ", "type ", "return", "break", "continue", "//", "#"))
            and "rustviz:" not in st
            and re.match(r"^(?:drop\(|[a-z_][a-zA-Z0-9_.]*(?:\.[a-z_]+\(|\s*=\s*))", st)
        ):
            indent = l[:len(l) - len(l.lstrip())]
            new_l = f"{indent}{{ {st} }}\n"
            ns = "".join(lines[:idx] + [new_l] + lines[idx + 1:])
            return ns, {"kind": "5f_block_wrap"}
    return None


def _extract_prop5_semantics(pg: rc.Page) -> dict:
    """
    Extract moves, borrows, borrow-ends, drops, and 'until' presence per body & column,
    normalizing callee names and line numbers (per Property 5 specification).
    """
    var_key, body_cols = _body_var_canonical_map(pg)
    cols = sorted(tuple(c) for c in body_cols.values() if c)
    body_tag = {b: tuple(body_cols.get(b, [])) for b in set(m.body for m in pg.marks)}

    moves: Counter = Counter()
    borrows: Counter = Counter()
    borrow_ends: Counter = Counter()
    drops: Counter = Counter()
    until_states: Counter = Counter()

    for m in pg.marks:
        if m.pointer_none and not m.tooltip:
            continue
        bt = body_tag.get(m.body, ())
        vk = var_key.get(m.var, (m.label, 0)) if m.var else ("", 0)
        for s in m.sentences:
            w = s.wid
            if w in ("8.1", "8.2"):
                moves[(bt, vk, w, s.fields.get("x", ""), s.fields.get("y", ""))] += 1
            elif w in ("8.3", "8.4"):
                moves[(bt, vk, w, s.fields.get("x", ""), "<callee>")] += 1
            elif w in ("12.1", "12.2", "12.5", "12.6"):
                borrows[(bt, vk, w, s.fields.get("s") or s.fields.get("place") or "", s.fields.get("mut", ""), s.fields.get("r", ""))] += 1
            elif w in ("12.3", "12.4", "12.7", "12.8"):
                borrows[(bt, vk, w, s.fields.get("s") or s.fields.get("place") or "", s.fields.get("mut", ""), "<callee>")] += 1
            elif w in ("13.1", "13.2", "13.3", "13.4"):
                borrow_ends[(bt, vk, s.fields.get("s", ""), s.fields.get("mut", ""))] += 1
            elif w in ("15.1", "15.2", "15.3", "15.4", "15.5", "15.6", "15.7"):
                drops[(bt, vk, w)] += 1
            elif w in ("5.1", "5.2", "5.3", "5.4", "5.5", "5.6", "5.7", "5.8"):
                has_until = w in ("5.1", "5.2", "5.3", "5.4")
                until_states[(bt, vk, w, s.fields.get("s", ""), has_until)] += 1
    return {
        "columns": cols,
        "moves": moves,
        "borrows": borrows,
        "borrow_ends": borrow_ends,
        "drops": drops,
        "until_states": until_states,
    }


def compare_prop5(svg_orig: str, svg_trans: str, meta: dict, prog_id: str = "p") -> Optional[dict]:
    s1 = _extract_prop5_semantics(rc.parse_page(prog_id, svg_orig))
    s2 = _extract_prop5_semantics(rc.parse_page(prog_id, svg_trans))
    if s1 == s2:
        return None
    diffs = {}
    for k in ("columns", "moves", "borrows", "borrow_ends", "drops", "until_states"):
        if s1[k] != s2[k]:
            if k == "columns":
                diffs["columns"] = (s1[k][:4], s2[k][:4])
            else:
                diffs[f"{k}_orig"] = list((s1[k] - s2[k]).elements())[:5]
                diffs[f"{k}_trans"] = list((s2[k] - s1[k]).elements())[:5]
    # Primary cause
    for k in ("columns", "drops", "moves", "borrows", "borrow_ends", "until_states"):
        if k in diffs or f"{k}_orig" in diffs:
            diffs["cause"] = f"{meta['kind']}:{k}_diff"
            break
    return diffs


def _prop5_worker(args: Tuple[str, str, str, str]) -> dict:
    prog_id, edition, cache_dir, driver = args
    src, svg1 = load_cached(cache_dir, prog_id)
    tr = transform_prop5(src)
    if tr is None:
        return {"prog_id": prog_id, "status": "not_applicable"}
    ns, meta = tr
    with tempfile.TemporaryDirectory() as td:
        r = shrink.render_page(ns, td, driver=driver, edition=edition)
        if r["status"] != "ok":
            return {"prog_id": prog_id, "status": "trans_compile_err", "kind": meta["kind"]}
        svg2 = r["timeline_panel"]
    d = compare_prop5(svg1, svg2, meta, prog_id)
    if d is None:
        return {"prog_id": prog_id, "status": "pass", "kind": meta["kind"]}
    return {"prog_id": prog_id, "status": "violation", "kind": meta["kind"], "diff": d, "edition": edition}


def run_prop5(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, info["edition"], cache_dir, driver) for pid, info in sorted(manifest["programs"].items())]
    t0 = time.time()
    counts = Counter()
    by_kind = defaultdict(Counter)
    by_origin = defaultdict(Counter)
    causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    pass_ids = []

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop5_worker, work, chunksize=24):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            st = res["status"]
            counts[st] += 1
            by_origin[orig][st] += 1
            if "kind" in res:
                by_kind[res["kind"]][st] += 1
            if st == "pass" and len(pass_ids) < 20:
                pass_ids.append(pid)
            elif st == "violation":
                c = res["diff"]["cause"]
                causes[c] += 1
                if len(samples[c]) < 8:
                    samples[c].append(res)

    planted = {}
    for cand_pid in pass_ids:
        s_c, g_c = load_cached(cache_dir, cand_pid)
        tr_c = transform_prop5(s_c)
        if not tr_c:
            continue
        ns_c, mt_c = tr_c
        with tempfile.TemporaryDirectory() as td:
            g2_c = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][cand_pid]["edition"])["timeline_panel"]
        res_p = {}
        ok = True
        for fk in ("extra_sentence", "missing_drop", "missing_column", "missing_borrow_end"):
            mut = plant_svg_fault(g2_c, fk)
            if mut is None:
                ok = False
                break
            d = compare_prop5(g_c, mut, mt_c, cand_pid)
            res_p[fk] = (d is not None, d["cause"] if d else None)
        if ok:
            planted = {"prog_id": cand_pid, "results": res_p}
            break

    out = {
        "property": 5,
        "elapsed_sec": round(time.time() - t0, 2),
        "counts": dict(counts),
        "by_kind": {k: dict(v) for k, v in by_kind.items()},
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "causes": dict(causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, "prop_5.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop5] Done in {out['elapsed_sec']}s: {dict(counts)} by_kind={out['by_kind']} causes={dict(causes.most_common(10))}\n")
    sys.stderr.write(f"[prop5] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 11. Property 6: Independent statement added (`let unused_probe = 0;`)
# ---------------------------------------------------------------------------

def transform_prop6(src: str) -> Optional[Tuple[str, dict]]:
    """Insert `let unused_probe = 0;` right after the opening `{` line of the first fn body."""
    fns = find_fn_items(src)
    if not fns:
        return None
    lines = src.splitlines(keepends=True)
    # Pick first non-const, non-empty multi-line fn whose `{` is at end of its line
    for f in fns:
        if f.is_const or f.end_line <= f.start_line + 1:
            continue
        open_ln = src[:f.body_open].count("\n") + 1
        if 1 <= open_ln < len(lines) and "rustviz:" not in lines[open_ln - 1]:
            # Ensure `{` is at the end of open_ln
            if lines[open_ln - 1].rstrip().endswith("{"):
                ins_line = open_ln + 1  # 1-based line number in new_src
                new_lines = lines[:open_ln] + ["    let unused_probe = 0;\n"] + lines[open_ln:]
                line_map = {ln: (ln if ln <= open_ln else ln + 1) for ln in range(1, len(lines) + 1)}
                return "".join(new_lines), {"ins_line": ins_line, "line_map": line_map, "fn_name": f.name}
    return None


def compare_prop6(svg_orig: str, svg_trans: str, meta: dict, prog_id: str = "p", merge_ins_gap: bool = False) -> Optional[dict]:
    """
    Wording 1 (`merge_ins_gap=False`): strict structural comparison excluding `unused_probe` marks.
    Wording 2 (`merge_ins_gap=True`): exclude `unused_probe` BEFORE computing body line spans,
      and coalesce the two adjacent identical continuation segments `(ins_ln-1, ins_ln)` +
      `(ins_ln, ins_ln+1)` (or `(ins_ln-1, ins_ln)` on a parameter) split by inserting `ins_ln`.
    """
    pg1 = rc.parse_page(prog_id, svg_orig)
    pg2 = rc.parse_page(prog_id, svg_trans)
    lm = lambda ln: meta["line_map"].get(ln, ln)
    probe_vars = {m.var for m in pg2.marks if m.kind == "header" and m.label == "unused_probe"}
    ins_ln = meta["ins_line"]

    def keep_mark2(m: rc.Mark) -> bool:
        if m.var in probe_vars or m.label == "unused_probe" or m.to in probe_vars:
            return False
        return True

    if not merge_ins_gap:
        s1 = extract_structural_slice(pg1, line_map=lm, check_rows=False)
        s2 = extract_structural_slice(pg2, include_mark=keep_mark2, check_rows=False)
        s2["columns"] = [
            (bk, tuple(c for c in cols if c[0] != "unused_probe"))
            for bk, cols in s2["columns"]
        ]
        s1["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
        s2["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
        return diff_structural(s1, s2)

    # Wording 2: filter pg2 marks to drop `unused_probe` FIRST, then coalesce split across `ins_ln`
    pg2_filt = rc.Page(
        program=pg2.program,
        n_rows=pg2.n_rows,
        max_line=pg2.max_line,
        marks=[m for m in pg2.marks if keep_mark2(m)],
        headers_by_var={k: v for k, v in pg2.headers_by_var.items() if k not in probe_vars},
    )
    # Coalesce adjacent identical `line`/`branch_line`/`bracket` segments that meet at `ins_ln`
    # (i.e. `(ins_ln-1, ins_ln)` followed by `(ins_ln, k)` with same (body, var, kind, state, style, tooltip))
    by_slot: Dict[tuple, List[rc.Mark]] = defaultdict(list)
    other_marks: List[rc.Mark] = []
    for m in pg2_filt.marks:
        if m.kind in ("line", "branch_line", "bracket") and (m.line == ins_ln or m.line_end == ins_ln):
            key = (m.body, m.var, m.kind, m.state, m.stroke_style, m.ref_class, m.pointer_none, m.tooltip)
            by_slot[key].append(m)
        else:
            other_marks.append(m)
    import copy
    merged_marks = list(other_marks)
    for key, ms in by_slot.items():
        ms.sort(key=lambda x: (x.line or 0, x.line_end or 0))
        i = 0
        while i < len(ms):
            if i + 1 < len(ms) and ms[i].line_end == ins_ln and ms[i + 1].line == ins_ln:
                mm = copy.copy(ms[i])
                mm.line_end = ms[i + 1].line_end
                merged_marks.append(mm)
                i += 2
            else:
                merged_marks.append(ms[i])
                i += 1
    pg2_filt.marks = merged_marks

    s1 = extract_structural_slice(pg1, line_map=lm, check_rows=False)
    s2 = extract_structural_slice(pg2_filt, check_rows=False)
    s1["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
    s2["columns"].sort(key=lambda x: (str(x[0]), str(x[1])))
    return diff_structural(s1, s2)


def _prop6_worker(args: Tuple[str, str, str, str, bool]) -> dict:
    prog_id, edition, cache_dir, driver, merge_gap = args
    src, svg1 = load_cached(cache_dir, prog_id)
    tr = transform_prop6(src)
    if tr is None:
        return {"prog_id": prog_id, "status": "not_applicable"}
    ns, meta = tr
    with tempfile.TemporaryDirectory() as td:
        r = shrink.render_page(ns, td, driver=driver, edition=edition)
        if r["status"] != "ok":
            return {"prog_id": prog_id, "status": "trans_compile_err"}
        svg2 = r["timeline_panel"]
    d = compare_prop6(svg1, svg2, meta, prog_id, merge_ins_gap=merge_gap)
    if d is None:
        return {"prog_id": prog_id, "status": "pass"}
    return {"prog_id": prog_id, "status": "violation", "diff": d, "edition": edition, "ins_line": meta["ins_line"]}


def run_prop6(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16, merge_gap: bool = False) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, info["edition"], cache_dir, driver, merge_gap) for pid, info in sorted(manifest["programs"].items())]
    t0 = time.time()
    counts = Counter()
    by_origin = defaultdict(Counter)
    causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    pass_ids = []

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop6_worker, work, chunksize=24):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            st = res["status"]
            counts[st] += 1
            by_origin[orig][st] += 1
            if st == "pass" and len(pass_ids) < 20:
                pass_ids.append(pid)
            elif st == "violation":
                c = res["diff"]["cause"]
                causes[c] += 1
                if len(samples[c]) < 8:
                    samples[c].append(res)

    planted = {}
    for cand_pid in pass_ids:
        s_c, g_c = load_cached(cache_dir, cand_pid)
        ns_c, mt_c = transform_prop6(s_c)
        with tempfile.TemporaryDirectory() as td:
            g2_c = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][cand_pid]["edition"])["timeline_panel"]
        res_p = {}
        ok = True
        for fk in ("extra_sentence", "missing_drop", "wrong_line", "wrong_style", "missing_column", "wrong_arrow"):
            mut = plant_svg_fault_in_slice(g2_c, fk, exclude_span=(mt_c["ins_line"], mt_c["ins_line"]))
            if mut is None:
                ok = False
                break
            d = compare_prop6(g_c, mut, mt_c, cand_pid, merge_ins_gap=merge_gap)
            res_p[fk] = (d is not None, d["cause"] if d else None)
        if ok:
            planted = {"prog_id": cand_pid, "results": res_p}
            break

    out = {
        "property": 6,
        "merge_gap": merge_gap,
        "elapsed_sec": round(time.time() - t0, 2),
        "counts": dict(counts),
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "causes": dict(causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, "prop_6.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop6 merge_gap={merge_gap}] Done in {out['elapsed_sec']}s: {dict(counts)} causes={dict(causes.most_common(10))}\n")
    sys.stderr.write(f"[prop6 merge_gap={merge_gap}] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 12. Property 7: `mut` added to a variable
# ---------------------------------------------------------------------------

def transform_prop7(src: str) -> Optional[Tuple[str, dict]]:
    """Add `mut ` to one non-mut simple `let x = ...;` binding."""
    toks = tokenize_rust(src)
    ctoks = code_tokens(toks)
    n = len(ctoks)
    for i, t in enumerate(ctoks):
        if t.kind == "ident" and t.text == "let" and i + 2 < n:
            nxt = ctoks[i + 1]
            nxt2 = ctoks[i + 2]
            if (
                nxt.kind == "ident"
                and nxt.text not in ("mut", "ref", "_")
                and not nxt.text.startswith("_")
                and nxt2.text in (":", "=")
            ):
                new_src = src[:nxt.start] + "mut " + src[nxt.start:]
                return new_src, {"var_name": nxt.text, "line": nxt.line}
    return None


def compare_prop7(svg_orig: str, svg_trans: str, meta: dict, prog_id: str = "p", allow_own_lane_privilege: bool = False) -> Optional[dict]:
    """
    Wording 1 (`allow_own_lane_privilege=False`): ONLY `var_name`'s header sentence about `mut` (16.1) changes.
    Wording 2 (`allow_own_lane_privilege=True`): `var_name`'s 16.1 header sentence AND its own timeline lane
      privilege (`partial_privilege`/`hollow` -> `full_privilege`/`solid`) may change; everything else stays identical.
    """
    pg1 = rc.parse_page(prog_id, svg_orig)
    pg2 = rc.parse_page(prog_id, svg_trans)
    vname = meta["var_name"]
    vln = meta["line"]

    # Identify the exact var IDs on pg1/pg2 for `(vname, vln)` — in Wording 3 (allow_priv=True),
    # Rust mutability on `let mut x` is inherited by all field projections `x.*` and closure captures of `x`.
    def _target_vars(pg: rc.Page) -> Set[str]:
        out = set()
        target_body = None
        for m in pg.marks:
            if m.kind == "dot" and m.line == vln and rc.strip_sub(m.label) == vname:
                out.add(m.var)
                target_body = m.body
        if not out:
            # Handle multi-line `let x = ...;` where the `dot` lands on the closing line (> vln):
            # pick the body whose line span contains `vln` (closest span containing `vln`).
            b_spans = _body_line_spans(pg)
            best_b = None
            best_len = 10**9
            for b, (s0, s1) in b_spans.items():
                if s0 - 1 <= vln <= s1 + 1 and (s1 - s0) < best_len:
                    if any(m.kind == "header" and m.body == b and rc.strip_sub(m.label) == vname for m in pg.marks):
                        best_b = b
                        best_len = s1 - s0
            if best_b is not None:
                target_body = best_b
                for m in pg.marks:
                    if m.kind == "header" and m.body == best_b and rc.strip_sub(m.label) == vname:
                        out.add(m.var)
            else:
                for m in pg.marks:
                    if m.kind == "header" and rc.strip_sub(m.label) == vname:
                        out.add(m.var)
                        target_body = m.body
                        break
        if allow_own_lane_privilege and target_body is not None:
            # Find the line span of target_body so we also include field projections `vname.*`
            # in target_body AND closure bodies nested inside target_body that capture `vname`!
            b_spans = _body_line_spans(pg)
            tb_span = b_spans.get(target_body, (0, 10**9))
            for m in pg.marks:
                if m.kind != "header":
                    continue
                base_l = rc.strip_sub(m.label)
                if m.body == target_body and (base_l == vname or base_l.startswith(vname + ".")):
                    out.add(m.var)
                elif base_l == vname or base_l.startswith(vname + "."):
                    bsp = b_spans.get(m.body)
                    if bsp and bsp[0] >= tb_span[0] and bsp[1] <= tb_span[1]:
                        out.add(m.var)
        return out

    tv1 = _target_vars(pg1)
    tv2 = _target_vars(pg2)

    def _strip_16_1(tt: str) -> str:
        return re.sub(r"\s*[^.]+ isn't mut, so you can't (?:change it|reassign it or borrow it mutably)\.", "", tt).strip()

    def _extract_p7(pg: rc.Page, tvs: Set[str]) -> dict:
        var_key, body_cols = _body_var_canonical_map(pg)
        b_spans = _body_line_spans(pg)
        cols = sorted(((b_spans.get(b, ()), tuple(c)) for b, c in body_cols.items() if c), key=lambda x: (str(x[0]), str(x[1])))
        marks: Counter = Counter()
        for m in pg.marks:
            vk = var_key.get(m.var, (m.label, 0)) if m.var else ("", 0)
            tk = var_key.get(m.to, (m.to_label, 0)) if m.to else ("", 0)
            tt = m.tooltip
            st = m.state
            sty = m.stroke_style
            if m.var in tvs and m.kind == "header":
                tt = _strip_16_1(tt)
            if allow_own_lane_privilege and m.var in tvs and m.kind in ("line", "branch_line"):
                if st in ("full_privilege", "partial_privilege"):
                    st = "live_privilege"
                if sty in ("solid", "hollow"):
                    sty = "live_stroke"
            tup = (
                m.kind, vk, tk, m.line, m.line_end, st, m.event,
                m.drop_attr or "", m.drop_shape, sty, m.ref_class,
                m.pointer_none, m.header_text, tt,
            )
            marks[tup] += 1
        return {"n_rows": None, "columns": cols, "marks": marks}

    return diff_structural(_extract_p7(pg1, tv1), _extract_p7(pg2, tv2))


def _prop7_worker(args: Tuple[str, str, str, str, bool]) -> dict:
    prog_id, edition, cache_dir, driver, allow_priv = args
    src, svg1 = load_cached(cache_dir, prog_id)
    tr = transform_prop7(src)
    if tr is None:
        return {"prog_id": prog_id, "status": "not_applicable"}
    ns, meta = tr
    with tempfile.TemporaryDirectory() as td:
        r = shrink.render_page(ns, td, driver=driver, edition=edition)
        if r["status"] != "ok":
            return {"prog_id": prog_id, "status": "trans_compile_err"}
        svg2 = r["timeline_panel"]
    d = compare_prop7(svg1, svg2, meta, prog_id, allow_own_lane_privilege=allow_priv)
    if d is None:
        return {"prog_id": prog_id, "status": "pass"}
    return {"prog_id": prog_id, "status": "violation", "diff": d, "edition": edition, "meta": meta}


def run_prop7(cache_dir: str = DEFAULT_CACHE_DIR, driver: str = FROZEN_DRIVER, jobs: int = 16, allow_priv: bool = False) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, info["edition"], cache_dir, driver, allow_priv) for pid, info in sorted(manifest["programs"].items())]
    t0 = time.time()
    counts = Counter()
    by_origin = defaultdict(Counter)
    causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    pass_id = None

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop7_worker, work, chunksize=24):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            st = res["status"]
            counts[st] += 1
            by_origin[orig][st] += 1
            if st == "pass" and pass_id is None:
                pass_id = pid
            elif st == "violation":
                c = res["diff"]["cause"]
                causes[c] += 1
                if len(samples[c]) < 8:
                    samples[c].append(res)

    planted = {}
    if pass_id:
        s_c, g_c = load_cached(cache_dir, pass_id)
        ns_c, mt_c = transform_prop7(s_c)
        with tempfile.TemporaryDirectory() as td:
            g2_c = shrink.render_page(ns_c, td, driver=driver, edition=manifest["programs"][pass_id]["edition"])["timeline_panel"]
        res_p = {}
        for fk in ("extra_sentence", "missing_drop", "wrong_line", "wrong_style", "missing_column", "wrong_arrow"):
            mut = plant_svg_fault(g2_c, fk)
            if mut is not None:
                d = compare_prop7(g_c, mut, mt_c, pass_id, allow_own_lane_privilege=allow_priv)
                res_p[fk] = (d is not None, d["cause"] if d else None)
        planted = {"prog_id": pass_id, "results": res_p}

    out = {
        "property": 7,
        "allow_priv": allow_priv,
        "elapsed_sec": round(time.time() - t0, 2),
        "counts": dict(counts),
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "causes": dict(causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, f"prop_7_p{int(allow_priv)}.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop7 allow_priv={allow_priv}] Done in {out['elapsed_sec']}s: {dict(counts)} causes={dict(causes.most_common(10))}\n")
    sys.stderr.write(f"[prop7 allow_priv={allow_priv}] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 13. Property 9 (Part B): Loans balance — purely from the page's own marks
# ---------------------------------------------------------------------------

def _norm_holder_list(r_field: str) -> List[str]:
    """Split a holder field like 'r1 and r2' or 'a, b and c' into individual holder names."""
    parts = re.split(r",\s*and\s+|,\s*|\s+and\s+", r_field.strip())
    return [rc.strip_sub(p.strip()) for p in parts if p.strip()]


def check_prop9_page(pg: rc.Page, wording: int = 1) -> List[dict]:
    """
    Property 9 (Loans balance — NO second program, NO rustc):
    Every persistent borrow started on a lender column has a matching end on each
    path, never ending before its last 'Until L<n>' and never lasting after its
    holder is gone.
    """
    violations: List[dict] = []
    marks_by_var: Dict[str, List[rc.Mark]] = defaultdict(list)
    vars_by_body_label: Dict[Tuple[str, str], List[str]] = defaultdict(list)
    for m in pg.marks:
        if m.var:
            marks_by_var[m.var].append(m)
        if m.kind == "header":
            vars_by_body_label[(m.body, rc.strip_sub(m.label))].append(m.var)

    # Precompute holder fate per var: scope-end line, whether moved out (to caller/other holder),
    # and last re-init line
    holder_gone_line: Dict[str, int] = {}
    holder_moved_out: Set[str] = set()
    holder_returned: Set[str] = set()
    holder_max_in: Dict[str, int] = {}
    for var, hdr in pg.headers_by_var.items():
        ms = marks_by_var.get(var, [])
        lbl = rc.strip_sub(hdr.label)
        scope_lns = []
        in_lns = []
        for m in ms:
            if m.line is None:
                continue
            for s in m.sentences:
                if s.wid in ("7.1", "7.2", "7.6"):
                    in_lns.append(m.line)
                elif s.wid == "14.1":
                    scope_lns.append(m.line)
                elif s.wid in ("8.1", "8.2", "8.3", "8.4"):
                    xf = rc.strip_sub(s.fields.get("x", ""))
                    if xf == lbl or xf.lower() == lbl.lower():
                        holder_moved_out.add(var)
                        if s.fields.get("y", "") == "the caller" or s.fields.get("f", "") == "the caller":
                            holder_returned.add(var)
            if m.kind == "arrow" and m.var == var and m.event in ("move", "copy", "return"):
                if m.to_label == "caller" or "the caller" in m.tooltip:
                    holder_returned.add(var)
                elif m.event == "move":
                    holder_moved_out.add(var)
        if in_lns:
            holder_max_in[var] = max(in_lns)
        # Only record unambiguous single-scope gone line (not early-return branch scope-end followed by live seg)
        if len(scope_lns) == 1:
            g_ln = scope_lns[0]
            has_live_after = any(
                m.kind in ("line", "branch_line") and not m.pointer_none and m.line is not None and m.line >= g_ln
                and any(s.wid in ("1.1", "1.2", "1.3", "1.4") for s in m.sentences)
                for m in ms
            )
            if not has_live_after:
                holder_gone_line[var] = g_ln

    # Check each column as a lender
    for var, hdr in pg.headers_by_var.items():
        ms = marks_by_var.get(var, [])
        body = hdr.body
        body_has_scope_end = any(
            m.kind == "dot" and any(s.wid in ("14.1", "14.2") for s in m.sentences)
            for m in pg.marks if m.body == body
        )
        has_branch = any(
            m.kind == "branch_line" or any(s.wid == "6.1" for s in m.sentences)
            for m in ms
        )

        # Collect persistent borrows started on `var` (`12.1`, `12.2`, `12.5`, `12.6`)
        # (exclude call-scoped `12.3`, `12.4`, `12.7`, `12.8` "until it returns")
        starts: List[Tuple[int, str, str, str]] = []  # (line, wid, holder, mut)
        ends: List[Tuple[int, str, str, str, bool]] = []  # (line, wid, holder, mut, has_prefix)
        untils: List[Tuple[int, int, str, int, str]] = []  # (seg_start, seg_end, holder, until_ln, mut)
        active_segs: List[Tuple[int, int, str, str]] = []  # (seg_start, seg_end, holder, mut)

        for m in ms:
            if m.line is None:
                continue
            if m.kind in ("dot", "arrow"):
                for s in m.sentences:
                    w = s.wid
                    if w in ("12.1", "12.2", "12.5", "12.6"):
                        r_raw = s.fields.get("r", "")
                        mut = s.fields.get("mut", "")
                        # In Wording 4: reborrows (12.5/12.6) through an immutable Copy reference (`16.3`/`23.2`)
                        # borrow the underlying root referent (whose column carries the loan end), not the ref slot.
                        hdr_wids = {hs.wid for hs in hdr.sentences}
                        if wording >= 4 and w in ("12.5", "12.6") and ("16.3" in hdr_wids or "23.2" in hdr_wids or "23.3" in hdr_wids):
                            continue
                        if r_raw and r_raw != "[]":
                            starts.append((m.line, w, rc.strip_sub(r_raw), mut))
                    elif w in ("13.1", "13.2", "13.3", "13.4"):
                        r_raw = s.fields.get("r", "")
                        mut = s.fields.get("mut", "")
                        ends.append((m.line, w, rc.strip_sub(r_raw) if r_raw else "", mut, bool(s.prefix)))
            elif m.kind in ("line", "branch_line") and not m.pointer_none and m.line_end is not None:
                for s in m.sentences:
                    w = s.wid
                    if w in ("5.1", "5.2", "5.3", "5.4", "5.5", "5.6", "5.7", "5.8"):
                        mut = "mutably" if w in ("5.1", "5.3", "5.5", "5.7") else "immutably"
                        holders = _norm_holder_list(s.fields.get("r", ""))
                        lns = s.line_nums()
                        for h in holders:
                            active_segs.append((m.line, m.line_end, h, mut))
                            if lns:
                                untils.append((m.line, m.line_end, h, lns[0], mut, len(holders)))

        # Deduplicate starts & ends by (line, holder, mut)
        starts_uniq = sorted(set((ln, h, mut) for ln, _, h, mut in starts))
        ends_uniq = sorted(set((ln, w, h, mut, pfx) for ln, w, h, mut, pfx in ends))

        # 9a. Every persistent borrow has at least one matching end at L_end >= L_start
        for st_ln, h, mut in starts_uniq:
            mut_adj = "mutable" if mut == "mutably" else "immutable"
            if wording >= 3:
                # Loan provenance transfer: a borrow created by e.g. `iter_mut` or `r` may transfer
                # into `the loop` or another holder `h2`, so match any end on this lender of matching
                # mutability at L_end >= L_start!
                matching_ends = [
                    e for e in ends_uniq
                    if e[0] >= st_ln and (e[3] == mut_adj or not e[3])
                ]
            else:
                matching_ends = [
                    e for e in ends_uniq
                    if e[0] >= st_ln and (e[3] == mut_adj or not e[3]) and (not e[2] or e[2] == h or h.endswith(" " + e[2]))
                ]
            if not matching_ends:
                h_vars = vars_by_body_label.get((body, h), [])
                is_ret = any(hv in holder_returned for hv in h_vars)
                body_returns_ref = any(
                    m.body == body and m.kind == "arrow" and m.event == "return"
                    and ("reference" in m.tooltip or "borrows" in m.tooltip)
                    for m in pg.marks
                )
                if wording >= 2 and (is_ret or not body_has_scope_end or (h in ("the caller", "This line") or body_returns_ref)):
                    continue
                violations.append({
                    "cause": "loan_no_end",
                    "var": hdr.label,
                    "line": st_ln,
                    "detail": f"`{hdr.label}` borrowed {mut} by `{h}` on L{st_ln}, but no matching borrow-end (13.x) appears on L>={st_ln}",
                })

        # 9b. Borrow does NOT end before its last "Until L<n>"
        for seg_s, seg_e, h, u_ln, mut, n_holders in untils:
            if seg_e > u_ln:
                violations.append({
                    "cause": "loan_segment_past_until",
                    "var": hdr.label,
                    "line": seg_s,
                    "detail": f"`{hdr.label}` segment L{seg_s}–L{seg_e} says borrowed by `{h}` `Until L{u_ln}`, extending past L{u_ln}",
                })
            # In Wording 3: when multiple shared borrowers overlap (`a and b`), `Until L<n>` is
            # `max(end_i)`, so an individual holder ending early is valid; check only when `n_holders == 1`!
            if wording >= 3 and n_holders > 1:
                continue
            mut_adj = "mutable" if mut == "mutably" else "immutable"
            early_ends = [
                e for e in ends_uniq
                if seg_s < e[0] < u_ln and e[1] in ("13.1", "13.3") and not e[4]
                and e[3] == mut_adj and (e[2] == h or (not e[2] and not has_branch))
            ]
            if early_ends:
                reborrowed = any(seg_s < st_ln <= u_ln and sh == h for st_ln, sh, _ in starts_uniq)
                # In Wording 4: an overlapping shared borrow by ANOTHER holder starting on <= early_end
                # extends the lender's combined read-only restriction `Until L<n>` to max(end_i).
                extended_by_other = (
                    wording >= 4
                    and mut == "immutably"
                    and any(seg_s < st_ln <= early_ends[0][0] and sh != h for st_ln, sh, _ in starts_uniq)
                )
                if not reborrowed and not extended_by_other and not has_branch:
                    violations.append({
                        "cause": "loan_end_before_until",
                        "var": hdr.label,
                        "line": early_ends[0][0],
                        "detail": f"`{hdr.label}` borrow by `{h}` has definite end on L{early_ends[0][0]}, before `Until L{u_ln}` stated on L{seg_s}–L{seg_e}",
                    })

        # 9c. Loan NEVER active after its holder is gone (went out of scope without moving/returning)
        for seg_s, seg_e, h, mut in active_segs:
            h_vars = vars_by_body_label.get((body, h), [])
            if len(h_vars) != 1:
                continue  # skip shadowed multi-column holders
            hv = h_vars[0]
            if hv in holder_gone_line and hv not in holder_moved_out and hv not in holder_returned:
                g_ln = holder_gone_line[hv]
                if seg_s >= g_ln:
                    violations.append({
                        "cause": "loan_active_after_holder_gone",
                        "var": hdr.label,
                        "line": seg_s,
                        "detail": f"`{hdr.label}` still marked borrowed by `{h}` on L{seg_s}–L{seg_e}, after `{h}` went out of scope on L{g_ln}",
                    })
        for e_ln, e_wid, h, mut_adj, pfx in ends_uniq:
            if not h:
                continue
            h_vars = vars_by_body_label.get((body, h), [])
            if len(h_vars) != 1:
                continue
            hv = h_vars[0]
            if hv in holder_gone_line and hv not in holder_moved_out and hv not in holder_returned:
                g_ln = holder_gone_line[hv]
                if e_ln > g_ln:
                    violations.append({
                        "cause": "loan_end_after_holder_gone",
                        "var": hdr.label,
                        "line": e_ln,
                        "detail": f"`{hdr.label}` borrow by `{h}` ends on L{e_ln}, after `{h}` already went out of scope on L{g_ln}",
                    })

    return violations


def _prop9_worker(args: Tuple[str, str, int]) -> dict:
    prog_id, cache_dir, wording = args
    _, svg = load_cached(cache_dir, prog_id)
    pg = rc.parse_page(prog_id, svg)
    return {"prog_id": prog_id, "violations": check_prop9_page(pg, wording=wording)}


def run_prop9(cache_dir: str = DEFAULT_CACHE_DIR, jobs: int = 16, wording: int = 1) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, cache_dir, wording) for pid in sorted(manifest["programs"].keys())]
    t0 = time.time()
    n_pass = n_viol = 0
    by_origin = defaultdict(Counter)
    causes = Counter()
    prog_causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    pass_ids = []

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop9_worker, work, chunksize=40):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            vs = res["violations"]
            if not vs:
                n_pass += 1
                by_origin[orig]["pass"] += 1
                if len(pass_ids) < 30:
                    pass_ids.append(pid)
            else:
                n_viol += 1
                by_origin[orig]["violation"] += 1
                seen = set()
                for v in vs:
                    c = v["cause"]
                    causes[c] += 1
                    seen.add(c)
                    if len(samples[c]) < 12:
                        samples[c].append({"prog_id": pid, "edition": manifest["programs"][pid]["edition"], **v})
                for c in seen:
                    prog_causes[c] += 1

    # Planted faults: missing_borrow_end & until_before_seg_end
    planted = {}
    for pid in pass_ids:
        _, svg = load_cached(cache_dir, pid)
        mut = plant_svg_fault(svg, "missing_borrow_end")
        if mut is not None:
            vs_m = check_prop9_page(rc.parse_page(pid, mut), wording=wording)
            if vs_m:
                planted["missing_borrow_end"] = {"prog_id": pid, "caught": True, "cause": vs_m[0]["cause"]}
                break
    # Plant wrong_until_line (set `Until L<n>` to `Until L1`)
    for pid in pass_ids:
        _, svg = load_cached(cache_dir, pid)
        if "Until L" in svg:
            mut = re.sub(r"Until L\d+", "Until L1", svg, count=1)
            vs_m = check_prop9_page(rc.parse_page(pid, mut), wording=wording)
            if vs_m:
                planted["wrong_until_line"] = {"prog_id": pid, "caught": True, "cause": vs_m[0]["cause"]}
                break

    out = {
        "property": 9,
        "wording": wording,
        "elapsed_sec": round(time.time() - t0, 2),
        "pages_checked": len(work),
        "pass": n_pass,
        "violation_pages": n_viol,
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "hit_causes": dict(causes.most_common()),
        "program_causes": dict(prog_causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, f"prop_9_w{wording}.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop9 w{wording}] Done in {out['elapsed_sec']}s: pass={n_pass} viol_pages={n_viol} hits={dict(causes.most_common())}\n")
    sys.stderr.write(f"[prop9 w{wording}] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 14. Property 10 (Part B): Joins — certain iff all incoming agree, "may" iff they differ
# ---------------------------------------------------------------------------

def _classify_seg_state(m: rc.Mark) -> Optional[Tuple[str, bool]]:
    """
    Classify an interactive timeline segment into `(abstract_state, is_may)`.
    Returns None for `6.1` (other path) or empty/unparsed segments.
    """
    if m.pointer_none or not m.sentences:
        return None
    wids = {s.wid for s in m.sentences}
    if "6.1" in wids:
        return None

    # Check borrow states first (5.x)
    borrow_parts = []
    is_may = False
    for s in m.sentences:
        w = s.wid
        if w in ("5.1", "5.5"):
            borrow_parts.append(("mut", s.fields.get("s", ""), tuple(sorted(_norm_holder_list(s.fields.get("r", ""))))))
        elif w in ("5.3", "5.7"):
            is_may = True
            borrow_parts.append(("mut", s.fields.get("s", ""), tuple(sorted(_norm_holder_list(s.fields.get("r", ""))))))
        elif w in ("5.2", "5.6"):
            borrow_parts.append(("imm", s.fields.get("s", ""), tuple(sorted(_norm_holder_list(s.fields.get("r", ""))))))
        elif w in ("5.4", "5.8"):
            is_may = True
            borrow_parts.append(("imm", s.fields.get("s", ""), tuple(sorted(_norm_holder_list(s.fields.get("r", ""))))))
    if borrow_parts:
        return ("borrow:" + str(sorted(borrow_parts)), is_may)

    if wids & {"3.1", "3.3"}:
        return ("moved", False)
    if wids & {"3.2", "3.4"}:
        return ("moved", True)
    if "4.1" in wids:
        return ("part_moved", False)
    if "4.2" in wids:
        return ("part_moved", True)
    if "2.1" in wids:
        return ("uninit", False)
    if "2.2" in wids:
        return ("uninit", True)
    if wids & {"1.1", "1.2", "1.3", "1.4"}:
        return ("live", False)
    return None


def check_prop10_page(pg: rc.Page, wording: int = 1, src_lines: Optional[List[str]] = None) -> List[dict]:
    """
    Property 10 (Joins — NO second program, NO rustc):
    At every join point `L_join` on a column `var` where >=2 distinct non-`6.1`
    incoming segments arrive (`seg.line_end == L_join`) and a single outgoing
    segment leaves (`out.line == L_join`) with NO state-changing event on `L_join`:
      - Outgoing state must be CERTAIN iff all arriving incoming states are certain and identical.
      - Outgoing state must be MAY iff incoming states differ (or at least one is already MAY).
    Wording 2:
      - Events on any child place `var.*` on `L_join` also count as updating `var` at `L_join`.
      - Only paths that actually ARRIVE at `L_join` enter the join: exclude `loop` closing
        braces (where the non-breaking stretch is a back-edge to the loop head, not arriving
        at the post-loop exit) and `} else ...` branch headers (disjoint from the `if` branch).
    """
    violations: List[dict] = []
    marks_by_var: Dict[str, List[rc.Mark]] = defaultdict(list)
    child_event_lines: Dict[Tuple[str, str], Set[int]] = defaultdict(set)
    for m in pg.marks:
        if m.var:
            marks_by_var[m.var].append(m)
        if m.kind in ("dot", "arrow", "call") and m.line is not None and "." in m.label:
            parent_lbl = m.label.rsplit(".", 1)[0]
            child_event_lines[(m.body, parent_lbl)].add(m.line)

    # Identify `else` lines and `loop { ... }` closing-brace lines if src_lines given (for Wording 2)
    non_join_lines: Set[int] = set()
    if wording >= 2 and src_lines:
        for i, l in enumerate(src_lines, 1):
            st = l.strip()
            if re.match(r"^\}\s*else\b", st):
                non_join_lines.add(i)
        # Find `loop { ... }` closing brace lines via balanced brace scan
        src_full = "\n".join(src_lines)
        ctoks = code_tokens(tokenize_rust(src_full))
        for idx, t in enumerate(ctoks):
            if t.kind == "ident" and t.text == "loop" and idx + 1 < len(ctoks) and ctoks[idx + 1].text == "{":
                bc = find_matching_delim(ctoks, idx + 1, "{", "}")
                if bc is not None:
                    non_join_lines.add(ctoks[bc].line)

    for var, hdr in pg.headers_by_var.items():
        ms = marks_by_var.get(var, [])
        inc_by_line: Dict[int, List[rc.Mark]] = defaultdict(list)
        out_by_line: Dict[int, List[rc.Mark]] = defaultdict(list)
        event_lines: Set[int] = set()
        for m in ms:
            if m.kind in ("line", "branch_line") and not m.pointer_none and m.line is not None and m.line_end is not None:
                st = _classify_seg_state(m)
                if st is not None:
                    inc_by_line[m.line_end].append(m)
                    out_by_line[m.line].append(m)
            elif m.kind in ("dot", "arrow", "call") and m.line is not None:
                event_lines.add(m.line)

        if wording >= 2:
            event_lines |= child_event_lines.get((hdr.body, hdr.label), set())

        for ln, incs in sorted(inc_by_line.items()):
            if len(incs) < 2:
                continue
            outs = out_by_line.get(ln, [])
            if len(outs) != 1:
                continue
            if ln in event_lines or (wording >= 2 and ln in non_join_lines):
                continue

            inc_states = [_classify_seg_state(im) for im in incs]
            out_state = _classify_seg_state(outs[0])
            if out_state is None or any(x is None for x in inc_states):
                continue

            inc_abs = [x[0] for x in inc_states]
            inc_mays = [x[1] for x in inc_states]
            out_abs, out_may = out_state

            all_same_certain = (len(set(inc_abs)) == 1 and not any(inc_mays))
            if all_same_certain and out_may:
                violations.append({
                    "cause": "join_may_when_all_agree",
                    "var": hdr.label,
                    "line": ln,
                    "detail": f"`{hdr.label}` at join L{ln}: all {len(incs)} incoming stretches agree on certain `{inc_abs[0]}`, but outgoing says MAY (`{outs[0].tooltip}`)",
                })
            elif all_same_certain and not out_may and out_abs != inc_abs[0]:
                violations.append({
                    "cause": "join_state_contradicts_incoming",
                    "var": hdr.label,
                    "line": ln,
                    "detail": f"`{hdr.label}` at join L{ln}: all {len(incs)} incoming stretches agree on `{inc_abs[0]}`, but outgoing says `{out_abs}` (`{outs[0].tooltip}`)",
                })
            elif not all_same_certain and not out_may:
                violations.append({
                    "cause": "join_certain_when_incoming_differ",
                    "var": hdr.label,
                    "line": ln,
                    "detail": f"`{hdr.label}` at join L{ln}: incoming stretches differ ({inc_states}), but outgoing is CERTAIN `{out_abs}` (`{outs[0].tooltip}`)",
                })

    return violations


def _prop10_worker(args: Tuple[str, str, int]) -> dict:
    prog_id, cache_dir, wording = args
    src, svg = load_cached(cache_dir, prog_id)
    pg = rc.parse_page(prog_id, svg)
    return {"prog_id": prog_id, "violations": check_prop10_page(pg, wording=wording, src_lines=src.splitlines())}


def run_prop10(cache_dir: str = DEFAULT_CACHE_DIR, jobs: int = 16, wording: int = 1) -> dict:
    manifest = json.load(open(os.path.join(cache_dir, "manifest.json")))
    work = [(pid, cache_dir, wording) for pid in sorted(manifest["programs"].keys())]
    t0 = time.time()
    n_pass = n_viol = 0
    by_origin = defaultdict(Counter)
    causes = Counter()
    prog_causes = Counter()
    samples: Dict[str, List[dict]] = defaultdict(list)
    join_pass_ids = []

    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(_prop10_worker, work, chunksize=40):
            pid = res["prog_id"]
            orig = manifest["programs"][pid]["origin"]
            vs = res["violations"]
            if not vs:
                n_pass += 1
                by_origin[orig]["pass"] += 1
                if len(join_pass_ids) < 60:
                    join_pass_ids.append(pid)
            else:
                n_viol += 1
                by_origin[orig]["violation"] += 1
                seen = set()
                for v in vs:
                    c = v["cause"]
                    causes[c] += 1
                    seen.add(c)
                    if len(samples[c]) < 12:
                        samples[c].append({"prog_id": pid, "edition": manifest["programs"][pid]["edition"], **v})
                for c in seen:
                    prog_causes[c] += 1

    # Planted fault: flip_certainty on an outgoing segment of a real join point!
    planted = {}
    for pid in join_pass_ids:
        _, svg = load_cached(cache_dir, pid)
        pg = rc.parse_page(pid, svg)
        # Find a real join line & var on this passing page and flip its outgoing segment certainty
        inc_c = defaultdict(int)
        for m in pg.marks:
            if m.kind in ("line", "branch_line") and not m.pointer_none and m.line_end is not None and _classify_seg_state(m) is not None:
                inc_c[(m.var, m.line_end)] += 1
        target_join = next(((v, l) for (v, l), c in inc_c.items() if c >= 2), None)
        if not target_join:
            continue
        root = ET.fromstring(svg)
        mutated = False
        for el in root.iter():
            if el.attrib.get("data-rv-kind") in ("line", "branch_line") and el.attrib.get("data-rv-var") == target_join[0] and el.attrib.get("data-rv-line") == str(target_join[1]):
                tt = el.attrib.get("data-tooltip-text", "")
                if " may have moved " in tt:
                    el.attrib["data-tooltip-text"] = tt.replace(" may have moved ", " moved ", 1)
                    mutated = True
                    break
                if " may be borrowed " in tt:
                    el.attrib["data-tooltip-text"] = tt.replace(" may be borrowed ", " is borrowed ", 1)
                    mutated = True
                    break
                if " owns " in tt or " holds " in tt:
                    el.attrib["data-tooltip-text"] = f"{el.attrib.get('data-rv-label', 'x')} may have moved on L1, so you can't use {el.attrib.get('data-rv-label', 'x')}."
                    mutated = True
                    break
        if mutated:
            mut_svg = ET.tostring(root, encoding="unicode")
            vs_m = check_prop10_page(rc.parse_page(pid, mut_svg), wording=wording)
            if vs_m:
                planted["flip_join_certainty"] = {"prog_id": pid, "caught": True, "cause": vs_m[0]["cause"]}
                break

    out = {
        "property": 10,
        "wording": wording,
        "elapsed_sec": round(time.time() - t0, 2),
        "pages_checked": len(work),
        "pass": n_pass,
        "violation_pages": n_viol,
        "by_origin": {k: dict(v) for k, v in by_origin.items()},
        "hit_causes": dict(causes.most_common()),
        "program_causes": dict(prog_causes.most_common()),
        "samples": dict(samples),
        "planted_faults": planted,
    }
    with open(os.path.join(cache_dir, f"prop_10_w{wording}.json"), "w", encoding="utf-8") as fp:
        json.dump(out, fp, indent=2)
    sys.stderr.write(f"[prop10 w{wording}] Done in {out['elapsed_sec']}s: pass={n_pass} viol_pages={n_viol} hits={dict(causes.most_common())}\n")
    sys.stderr.write(f"[prop10 w{wording}] Planted faults: {planted}\n")
    return out


# ---------------------------------------------------------------------------
# 15. CLI entry point
# ---------------------------------------------------------------------------

def main() -> None:
    ap = argparse.ArgumentParser(description="Round 5 Invariance & Account Checker")
    ap.add_argument("--build-cache", action="store_true", help="Render and cache all corpus + generated baseline pages")
    ap.add_argument("--prop", type=int, help="Run property N (1..10)")
    ap.add_argument("--wording", type=int, default=1, help="Wording revision")
    ap.add_argument("--cache-dir", default=DEFAULT_CACHE_DIR)
    ap.add_argument("--driver", default=FROZEN_DRIVER)
    ap.add_argument("--n-gen", type=int, default=5000)
    ap.add_argument("--jobs", type=int, default=16)
    args = ap.parse_args()

    if args.build_cache:
        build_cache(cache_dir=args.cache_dir, driver=args.driver, n_gen=args.n_gen, jobs=args.jobs)
    if args.prop == 1:
        run_prop1(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs)
    elif args.prop == 2:
        run_prop2(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs)
    elif args.prop == 3:
        run_prop3(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs)
    elif args.prop == 4:
        run_prop4(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs, relax_cols=(args.wording >= 2))
    elif args.prop == 5:
        run_prop5(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs)
    elif args.prop == 6:
        run_prop6(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs, merge_gap=(args.wording >= 2))
    elif args.prop == 7:
        run_prop7(cache_dir=args.cache_dir, driver=args.driver, jobs=args.jobs, allow_priv=(args.wording >= 2))
    elif args.prop == 8:
        run_prop8(cache_dir=args.cache_dir, jobs=args.jobs, wording=args.wording)
    elif args.prop == 9:
        run_prop9(cache_dir=args.cache_dir, jobs=args.jobs, wording=args.wording)
    elif args.prop == 10:
        run_prop10(cache_dir=args.cache_dir, jobs=args.jobs, wording=args.wording)


if __name__ == "__main__":
    main()
