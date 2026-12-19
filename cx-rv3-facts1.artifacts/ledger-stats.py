from pathlib import Path
import collections,gzip,zlib,json,os,sys
C=collections.Counter
base=Path(os.getenv("RUNDIR"))/'big'; prefix,tag=sys.argv[1:3]
groups=collections.defaultdict(C); fate=collections.defaultdict(C);sums=collections.defaultdict(C)
previous={(row['program'],row['body'],row['index']) for row in map(json.loads,(base/'lg-start.jsonl').open())} if (base/'lg-start.jsonl').exists() else set()
counts=C()
with gzip.open(base/(prefix+'.ledger.gz'))as f,gzip.open(base/(prefix+'.open.gz'),'wt',compresslevel=1)as out:
 for line in f:
    r=json.loads(line);n=r['program']
    suite=n.split('/')[0]if n.startswith(('book/','combos/'))else 'corpus'
    bodies={d['body']:d for d in map(json.loads,zlib.decompress((base/tag/(n+'.rustc')).read_bytes()).splitlines())}
    for row in r['events']:
        b=row['body'];q=row['place'];d=bodies[b];k=row['k'];owner=row['owner'].split('-')[0]
        if k=="RuntimeDrop":
            parent=next((a for a in d['events']if a['k']=='DropSite' and a['at']==row['at']),None)
            if parent:q=parent['place']
        l=q['local']
        v=d['vars'][l]if l<len(d['vars'])else {}
        g='return'if not l else ('named' if v.get('names') or v.get("static") else 'arg' if v.get('arg') else 'own'if v.get('needs_drop') or k=='RuntimeDrop' else 'ref' if v.get('ref')else 'other')
        result=row['result']
        if (n,b,row['index'])in previous:
            counts[suite,result]+=1
        sums[suite][result]+=1
        if result=='missing':
            groups[suite,k][g]+=1
            print(n,b,row['index'],row['line'],k,row['owner'],g,l,json.dumps(row['at']),v.get('ty'),sep='\t',file=out)
print('CP16 legacy gap keys',dict(counts))
for s in sorted(sums):
 print(s,dict(sums[s]))
 print('%-19s %6s %6s %6s %6s %6s %6s %6s'%('open','total','named','arg','return','own','ref','other'))
 for (tag,k),v in sorted(groups.items()):
    if tag==s:print('%-19s %6d %6d %6d %6d %6d %6d %6d'%(k,sum(v.values()),*[v[t]for t in ('named','arg','return','own','ref','other')]))
