#!/usr/bin/env python3
"""lanes.py SVG VAR L0 L1: every element of VAR's column (any kind) whose rows touch L0..L1, with kind, rows, leg,
state, events and tooltip text."""
import html, re, sys
svg, var, l0, l1 = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
seen = set(); FULL = bool(__import__("os").environ.get("FULL"))
for m in re.finditer(r'<(?:line|g|circle|path|polyline|rect|text)\b[^>]*>', open(svg).read()):
    a = dict(re.findall(r'([\w-]+)="([^"]*)"', m.group(0)))
    if (a.get('data-rv-label') or a.get('data-rv-var')) != var or 'data-rv-line' not in a: continue
    lo = int(a['data-rv-line']); hi = int(a.get('data-rv-line-end', lo))
    if hi < l0 or lo > l1: continue
    t = re.sub(r'\s+', ' ', re.sub(r'<[^>]+>', ' ', html.unescape(a.get('data-tooltip-text', '')))).strip()
    k = (a.get('data-rv-kind'), lo, hi, a.get('data-rv-leg', ''), a.get('data-rv-state', ''), t)
    if k in seen: continue
    seen.add(k)
    print(f"{k[0]} L{lo}-{hi} leg={k[3]} {k[4]} ev={a.get('data-rv-event','')}: {t if FULL else t[:300]}")
