"""List every changed tooltip between the two frozen builds, tying each target to its dump."""
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path
import sys

stem = Path(sys.argv[1])
readings = {}
raw = set()
changes = defaultdict(list)
for delta in map(json.loads, open(str(stem) + '-conserve.jsonl')):
    k = (delta['program'], delta['mark'])
    if delta['reason'] == 'reading':
        k += (delta['target'],)
        assert k not in readings
        readings[k] = delta['suite']
    if delta['reason'] == 'raw tooltip or plan':
        raw.add(k)
for event in map(json.loads, open(str(stem) + '-order67-nll.jsonl')):
    k = event['file'], event['mark'], event['target']
    assert k in readings, k
    why = {
        'Copy': 'State the copy into ? before the outcomes',
        'Move': 'State the move into ? before the outcomes',
        'Lent': ('State the String to str deref coercion and pass before dropping the temporary'
                 if event['string'] else 'State the reborrow and pass before dropping the temporary'),
    }[event['operand']]
    changes[k].append((event['body'], event['at'], why, event['mir'][event['at']]))
assert set(changes) == set(readings), set(readings) - set(changes)
assert raw == {k[:2] for k in changes}, raw ^ {k[:2] for k in changes}
w = csv.writer(sys.stdout, delimiter='\t', lineterminator='\n')
w.writerow(['suite', 'program', 'mark', 'target', 'body', 'at', 'reason', 'MIR'])
for k in sorted(changes, key=lambda k:(readings[k],k)):
    for issue in changes[k]:
        w.writerow([readings[k], *k, *issue])
print(len(changes), 'targets', Counter(v for _, v in {(k[0], v) for k, v in readings.items()}), file=sys.stderr)
