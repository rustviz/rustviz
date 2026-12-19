"""Classify changed reader citations per occurrence across the CP54 caption change."""
from collections import Counter
from pathlib import Path
import os,json,sys,re
counts=Counter()
for raw in open(Path(os.environ['RUNDIR'])/'big'/(sys.argv[1]+'-claimdiff.jsonl')):
    d=json.loads(raw)
    if 'claim' in d:
        assert d['before']!=d['after']
        counts['adjacent text']+=1
        continue
    a=d['before'][0]
    q,=[x for x,_,_ in d['after'] if a['indices']==x['indices']]
    fields=set(k for k in a if a[k]!=q[k])
    cites=set(k for l,r in zip(a['cites'],q['cites'],strict=True) for k in l if l[k]!=r[k])
    assert fields<=set(['reason','cites','via'])
    if fields!={"cites"}:
        assert (d["program"],d["body"],d["index"])==("n2_note_lanes.rs",6,24)
        assert q["reason"]=="loan ends on iterator exhaustion"
        assert cites=={"position","quotes"}
        counts["independent None proof"]+=1
    elif cites=={"quotes"}:counts["quote only"]+=1
    elif cites=={"brief","explain"}:
        assert d["program"]=="assert_macro_args_817.rs"
        counts["clause index only"]+=1
    else:
        assert cites=={"id"}
        for l,r in zip(a['cites'],q['cites'],strict=True):
            assert re.sub(r'#occ-(\d+)-\d+$',r'#occ-\1',l["id"])==re.sub(r'#occ-(\d+)-\d+$',r'#occ-\1',r["id"])
        counts["ordinal only"]+=1
print(counts)
