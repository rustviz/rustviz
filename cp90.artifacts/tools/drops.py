#!/usr/bin/env python3
"""drops.py PAGES_DIR [N] : does each dot's triangle (data-rv-drop) say the same as its text? PAGES_DIR: render.py's output (.json with the page).
filled <-> "is dropped" for certain; hollow (data-rv-drop="maybe") <-> "If it still has its value / anything is left"; none <-> no drop told."""
import collections, html, json, re, sys
from pathlib import Path
n = int(sys.argv[2]) if len(sys.argv) > 2 else 4
SURE = re.compile(r"(?<!nothing )\b(?:is|are) dropped(?! here because)|What is left of it is dropped|The rest of .* is dropped")
MAY = re.compile(r"If (?:it still has its value|anything is left|the old|it still had|this line has|\S+ goes out of scope here|its value needs)[^.]*")
got = collections.defaultdict(list); all_ = 0
def pages(j):
    if isinstance(j, str): yield j
    elif isinstance(j, dict): yield from (s for v in j.values() for s in pages(v))
    elif isinstance(j, list): yield from (s for v in j for s in pages(v))
for f in sorted(Path(sys.argv[1]).glob("*.json")):
    try: j = json.loads(f.read_text())
    except ValueError: continue
    seen = set()
    for s in pages(j):
        for tag in re.findall(r"<[^<>]*data-rv-kind=\"dot\"[^<>]*>", s):
            at = dict(re.findall(r'([\w-]+)="([^"]*)"', tag)); i = at.get("data-rv-id")
            if not i or i in seen: continue
            seen.add(i); all_ += 1
            text = html.unescape(html.unescape(at.get("data-tooltip-text", "")))
            text_ = re.sub(r"[^.;]*(?:is|are) dropped on L\d+[^.;]*[.;]", "", text)      # (a fork tells what comes further down)
            # (On one of the ways only, named: some of those that come to the dot.)
            text_ = re.sub(r"(?:When|In) [^.]*?(?:is|are) dropped[^.]*", "If it still has its value", text_)
            may = MAY.search(text_); rest = MAY.sub("", text_)
            told = "sure" if SURE.search(re.sub(r"moves? into drop and is dropped here|so (?:nothing|it isn.t) (?:is )?dropped here|[Nn]othing is left to drop", "", rest)) else "may" if may else "none"
            sign = {"true": "filled", "maybe": "hollow"}.get(at.get("data-rv-drop"), "none")
            got[sign, told].append((f.stem, i, text))
print(all_, "dots")
for (sign, told), xs in sorted(got.items(), key=lambda z: -len(z[1])):
    ok = (sign, told) in (("filled", "sure"), ("hollow", "may"), ("none", "none"))
    if told == "may" and sign == "filled" and all("needs a drop" in t for _, _, t in xs): ok = True
    print(f"{len(xs):6} sign {sign:6} text {told:4} {'' if ok else '  <-- differ'}")
    if not ok: [print("          ", a, i[:40], "|", t[:170]) for a, i, t in xs[:n]]
