"""Count the effect on each actual deadline and retain the supporting exits."""
from pathlib import Path
from collections import Counter,defaultdict
import json,gzip,sys
old,new=map(Path,sys.argv[1:3])
files=json.load(open(new/'sources.json'))
def index(p):
    ds={}
    for k,r in json.load(gzip.open(p/'deadlines.json.gz')).items():
        for m,b,above,l,points,line,proof,seen,flags in r:
            key=(k,m,b,l.get('loan'),json.dumps(points,sort_keys=True))
            assert key not in ds or ds[key][1]==line
            ds[key]=above,line,proof,flags
    return ds

a,b=index(old),index(new)
changes=defaultdict(list)
def test(above,d,proof,src):
    if d<=above or not proof:return False
    for x,e,ends,marks,site in proof:
        if not ends:return False
        lo,hi=site['callsite']
        if 'Desugaring(ForLoop)' not in site['lowering']:return False
        if d!=src.count(b'\n',0,hi)+1 or not src[lo:hi].strip().endswith(b'}'):return False
        if marks and marks!=[d]:return False
    return True

for key in sorted(set(a)|set(b)):
    k,m,body,i,_=key
    prev=a.get(key)
    now=b.get(key)
    if prev and now and prev[1]==now[1]:continue
    if now:
        src=Path(files[k]).read_bytes()
        top,z,proof,flags=now
        if test(top,z,proof,src):
            reason='closing brace'
            assert not test(top,z-1,proof,src)
            assert not test(top,z+1,proof,src)
        elif 'no raw end' in flags:reason='missing proof'
        elif 'outside'in flags:reason='outside raw span'
        elif 'different mark' in flags:reason='displaced mark'
        else:reason='proved inside span'
    elif 'no raw end'in prev[3]:reason='removed terminal'
    elif prev[1]<=prev[0]:reason='removed backwards'
    elif 'outside'in prev[3]:reason='removed another row'
    else:reason='removed other'
    changes[reason].append([list(key[:4]),prev,now])
summary={k:[len(s),len({x[0][0]for x in s})] for k,s in changes.items()}
print(new.name,'deadlines changed',summary)
(new/'limit-changes.json').write_text(json.dumps(summary,indent=2)+'\n')
(new/'limit-changes.json.gz').write_bytes(gzip.compress(json.dumps(changes,ensure_ascii=False).encode(),mtime=0))
