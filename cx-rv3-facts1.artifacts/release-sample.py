"""A reproducible sample from the changed hover text. One program is
one draw. Within it take one changed reachable target at random, including
newly voiced and newly reachable targets and joined readings. Do not use
the proof label, fact kind, previous review result or MIR availability for
selection. Check the actual program again against rustc after this draw.
"""
from collections import Counter,defaultdict
from pathlib import Path
import gzip,json,os,random,sys
base=Path(os.environ['B'])
file=base/(sys.argv[1]+'-marks.jsonl.gz')
seed=int(Path(__file__).with_name("release-seed").read_text())
sizes={'book':6,'corpus':10,'combos':6,'examples':3,'generated':10}
candidates=defaultdict(dict)
rng=random.Random(seed)
counts=Counter()
with gzip.open(file,'rt') as stream:
    for line in stream:
        data=json.loads(line)
        suite=data['suite']
        name=data['program']
        options=[]
        for x in data['details']:
            a,z=(x[k].get('read',{}) for k in ('before','after'))
            if not z.get('hit'):continue
            if a.get('hit') and a['words']==z['words']:continue
            options.append(z['target'])
        if options:
            assert name not in candidates[suite]
            assert len(options)==len(set(options))
            candidates[suite][name]=options
            counts[suite]+=len(options)
selected={}
for suite,n in sizes.items():
    options=candidates[suite]
    print(suite,'programs',len(options),'targets',counts[suite],'sample',n,file=sys.stderr)
    for name in sorted(rng.sample(sorted(options),n)):
        selected[suite,name]=rng.choice(sorted(options[name]))
print("seed",seed,"selected",len(selected),file=sys.stderr)
with gzip.open(file,'rt') as stream:
    for line in stream:
        data=json.loads(line)
        key=data['suite'],data['program']
        if key not in selected:continue
        index=selected.pop(key)
        picked,=[x for x in data['details'] if x['after'].get('read',{}).get('target')==index]
        print(json.dumps(dict(suite=key[0],file=key[1],target=index,item=picked),ensure_ascii=False))
assert not selected
