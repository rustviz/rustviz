"""Revisit worker reports on a new render by exact mark and ordinal.
The compiler index, not either reading, identifies the reported operation.
Mark ordinal changes must be reviewed. Never assume the worker had the
same text as the release, or that a wording difference fixed it.
"""
from read import *
import csv,re
I=Path(os.environ['I'])
B=Path(os.environ['B'])
tag=sys.argv[1]
inputs=sorted((I/'71-astra-p1').glob('*.tsv'))+[I/'links-130/handoff.tsv']
groups=collections.defaultdict(list)
for f in inputs:
    for x in csv.DictReader(f.open(),delimiter='\t'):
        groups[f.name.split('-')[0],x['program'],int(x['body'])].append(x)
for (kind,file,body),rows in groups.items():
    path=B/tag/(file+'.z')
    if not path.exists():continue
    db=get(path)
    taps=dict(get(B/('hit-'+tag)/(file+'.z'))['list'])
    data=collections.defaultdict(list)
    for q in db['audit']['records']:
        data[q['mark']].append(q)
    raw=collections.defaultdict(list)
    for r in rows:
        for s in r['target'].split(' | '):
            raw[s].append(int(r['index']))
    cert={}
    for s,ids in raw.items():
        m=re.match(r'^(\d+) (.+)$',s)
        if not m:continue
        target,mark=int(m[1]),m[2]
        if target in taps and taps[target]['id']==mark:now=target
        else:
            matches=[j for j,y in taps.items()if y['id']==mark]
            now=matches[0]if len(matches)==1 else None
        if now is None:
            cert[s]=dict(unresolved=ids)
            continue
        t=taps[now]
        cert[s]=dict(indexes=ids,now=now,words=t['words'],hit=t['hit'],
                       proof=[dict(kind=q['fact']['kind'],body=q['body'],position=q['witness'],text=q['brief'],id=q['id'])for q in data[mark]])
    print(json.dumps(dict(file=file,body=body,group=kind,rows=rows,checks=cert),ensure_ascii=False))
