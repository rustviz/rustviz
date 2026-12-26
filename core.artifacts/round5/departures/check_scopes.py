from pathlib import Path
from collections import Counter,defaultdict
import json,sys
for root in map(Path,sys.argv[1:]):
 t=Counter();examples={}
 d=json.load(open(root/'arrow-sources.json'))
 for key,rows in d['cases'].items():
    groups=defaultdict(list)
    for r in rows:groups[tuple(r['key']),r['arrow']['mid']].append(r)
    for (k,mid),group in groups.items():
        kind=k[1];arrow=group[0]['arrow'];detail=arrow['transfer'][kind]
        if any('may' in r['diff'] for r in group):
            if kind=='Back':
                same=any(not any(x in r['diff'] for x in ['transfer','may','forks','when','piece'])for r in group)
                label=(kind,len(group),same,tuple(sorted(r['dot']['may'] for r in group)))
            elif kind=='Result':
                role=next(iter(detail['from'])) if isinstance(detail['from'],dict) else detail['from']
                label=(kind,role,len(group),bool(group[0]['dot']['forks']))
            else:label=(kind,len(group))
            t[label]+=1
            examples.setdefault(label,(key,mid))
 print(root.name,len(d['cases']),t,examples)
