"""Confirm completeness of a Chromium centre run, including blank layers.

No producer or receiver facts needed. Reject a blank mark inheriting
a reading from another row, leg, binding handle or name.
"""
import os, json, sys, collections
from pathlib import Path
B=Path(os.environ["B"])
tag=sys.argv[1]
prefix=B/(tag+'-centres')
report=list(map(json.loads,open(str(prefix)+'.log')))
rows=list(map(json.loads,open(str(prefix)+'.jsonl')))
details=collections.Counter()
bad=[]
for r in rows:
    assert len(r['group'])>1
    distinct=len({(x['handle'],x['label'],x['row'],x['leg'])for x in r['group']})>1
    additions=[x['id'] for x in r['group']if any(not before and after
                 for before,after in zip(x['original'],x['text'],strict=True))]
    assert distinct==r['distinct'] and bool(additions)==r['borrowed']
    assert any(x['role']=='dot'for x in r['group'])
    details['distinct']+=int(distinct)
    details['borrowed']+=int(bool(additions))
    if distinct and additions:
        bad.append((r['file'],r['point'],additions))
total=collections.Counter()
for root in sorted({row['root']for row in report}):
    shards=[row for row in report if row["root"]==root]
    assert sorted(x['shard']for x in shards)==list(range(len(shards)))
    figures=list(Path(root).rglob('*.rs.z'))
    assert figures and len(figures)==sum(row['counts']['files']for row in shards)
    for row in shards:total.update(row['counts'])
assert total['shared']>=len(rows)>0
assert details['distinct']==total['distinct'] and details['borrowed']==total['borrowed']
print(tag,dict(total),'distinct with copied words',len(bad))
for b in bad:print(json.dumps(b))
assert not bad
