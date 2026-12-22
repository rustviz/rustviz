#!/usr/bin/env python3
"""The proof by construct: for every construct of rustc's syntax and MIR,
programs that contain it and that RustViz draws, or why there can be none.

    constructs.py --index INDEX --table TABLE --toolchain DIR --out DIR

INDEX is collect.py's index.tsv, TABLE run.py's table.tsv (both can be given
more than once). constructs.rs is compiled with the pinned nightly first; if
that fails, the compiler has new constructs: add them there. Writes to --out:
contains.tsv (program, its constructs; kept, so a second run only adds what is
new), constructs.md (the table) and missing-pairs.txt, and prints what no
drawn program contains. Exit 1 if a construct has neither a drawn program nor
a reason in NONE below.
"""
import argparse, collections, os, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
COMMON = 30   # of these most common expressions, each is looked for inside each

# Constructs no accepted program can show the borrow checker, and why.
NONE = {}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--index', type=Path, required=True, action='append')
    ap.add_argument('--table', type=Path, required=True, action='append')
    ap.add_argument('--toolchain', type=Path, required=True)
    ap.add_argument('--out', type=Path, required=True)
    ap.add_argument('--jobs', type=int, default=int(os.environ.get('STEVEDORE_THREADS', 4)))
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    tc, tool, seen = a.toolchain.resolve(), a.out.resolve() / 'constructs', a.out / 'contains.tsv'
    env = {**os.environ, 'DYLD_LIBRARY_PATH': f'{tc}/lib', 'LD_LIBRARY_PATH': f'{tc}/lib'}
    subprocess.run([f'{tc}/bin/rustc', '--edition=2024', '-O', '-o', str(tool), str(HERE / 'constructs.rs')], check=True)
    every = subprocess.run([str(tool), '--all'], env=env, capture_output=True, text=True, check=True).stdout.split('\n')[:-1]
    unknown = set(NONE) - set(every)
    if unknown:
        sys.exit(f'NONE names constructs that are gone: {sorted(unknown)}')

    outcome = {}
    for t in a.table:
        for line in t.open():
            c = line.rstrip('\n').split('\t')
            outcome[c[0]] = (c[2], int(c[6]) if len(c) > 6 and c[6].isdigit() else 0)
    where = {}
    for i in a.index:
        for line in i.open():
            name, _, edition, path = line.rstrip('\n').split('\t')
            if outcome.get(name, ('rejected',))[0] not in ('rejected', 'rustc-crash', 'outcome'):
                where[name] = (edition, str((i.parent / path).resolve()))
    contains = {}
    if seen.exists():
        for line in seen.open():
            name, *kinds = line.rstrip('\n').split('\t')
            contains[name] = kinds

    def one(name):
        edition, path = where[name]
        with tempfile.TemporaryDirectory() as tmp:
            try:
                r = subprocess.run([str(tool), f'--edition={edition}', '--crate-name=example', '--crate-type=lib', '--emit=metadata',
                                    '-Awarnings', f'--sysroot={tc}', f'--out-dir={tmp}', path],
                                   cwd=tmp, env=env, capture_output=True, text=True, timeout=60)
            except subprocess.TimeoutExpired:
                return name, None
        return name, r.stdout.split('\n')[:-1] if r.returncode == 0 else None
    failed = 0
    with ThreadPoolExecutor(a.jobs) as pool, seen.open('a') as f:
        for name, kinds in pool.map(one, [n for n in where if n not in contains]):
            if kinds is None:
                failed += 1
                continue
            contains[name] = kinds
            f.write('\t'.join([name, *kinds]) + '\n')

    size = {n: Path(where[n][1]).stat().st_size for n in contains if n in where}
    drawn, not_drawn = collections.defaultdict(list), collections.defaultdict(list)
    for name in size:
        for k in contains[name]:
            (drawn if outcome[name][0] in ('ok', 'no-words', 'part-words') else not_drawn)[k].append(name)

    def shortest(names):
        # (One with captions shows more than a page of code.)
        return min(names, key=lambda n: (outcome[n][1] == 0, size[n], n))
    lines, gaps = [f'{len(size)} programs rustc accepts. Drawn: a page with both panels, with or without captions.', '',
                   '| construct | drawn | not drawn | smallest drawn |', '|---|---|---|---|'], []
    for k in every:
        if drawn[k]:
            cell = f'`{shortest(drawn[k])}`'
        elif k in NONE:
            cell = 'none can exist: ' + NONE[k]
        else:
            cell = '**missing**'
            gaps.append(k)
        lines.append(f'| {k} | {len(drawn[k])} | {len(not_drawn[k])} | {cell} |')
    exprs = sorted((k for k in every if k.startswith('expr ')), key=lambda k: -len(drawn[k]))
    usual = [k.split()[1] for k in exprs][:COMMON]
    lines += ['', f'## One expression directly inside another, the {COMMON} most common', '',
              'Programs drawn (row: outer, column: inner); `.` none, `x` only programs that are not drawn.', '',
              '| | ' + ' | '.join(usual) + ' |', '|---' * (len(usual) + 1) + '|']
    pairs = []
    for outer in usual:
        cells = []
        for inner in usual:
            k = f'in {outer} {inner}'
            cells.append(str(len(drawn[k])) if drawn[k] else 'x' if not_drawn[k] else '.')
            if not drawn[k]:
                pairs.append(k)
        lines.append(f'| **{outer}** | ' + ' | '.join(cells) + ' |')
    (a.out / 'constructs.md').write_text('\n'.join(lines) + '\n')
    (a.out / 'missing-pairs.txt').write_text('\n'.join(pairs) + '\n')
    stale = [k for k in NONE if drawn[k] or not_drawn[k]]
    print(f'{len(size)} programs, {failed} the tool failed on; {len(every)} constructs: {sum(bool(drawn[k]) for k in every)} drawn, '
          f'{sum(k in NONE and not drawn[k] for k in every)} impossible, {len(gaps)} missing; '
          f'{COMMON * COMMON - len(pairs)} of {COMMON * COMMON} pairs drawn')
    for k in gaps:
        print('missing:', k, f'(in {len(not_drawn[k])} not drawn, e.g. {shortest(not_drawn[k])})' if not_drawn[k] else '')
    for k in stale:
        print('NONE says impossible, but a program has it:', k)
    sys.exit(bool(gaps or stale))


if __name__ == '__main__':
    main()
