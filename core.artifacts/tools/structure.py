"""Print seven independent occurrence counts from a projection run, by cause and program."""
import sys, json, collections
from pathlib import Path
d=Path(sys.argv[1])
totals=collections.Counter()
activity=collections.Counter()
examples={}
programs=collections.Counter()
def groups(counts):
    s=[0]*7
    for cause,n in counts.items():s[int(cause[0])-1]+=n
    return s
items={}
for line in open(d/'inventory.jsonl'):
    r=json.loads(line)
    items[r['name']]=r
misses=collections.Counter()
for name,row in sorted(items.items()):
    if row['outcome']!='ok':misses[row['outcome']]+=1
    for key,n in row.get('counts',{}).items():
        if key.startswith('calls.') or key=='junctions': activity[key]+=n
        if key.startswith('structure.'):
            cause=key[10:]
            totals[cause]+=n
            programs[cause]+=1
            examples.setdefault(cause,[name,row['violations'][cause]])
print(d.name,dict(activity),"structure on",len(items),"programs",dict(misses),"1 to 7",','.join(map(str,groups(totals))),"cases/programs",', '.join(f'{k} {totals[k]}/{programs[k]}' for k in sorted(totals)))
(d/'structure.json').write_text(json.dumps(dict(activity=activity,files=len(items),outside=misses,properties=groups(totals),causes=totals,programs=programs,examples=examples),sort_keys=True,indent=2)+'\n')
