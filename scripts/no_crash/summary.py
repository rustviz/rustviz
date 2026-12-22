#!/usr/bin/env python3
"""Summarize run.py's table: summary.py TABLE [OLD_TABLE]

Counts by group and outcome, the causes (messages without their names and
numbers) by number of programs, and what changed since OLD_TABLE.
"""
import re, sys
from collections import Counter, defaultdict

FIELDS = ('name', 'group', 'outcome', 'cpu', 'wall', 'mb', 'captions', 'rustc_cpu', 'message')  # run.py's
GROUPS = {'doc-rbe': 'Rust by Example', 'doc-reference': 'Rust Reference', 'rustlings': 'Rustlings solutions',
          'doc-std': 'std docs', 'doc-alloc': 'alloc docs', 'doc-core': 'core docs',
          'ui-stable': 'rustc tests/ui', 'ui-feature': 'rustc tests/ui with #![feature]'}


def read(path):
    rows = {}
    for line in open(path):
        values = line.rstrip('\n').split('\t')
        assert len(values) == len(FIELDS), f'{path}: {line!r}'
        r = dict(zip(FIELDS, values))
        rows[r['name']] = r  # the last row of a name counts
    return rows


def cause(r):
    # A panic is named by its place, the rest by the message.
    m = re.search(r'internal error at ([^:)]+:\d+|[^:)]+)', r['message'])
    text = m[1] if m else re.sub(r'`[^`]*`', '`_`', r['message'])
    return re.sub(r'\b\d+\b', 'N', text) if not m else text


def main():
    rows = read(sys.argv[1])
    kinds = [k for k, _ in Counter(r['outcome'] for r in rows.values()).most_common() if k not in ('ok', 'rejected', 'rustc-crash')]
    print(f"| group | tried | rustc accepts | ok | {' | '.join(kinds)} |\n|{'---|' * (len(kinds) + 4)}")
    by = defaultdict(Counter)
    for r in rows.values():
        by[r['group']][r['outcome']] += 1
        by['all'][r['outcome']] += 1
    for g in [g for g in GROUPS if g in by] + sorted(g for g in by if g not in GROUPS and g != 'all') + ['all']:
        c = by[g]
        tried = sum(c.values())
        print(f"| {GROUPS.get(g, g)} | {tried} | {tried - c['rejected'] - c['rustc-crash']} | {c['ok']} | "
              + ' | '.join(str(c[k]) for k in kinds) + ' |')
    causes = defaultdict(list)
    for r in rows.values():
        if r['outcome'] in kinds:
            causes[r['outcome'], cause(r)].append(r['name'])
    print('\nCauses, most programs first:\n')
    for (kind, why), names in sorted(causes.items(), key=lambda x: (-len(x[1]), x[0])):
        print(f"- {len(names)} {kind}: {why[:200] or '(no message)'} (e.g. {min(names, key=len)})")
    silent = [r['name'] for r in rows.values() if r['outcome'] == 'ok' and r['captions'] == '0']
    print(f'\nDrawn with no caption and no warning: {len(silent)} (a program with nothing to explain, or a gap)')
    if len(sys.argv) > 2:
        old, moved = read(sys.argv[2]), Counter()
        names = defaultdict(list)
        for n, r in rows.items():
            if n in old and old[n]['outcome'] != r['outcome']:
                moved[old[n]['outcome'], r['outcome']] += 1
                names[old[n]['outcome'], r['outcome']].append(n)
        print(f'\nChanged since {sys.argv[2]} ({len(rows.keys() & old.keys())} programs in both):')
        for (x, y), n in moved.most_common():
            print(f"- {n} {x} -> {y} (e.g. {', '.join(sorted(names[x, y], key=len)[:3])})")


if __name__ == '__main__':
    main()
