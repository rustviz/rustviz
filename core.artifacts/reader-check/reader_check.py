#!/usr/bin/env python3
"""
reader_check.py - Independent reader-level checks for RustViz pages.

Reads only what a student sees on the page: the rendered SVG timeline panel
(text in data-tooltip-text, marks, lines, dots, arrows, headers, coordinates,
stroke styles) and the Rust source code. Never reads MIR, claims, or generator
internals.

Output: JSON lines with fields:
  program, line, mark, sentence, rule, why
"""

import argparse
import glob
import gzip
import html
import json
import os
import random
import re
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field
from typing import Dict, List, Optional, Tuple


# ---------------------------------------------------------------------------
# 1. Exact parser for the 77 wordings in wordings.md
# ---------------------------------------------------------------------------

def norm_text(s: str) -> str:
    return html.unescape(s).replace("\u2019", "'").strip()


PREFIX_RE = re.compile(
    r"^(When \? succeeds, |When \? returns early, |On each pass, |After the last pass, )"
)
LINES_PAT = r"L\d+(?:(?:, L\d+)*(?: or L\d+))?"
LINE_NUM_RE = re.compile(r"\bL(\d+)\b")

# Field pattern that NEVER crosses a sentence boundary ('. ' or ';' or end-of-string '.')
# while still allowing field paths ('p.a') and nested array types ('[[i32; 2]; 2]').
F = r"(?:\[(?:[^\[\]]|\[[^\]]*\])*\]|\.(?!\s|$)|[^.;])+?"

# Ordered from most specific to most general so regex groups never mis-capture.
WORDING_SPECS: List[Tuple[str, str]] = [
    # 17. Prepared borrow
    ("17.1", rf"(?P<f>{F}) borrows (?P<v>{F}) mutably\. Until its arguments are done, (?P<v2>{F}) can still be read[.;]"),
    # 19. Raw pointer
    ("19.1", rf"(?P<p>{F}) gets a raw pointer to (?P<n>{F})\. (?P<n2>{F}) isn't borrowed by it[.;]"),
    # 5. Borrowed (8 wordings)
    ("5.3", rf"(?P<s>{F}) may be borrowed mutably by (?P<r>{F})\. Until (?P<ln>L\d+), you can't use (?P<s2>{F})[.;]"),
    ("5.4", rf"(?P<s>{F}) may be borrowed immutably by (?P<r>{F})\. Until (?P<ln>L\d+), you can read (?P<s2>{F}) but not change or move it[.;]"),
    ("5.1", rf"(?P<s>{F}) is borrowed mutably by (?P<r>{F})\. Until (?P<ln>L\d+), you can't use (?P<s2>{F})[.;]"),
    ("5.2", rf"(?P<s>{F}) is borrowed immutably by (?P<r>{F})\. Until (?P<ln>L\d+), you can read (?P<s2>{F}) but not change or move it[.;]"),
    ("5.7", rf"(?P<s>{F}) may be borrowed mutably by (?P<r>{F})\. You can't use (?P<s2>{F}) here[.;]"),
    ("5.8", rf"(?P<s>{F}) may be borrowed immutably by (?P<r>{F})\. You can read (?P<s2>{F}) here but not change or move it[.;]"),
    ("5.5", rf"(?P<s>{F}) is borrowed mutably by (?P<r>{F})\. You can't use (?P<s2>{F}) here[.;]"),
    ("5.6", rf"(?P<s>{F}) is borrowed immutably by (?P<r>{F})\. You can read (?P<s2>{F}) here but not change or move it[.;]"),
    # 16. Allowed at all (6 wordings)
    ("16.2", rf"(?P<x>{F}) isn't mut and may already have its value, so you can't assign to it[.;]"),
    ("16.1", rf"(?P<x>{F}) isn't mut, so you can't change it[.;]"),
    ("16.3", rf"(?P<r>{F}) is an immutable reference, so you can only read (?P<place>{F})[.;]"),
    ("16.4", rf"(?P<place>{F}) can't be moved out through (?P<r>{F})[.;]"),
    ("16.5", rf"(?P<v>{F})\[(?P<i>{F})\] can't be moved out of (?P<v2>{F})[.;]"),
    ("16.6", rf"(?P<T>{F}) has its own Drop, so its parts can't be moved out[.;]"),
    # 23. Copy or move (3 wordings)
    ("23.1", rf"(?P<T>{F}) isn't Copy, so assigning or passing (?P<x>{F}) moves it[.;]"),
    ("23.2", rf"(?P<T>{F}) is Copy, so assigning or passing (?P<x>{F}) copies it[.;]"),
    ("23.3", rf"(?P<x>{F}) is a mutable reference, so passing it on moves or reborrows it[.;]"),
    # 1. What it is (4 wordings)
    ("1.4", rf"(?P<x>{F}) holds an? (?P<T>{F}) that borrows (?P<s>{F})[.;]"),
    ("1.1", rf"(?P<x>{F}) owns an? (?P<T>{F})[.;]"),
    ("1.2", rf"(?P<x>{F}) holds an? (?P<T>{F})[.;]"),
    ("1.3", rf"(?P<r>{F}) is an? (?P<mut>immutable|mutable) reference to (?P<place>{F})[.;]"),
    # 2. No value (2 wordings)
    ("2.2", rf"(?P<x>{F}) may have no value yet[.;]"),
    ("2.1", rf"(?P<x>{F}) has no value yet[.;]"),
    # 4. Moved in part (2 wordings - before 3!)
    ("4.2", rf"(?P<sp>{F}) may have moved on (?P<lns>{LINES_PAT}), so you can't use (?P<s>{F}) as a whole[.;]"),
    ("4.1", rf"(?P<sp>{F}) moved on (?P<lns>{LINES_PAT}), so you can't use (?P<s>{F}) as a whole[.;]"),
    # 3. Moved (4 wordings)
    ("3.4", rf"(?P<s>{F}) may have moved on (?P<lns>{LINES_PAT}), so you can't use (?P<s2>{F}) until it gets a new value[.;]"),
    ("3.3", rf"(?P<s>{F}) moved on (?P<lns>{LINES_PAT}), so you can't use (?P<s2>{F}) until it gets a new value[.;]"),
    ("3.2", rf"(?P<s>{F}) may have moved on (?P<lns>{LINES_PAT}), so you can't use (?P<s2>{F})[.;]"),
    ("3.1", rf"(?P<s>{F}) moved on (?P<lns>{LINES_PAT}), so you can't use (?P<s2>{F})[.;]"),
    # 6. Other path (1 wording)
    ("6.1", r"The code beside this belongs to another path[.;]"),
    # 7. Gets a value (6 wordings)
    ("7.4", rf"The caller may get an? (?P<T>{F})[.;]"),
    ("7.3", rf"The caller gets an? (?P<T>{F})[.;]"),
    ("7.5", rf"The result of (?P<f>{F}) is a temporary (?P<T>{F})[.;]"),
    ("7.6", rf"The caller passes an? (?P<T>{F}) as (?P<x>{F})[.;]"),
    ("7.2", rf"(?P<x>{F}) may get an? (?P<T>{F})[.;]"),
    ("7.1", rf"(?P<x>{F}) gets an? (?P<T>{F})[.;]"),
    # 8. Moves (4 wordings)
    ("8.2", rf"(?P<x>{F}) may move to (?P<y>{F})[.;]"),
    ("8.1", rf"(?P<x>{F}) moves to (?P<y>{F})[.;]"),
    ("8.4", rf"(?P<x>{F}) may move into (?P<f>{F})[.;]"),
    ("8.3", rf"(?P<x>{F}) moves into (?P<f>{F})[.;]"),
    # 9. Copied (4 wordings)
    ("9.2", rf"(?P<x>{F}) may be copied to (?P<y>{F})[.;]"),
    ("9.1", rf"(?P<x>{F}) is copied to (?P<y>{F})[.;]"),
    ("9.4", rf"(?P<x>{F}) may be copied into (?P<f>{F})[.;]"),
    ("9.3", rf"(?P<x>{F}) is copied into (?P<f>{F})[.;]"),
    # 10. Reads (2 wordings)
    ("10.2", rf"This line may read (?P<x>{F})[.;]"),
    ("10.1", rf"This line reads (?P<x>{F})[.;]"),
    # 11. Changes (4 wordings)
    ("11.4", rf"This line may change (?P<x>{F}) through (?P<r>{F})[.;]"),
    ("11.3", rf"This line changes (?P<x>{F}) through (?P<r>{F})[.;]"),
    ("11.2", rf"This line may change (?P<x>{F})[.;]"),
    ("11.1", rf"This line changes (?P<x>{F})[.;]"),
    # 12. Borrow made (8 wordings)
    ("12.4", rf"(?P<f>{F}) may borrow (?P<s>{F}) (?P<mut>immutably|mutably) until it returns[.;]"),
    ("12.3", rf"(?P<f>{F}) borrows (?P<s>{F}) (?P<mut>immutably|mutably) until it returns[.;]"),
    ("12.2", rf"(?P<r>{F}) may borrow (?P<s>{F}) (?P<mut>immutably|mutably)[.;]"),
    ("12.1", rf"(?P<r>{F}) borrows (?P<s>{F}) (?P<mut>immutably|mutably)[.;]"),
    ("12.8", rf"(?P<f>{F}) may reborrow (?P<place>{F}) (?P<mut>immutably|mutably) until it returns[.;]"),
    ("12.7", rf"(?P<f>{F}) reborrows (?P<place>{F}) (?P<mut>immutably|mutably) until it returns[.;]"),
    ("12.6", rf"(?P<r>{F}) may reborrow (?P<place>{F}) (?P<mut>immutably|mutably)[.;]"),
    ("12.5", rf"(?P<r>{F}) reborrows (?P<place>{F}) (?P<mut>immutably|mutably)[.;]"),
    # 13. Borrow ends (4 wordings)
    ("13.1", rf"(?P<r>{F}) isn't used after this, so the (?P<mut>immutable|mutable) borrow of (?P<s>{F}) ends here[.;]"),
    ("13.2", rf"(?P<r>{F}) isn't used on this branch, so the (?P<mut>immutable|mutable) borrow of (?P<s>{F}) ends here[.;]"),
    ("13.4", rf"The (?P<mut>immutable|mutable) borrow of (?P<s>{F}) may end here[.;]"),
    ("13.3", rf"The (?P<mut>immutable|mutable) borrow of (?P<s>{F}) ends here[.;]"),
    # 14. Scope ends (2 wordings)
    ("14.2", rf"(?P<x>{F}) may go out of scope here[.;]"),
    ("14.1", rf"(?P<x>{F}) goes out of scope[.;]"),
    # 15. Dropped (7 wordings — 15.4 BEFORE 15.1!)
    ("15.4", rf"Its value moved on (?P<lns>{LINES_PAT}), so nothing is dropped here[.;]"),
    ("15.1", rf"Its (?P<T>{F}) is dropped here[.;]"),
    ("15.2", rf"If it does, its (?P<T>{F}) is dropped[.;]"),
    ("15.3", r"If it still has its value, that is dropped here[.;]"),
    ("15.5", rf"The old value of (?P<x>{F}) is dropped here[.;]"),
    ("15.6", rf"If it does, the old value of (?P<x>{F}) is dropped[.;]"),
    ("15.7", rf"If (?P<x>{F}) still has its old value, that is dropped here[.;]"),
    # 18. Guard (1 wording)
    ("18.1", rf"Until the guard is done, (?P<x>{F}) can't be changed[.;]"),
    # 20. Tied by a signature (1 wording)
    ("20.1", rf"The signature of (?P<f>{F}) ties (?P<r>{F}) to (?P<ab>{F}), so (?P<both>{F}) stay borrowed while (?P<r2>{F}) is used[.;]"),
    # 21. Kept by a drop (1 wording)
    ("21.1", rf"(?P<s>{F}) stays borrowed until (?P<g>{F}) is dropped on (?P<ln>L\d+)[.;]"),
    # 22. Kept by a lifetime (1 wording)
    ("22.1", rf"The type of (?P<x>{F}) asks for a borrow that lasts for all of (?P<lt>{F})[.;]"),
]

COMPILED_WORDINGS = [
    (wid, re.compile(r"^" + pat + r"(?:\s+|$)", re.IGNORECASE))
    for wid, pat in WORDING_SPECS
]


@dataclass
class Sentence:
    wid: str
    prefix: Optional[str]
    fields: Dict[str, str]
    text: str
    sep: str  # '.' or ';'

    @property
    def is_may(self) -> bool:
        return self.wid in {
            "2.2", "3.2", "3.4", "4.2", "5.3", "5.4", "5.7", "5.8",
            "7.2", "7.4", "8.2", "8.4", "9.2", "9.4", "10.2", "11.2",
            "11.4", "12.2", "12.4", "12.6", "12.8", "13.4", "14.2",
        }

    def line_nums(self) -> List[int]:
        out = []
        for k in ("ln", "lns"):
            if k in self.fields and self.fields[k]:
                out.extend(int(m) for m in LINE_NUM_RE.findall(self.fields[k]))
        return out


def parse_tooltip(text: str, kind: str) -> Tuple[List[Sentence], str]:
    s = norm_text(text)
    if not s:
        return [], ""
    if kind == "closure_frame":
        return [], ""
    if kind == "header":
        if not any(w in s for w in (" is ", " isn't ", " can't ", " has ", " owns ", " holds ", " moves ")):
            return [Sentence("hdr_bare", None, {"x": s}, s, "")], ""

    parsed: List[Sentence] = []
    active_prefix: Optional[str] = None
    while s:
        m = PREFIX_RE.match(s)
        if m:
            active_prefix = m.group(1).strip()
            s = s[m.end():]
        matched = False
        for wid, cre in COMPILED_WORDINGS:
            mm = cre.match(s)
            if mm:
                raw = mm.group(0).strip()
                sep = ";" if raw.endswith(";") else "."
                parsed.append(Sentence(
                    wid=wid,
                    prefix=active_prefix,
                    fields=mm.groupdict(),
                    text=raw,
                    sep=sep,
                ))
                s = s[mm.end():].lstrip()
                if sep == ".":
                    active_prefix = None
                matched = True
                break
        if not matched:
            return parsed, s
    return parsed, ""


# ---------------------------------------------------------------------------
# 2. SVG Page Parser (purely reader-visible marks, coordinates, styles, text)
# ---------------------------------------------------------------------------

@dataclass
class Mark:
    kind: str
    rv_id: str
    var: str
    label: str
    to: str
    to_label: str
    body: str
    line: Optional[int]
    line_end: Optional[int]
    state: str
    event: str
    drop_attr: Optional[str]
    drop_shape: str  # "none", "filled", "hollow"
    stroke_style: str  # "solid", "hollow", "lent", "dashed_uninit", "dashed_other", ""
    pointer_none: bool
    ref_class: str  # for bracket: "staticref", "mutref", ""
    x: Optional[float]
    y: Optional[float]
    x_end: Optional[float]
    y_end: Optional[float]
    header_text: str
    tooltip: str
    sentences: List[Sentence]
    unparsed: str


@dataclass
class Page:
    program: str
    n_rows: int
    max_line: int
    marks: List[Mark]
    headers_by_var: Dict[str, Mark] = field(default_factory=dict)
    source_lines: Optional[List[str]] = None


NUM_PAIR_RE = re.compile(r"(-?\d+(?:\.\d+)?)[,\s]+(-?\d+(?:\.\d+)?)")


def extract_endpoints(el: ET.Element) -> Tuple[Optional[float], Optional[float], Optional[float], Optional[float]]:
    tag = el.tag.split("}")[-1]
    if tag == "circle":
        cx = float(el.attrib["cx"]) if "cx" in el.attrib else None
        cy = float(el.attrib["cy"]) if "cy" in el.attrib else None
        return cx, cy, cx, cy
    if tag in ("text", "use", "rect"):
        x = float(el.attrib["x"]) if "x" in el.attrib else None
        y = float(el.attrib["y"]) if "y" in el.attrib else None
        return x, y, x, y
    for ch in el:
        ctag = ch.tag.split("}")[-1]
        if ctag == "circle" and "cx" in ch.attrib:
            cx, cy = float(ch.attrib["cx"]), float(ch.attrib["cy"])
            return cx, cy, cx, cy
    best_pts = None
    fallback_pts = None
    for ch in el:
        ctag = ch.tag.split("}")[-1]
        if ctag == "polyline" and "points" in ch.attrib:
            pts = [(float(a), float(b)) for a, b in NUM_PAIR_RE.findall(ch.attrib["points"])]
            if pts:
                if "transparent" in ch.attrib.get("style", ""):
                    best_pts = pts
                    break
                if fallback_pts is None:
                    fallback_pts = pts
        elif ctag == "path" and "d" in ch.attrib:
            pts = [(float(a), float(b)) for a, b in NUM_PAIR_RE.findall(ch.attrib["d"])]
            if pts and fallback_pts is None:
                fallback_pts = pts
    pts = best_pts or fallback_pts
    if pts:
        return pts[0][0], pts[0][1], pts[-1][0], pts[-1][1]
    return None, None, None, None


def extract_stroke_style(el: ET.Element) -> str:
    for ch in el:
        ctag = ch.tag.split("}")[-1]
        if ctag in ("polyline", "path"):
            st = ch.attrib.get("style", "")
            if "transparent" in st:
                continue
            cls = ch.attrib.get("class", "")
            if "stroke-dasharray: 9 5" in st or "stroke-dasharray:9 5" in st:
                return "dashed_other"
            if "stroke-dasharray: 4 4" in st or "stroke-dasharray:4 4" in st:
                return "dashed_uninit"
            if "lent" in cls:
                return "lent"
            if "hollow" in cls:
                return "hollow"
            if "solid" in cls:
                return "solid"
    return ""


def extract_drop_shape(el: ET.Element) -> str:
    for ch in el:
        ctag = ch.tag.split("}")[-1]
        if ctag == "polygon":
            st = ch.attrib.get("style", "")
            if "fill: none" in st or "fill:none" in st:
                return "hollow"
            if "rv-drop-notch" in st:
                return "filled"
    return "none"


def parse_page(program: str, svg_text: str) -> Page:
    root = ET.fromstring(svg_text)
    ht_str = root.attrib.get("height", "65px").replace("px", "")
    try:
        ht = int(float(ht_str))
    except ValueError:
        ht = 65
    n_rows = max(0, (ht - 65) // 30)

    bracket_ref_class: Dict[int, str] = {}
    for parent in root.iter():
        if parent.tag.split("}")[-1] == "g" and parent.attrib.get("id") == "ref_line":
            last_cls = ""
            for ch in parent:
                ctag = ch.tag.split("}")[-1]
                if ctag == "path":
                    c = ch.attrib.get("class", "")
                    if c in ("staticref", "mutref"):
                        last_cls = c
                elif ch.attrib.get("data-rv-kind") == "bracket":
                    bracket_ref_class[id(ch)] = last_cls
                    last_cls = ""

    marks: List[Mark] = []
    max_line = 0
    for el in root.iter():
        kind = el.attrib.get("data-rv-kind")
        if not kind:
            continue
        rv_id = el.attrib.get("data-rv-id", "")
        var = el.attrib.get("data-rv-var", "")
        label = el.attrib.get("data-rv-label", "")
        to = el.attrib.get("data-rv-to", "")
        to_label = el.attrib.get("data-rv-to-label", "")
        body = el.attrib.get("data-rv-body", "")
        line = int(el.attrib["data-rv-line"]) if "data-rv-line" in el.attrib else None
        line_end = int(el.attrib["data-rv-line-end"]) if "data-rv-line-end" in el.attrib else None
        if line is not None and line > max_line:
            max_line = line
        if line_end is not None and line_end > max_line:
            max_line = line_end
        state = el.attrib.get("data-rv-state", "")
        event = el.attrib.get("data-rv-event", "")
        drop_attr = el.attrib.get("data-rv-drop")
        pointer_none = el.attrib.get("pointer-events") == "none"
        tt_raw = el.attrib.get("data-tooltip-text", "")
        tt = norm_text(tt_raw)
        sents, unp = parse_tooltip(tt_raw, kind)
        x, y, x_end, y_end = extract_endpoints(el)
        stroke_style = extract_stroke_style(el) if kind in ("line", "branch_line") else ""
        drop_shape = extract_drop_shape(el) if kind == "dot" else "none"
        header_text = (el.text or "").strip() if kind == "header" else ""
        if not label:
            if header_text:
                label = header_text
            else:
                label = var.split("@")[0] if "@" in var else var
        if not to_label and to:
            to_label = to.split("@")[0] if "@" in to else to
        marks.append(Mark(
            kind=kind, rv_id=rv_id, var=var, label=label, to=to, to_label=to_label,
            body=body, line=line, line_end=line_end, state=state, event=event,
            drop_attr=drop_attr, drop_shape=drop_shape, stroke_style=stroke_style,
            pointer_none=pointer_none, ref_class=bracket_ref_class.get(id(el), ""),
            x=x, y=y, x_end=x_end, y_end=y_end, header_text=header_text,
            tooltip=tt, sentences=sents, unparsed=unp,
        ))

    page = Page(program=program, n_rows=n_rows, max_line=max_line, marks=marks)
    for m in marks:
        if m.kind == "header":
            page.headers_by_var[m.var] = m
    return page


# ---------------------------------------------------------------------------
# Helpers for place/name matching and timeline graph
# ---------------------------------------------------------------------------

def finding(program: str, line: Optional[int], mark: str, sentence: str, rule: str, why: str) -> dict:
    return {
        "program": program,
        "line": line,
        "mark": mark,
        "sentence": sentence,
        "rule": rule,
        "why": why,
    }


def snap_x(x: Optional[float], grid: float = 5.0) -> Optional[int]:
    if x is None:
        return None
    return int(round(x / grid))


def base_name(place: str) -> str:
    p = place.strip()
    while p.lower().startswith("what ") and p.lower().endswith(" points to"):
        p = p[5:-10].strip()
    if p.lower().startswith("the value inside "):
        p = p[17:].strip()
    if p.lower().startswith("an element of "):
        p = p[14:].strip()
    if p.lower().startswith("the temporary "):
        return p.lower()
    return p.split(".")[0].split("[")[0].strip()


def split_list_names(s: str) -> List[str]:
    """Split 'a, b and c' or 'a or b' without splitting inside <...>, (...), [...]."""
    out: List[str] = []
    buf: List[str] = []
    depth = 0
    i = 0
    n = len(s)
    while i < n:
        ch = s[i]
        if ch in "<([":
            depth += 1
            buf.append(ch)
            i += 1
        elif ch in ">)]":
            depth = max(0, depth - 1)
            buf.append(ch)
            i += 1
        elif depth == 0 and ch == ",":
            tok = "".join(buf).strip()
            if tok:
                out.append(tok)
            buf = []
            i += 1
        elif depth == 0 and s[i:i+5] == " and ":
            tok = "".join(buf).strip()
            if tok:
                out.append(tok)
            buf = []
            i += 5
        elif depth == 0 and s[i:i+4] == " or ":
            tok = "".join(buf).strip()
            if tok:
                out.append(tok)
            buf = []
            i += 4
        else:
            buf.append(ch)
            i += 1
    tok = "".join(buf).strip()
    if tok:
        out.append(tok)
    return out


def same_var_or_field(place_str: str, var_label: str) -> bool:
    ps = place_str.strip()
    vl = var_label.strip()
    if ps == vl or ps.startswith(vl + ".") or ps.startswith(vl + "["):
        return True
    if base_name(ps) == base_name(vl):
        return True
    return False


def parent_var_prefixes(var: str) -> List[str]:
    """For 'p@b1.a.b', return ['p@b1.a', 'p@b1']."""
    res = []
    cur = var
    while "." in cur:
        cur = cur.rsplit(".", 1)[0]
        res.append(cur)
    return res


# ---------------------------------------------------------------------------
# AREA 1: The page as a story
# ---------------------------------------------------------------------------

def check_story(page: Page) -> List[dict]:
    out: List[dict] = []
    prog = page.program

    by_var: Dict[str, List[Mark]] = defaultdict(list)
    by_body_label: Dict[Tuple[str, str], List[Mark]] = defaultdict(list)
    gets_on_var_line: Dict[Tuple[str, int], bool] = defaultdict(bool)
    for m in page.marks:
        if m.kind in ("line", "branch_line", "dot", "arrow", "call", "fn", "bracket"):
            by_var[m.var].append(m)
            if m.label:
                by_body_label[(m.body, m.label)].append(m)
            if m.kind in ("dot", "arrow") and m.line is not None:
                if any(s.wid in ("7.1", "7.2", "7.6") for s in m.sentences):
                    gets_on_var_line[(m.var, m.line)] = True
                    if m.to:
                        gets_on_var_line[(m.to, m.line)] = True

    move_lines_var: Dict[str, set] = defaultdict(set)
    move_lines_body_base: Dict[Tuple[str, str], set] = defaultdict(set)
    borrow_made_body_base: Dict[Tuple[str, str], List[Tuple[int, str, bool]]] = defaultdict(list)
    borrow_end_lines_body: Dict[Tuple[str, int], List[Tuple[str, str, str]]] = defaultdict(list)
    borrow_end_var_lines: Dict[Tuple[str, int], bool] = defaultdict(bool)
    scope_end_var_lines: Dict[Tuple[str, int], bool] = defaultdict(bool)
    drop_lines_body_label: Dict[Tuple[str, str], set] = defaultdict(set)
    any_drop_on_body_line: Dict[Tuple[str, int], bool] = defaultdict(bool)
    any_event_on_body_line: Dict[Tuple[str, int], List[Mark]] = defaultdict(list)
    # Detect loops in source text as well as 'On each pass'/'After the last pass'
    src_has_loop = bool(
        page.source_lines
        and any(re.search(r"\b(?:loop|while|for)\b", strip_comments_and_strings(l)) for l in page.source_lines)
    )
    loop_header_lines: set = set()
    if page.source_lines and not any("rustviz: hide" in l or "rustviz:hide" in l for l in page.source_lines):
        for idx_l, raw_l in enumerate(page.source_lines, 1):
            c_l = strip_comments_and_strings(raw_l).strip()
            if re.match(r"^(?:'[a-z_][a-z0-9_]*\s*:\s*)?(?:loop|while|for)\b", c_l):
                loop_header_lines.add(idx_l)

    body_has_loop: Dict[str, bool] = defaultdict(bool)
    for m in page.marks:
        if m.kind in ("dot", "arrow", "call", "fn"):
            if m.line is not None:
                any_event_on_body_line[(m.body, m.line)].append(m)
            for s in m.sentences:
                if s.prefix in ("On each pass,", "After the last pass,"):
                    body_has_loop[m.body] = True
                if s.wid in ("8.1", "8.2", "8.3", "8.4"):
                    if m.line is not None:
                        move_lines_var[m.var].add(m.line)
                        move_lines_body_base[(m.body, base_name(m.label))].add(m.line)
                        if "x" in s.fields:
                            move_lines_body_base[(m.body, base_name(s.fields["x"]))].add(m.line)
                elif s.wid in ("12.1", "12.2", "12.3", "12.4", "12.5", "12.6", "12.7", "12.8"):
                    if m.line is not None:
                        mut = s.fields.get("mut", "")
                        until_ret = s.wid in ("12.3", "12.4", "12.7", "12.8")
                        target = s.fields.get("s") or s.fields.get("place") or m.label
                        borrow_made_body_base[(m.body, base_name(m.label))].append((m.line, mut, until_ret))
                        borrow_made_body_base[(m.body, base_name(target))].append((m.line, mut, until_ret))
                elif s.wid == "17.1":
                    if m.line is not None:
                        borrow_made_body_base[(m.body, base_name(m.label))].append((m.line, "mutably", True))
                elif s.wid in ("13.1", "13.2", "13.3", "13.4"):
                    if m.line is not None:
                        mut = s.fields.get("mut", "")
                        subj = s.fields.get("s", "")
                        holder = s.fields.get("r", "")
                        borrow_end_lines_body[(m.body, m.line)].append((mut, subj, holder))
                        borrow_end_var_lines[(m.var, m.line)] = True
                elif s.wid in ("14.1", "14.2"):
                    if m.line is not None:
                        scope_end_var_lines[(m.var, m.line)] = True
                elif s.wid in ("15.1", "15.2", "15.3", "15.5", "15.6", "15.7"):
                    if m.line is not None:
                        drop_lines_body_label[(m.body, base_name(m.label))].add(m.line)
                        any_drop_on_body_line[(m.body, m.line)] = True
        elif m.kind in ("line", "branch_line", "bracket"):
            for s in m.sentences:
                if s.wid in ("1.3", "1.4"):
                    if m.line is not None:
                        mut = "mutably" if s.fields.get("mut") == "mutable" else "immutably"
                        target = s.fields.get("place") or s.fields.get("s") or ""
                        for part in split_list_names(target):
                            borrow_made_body_base[(m.body, base_name(part))].append((m.line, mut, False))
                elif s.wid in ("5.1", "5.2", "5.3", "5.4", "5.5", "5.6", "5.7", "5.8"):
                    if m.line is not None:
                        mut = "mutably" if s.wid in ("5.1", "5.3", "5.5", "5.7") else "immutably"
                        borrow_made_body_base[(m.body, base_name(m.label))].append((m.line, mut, False))

    # --- Check 1A: "moved on L{n}" cites a line with an actual move event ---
    for m in page.marks:
        if m.kind not in ("line", "branch_line", "dot"):
            continue
        for s in m.sentences:
            if s.wid in ("3.1", "3.2", "3.3", "3.4", "4.1", "4.2", "15.4"):
                for ln in s.line_nums():
                    if ln > page.max_line and ln > page.n_rows:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "story_move_line_out_of_panel",
                            f"Sentence says moved on L{ln}, but the panel only reaches L{max(page.max_line, page.n_rows)}."
                        ))
                        continue
                    ml_var = move_lines_var.get(m.var, set())
                    ml_base = move_lines_body_base.get((m.body, base_name(m.label)), set())
                    in_loop = body_has_loop[m.body] or src_has_loop
                    if m.line is not None and ln > m.line and not (in_loop and (ln in ml_var or ln in ml_base)):
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "story_move_line_mismatch",
                            f"At L{m.line}, sentence says '{m.label}' moved on L{ln}, which is after L{m.line} (and not a loop back-edge move)."
                        ))
                        continue
                    if ln not in ml_var and ln not in ml_base:
                        sp = s.fields.get("sp", "")
                        extra_ok = False
                        if sp:
                            for part in split_list_names(sp):
                                if ln in move_lines_body_base.get((m.body, base_name(part)), set()):
                                    extra_ok = True
                                    break
                        if not extra_ok:
                            for evm in any_event_on_body_line.get((m.body, ln), []):
                                for es in evm.sentences:
                                    if es.wid in ("8.1", "8.2", "8.3", "8.4"):
                                        if same_var_or_field(es.fields.get("x", ""), m.label):
                                            extra_ok = True
                                            break
                                if extra_ok:
                                    break
                        if not extra_ok:
                            out.append(finding(
                                prog, m.line, m.rv_id, m.tooltip,
                                "story_move_line_mismatch",
                                f"Sentence says moved on L{ln}, but no move event for '{m.label}' appears on L{ln}."
                            ))

    # --- Check 1B: "Until L{n}" is not past, is in panel, and something ends the borrow on L{n} ---
    for m in page.marks:
        if m.kind not in ("line", "branch_line"):
            continue
        for s in m.sentences:
            if s.wid in ("5.1", "5.2", "5.3", "5.4"):
                lns = s.line_nums()
                if not lns:
                    continue
                until_ln = lns[0]
                if until_ln > page.max_line and until_ln > page.n_rows:
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "story_until_past_or_oob",
                        f"Sentence says 'Until L{until_ln}', which is outside the panel (max L{max(page.max_line, page.n_rows)})."
                    ))
                    continue
                if m.line is not None and until_ln <= m.line and not body_has_loop[m.body]:
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "story_until_past_or_oob",
                        f"Beside L{m.line}-L{m.line_end}, sentence says 'Until L{until_ln}', which is already past."
                    ))
                    continue
                holders = split_list_names(s.fields.get("r", ""))
                ended = borrow_end_var_lines.get((m.var, until_ln), False)
                if not ended:
                    for emut, esubj, eholder in borrow_end_lines_body.get((m.body, until_ln), []):
                        if any(same_var_or_field(part, m.label) for part in split_list_names(esubj)):
                            ended = True
                            break
                        if eholder and any(same_var_or_field(eholder, h) for h in holders):
                            ended = True
                            break
                if not ended:
                    for h in holders:
                        if until_ln in drop_lines_body_label.get((m.body, base_name(h)), set()):
                            ended = True
                            break
                if not ended and scope_end_var_lines.get((m.var, until_ln), False) and any_drop_on_body_line.get((m.body, until_ln), False):
                    ended = True
                if not ended:
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "story_until_no_end",
                        f"Sentence says 'Until L{until_ln}' (borrowed by {s.fields.get('r')}), but no borrow-end or holder-drop event appears on L{until_ln}."
                    ))

    # --- Check 1C: Borrow end without a matching borrow ---
    for m in page.marks:
        if m.kind not in ("dot", "arrow"):
            continue
        for s in m.sentences:
            if s.wid in ("13.1", "13.2", "13.3", "13.4"):
                mut_word = s.fields.get("mut", "")
                want_adv = "mutably" if mut_word == "mutable" else "immutably"
                subj_list = split_list_names(s.fields.get("s", ""))
                for subj in subj_list:
                    sb = base_name(subj)
                    if sb.startswith("the temporary") or sb == "the loop":
                        continue
                    borrows = borrow_made_body_base.get((m.body, sb), [])
                    has_matching = any(bm == want_adv for _, bm, _ in borrows)
                    if not has_matching:
                        holder = s.fields.get("r", "")
                        holder_is_param = False
                        if holder:
                            for hm in by_body_label.get((m.body, base_name(holder)), []):
                                if any(hs.wid == "7.6" for hs in hm.sentences):
                                    holder_is_param = True
                                    break
                        subj_is_param = False
                        for sm in by_body_label.get((m.body, sb), []):
                            if any(ss.wid == "7.6" for ss in sm.sentences):
                                subj_is_param = True
                                break
                        if not holder_is_param and not subj_is_param:
                            why_detail = (
                                f"only the opposite mutability borrow exists on '{subj}'"
                                if borrows
                                else f"no borrow of '{subj}' was ever made on this page"
                            )
                            out.append(finding(
                                prog, m.line, m.rv_id, m.tooltip,
                                "story_end_without_borrow",
                                f"Sentence says the {mut_word} borrow of '{subj}' ends on L{m.line}, but {why_detail}."
                            ))

    # --- Build per-variable visual timeline graph for 1D-1I ---
    for var, vmarks in by_var.items():
        segs = [m for m in vmarks if m.kind in ("line", "branch_line")]
        dots = [m for m in vmarks if m.kind == "dot"]
        if not segs and not dots:
            continue

        in_segs: Dict[Tuple[int, int], List[Mark]] = defaultdict(list)
        out_segs: Dict[Tuple[int, int], List[Mark]] = defaultdict(list)
        node_dots: Dict[Tuple[int, int], List[Mark]] = defaultdict(list)

        for seg in segs:
            if seg.line is None or seg.line_end is None:
                continue
            sx = snap_x(seg.x)
            ex = snap_x(seg.x_end)
            if sx is None or ex is None:
                continue
            out_segs[(sx, seg.line)].append(seg)
            in_segs[(ex, seg.line_end)].append(seg)

        for d in dots:
            if d.line is None:
                continue
            dx = snap_x(d.x)
            if dx is not None:
                node_dots[(dx, d.line)].append(d)

        def get_dots_at(lx: int, ln: int) -> List[Mark]:
            res = []
            for dx in (lx - 1, lx, lx + 1):
                res.extend(node_dots.get((dx, ln), []))
            return res

        def parent_refilled_at(ln: int) -> bool:
            return any(gets_on_var_line.get((pv, ln), False) for pv in parent_var_prefixes(var))

        # --- Check 1D: After certain whole-variable move dot (no refill), outgoing segment must say moved ---
        for d in dots:
            if d.line is None or d.x is None:
                continue
            dx = snap_x(d.x)
            if dx is None:
                continue
            whole_moves = [
                s for s in d.sentences
                if s.wid in ("8.1", "8.3")
                and s.prefix is None
                and s.fields.get("x", "").strip() == d.label
            ]
            if not whole_moves:
                continue
            has_refill_or_end = any(
                s.wid in ("7.1", "7.2", "7.6", "14.1", "14.2")
                for s in d.sentences
            ) or parent_refilled_at(d.line)
            if has_refill_or_end:
                continue
            for ox in (dx - 1, dx, dx + 1):
                for seg in out_segs.get((ox, d.line), []):
                    if seg.pointer_none or not seg.sentences:
                        continue
                    if any(s.wid == "6.1" for s in seg.sentences):
                        continue
                    if any(s.wid in ("1.1", "1.2", "1.3", "1.4") for s in seg.sentences):
                        out.append(finding(
                            prog, seg.line, seg.rv_id, seg.tooltip,
                            "story_after_move_still_alive",
                            f"On L{d.line}, '{d.label}' moved ({whole_moves[0].text}), yet the segment right below (L{seg.line}-L{seg.line_end}) says '{seg.tooltip}'."
                        ))
                    elif any(s.wid in ("3.1", "3.2", "3.3", "3.4") for s in seg.sentences):
                        moved_s = [s for s in seg.sentences if s.wid in ("3.1", "3.2", "3.3", "3.4")][0]
                        if d.line not in moved_s.line_nums():
                            out.append(finding(
                                prog, seg.line, seg.rv_id, seg.tooltip,
                                "story_move_line_mismatch",
                                f"On L{d.line}, '{d.label}' moved ({whole_moves[0].text}), yet the segment right below says '{seg.tooltip}' (doesn't cite L{d.line})."
                            ))

        # --- Check 1E & 1F: Reappearance without 'gets' & Certainty flip on unbranched lane ---
        all_nodes = set(in_segs.keys()) & set(out_segs.keys())
        for (lx, ln) in sorted(all_nodes, key=lambda t: (t[1], t[0])):
            ins = [s for s in in_segs[(lx, ln)] if not s.pointer_none and s.sentences and not any(x.wid == "6.1" for x in s.sentences)]
            outs = [s for s in out_segs[(lx, ln)] if not s.pointer_none and s.sentences and not any(x.wid == "6.1" for x in s.sentences)]
            if len(in_segs[(lx, ln)]) != 1 or len(ins) != 1 or not outs:
                continue
            in_seg = ins[0]
            in_wids = {s.wid for s in in_seg.sentences}
            ndots = get_dots_at(lx, ln)
            dot_wids = {s.wid for d in ndots for s in d.sentences}

            in_certainly_gone = bool(in_wids & {"2.1", "3.1", "3.3"})
            if in_certainly_gone and not (dot_wids & {"7.1", "7.2", "7.6"}) and not parent_refilled_at(ln):
                for out_seg in outs:
                    out_wids = {s.wid for s in out_seg.sentences}
                    if out_wids & {"1.1", "1.2", "1.3", "1.4", "5.1", "5.2", "5.5", "5.6"}:
                        out.append(finding(
                            prog, ln, out_seg.rv_id, out_seg.tooltip,
                            "story_reappear_without_gets",
                            f"Above L{ln}, '{in_seg.label}' had no value ('{in_seg.tooltip}'), no 'gets' happens at L{ln}, yet below L{ln} it says '{out_seg.tooltip}'."
                        ))

            if len(out_segs[(lx, ln)]) == 1 and len(outs) == 1 and not ndots and ln not in loop_header_lines:
                out_seg = outs[0]
                out_wids = {s.wid for s in out_seg.sentences}
                if ("3.1" in in_wids and "3.2" in out_wids) or ("3.2" in in_wids and "3.1" in out_wids):
                    out.append(finding(
                        prog, ln, out_seg.rv_id, out_seg.tooltip,
                        "story_certainty_flip",
                        f"With no visible branch merge or event at L{ln}, state flips certainty from '{in_seg.tooltip}' to '{out_seg.tooltip}'."
                    ))
                if ("2.1" in in_wids and "2.2" in out_wids) or ("2.2" in in_wids and "2.1" in out_wids):
                    out.append(finding(
                        prog, ln, out_seg.rv_id, out_seg.tooltip,
                        "story_certainty_flip",
                        f"With no visible branch merge or event at L{ln}, state flips certainty from '{in_seg.tooltip}' to '{out_seg.tooltip}'."
                    ))
                if (bool(in_wids & {"5.1", "5.2", "5.5", "5.6"}) and bool(out_wids & {"5.3", "5.4", "5.7", "5.8"})) or (
                    bool(in_wids & {"5.3", "5.4", "5.7", "5.8"}) and bool(out_wids & {"5.1", "5.2", "5.5", "5.6"})
                ):
                    out.append(finding(
                        prog, ln, out_seg.rv_id, out_seg.tooltip,
                        "story_certainty_flip",
                        f"With no visible branch merge or event at L{ln}, borrow certainty flips from '{in_seg.tooltip}' to '{out_seg.tooltip}'."
                    ))

        # --- Check 1G: Scope-end drop certainty contradicts incoming segment state ---
        for (lx, ln), ndots in node_dots.items():
            ins = in_segs.get((lx, ln), [])
            if len(ins) != 1:
                continue
            in_seg = ins[0]
            if in_seg.pointer_none or not in_seg.sentences or any(s.wid == "6.1" for s in in_seg.sentences):
                continue
            in_wids = {s.wid for s in in_seg.sentences}
            for d in ndots:
                if any(s.wid in ("7.1", "7.2", "7.6", "8.1", "8.2", "8.3", "8.4") for s in d.sentences):
                    continue
                if any(s.prefix is not None for s in d.sentences):
                    continue
                dwids = {s.wid for s in d.sentences}
                if "14.1" not in dwids:
                    continue
                if (in_wids & {"3.1", "3.3", "2.1"}) and (dwids & {"15.1", "15.3"}):
                    out.append(finding(
                        prog, ln, d.rv_id, d.tooltip,
                        "story_drop_contradicts_state",
                        f"Incoming segment (L{in_seg.line}-L{in_seg.line_end}) says '{in_seg.tooltip}', yet scope-end at L{ln} says '{d.tooltip}'."
                    ))
                if (in_wids & {"3.2", "3.4", "2.2"}) and (dwids & {"15.1", "15.4"}):
                    out.append(finding(
                        prog, ln, d.rv_id, d.tooltip,
                        "story_drop_contradicts_state",
                        f"Incoming segment (L{in_seg.line}-L{in_seg.line_end}) says '{in_seg.tooltip}' (uncertain), yet scope-end at L{ln} is certain: '{d.tooltip}'."
                    ))
                if ("1.1" in in_wids) and (dwids & {"15.3", "15.4"}):
                    out.append(finding(
                        prog, ln, d.rv_id, d.tooltip,
                        "story_drop_contradicts_state",
                        f"Incoming segment (L{in_seg.line}-L{in_seg.line_end}) says '{in_seg.tooltip}' (certainly owned), yet scope-end at L{ln} says '{d.tooltip}'."
                    ))

        # --- Check 1H: Timeline continues after plain certain "goes out of scope" ---
        for (lx, ln), ndots in node_dots.items():
            for d in ndots:
                plain_eos = [s for s in d.sentences if s.wid == "14.1" and s.prefix is None]
                # Also flag if BOTH "When ? returns early, x goes out of scope" AND "When ? succeeds, x goes out of scope"!
                both_try_eos = (
                    any(s.wid == "14.1" and s.prefix == "When ? returns early," for s in d.sentences)
                    and any(s.wid == "14.1" and s.prefix == "When ? succeeds," for s in d.sentences)
                )
                if not plain_eos and not both_try_eos:
                    continue
                for ox in (lx - 1, lx, lx + 1):
                    for oseg in out_segs.get((ox, ln), []):
                        if oseg.pointer_none:
                            continue
                        if any(s.wid == "6.1" for s in oseg.sentences):
                            continue
                        out.append(finding(
                            prog, oseg.line, oseg.rv_id, oseg.tooltip,
                            "story_after_scope_end",
                            f"'{d.label}' goes out of scope on all paths at L{ln} ('{d.tooltip}'), yet its timeline continues on L{oseg.line}-L{oseg.line_end} ('{oseg.tooltip}')."
                        ))

        # --- Check 1I: Certain lasting borrow not reflected on outgoing segment ---
        for d in dots:
            if d.line is None or d.x is None:
                continue
            dx = snap_x(d.x)
            if dx is None:
                continue
            lasting_borrows = [
                s for s in d.sentences
                if s.wid == "12.1"
                and s.prefix is None
                and s.fields.get("s", "").strip() == d.label
            ]
            if not lasting_borrows:
                continue
            if any(s.wid in ("13.1", "13.2", "13.3", "13.4", "14.1", "14.2") for s in d.sentences):
                continue
            for ox in (dx - 1, dx, dx + 1):
                for seg in out_segs.get((ox, d.line), []):
                    if seg.pointer_none or not seg.sentences:
                        continue
                    if any(s.wid == "6.1" for s in seg.sentences):
                        continue
                    if any(s.wid in ("1.1", "1.2") for s in seg.sentences) and not any(
                        s.wid.startswith("5.") or s.wid in ("18.1", "21.1") for s in seg.sentences
                    ):
                        out.append(finding(
                            prog, seg.line, seg.rv_id, seg.tooltip,
                            "story_borrow_not_reflected",
                            f"On L{d.line}, '{lasting_borrows[0].text}' (lasting borrow), yet the segment right below (L{seg.line}-L{seg.line_end}) says '{seg.tooltip}'."
                        ))

    return out


# ---------------------------------------------------------------------------
# AREA 2: Marks that belong together agree
# ---------------------------------------------------------------------------

def check_agreement(page: Page) -> List[dict]:
    out: List[dict] = []
    prog = page.program

    dots_by_vl: Dict[Tuple[str, int], List[Mark]] = defaultdict(list)
    arrows_by_vtl: Dict[Tuple[str, str, int], List[Mark]] = defaultdict(list)
    arrows_by_line: Dict[int, List[Mark]] = defaultdict(list)
    for m in page.marks:
        if m.kind == "dot" and m.line is not None:
            dots_by_vl[(m.var, m.line)].append(m)
        elif m.kind == "arrow" and m.line is not None:
            arrows_by_vtl[(m.var, m.to, m.line)].append(m)
            arrows_by_line[m.line].append(m)

    # --- Check 2A: call (#functionDot) agrees with its underlying dot ---
    for m in page.marks:
        if m.kind != "call" or m.line is None:
            continue
        dots = dots_by_vl.get((m.var, m.line), [])
        matching_dots = [
            d for d in dots
            if d.x is None or m.x is None or abs(d.x - m.x) <= 6.0
        ]
        if not matching_dots:
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_call_missing_dot",
                f"An 'f' call sign sits on '{m.label}' at L{m.line} ('{m.tooltip}'), but there is no dot underneath it."
            ))
            continue
        dot_sents = [s for d in matching_dots for s in d.sentences]
        dot_texts = " ".join(d.tooltip for d in matching_dots)
        for cs in m.sentences:
            same = any(
                ds.wid == cs.wid and ds.fields == cs.fields
                for ds in dot_sents
            ) or (cs.text.rstrip(".;") in dot_texts)
            if not same:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "agree_call_dot_mismatch",
                    f"The 'f' sign says '{m.tooltip}', which disagrees with the dot underneath it ('{dot_texts}')."
                ))

    # --- Check 2B: fn ('f' at arrow end) agrees with its arrow ---
    for m in page.marks:
        if m.kind != "fn" or m.line is None:
            continue
        arrs = arrows_by_vtl.get((m.var, m.to, m.line), [])
        if not arrs:
            arrs = [
                a for a in arrows_by_line.get(m.line, [])
                if (a.var == m.var and a.to == m.to) or (a.tooltip == m.tooltip)
            ]
        if not arrs:
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_fn_missing_arrow",
                f"An 'f' sign at L{m.line} says '{m.tooltip}', but no matching arrow connects to it."
            ))
        else:
            if not any(a.tooltip == m.tooltip or m.tooltip in a.tooltip for a in arrs):
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "agree_fn_arrow_mismatch",
                    f"The 'f' sign says '{m.tooltip}', while its arrow says '{arrs[0].tooltip}'."
                ))

    # --- Check 2C: arrow agrees with the dot at its source ---
    for a in page.marks:
        if a.kind != "arrow" or a.line is None:
            continue
        if a.var in page.headers_by_var:
            sdots = dots_by_vl.get((a.var, a.line), [])
            if sdots:
                s_sents = [s for d in sdots for s in d.sentences]
                for as_ in a.sentences:
                    has_same = any(ds.wid == as_.wid and ds.fields == as_.fields for ds in s_sents)
                    if has_same:
                        continue
                    if as_.wid in ("8.1", "8.2", "8.3", "8.4"):
                        if any(ds.wid in ("9.1", "9.2", "9.3", "9.4") and ds.fields.get("x") == as_.fields.get("x") for ds in s_sents):
                            out.append(finding(
                                prog, a.line, a.rv_id, a.tooltip,
                                "agree_arrow_dot_mismatch",
                                f"Arrow says '{a.tooltip}' (move), but source dot on '{a.label}' says '{sdots[0].tooltip}' (copy)."
                            ))
                    if as_.wid in ("12.1", "12.2", "12.5", "12.6"):
                        amut = as_.fields.get("mut")
                        if any(ds.wid == as_.wid and ds.fields.get("r") == as_.fields.get("r") and ds.fields.get("mut") != amut for ds in s_sents):
                            out.append(finding(
                                prog, a.line, a.rv_id, a.tooltip,
                                "agree_arrow_dot_mismatch",
                                f"Arrow says '{a.tooltip}', but source dot says '{sdots[0].tooltip}' (mutability mismatch)."
                            ))
                    if as_.wid in ("8.1", "8.2", "8.3", "8.4", "9.1", "9.2", "9.3", "9.4"):
                        opp = {
                            "8.1": "8.2", "8.2": "8.1", "8.3": "8.4", "8.4": "8.3",
                            "9.1": "9.2", "9.2": "9.1", "9.3": "9.4", "9.4": "9.3",
                        }[as_.wid]
                        if any(ds.wid == opp and ds.fields == as_.fields for ds in s_sents):
                            out.append(finding(
                                prog, a.line, a.rv_id, a.tooltip,
                                "agree_arrow_dot_mismatch",
                                f"Arrow says '{a.tooltip}', while source dot on '{a.label}' disagrees on certainty ('{sdots[0].tooltip}')."
                            ))

    # --- Check 2D: Drop triangle (filled vs hollow vs none) agrees with drop sentence ---
    for m in page.marks:
        if m.kind != "dot":
            continue
        drop_sents = [s for s in m.sentences if s.wid.startswith("15.")]
        has_certain_drop = any(s.wid in ("15.1", "15.5") for s in drop_sents)
        has_unprefixed_certain = any(s.wid in ("15.1", "15.5") and s.prefix is None for s in drop_sents)
        has_maybe_drop = any(s.wid in ("15.2", "15.3", "15.6", "15.7") for s in drop_sents)
        has_unprefixed_maybe = any(s.wid in ("15.2", "15.3", "15.6", "15.7") and s.prefix is None for s in drop_sents)
        has_prefixed_drop = any(s.wid in ("15.1", "15.5") and s.prefix in ("When ? returns early,", "When ? succeeds,") for s in drop_sents)

        if m.drop_shape == "filled":
            if not has_certain_drop:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "agree_drop_triangle",
                    f"Dot shows a filled drop triangle (certain drop), but its tooltip does not state a certain drop ('{m.tooltip}')."
                ))
        elif m.drop_shape == "hollow":
            if not has_maybe_drop and not has_prefixed_drop:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "agree_drop_triangle",
                    f"Dot shows a hollow drop triangle (conditional drop), but its tooltip states a certain drop or none ('{m.tooltip}')."
                ))
        elif m.drop_shape == "none":
            if has_unprefixed_certain or has_unprefixed_maybe:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "agree_drop_triangle",
                    f"Tooltip says a value is dropped ('{m.tooltip}'), but the dot has no drop triangle."
                ))

    # --- Check 2E: Line stroke style agrees with its tooltip state ---
    for m in page.marks:
        if m.kind not in ("line", "branch_line") or m.pointer_none or not m.sentences:
            continue
        wids = {s.wid for s in m.sentences}
        if m.stroke_style == "dashed_other" and "6.1" not in wids:
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_line_style",
                f"Segment is drawn as a long-dashed 'other path' line, but its tooltip says '{m.tooltip}' instead of 'belongs to another path'."
            ))
        elif "6.1" in wids and m.stroke_style != "dashed_other":
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_line_style",
                f"Tooltip says 'belongs to another path', but the segment is drawn as '{m.stroke_style}' instead of dashed."
            ))
        elif m.stroke_style == "dashed_uninit" and not (wids & {"2.1", "2.2", "3.1", "3.2", "3.3", "3.4", "4.1", "4.2"}):
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_line_style",
                f"Segment is drawn as short-dashed (uninitialized/moved), but its tooltip says '{m.tooltip}'."
            ))
        elif m.stroke_style == "lent" and not (wids & {"5.1", "5.3", "5.5", "5.7", "18.1"}):
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_line_style",
                f"Segment is drawn as 'lent' (revoked/mutably borrowed), but its tooltip says '{m.tooltip}'."
            ))
        elif (wids & {"5.1", "5.3", "5.5", "5.7"}) and m.stroke_style == "solid":
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "agree_line_style",
                f"Tooltip says mutably borrowed ('{m.tooltip}'), yet segment is drawn as a solid (full-privilege) line."
            ))

    # --- Check 2F: Header properties agree with body sentences ---
    for var, hdr in page.headers_by_var.items():
        hwids = {s.wid for s in hdr.sentences}
        is_copy = "23.2" in hwids
        is_not_copy = "23.1" in hwids
        is_not_mut = "16.1" in hwids
        is_imm_ref = "16.3" in hwids
        is_mut_ref = "23.3" in hwids

        for m in page.marks:
            if m.var != var or m.kind == "header":
                continue
            for s in m.sentences:
                if is_copy:
                    if s.wid in ("8.1", "8.2", "8.3", "8.4") and s.fields.get("x", "").strip() == hdr.label:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_copy_move",
                            f"Header says '{hdr.tooltip}' (Copy), yet body at L{m.line} says '{s.text}' (moves)."
                        ))
                    elif s.wid == "1.1" and s.fields.get("x", "").strip() == hdr.label:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_copy_move",
                            f"Header says '{hdr.tooltip}' (Copy), yet segment says '{s.text}' ('owns' means needs drop, impossible for Copy)."
                        ))
                    elif s.wid in ("15.1", "15.2"):
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_copy_move",
                            f"Header says '{hdr.tooltip}' (Copy), yet dot at L{m.line} says '{s.text}' (dropped)."
                        ))
                if is_not_copy:
                    if s.wid in ("9.1", "9.2", "9.3", "9.4") and s.fields.get("x", "").strip() == hdr.label:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_copy_move",
                            f"Header says '{hdr.tooltip}' (not Copy), yet body at L{m.line} says '{s.text}' (copied)."
                        ))
                if is_not_mut and not is_mut_ref:
                    if s.wid in ("11.1", "11.2") and s.fields.get("x", "").strip() == hdr.label:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_mut",
                            f"Header says '{hdr.label} isn't mut, so you can't change it.', yet L{m.line} says '{s.text}'."
                        ))
                    elif s.wid in ("12.1", "12.2", "12.3", "12.4") and s.fields.get("mut") == "mutably" and s.fields.get("s", "").strip() == hdr.label:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_mut",
                            f"Header says '{hdr.label} isn't mut, so you can't change it.', yet L{m.line} says '{s.text}' (mutable borrow)."
                        ))
                if is_imm_ref:
                    if s.wid in ("11.3", "11.4") and s.fields.get("r", "").strip() == hdr.label:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "agree_header_mut",
                            f"Header says '{hdr.label}' is an immutable reference (read-only), yet L{m.line} says '{s.text}'."
                        ))

    # --- Check 2G: Ref bracket style (staticref vs mutref) agrees with its tooltip ---
    for m in page.marks:
        if m.kind != "bracket" or not m.ref_class or not m.sentences:
            continue
        for s in m.sentences:
            if s.wid == "1.3":
                mut = s.fields.get("mut", "")
                if m.ref_class == "staticref" and mut == "mutable":
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "agree_bracket_ref",
                        f"Reference strand is drawn dashed (immutable 'staticref'), but tooltip says mutable reference ('{m.tooltip}')."
                    ))
                elif m.ref_class == "mutref" and mut == "immutable":
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "agree_bracket_ref",
                        f"Reference strand is drawn solid (mutable 'mutref'), but tooltip says immutable reference ('{m.tooltip}')."
                    ))
            elif s.wid == "1.2":
                t = s.fields.get("T", "").lower()
                if m.ref_class == "staticref" and re.search(r"\bmutable reference\b", t):
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "agree_bracket_ref",
                        f"Reference strand is drawn dashed (immutable 'staticref'), but tooltip says '{m.tooltip}'."
                    ))
                elif m.ref_class == "mutref" and re.search(r"\bimmutable reference\b", t):
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "agree_bracket_ref",
                        f"Reference strand is drawn solid (mutable 'mutref'), but tooltip says '{m.tooltip}'."
                    ))

    # --- Check 2H: Mark's sentence subject matches its column ---
    def _matches_col(subj: str, col_label: str) -> bool:
        sl = subj.strip().lower()
        cl = col_label.strip().lower()
        if not sl or not cl:
            return True
        if sl == cl or sl.startswith(cl + ".") or sl.startswith(cl + "[") or cl.startswith(sl + "."):
            return True
        # Strip outer 'what ... points to'
        inner = sl
        while inner.startswith("what ") and inner.endswith(" points to"):
            inner = inner[5:-10].strip()
        if inner == cl or inner.startswith(cl + ".") or inner.startswith(cl + "[") or cl.startswith(inner + "."):
            return True
        if cl in sl:
            return True
        if inner.startswith(("the value inside ", "the field ", "field ", "an element of ", "a slice of ")):
            return True
        return False

    for m in page.marks:
        if m.kind not in ("header", "line", "branch_line", "bracket", "dot") or not m.label:
            continue
        col = m.label
        for s in m.sentences:
            # Dots on a reference holder may validly state remaining borrow of the lender after 13.x
            if m.kind == "dot" and s.wid.startswith("5."):
                continue
            subj = None
            if s.wid in (
                "1.1", "1.2", "1.4", "2.1", "2.2", "7.1", "7.2", "10.1", "10.2",
                "11.1", "11.2", "14.1", "14.2", "16.1", "16.2", "22.1", "23.1", "23.2", "23.3",
            ):
                subj = s.fields.get("x")
            elif s.wid in ("1.3", "16.3", "16.4"):
                subj = s.fields.get("r")
            elif s.wid in ("3.1", "3.2", "3.3", "3.4", "4.1", "4.2", "5.1", "5.2", "5.3", "5.4", "5.5", "5.6", "5.7", "5.8"):
                subj = s.fields.get("s")
            elif s.wid in ("8.1", "8.2", "8.3", "8.4", "9.1", "9.2", "9.3", "9.4"):
                subj = s.fields.get("x")
            if subj and not _matches_col(subj, col):
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "agree_column_subject",
                    f"Mark on column '{col}' states a fact about unrelated variable '{subj}' ('{s.text}')."
                ))

    return out


# ---------------------------------------------------------------------------
# AREA 3: One hover is one thought
# ---------------------------------------------------------------------------

def check_hover(page: Page) -> List[dict]:
    out: List[dict] = []
    prog = page.program

    # Pre-index header labels and drop lines per body for 21.1 check
    body_headers: Dict[str, set] = defaultdict(set)
    drop_lines: Dict[Tuple[str, str], set] = defaultdict(set)
    for m in page.marks:
        if m.kind == "header":
            body_headers[m.body].add(m.label)
        elif m.kind == "dot" and m.line is not None:
            if any(s.wid in ("15.1", "15.2", "15.3", "15.5", "15.6", "15.7") for s in m.sentences):
                drop_lines[(m.body, m.label)].add(m.line)

    for m in page.marks:
        if m.kind == "closure_frame":
            continue

        # 3A: Unparsed text outside wordings.md
        if m.unparsed:
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "hover_unparsed_wording",
                f"Tooltip contains text that does not match any of the 77 wordings: '{m.unparsed}'."
            ))

        # 3B: Timeline segment has multiple states or words in front (design.md §10.1 & §10.2)
        if m.kind in ("line", "branch_line") and not m.pointer_none:
            if len(m.sentences) > 1:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_line_multi_state",
                    f"Timeline segment carries {len(m.sentences)} state sentences instead of one ('{m.tooltip}')."
                ))
            if any(s.prefix is not None for s in m.sentences):
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_line_multi_state",
                    f"Timeline segment has a condition/loop prefix ('{m.tooltip}'), which belongs only on events."
                ))

        # 3C: Exact duplicate sentence in one hover
        seen_sents = set()
        dup_reported = False
        for s in m.sentences:
            key = (s.wid, s.prefix, tuple(sorted((k, v.lower()) for k, v in s.fields.items())))
            if key in seen_sents and not dup_reported:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_duplicate_sentence",
                    f"Hover repeats the exact same sentence ('{s.text}')."
                ))
                dup_reported = True
            seen_sents.add(key)

        # 3D: Contradictory drop/scope/header sentences under the same prefix
        by_pref: Dict[Optional[str], List[Sentence]] = defaultdict(list)
        for s in m.sentences:
            by_pref[s.prefix].append(s)
        for pref, psents in by_pref.items():
            pwids = {s.wid for s in psents}
            if ("15.1" in pwids and "15.3" in pwids) or ("15.1" in pwids and "15.4" in pwids) or ("15.3" in pwids and "15.4" in pwids):
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_contradict_drop",
                    f"Under the same condition ({pref or 'unconditional'}), hover states contradictory drop outcomes ('{m.tooltip}')."
                ))
            if "14.1" in pwids and "14.2" in pwids:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_contradict_drop",
                    f"Under the same condition ({pref or 'unconditional'}), hover says both 'goes out of scope' and 'may go out of scope here'."
                ))
            if "15.5" in pwids and "15.7" in pwids:
                # Only contradict if same place x
                xs_cert = {s.fields.get("x", "").lower() for s in psents if s.wid == "15.5"}
                xs_maybe = {s.fields.get("x", "").lower() for s in psents if s.wid == "15.7"}
                if xs_cert & xs_maybe:
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "hover_contradict_drop",
                        f"Hover says the old value of '{next(iter(xs_cert & xs_maybe))}' is both certainly and conditionally dropped."
                    ))
            if "23.1" in pwids and "23.2" in pwids:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_contradict_drop",
                    f"Header says the variable is both Copy and not Copy ('{m.tooltip}')."
                ))
            if "16.3" in pwids and "23.3" in pwids:
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_contradict_drop",
                    f"Header says the variable is both an immutable reference and a mutable reference ('{m.tooltip}')."
                ))

        # 3E: Dangling "If it does, ..." without preceding "may go out of scope here" / "may get"
        all_wids = {s.wid for s in m.sentences}
        if "15.2" in all_wids and "14.2" not in all_wids:
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "hover_dangling_if_it_does",
                f"Hover says 'If it does, its T is dropped.' without a preceding 'may go out of scope here', leaving 'it does' dangling ('{m.tooltip}')."
            ))
        if "15.6" in all_wids and "7.2" not in all_wids:
            out.append(finding(
                prog, m.line, m.rv_id, m.tooltip,
                "hover_dangling_if_it_does",
                f"Hover says 'If it does, the old value is dropped.' without a preceding 'may get' ('{m.tooltip}')."
            ))

        # 3F: Self-transfer / self-borrow / internal subject mismatch / 21.1 drop line check
        for s in m.sentences:
            if s.wid in ("8.1", "8.2", "9.1", "9.2") and s.fields.get("x", "").strip() == s.fields.get("y", "").strip():
                v_self = s.fields.get("x", "").strip()
                # Exclude literal direct self-assignments like `x = x;` where the source itself wrote that
                direct_self_assign = False
                if page.source_lines and m.line is not None and 1 <= m.line <= len(page.source_lines):
                    code_l = strip_comments_and_strings(page.source_lines[m.line - 1]).strip()
                    if re.match(rf"^{re.escape(v_self)}\s*=\s*{re.escape(v_self)}\s*;\s*$", code_l):
                        direct_self_assign = True
                if not direct_self_assign:
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "hover_self_transfer",
                        f"Hover says a variable transfers to itself ('{s.text}') even though the source does not write '{v_self} = {v_self};'."
                    ))
            if s.wid in ("12.1", "12.2") and s.fields.get("r", "").strip() == s.fields.get("s", "").strip():
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_self_transfer",
                    f"Hover says a variable borrows itself ('{s.text}')."
                ))
            if s.wid in ("3.1", "3.2", "3.3", "3.4", "5.1", "5.2", "5.3", "5.4", "5.5", "5.6", "5.7", "5.8"):
                if s.fields.get("s", "").strip().lower() != s.fields.get("s2", "").strip().lower():
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "hover_subject_mismatch",
                        f"Sentence names '{s.fields.get('s')}' first but '{s.fields.get('s2')}' second ('{s.text}')."
                    ))
            if s.wid == "17.1" and s.fields.get("v", "").strip().lower() != s.fields.get("v2", "").strip().lower():
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_subject_mismatch",
                    f"Prepared-borrow sentence names '{s.fields.get('v')}' first but '{s.fields.get('v2')}' second ('{s.text}')."
                ))
            if s.wid == "19.1" and s.fields.get("n", "").strip().lower() != s.fields.get("n2", "").strip().lower():
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "hover_subject_mismatch",
                    f"Raw-pointer sentence names '{s.fields.get('n')}' first but '{s.fields.get('n2')}' second ('{s.text}')."
                ))
            if s.wid == "21.1":
                g = s.fields.get("g", "").strip()
                lns = s.line_nums()
                if lns:
                    ln = lns[0]
                    if ln > page.max_line and ln > page.n_rows:
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "hover_kept_by_drop_wrong_line",
                            f"Sentence says '{g}' is dropped on L{ln}, which is outside the panel."
                        ))
                    elif g in body_headers[m.body] and ln not in drop_lines.get((m.body, g), set()):
                        actual = sorted(drop_lines.get((m.body, g), set()))
                        out.append(finding(
                            prog, m.line, m.rv_id, m.tooltip,
                            "hover_kept_by_drop_wrong_line",
                            f"Sentence says '{g}' is dropped on L{ln}, but '{g}' is not dropped on L{ln} (actual drop lines: {actual})."
                        ))

    return out


# ---------------------------------------------------------------------------
# AREA 4: The source is in view
# ---------------------------------------------------------------------------

ALLOWED_DEST_PHRASES = {
    "the caller", "the loop", "the closure", "the new tuple", "the new array",
    "the new struct", "the new value", "the new enum", "a new value",
}

COMPILER_TRAIT_METHODS = {
    "deref", "deref_mut", "index", "index_mut", "branch", "from_residual",
    "into_iter", "call", "call_mut", "call_once", "into_future", "poll",
    "drop_in_place", "add", "sub", "mul", "div", "rem", "neg",
    "add_assign", "sub_assign", "mul_assign", "div_assign", "rem_assign",
    "bitand", "bitor", "bitxor", "shl", "shr",
    "eq", "ne", "lt", "le", "gt", "ge", "cmp", "partial_cmp",
}

DROP_CALL_RE = re.compile(r"\b(?:std::mem::|core::mem::|mem::)?drop\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)")
RETURN_VAR_RE = re.compile(r"\breturn\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
SINGLE_ASSIGN_RE = re.compile(r"^\s*([a-z_][A-Za-z0-9_]*)\s*=\s*([^={]+);\s*$")
DIVERGING_RHS_RE = re.compile(r"\b(?:return|break|continue|exit)\b|\b(?:panic|todo|unimplemented|unreachable)!")


def strip_sub(name: str) -> str:
    return re.sub(r"[₀₁₂₃₄₅₆₇₈₉]+$", "", name)


def strip_comments_and_strings(line: str) -> str:
    out = []
    i = 0
    n = len(line)
    in_str = False
    while i < n:
        if in_str:
            if line[i] == "\\" and i + 1 < n:
                i += 2
                continue
            if line[i] == '"':
                in_str = False
                out.append('""')
            i += 1
        else:
            if line[i:i + 2] == "//":
                break
            if line[i] == '"':
                in_str = True
                i += 1
            else:
                out.append(line[i])
                i += 1
    return "".join(out)


def check_source(page: Page) -> List[dict]:
    if not page.source_lines:
        return []
    out: List[dict] = []
    prog = page.program
    src_lines = page.source_lines
    full_src = "\n".join(src_lines)
    has_hide = any("rustviz: hide" in l or "rustviz:hide" in l for l in src_lines)

    # All identifiers written in the source (Unicode + raw r# identifiers)
    src_idents = set(re.findall(r"(?:r#)?\w+", full_src))

    body_vars: Dict[str, set] = defaultdict(set)
    body_lines: Dict[str, List[int]] = defaultdict(list)
    events_at: Dict[Tuple[int, str], List[Mark]] = defaultdict(list)
    # Track which (line, base_var) have a non-gray timeline segment covering that line
    live_at: Dict[Tuple[int, str], bool] = defaultdict(bool)

    for m in page.marks:
        if m.kind == "header":
            lbl = m.label.strip()
            if not lbl.startswith("the temporary "):
                base = strip_sub(lbl.split(".")[0])
                body_vars[m.body].add(base)
                # 4A: Phantom column (variable name nobody wrote in the source)
                if base and base not in src_idents:
                    out.append(finding(
                        prog, m.line, m.rv_id, m.tooltip,
                        "source_phantom_column",
                        f"Column header '{lbl}' names a variable '{base}' that never appears in the source code."
                    ))
        if m.line is not None:
            body_lines[m.body].append(m.line)
            if m.line_end is not None:
                body_lines[m.body].append(m.line_end)
        if m.kind in ("dot", "arrow", "call", "fn") and m.line is not None:
            events_at[(m.line, strip_sub(m.label.split(".")[0]))].append(m)
            if m.to_label:
                events_at[(m.line, strip_sub(m.to_label.split(".")[0]))].append(m)
        if m.kind in ("line", "branch_line") and m.line is not None and m.line_end is not None:
            if not any(s.wid == "6.1" for s in m.sentences):
                bv = strip_sub(m.label.split(".")[0])
                for ln in range(m.line, m.line_end + 1):
                    live_at[(ln, bv)] = True

    # 4B: Compiler-internal / unwritten function names in tooltips
    # Avoid duplicate reports across dot + call/arrow on the same (var, line, fn)
    reported_fn: set = set()
    for m in page.marks:
        if m.kind not in ("dot", "arrow", "call", "fn") or m.line is None:
            continue
        for s in m.sentences:
            fn = None
            is_explicit_fn = s.wid in ("8.3", "8.4", "9.3", "9.4", "12.3", "12.4", "12.7", "12.8", "17.1")
            if is_explicit_fn:
                fn = s.fields.get("f", "").strip()
            elif s.wid in ("12.1", "12.2", "12.5", "12.6"):
                cand = s.fields.get("r", "").strip()
                if re.match(r"^[a-z_][a-z0-9_]*$", cand) and cand not in body_vars[m.body]:
                    fn = cand
            if not fn:
                continue
            low = fn.lower()
            if (
                low in ALLOWED_DEST_PHRASES
                or low.startswith("the new ")
                or low.startswith("the closure ")
                or low.startswith("the temporary ")
            ):
                continue
            bare = fn.rstrip("!").split("::")[-1]
            if not re.match(r"^[A-Za-z_][A-Za-z0-9_]*$", bare):
                continue
            # Case 1: Function name never appears anywhere in the source file!
            unwritten = bare not in src_idents
            # Case 2: Known compiler-desugared trait method that isn't written near this line (when no hide offset)
            if not unwritten and not has_hide and bare in COMPILER_TRAIT_METHODS and bare not in body_vars[m.body]:
                lo = max(1, m.line - 2)
                hi = min(len(src_lines), m.line + 2)
                window = "\n".join(strip_comments_and_strings(src_lines[i - 1]) for i in range(lo, hi + 1))
                if not re.search(r"\b" + re.escape(bare) + r"\b", window):
                    unwritten = True
            if unwritten:
                dedup_key = (m.body, m.var, m.line, bare)
                if dedup_key in reported_fn:
                    continue
                reported_fn.add(dedup_key)
                src_snippet = src_lines[m.line - 1].strip() if (not has_hide and 1 <= m.line <= len(src_lines)) else ""
                out.append(finding(
                    prog, m.line, m.rv_id, m.tooltip,
                    "source_compiler_method_name",
                    f"Tooltip names compiler/trait function '{fn}' ('{s.text}') which the reader never wrote"
                    + (f" on L{m.line} ('{src_snippet}')." if src_snippet else ".")
                ))

    # Line-aligned source checks (skip when rustviz: hide shifts visual row numbers)
    if has_hide:
        return out

    body_ranges = {b: (min(lns), max(lns)) for b, lns in body_lines.items() if lns}

    def var_in_body_at_line(v: str, ln: int) -> bool:
        return any(lo <= ln <= hi and v in body_vars[b] for b, (lo, hi) in body_ranges.items())

    for idx, raw_line in enumerate(src_lines, 1):
        if "rustviz: skip" in raw_line or "rustviz:skip" in raw_line:
            continue
        code = strip_comments_and_strings(raw_line)
        if not code.strip():
            continue

        # 4C: Explicit drop(x) on a live column variable without any mark on x
        for dm in DROP_CALL_RE.finditer(code):
            v = dm.group(1)
            if var_in_body_at_line(v, idx) and live_at.get((idx, v), False) and not events_at.get((idx, v)):
                out.append(finding(
                    prog, idx, f"src:{v}@L{idx}", raw_line.strip(),
                    "source_drop_unmarked",
                    f"Source calls 'drop({v})' on L{idx}, but there is no event mark for '{v}' on L{idx}."
                ))

        # 4D: Explicit return x; on a live column variable without any mark on x
        for rm in RETURN_VAR_RE.finditer(code):
            v = rm.group(1)
            if v in ("true", "false", "None", "Ok", "Err", "Some"):
                continue
            if var_in_body_at_line(v, idx) and live_at.get((idx, v), False) and not events_at.get((idx, v)):
                out.append(finding(
                    prog, idx, f"src:{v}@L{idx}", raw_line.strip(),
                    "source_return_unmarked",
                    f"Source says 'return {v};' on L{idx}, but there is no event mark for '{v}' on L{idx}."
                ))

        # 4E: Single-line assignment x = expr; (non-diverging) on live column variable without gets/changes/borrows
        am = SINGLE_ASSIGN_RE.match(code)
        if am:
            v, rhs = am.group(1), am.group(2)
            if v != "_" and not DIVERGING_RHS_RE.search(rhs) and var_in_body_at_line(v, idx) and live_at.get((idx, v), False):
                evs = events_at.get((idx, v), [])
                if not any(
                    any(s.wid in ("7.1", "7.2", "11.1", "11.2", "11.3", "11.4", "12.1", "12.2", "12.5", "12.6", "19.1") for s in e.sentences)
                    for e in evs
                ):
                    out.append(finding(
                        prog, idx, f"src:{v}@L{idx}", raw_line.strip(),
                        "source_assign_no_gets",
                        f"Source assigns to '{v}' on L{idx} ('{raw_line.strip()}'), but there is no 'gets'/'changes'/'borrows' mark for '{v}' on L{idx}."
                    ))

    return out


# ---------------------------------------------------------------------------
# AREA 5: What would the reader now predict? (rustc verification)
# ---------------------------------------------------------------------------

BORROWCK_CODES = {
    "E0381", "E0382", "E0384", "E0499", "E0500", "E0501", "E0502", "E0503",
    "E0505", "E0506", "E0507", "E0508", "E0509", "E0510", "E0515", "E0524",
    "E0594", "E0596", "E0597", "E0713", "E0716",
}


def looks_like_stmt_gap(src_lines: List[str], ln: int) -> bool:
    if ln <= 2 or ln > len(src_lines):
        return False
    cur = strip_comments_and_strings(src_lines[ln - 1]).strip()
    prev = strip_comments_and_strings(src_lines[ln - 2]).strip()
    if not cur or not prev:
        return False
    if not (prev.endswith(";") or prev.endswith("{") or prev.endswith("}")):
        return False
    if cur.startswith((
        "else", "}", ")", "]", ".", "#", "fn ", "pub ", "struct ", "enum ",
        "impl ", "trait ", "type ", "const ", "static ", "mod ", "use ",
    )):
        return False
    if "=>" in cur and not cur.startswith(("let ", "if ", "while ", "for ")):
        return False
    if not src_lines[ln - 1].startswith((" ", "\t")):
        return False
    return True


def extract_rustc_candidates(arg: Tuple[str, Optional[str]]) -> List[tuple]:
    path, src_path = arg
    if not src_path or not os.path.isfile(src_path):
        return []
    prog = os.path.basename(path)
    prog = prog[:-8] if prog.endswith(".json.gz") else (prog[:-5] if prog.endswith(".json") else prog)
    with open(src_path, "r", encoding="utf-8") as fp:
        src_lines = fp.read().splitlines()
    if any("rustviz: hide" in l or "rustviz:hide" in l for l in src_lines):
        return []
    full_src = "\n".join(src_lines)
    if "extern crate" in full_src or "#![no_std]" in full_src:
        return []

    if path.endswith(".gz"):
        with gzip.open(path, "rt", encoding="utf-8") as fp:
            svg = json.load(fp).get("timeline_panel", "")
    else:
        with open(path, "r", encoding="utf-8") as fp:
            svg = json.load(fp).get("timeline_panel", "")
    if not svg:
        return []
    pg = parse_page(prog, svg)

    label_counts = Counter((m.body, strip_sub(m.label)) for m in pg.marks if m.kind == "header")
    segs_by_var_end: Dict[Tuple[str, int], List[Mark]] = defaultdict(list)
    active_at: Dict[Tuple[str, int], int] = defaultdict(int)
    for m in pg.marks:
        if m.kind in ("line", "branch_line") and not m.pointer_none and m.line is not None and m.line_end is not None:
            if not m.sentences or any(s.wid == "6.1" for s in m.sentences):
                continue
            segs_by_var_end[(m.var, m.line_end)].append(m)
            for l in range(m.line, m.line_end):
                active_at[(m.var, l)] += 1

    cands = []
    for (var, ln), segs in segs_by_var_end.items():
        if len(segs) != 1:
            continue
        seg = segs[0]
        if seg.kind != "line" or active_at[(var, ln - 1)] != 1:
            continue
        lbl = seg.label
        if not re.match(r"^[a-z_][a-zA-Z0-9_]*$", lbl) or lbl in ("self", "_"):
            continue
        if label_counts[(seg.body, lbl)] != 1:
            continue
        if not looks_like_stmt_gap(src_lines, ln):
            continue
        hdr = pg.headers_by_var.get(var)
        if not hdr or len(seg.sentences) != 1:
            continue
        hwids = {s.wid for s in hdr.sentences}
        is_not_copy = "23.1" in hwids
        is_not_mut = "16.1" in hwids
        is_ref_hdr = ("16.3" in hwids) or ("23.3" in hwids)
        wid = seg.sentences[0].wid

        if wid in ("1.1", "1.2"):
            bucket = "alive"
            preds = [("read", True)]
            # For reference variables, RustViz omits 16.1 ("isn't mut"), which we track separately
            preds.append(("change", not is_not_mut))
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", True))
        elif wid in ("2.1", "2.2"):
            bucket = "uninit"
            preds = [("read", False), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        elif wid in ("3.1", "3.2", "3.3", "3.4", "4.1", "4.2"):
            bucket = "moved"
            preds = [("read", False), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        elif wid in ("5.1", "5.3", "5.5", "5.7"):
            bucket = "lent_mut"
            preds = [("read", False), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        elif wid in ("5.2", "5.4", "5.6", "5.8"):
            bucket = "lent_imm"
            preds = [("read", True), ("change", False)]
            if is_not_copy and not is_ref_hdr:
                preds.append(("move", False))
        else:
            continue

        for op, expect_allow in preds:
            cands.append((
                bucket, prog, src_path, ln, var, lbl, seg.rv_id, seg.tooltip,
                hdr.tooltip, is_ref_hdr, op, expect_allow
            ))
    return cands


def run_rustc_probe(code_str: str, edition: str, td: str, tag: str) -> Tuple[int, List[Tuple[str, str, List[int], bool]]]:
    rs_path = os.path.join(td, f"{tag}.rs")
    rm_path = os.path.join(td, f"{tag}.rmeta")
    with open(rs_path, "w", encoding="utf-8") as fp:
        fp.write(code_str)
    try:
        res = subprocess.run(
            [
                "rustc", f"--edition={edition}", "--emit=metadata", "--crate-type=lib",
                "--error-format=json", "-A", "warnings", "-o", rm_path, rs_path,
            ],
            capture_output=True, text=True, timeout=15,
        )
    except subprocess.TimeoutExpired:
        return -1, []
    errs = []
    for line in res.stderr.splitlines():
        try:
            j = json.loads(line)
        except Exception:
            continue
        if j.get("level") == "error":
            code = (j.get("code") or {}).get("code", "")
            msg = j.get("message", "")
            if not code and "aborting due to" in msg:
                continue
            spans = j.get("spans", [])
            prim_lines = [sp.get("line_start") for sp in spans if sp.get("is_primary")]
            all_lines = [sp.get("line_start") for sp in spans if sp.get("line_start") is not None]
            loop_reentry = any(
                "previous iteration of loop" in (sp.get("label") or "")
                for sp in spans
            )
            errs.append((code, msg, prim_lines, all_lines, loop_reentry))
    return res.returncode, errs


def evaluate_rustc_group(item: Tuple[str, str, List[tuple]]) -> Tuple[int, int, List[dict]]:
    prog, src_path, probes = item
    with open(src_path, "r", encoding="utf-8") as fp:
        src_lines = fp.read().splitlines()
    edition = "2024" if prog.startswith("edition2024__") else "2021"
    findings: List[dict] = []
    tested = 0
    skipped = 0
    with tempfile.TemporaryDirectory() as td:
        base_ok: Dict[int, bool] = {}
        for idx, (ln, var, lbl, rv_id, seg_tt, hdr_tt, is_ref_hdr, op, expect_allow) in enumerate(probes):
            if ln not in base_ok:
                mod = src_lines[:ln - 1] + ["let _ = ();"] + src_lines[ln - 1:]
                rc0, _ = run_rustc_probe("\n".join(mod), edition, td, f"b_{ln}")
                if rc0 != 0 and edition == "2021":
                    rc0_24, _ = run_rustc_probe("\n".join(mod), "2024", td, f"b24_{ln}")
                    if rc0_24 == 0:
                        edition = "2024"
                        rc0 = 0
                base_ok[ln] = (rc0 == 0)
            if not base_ok[ln]:
                skipped += 1
                continue

            if op == "read":
                stmt = f"let _ = core::hint::black_box(&{lbl});"
            elif op == "change":
                stmt = f"let _ = core::hint::black_box(&mut {lbl});"
            else:
                stmt = f"core::mem::drop({lbl});"

            mod = src_lines[:ln - 1] + [stmt] + src_lines[ln - 1:]
            rc1, errs = run_rustc_probe("\n".join(mod), edition, td, f"p_{idx}")
            if rc1 < 0:
                skipped += 1
                continue
            probe_errs = [(c, m, lr) for c, m, pl, al, lr in errs if ln in pl]
            # Skip move probes where rustc's error is loop re-entry of our own inserted drop(x)
            has_loop_reentry = any(c == "E0382" and lr and ln in al for c, _, pl, al, lr in errs)
            if op == "move" and has_loop_reentry and not any(
                c in BORROWCK_CODES and not (c == "E0382" and lr) for c, _, lr in probe_errs
            ):
                skipped += 1
                continue
            bck_errs = [(c, m) for c, m, _ in probe_errs if c in BORROWCK_CODES]
            other_errs = [(c, m) for c, m, _ in probe_errs if c not in BORROWCK_CODES]
            if other_errs and not bck_errs:
                skipped += 1
                continue

            tested += 1
            actual_allow = (len(bck_errs) == 0)
            if actual_allow != expect_allow:
                if is_ref_hdr and op == "change" and expect_allow and not actual_allow and all(c == "E0596" for c, _ in bck_errs):
                    rule = "predict_rustc_ref_not_mut"
                    why = (
                        f"Header omits '{lbl} isn't mut, so you can't change it.' on reference '{lbl}' ('{hdr_tt}'), "
                        f"so a reader predicts '&mut {lbl}' is allowed before L{ln}, but rustc rejects it ({bck_errs[0][0]}: {bck_errs[0][1]})."
                    )
                else:
                    rule = "predict_rustc_disagree"
                    if expect_allow and not actual_allow:
                        why = (
                            f"From '{seg_tt}' (header: '{hdr_tt}'), a reader predicts '{op}' of '{lbl}' is allowed before L{ln}, "
                            f"but rustc rejects it ({bck_errs[0][0]}: {bck_errs[0][1]})."
                        )
                    else:
                        why = (
                            f"From '{seg_tt}' (header: '{hdr_tt}'), a reader predicts '{op}' of '{lbl}' is forbidden before L{ln}, "
                            f"but rustc accepts it."
                        )
                findings.append(finding(prog, ln, rv_id, seg_tt, rule, why))
    return tested, skipped, findings


def run_rustc_sample(work: List[Tuple[str, Optional[str]]], sample_size: int, seed: int, jobs: int) -> Tuple[int, int, List[dict]]:
    if sample_size <= 0:
        return 0, 0, []
    all_cands: List[tuple] = []
    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(extract_rustc_candidates, work, chunksize=40):
            all_cands.extend(res)
    rng = random.Random(seed)
    by_stratum: Dict[Tuple[str, str], List[tuple]] = defaultdict(list)
    for c in all_cands:
        by_stratum[(c[0], c[10])].append(c)
    for v in by_stratum.values():
        rng.shuffle(v)
    # Round-robin stratified sampling across all (state_bucket, op) pairs
    chosen: List[tuple] = []
    keys = sorted(by_stratum.keys())
    idx_map = {k: 0 for k in keys}
    while len(chosen) < sample_size:
        progressed = False
        for k in keys:
            if len(chosen) >= sample_size:
                break
            i = idx_map[k]
            if i < len(by_stratum[k]):
                chosen.append(by_stratum[k][i])
                idx_map[k] = i + 1
                progressed = True
        if not progressed:
            break
    grouped: Dict[Tuple[str, str], List[tuple]] = defaultdict(list)
    for bucket, prog, src_path, ln, var, lbl, rv_id, seg_tt, hdr_tt, is_ref_hdr, op, expect_allow in chosen:
        grouped[(prog, src_path)].append((ln, var, lbl, rv_id, seg_tt, hdr_tt, is_ref_hdr, op, expect_allow))
    items = [(prog, sp, ps) for (prog, sp), ps in grouped.items()]
    tot_tested = 0
    tot_skipped = 0
    findings: List[dict] = []
    with ProcessPoolExecutor(max_workers=jobs) as ex:
        for tested, skipped, fnds in ex.map(evaluate_rustc_group, items, chunksize=8):
            tot_tested += tested
            tot_skipped += skipped
            findings.extend(fnds)
    return tot_tested, tot_skipped, findings


# ---------------------------------------------------------------------------
# Runner
# ---------------------------------------------------------------------------

def check_page(page: Page) -> List[dict]:
    findings: List[dict] = []
    findings.extend(check_story(page))
    findings.extend(check_agreement(page))
    findings.extend(check_hover(page))
    findings.extend(check_source(page))
    return findings


def load_source_map(pages_dir: str, sources_dir: Optional[str]) -> Dict[str, str]:
    src_map: Dict[str, str] = {}
    # 1. Check sibling sources.json next to translated/
    cand = os.path.join(os.path.dirname(os.path.abspath(pages_dir)), "sources.json")
    if os.path.isfile(cand):
        try:
            with open(cand, "r", encoding="utf-8") as fp:
                d = json.load(fp)
            if isinstance(d, dict):
                for k, v in d.items():
                    if isinstance(v, str) and os.path.isfile(v):
                        src_map[k] = v
        except Exception:
            pass
    # 2. Scan sources_dir if provided (overrides / supplements)
    if sources_dir and os.path.isdir(sources_dir):
        for root_dir, _, fnames in os.walk(sources_dir):
            for fn in fnames:
                if fn.endswith(".rs"):
                    full = os.path.join(root_dir, fn)
                    rel = os.path.relpath(full, sources_dir)
                    key = rel[:-3].replace(os.sep, "__")
                    src_map.setdefault(key, full)
                    src_map.setdefault(fn[:-3], full)
    return src_map


def process_file(arg: Tuple[str, Optional[str]]) -> List[dict]:
    path, src_path = arg
    prog = os.path.basename(path)
    if prog.endswith(".json.gz"):
        prog = prog[:-8]
    elif prog.endswith(".json"):
        prog = prog[:-5]
    if path.endswith(".gz"):
        with gzip.open(path, "rt", encoding="utf-8") as fp:
            data = json.load(fp)
    else:
        with open(path, "r", encoding="utf-8") as fp:
            data = json.load(fp)
    svg = data.get("timeline_panel", "")
    if not svg:
        return []
    page = parse_page(prog, svg)
    if src_path and os.path.isfile(src_path):
        with open(src_path, "r", encoding="utf-8") as fp:
            page.source_lines = fp.read().splitlines()
    return check_page(page)


def main():
    ap = argparse.ArgumentParser(description="Reader-level checks for RustViz pages.")
    ap.add_argument("pages_dir", help="Folder of NAME.json.gz (or .json) pages")
    ap.add_argument("--sources-dir", default=None, help="Optional folder of .rs source files (default: auto-detect sibling sources.json or rustviz-plugin/tests)")
    ap.add_argument("-o", "--output", help="Write JSONL findings to file (default stdout)")
    ap.add_argument("-j", "--jobs", type=int, default=min(16, os.cpu_count() or 4))
    ap.add_argument("--rustc-sample", type=int, default=3000, help="Number of stratified rustc reader-prediction probes (0 to skip)")
    ap.add_argument("--seed", type=int, default=42, help="Random seed for rustc sample")
    ap.add_argument("--summary", action="store_true", help="Print rule count summary to stderr")
    args = ap.parse_args()

    files = sorted(glob.glob(os.path.join(args.pages_dir, "*.json.gz")))
    if not files:
        files = sorted(glob.glob(os.path.join(args.pages_dir, "*.json")))

    sdir = args.sources_dir
    if sdir is None and os.path.isdir("rustviz-plugin/tests"):
        sdir = "rustviz-plugin/tests"
    src_map = load_source_map(args.pages_dir, sdir)

    work = []
    for p in files:
        bn = os.path.basename(p)
        prog = bn[:-8] if bn.endswith(".json.gz") else (bn[:-5] if bn.endswith(".json") else bn)
        work.append((p, src_map.get(prog)))

    t0 = time.time()
    all_findings: List[dict] = []
    with ProcessPoolExecutor(max_workers=args.jobs) as ex:
        for res in ex.map(process_file, work, chunksize=40):
            all_findings.extend(res)

    tested, skipped, rustc_findings = run_rustc_sample(work, args.rustc_sample, args.seed, args.jobs)
    all_findings.extend(rustc_findings)

    out_fp = open(args.output, "w", encoding="utf-8") if args.output else sys.stdout
    try:
        for f in all_findings:
            out_fp.write(json.dumps(f, ensure_ascii=False) + "\n")
    finally:
        if args.output:
            out_fp.close()

    if args.summary:
        counts = Counter(f["rule"] for f in all_findings)
        sys.stderr.write(
            f"Checked {len(files)} pages (+ {tested} rustc probes, {skipped} skipped) "
            f"in {time.time()-t0:.2f}s -> {len(all_findings)} findings\n"
        )
        for rule, cnt in counts.most_common():
            sys.stderr.write(f"  {cnt:6d}  {rule}\n")


if __name__ == "__main__":
    main()
