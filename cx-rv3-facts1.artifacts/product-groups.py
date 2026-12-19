"""Summarize incomplete aggregate transfers, by site and field, before credit."""
from collections import defaultdict,Counter
from pathlib import Path
import json,sys,gzip,os,zlib
sys.path.insert(0,'scripts')
from rv3_inventory import inventory, loc
root=Path(os.getenv("RUNDIR"))/"big"
tag,base=sys.argv[1:3]
data=defaultdict(lambda:defaultdict(dict))
with gzip.open(root/(tag+'.open.gz'),'rt') as src:
 for row in src:
    fn,b,n,line,k,own,g,p,at,ty=row.rstrip().split('\t')
    data[fn][int(b)][int(n)]=g
c=Counter()
for fn,program in data.items():
 for body in map(json.loads,zlib.decompress((root/base/(fn+'.rustc')).read_bytes()).splitlines()):
    owner=body['body']
    if owner not in program:continue
    opens=program[owner]
    items=[r['raw'] for r in inventory(body)]
    defs=defaultdict(list);by=defaultdict(list)
    def slot(l):
        d=body["vars"][l]
        return 'return'if not l else 'named'if d.get('names')else 'arg'if d.get('arg')else 'temporary'
    for i,e in enumerate(items):
        a=loc(e['at']); l=e['place']['local']
        if e['k'] in ('Assignment','CallResult','Parameter') and not e['place']['projection']:defs[l].append(i)
        if e['k'] in ('Move','Copy','Borrow','Reservation'):by[a].append(i)
    for i,e in enumerate(items):
        if not (shape:=e.get('aggregate')):continue
        a=loc(e['at'])
        for j in by[a]:
            x=items[j];l=x['place']['local']
            if x['op']!='Aggregate' or j not in opens:continue
            d=defs[l]
            mode='direct'
            start=None;operand=None
            if slot(l)=='temporary' and len(d)==1:
                start=d[0];w=items[start]
                mode=w.get('op') or w['k']
                if mode=='Use' and len(by[loc(w['at'])])==1:
                    operand=by[loc(w['at'])][0]
                    mode+=items[operand]['k']
                if mode=='Guard':mode+=':guard'
            key=(opens[j],slot(e['place']['local']),shape['kind'],mode)
            c[key]+=1
            print(*key,fn,owner,body['sites'][a]['line'],i,j,start,operand,x['ordinal'],shape.get('name'),shape['arity'],','.join(str(z) for z in [operand,start,j,i] if z in opens),sep='\t')
for k,v in c.most_common():print(v,*k,file=sys.stderr)
