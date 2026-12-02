#!/usr/bin/env python3
"""Teaching-contract coverage of the single-source renderer: summary and gaps.

Reads the report `corpus_teaching_contract_coverage` writes (one JSON line
per mark and per census item, in `$CARGO_TARGET_TMPDIR`, i.e.
`target/tmp/contract-coverage.jsonl`). Produce it with

    RV3_SINGLE=1 cargo test -p rustviz-lib --test corpus \\
        corpus_teaching_contract_coverage -- --nocapture
    (add RV_INVARIANTS_ONLY=book/,foo to check some fixtures only)

then:

    scripts/contract-coverage.py                 # per-kind table, top gaps per rule
    scripts/contract-coverage.py --rule REF.R2   # that rule's gaps, with examples
    scripts/contract-coverage.py --kind dot:release --forbidden
    scripts/contract-coverage.py --fixture book/c4_06 --all   # every mark there
    scripts/contract-coverage.py --sample 30 --seed 1 --passing   # for hand checks

The rules are the teaching contract's (`RULES` in
rustviz-plugin/src/svg_generator/svg_frontend/contract.rs); the phrase
families that read the tooltips are in rustviz-lib/tests/common/contract.rs.
"""
import argparse, collections, json, pathlib, random, sys, textwrap

ROOT = pathlib.Path(__file__).resolve().parent.parent


def load(path):
    with open(path) as f:
        return [json.loads(l) for l in f if l.strip()]


def kind_table(marks, book):
    # marks, marks with a missing fact, required, missing, forbidden, marks flagged (missing or forbidden)
    rows = collections.defaultdict(lambda: [0, 0, 0, 0, 0, 0])
    for m in marks:
        if m['fixture'].startswith('book/') != book:
            continue
        for k in m['kinds']:
            r = rows[k]
            r[0] += 1
            miss = sum(1 for q in m['missing'] if q[1] == k)
            forb = sum(1 for q in m['forbidden'] if q[1] == k)
            r[1] += miss > 0
            r[2] += sum(1 for q in m['required'] if q[1] == k)
            r[3] += miss
            r[4] += forb
            r[5] += miss > 0 or forb > 0
    out = [f"{'kind':<20} {'marks':>7} {'gap marks':>9} {'rate':>7} {'required':>9} {'missing':>8} {'forbidden':>9} {'flagged':>8}"]
    tot = [0] * 6
    for k in sorted(rows):
        r = rows[k]
        out.append(f"{k:<20} {r[0]:>7} {r[1]:>9} {100 * r[1] / max(r[0], 1):>6.1f}% {r[2]:>9} {r[3]:>8} {r[4]:>9} {100 * r[5] / max(r[0], 1):>7.1f}%")
        if not k.startswith(('census', 'note')) and k != 'unmatched':
            tot = [a + b for a, b in zip(tot, r)]
    out.append(f"{'(mark kinds)':<20} {tot[0]:>7} {tot[1]:>9} {100 * tot[1] / max(tot[0], 1):>6.1f}% {tot[2]:>9} {tot[3]:>8} {tot[4]:>9} {100 * tot[5] / max(tot[0], 1):>7.1f}%")
    return '\n'.join(out)


def summary_line(marks):
    # The dashboard's line (the test's summary prints the same): every rule, all figures, then the Book's share.
    book = [m for m in marks if m['fixture'].startswith('book/')]
    count = lambda ms, key: sum(len(m[key]) for m in ms)
    return (f"contract-summary: missing {count(marks, 'missing')} forbidden {count(marks, 'forbidden')} "
            f"book-missing {count(book, 'missing')} book-forbidden {count(book, 'forbidden')}")


CONTEXT = 0


def source(fixture):
    p = ROOT / 'rustviz-plugin/tests' / f'{fixture}.rs'
    return p.read_text().splitlines() if p.exists() else []


def show(m, why=None, width=110):
    loc = f"L{m['line']}" + (f"-{m['line_end']}" if m.get('line_end') else '')
    head = f"  {m['fixture']} {m['var']} {loc} [{m['elem']} {' '.join(m['kinds'])}]"
    if why:
        head += f"  -- {why}"
    print(head)
    for line in textwrap.wrap(m['text'] or '(no text)', width, initial_indent='      ', subsequent_indent='      '):
        print(line)
    if CONTEXT:
        src = source(m['fixture'])
        lo, hi = m['line'], m.get('line_end') or m['line']
        for i in range(max(1, lo - CONTEXT), min(len(src), hi + CONTEXT) + 1):
            print(f"      {'>' if lo <= i <= hi else ' '}{i:4d}| {src[i - 1]}")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--report', default=str(ROOT / 'target/tmp/contract-coverage.jsonl'))
    ap.add_argument('--rule', help='list this rule\'s gaps (prefix match: REF, DROP.F)')
    ap.add_argument('--kind', help='only marks of this kind (prefix match: dot:, stroke:ref)')
    ap.add_argument('--fixture', help='only fixtures starting with this')
    ap.add_argument('--book', action='store_true', help='only Book figures')
    ap.add_argument('--forbidden', action='store_true', help='list forbidden claims instead of missing facts')
    ap.add_argument('--all', action='store_true', help='list every mark (with --fixture)')
    ap.add_argument('--examples', type=int, default=3, help='examples per rule/fact in the overview')
    ap.add_argument('--limit', type=int, default=40, help='marks listed with --rule/--kind')
    ap.add_argument('--sample', type=int, help='a seeded random sample of flagged (or --passing) marks, for hand checks')
    ap.add_argument('--passing', action='store_true', help='with --sample: marks with no gap and no forbidden claim')
    ap.add_argument('--seed', type=int, default=20261202)
    ap.add_argument('--context', type=int, default=0, help='show this many source lines around each listed mark')
    a = ap.parse_args()
    global CONTEXT
    CONTEXT = a.context
    path = pathlib.Path(a.report)
    if not path.exists():
        sys.exit(f"{path}: no report. Run RV3_SINGLE=1 cargo test -p rustviz-lib --test corpus corpus_teaching_contract_coverage first.")
    marks = load(path)
    if a.fixture:
        marks = [m for m in marks if m['fixture'].startswith(a.fixture)]
    if a.book:
        marks = [m for m in marks if m['fixture'].startswith('book/')]
    if a.kind:
        marks = [m for m in marks if any(k.startswith(a.kind) for k in m['kinds'])]

    if a.all:
        for m in marks:
            show(m)
            for q in m['required']:
                ok = 'MISSING' if q in m['missing'] else 'ok'
                print(f"      {ok:<8} {q[0]} {q[2]} {q[3]}")
            for f in m['forbidden']:
                print(f"      FORBIDDEN {f[0]} {f[2]}: {f[3]!r}")
            for i in m.get('info', []):
                print(f"      info: {i}")
        return

    if a.sample:
        def flagged(m):
            return bool(m['missing'] or m['forbidden'])
        pool = [m for m in marks if m['required'] or m['forbidden'] or m['missing']]
        pool = [m for m in pool if flagged(m) != a.passing and m['elem'] != 'census']
        rng = random.Random(a.seed)
        for i, m in enumerate(rng.sample(pool, min(a.sample, len(pool))), 1):
            why = '; '.join([f"missing {q[0]} {q[2]} {q[3]}" for q in m['missing']] + [f"forbidden {f[0]} {f[3]!r}" for f in m['forbidden']])
            print(f"#{i}")
            show(m, why or 'passes: ' + ', '.join(f"{q[0]} {q[2]}" for q in m['required']))
        return

    if a.rule:
        n = 0
        for m in marks:
            hits = [q for q in (m['forbidden'] if a.forbidden else m['missing']) if q[0].startswith(a.rule)]
            if not hits:
                continue
            n += 1
            if n <= a.limit:
                show(m, '; '.join(f"{q[0]} {q[2]} {q[3]}" for q in hits))
        print(f"{n} marks")
        return

    if a.kind and (a.forbidden or a.limit):
        listed = [m for m in marks if (m['forbidden'] if a.forbidden else m['missing'])]
        for m in listed[:a.limit]:
            hits = m['forbidden'] if a.forbidden else m['missing']
            show(m, '; '.join(f"{q[0]} {q[2]} {q[3]}" for q in hits))
        print(f"{len(listed)} marks")
        return

    print('Non-Book figures')
    print(kind_table(marks, False))
    print('\nBook figures')
    print(kind_table(marks, True))
    print('\n' + summary_line(marks))
    census = collections.Counter(m['text'] for m in marks if 'census:transfer' in m['kinds'])
    if census:
        print('\nTransfer census (status: count)')
        for s, c in sorted(census.items(), key=lambda x: -x[1]):
            print(f"  {s:<40} {c}")
    for label, key in (('missing facts', 'missing'), ('forbidden claims', 'forbidden')):
        groups = collections.defaultdict(list)
        for m in marks:
            for q in m[key]:
                groups[(q[0], q[2])].append(m)
        if not groups:
            continue
        print(f"\nTop {label} by rule and fact (with examples)")
        for (rule, fact), ms in sorted(groups.items(), key=lambda x: -len(x[1]))[:25]:
            print(f"{rule} {fact}: {len(ms)}")
            for m in ms[:a.examples]:
                show(m)


if __name__ == '__main__':
    main()
