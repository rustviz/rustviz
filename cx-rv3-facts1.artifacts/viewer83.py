"""Compare ordinary pointer results after the transformed host repair."""
from read import *
from collections import Counter
import hashlib
B=Path(os.environ['B'])
case,tag,old_file,new_file=sys.argv[1:5]
old,new=[hashlib.sha256(Path(p).read_bytes()).hexdigest()for p in (old_file,new_file)]
for pre in ['','examples-','generated-']:
    left=B/('hit-'+pre+case)
    right=B/('hit-'+pre+tag)
    names=lambda x:sorted(p.relative_to(x)for p in x.rglob('*.rs.z'))
    paths=names(left)
    assert paths==names(right) and paths
    c=Counter()
    for f in paths:
        a,b=get(left/f),get(right/f)
        assert (a['helperHash'],b['helperHash'])==(old,new)
        assert a['hash']==b['hash']
        c["files"]+=1
        seen=dict(a['list'])
        q=dict(b['list'])
        assert len(q)==len(b['list'])
        for j,m in a['list']:
            c["targets"]+=1
            c["reached"]+=int(bool(m.get("hit")))
            if m==q.get(j):continue
            c["different"]+=1
            print(json.dumps(dict(file=str(f)[:-2],position=j,old=m,new=q.get(j)),ensure_ascii=False))
        for j,m in b['list']:
            if j not in seen:
                c["extra"]+=1
                print(json.dumps(dict(file=str(f)[:-2],position=j,old=None,new=m),ensure_ascii=False))
    print(pre or 'normal',dict(c),file=sys.stderr)
    if c['extra']or c['different']:print('FAIL',file=sys.stderr)
