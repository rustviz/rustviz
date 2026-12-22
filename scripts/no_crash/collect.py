#!/usr/bin/env python3
"""Collect outside programs for the no-crash test into one directory.

Reads a checkout of rustc's tests/ui, rustdoc's doctest JSON
(`rustdoc --output-format=doctest`) and Rustlings' solutions. Nothing is
compiled or run here. Writes OUT/programs/GROUP/NAME.rs and OUT/index.tsv:
name, group, edition, origin.

A ui test stays where it is (it may `include_str!` a neighbour): the
index's origin is its path. A doc example is written out the way rustdoc
wraps it.
"""
import argparse, json, re
from pathlib import Path

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument('--ui', type=Path)
ap.add_argument('--doc', type=Path, help='folder of doctest JSON files')
ap.add_argument('--rustlings', type=Path)
ap.add_argument('--out', type=Path, required=True)
a = ap.parse_args()
rows = []

def add_file(group, name, edition, raw):
    p = a.out / 'programs' / group / name
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(raw)
    rows.append((f'{group}/{name}', group, edition, str(p)))

if a.ui:
    root = a.ui.resolve()
    for p in sorted(root.rglob('*.rs')):
        rel = p.relative_to(root)
        if 'auxiliary' in rel.parts:
            continue
        text = p.read_text(errors='replace')
        # compiletest compiles with edition 2015 unless the test says otherwise.
        m = re.search(r'^//@\s*(?:\[[^\]]*\]\s*)?edition:\s*(\d{4})?(?:\.\.=?)?(\d{4})?', text, re.M)
        edition = (m and (m[1] or m[2])) or '2015'
        gated = re.search(r'#!\[\s*(?:cfg_attr\([^\]]*)?feature\s*\(', text)
        rows.append((f'ui/{rel}', 'ui-feature' if gated else 'ui-stable', edition, str(p)))

if a.doc:
    repeats = {}
    files = [(p, p.stem) for p in sorted(a.doc.glob('*.json'))]
    default = {'rbe': '2021'}
    for p, group in files:
        for d in json.loads(p.read_text())['doctests']:
            attrs = d['doctest_attributes']
            if attrs['compile_fail'] or not attrs['rust']:
                continue
            code = d['doctest_code']
            if code is None:
                text = d['original_code']
            else:
                w = code.get('wrapper') or {'before': '', 'after': ''}
                # rustdoc's own first lines only quiet lints.
                level = '\n'.join(l for l in (code['crate_level'] or '').splitlines()
                                  if not l.startswith(('#![deny(warnings)]', '#![allow(dead_code , deprecated')))
                text = (level.strip() + '\n' if level.strip() else '') + w['before'] + code['code'] + w['after'] + '\n'
            src = d['file'].split('/library/')[-1]
            if group in ('reference', 'rbe'):
                src = re.search(r'\bpage_(\w+)', d['name'])[1]
            stem = re.sub(r'\W+', '_', src.removesuffix('.rs')) + f"_{d['line']}"
            # A doc comment a macro repeats for each integer type: two are enough.
            nth = repeats[group, stem] = repeats.get((group, stem), 0) + 1
            if nth > 2 and group in ('core', 'std', 'alloc'):
                continue
            name = stem + (f'_{nth}' if nth > 1 else '') + '.rs'
            add_file(f'doc-{group}', name, attrs['edition'] or default.get(group, '2024'), text)

if a.rustlings:
    for p in sorted(a.rustlings.rglob('*.rs')):
        add_file('rustlings', '_'.join(p.relative_to(a.rustlings).parts), '2024', p.read_text())

names = [r[0] for r in rows]
assert len(names) == len(set(names)), 'two programs of one name'
a.out.mkdir(parents=True, exist_ok=True)
(a.out / 'index.tsv').write_text(''.join('\t'.join(r) + '\n' for r in rows))
counts = {}
for r in rows:
    counts[r[1]] = counts.get(r[1], 0) + 1
print(len(rows), counts)
