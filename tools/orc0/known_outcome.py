#!/usr/bin/env python3
"""known_outcome.py KNOWN.tsv TRACE.log > OUT.tsv: what the drawing oracle did with each KNOWN_ORACLE_FAILURES entry on
this run, from the ORC_TRACE lines (orc0's trace patch, `orc0-trace.patch`). Per entry: the claim it made at
(line, column) and the verdict (passed under which check, undecided with rustc's errors, inconclusive, dead), or, with
no claim, why no claim was made. Columns: known fields..., outcome class, detail."""
import collections, re, sys
known = [l.rstrip('\n').split('\t') for l in open(sys.argv[1])]
snips = {k[0] for k in known}
tr = collections.defaultdict(list)
for l in open(sys.argv[2]):
    if not l.startswith('ORCTRACE'): continue
    f = l.rstrip('\n').split('\t', 4)
    if len(f) == 5 and f[1] in snips: tr[(f[1], f[2])].append((f[3], f[4]))
for k in known:
    s, chk, line, var = k[:4]
    hs = tr[(s, line)]
    claim = [w for v, w in hs if w.startswith('claimed ') and w.endswith(' as ' + var)]
    verdict = [w for v, w in hs if v == var and re.match(r'(passed|undecided|inconclusive|dead)', w)]
    skips = sorted({w for v, w in hs if (v == var or v == '*') and not w.startswith('claimed ') and not re.match(r'(passed|undecided|inconclusive|dead)', w)})
    if claim:
        drawn = claim[0].split()[1]
        if any(w.startswith('passed') for w in verdict):
            p = [w for w in verdict if w.startswith('passed')]
            same = any(w.split()[1] == chk for w in p)
            cls = 'passed-same-check' if same else 'redrawn-and-passed'
        elif any(w.startswith('undecided') for w in verdict): cls = 'redrawn-undecided' if not ((drawn == 'Usable') == (chk == 'oracle-usable')) else 'claim-undecided'
        elif any(w.startswith('inconclusive') for w in verdict): cls = 'inconclusive'
        elif any(w.startswith('dead') for w in verdict): cls = 'dead-code'
        else: cls = 'claimed-no-verdict'
        detail = claim[0] + ' | ' + ' | '.join(verdict)
    else:
        cls = 'no-claim'
        detail = ' | '.join(skips) or 'no trace at this point'
    print('\t'.join(k + [cls, detail]))
