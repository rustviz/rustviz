"""Join hand judgments to their actual pointer hits. No ledger credits are awarded.
python3 sample-summary.py "$B/sample.jsonl" >"$B/sample-table.md"
"""
import collections
import csv
import json
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
draw = sys.argv[2] if len(sys.argv)>2 else 'cp23'
sheet = (root / f'{draw}-sample.tsv').read_text().splitlines()
decisions = (root / f'{draw}-hand.txt').read_text().splitlines()
cases = list(map(json.loads, Path(sys.argv[1]).read_text().splitlines()))
assert len(decisions) == len(sheet) == len(cases) == 200
counts = collections.defaultdict(collections.Counter)
files = set()
with (root / f'{draw}-evidence.tsv').open('w') as f:
    rows = csv.writer(f, delimiter='\t', lineterminator='\n')
    rows.writerow(['draw', 'judgment', 'review', 'file', 'body', 'index', 'line',
                   'operation', 'type', 'source', 'target', 'mark', 'lane', 'shown',
                   'x', 'y', 'Explain', 'Brief'])
    for j,(key, case, decision) in enumerate(zip(sheet, cases, decisions), 1):
        num, vote, ids, note = decision.split(' ', 3)
        assert num == '%03d'%j == case['num'] and vote in list("RSIC") and note
        assert key.split('\t')[:6] == [str(case[k]) for k in
              ('num','name','body','index','line','kind')]
        files.add(case['name'])
        for k in [case['kind'], 'All', 'Group ' + case['group']]:
            counts[k][vote] += 1
        selected = []
        for mark in ids.split(','):
            if mark == '-':
                assert vote != 'R'
                selected.append([''] * 8)
                continue
            ms = [m for m in case['marks'] if str(m['target']) == mark]
            assert len(ms) == 1, (num, mark, case['name'])
            m = ms[0]
            assert len(m['words']) == len(m['hit']) == 2 and all(m['words'])
            selected.append([mark, m['id'], m['lane'], m['line'], *m['hit'], *m['words']])
        for row in selected:
            rows.writerow([num, vote, note, *[case[k] for k in
                 ('name','body','index','line','description','ty','source')], *row])
print('Across',len(files),'distinct programs. Counts are operations. Group rows partition the same sample.\n')
print('| Raw operation | R | S | I | C | n |\n|---|---:|---:|---:|---:|---:|')
for k in sorted(counts,key=lambda k:(2 if k.startswith('Group ') else 1 if k=='All' else 0,-sum(counts[k].values()), k)):
    v=counts[k]
    print('|', k, *(x for c in 'RSIC' for x in ['|',v[c]]), '|', sum(v.values()), '|')
