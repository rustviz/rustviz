"""Require every changed site to be the same English phrase in sentence case."""
from read import *
from collections import Counter
import csv,re,hashlib,multiprocessing
from concurrent.futures import ProcessPoolExecutor
sys.path.insert(0,"scripts")
from rv3_words import clauses,interior_subject
left,right=sys.argv[1:3]
partial=sys.argv[3:]==["--partial"]
B=Path(os.environ['RUNDIR'])/'big'

def check(p):
    prefix,rel=p
    suite=prefix[:-1] or (rel.parts[0] if rel.parts[0] in ("book","combos") else "corpus")
    name=str(rel)[:-2]
    old,new=[get(B/("hit-"+prefix+k)/rel)for k in (left,right)]
    stats=Counter(programs=1)
    lines=[]
    for (i,x),(j,y) in zip(old['list'],new['list'],strict=True):
        assert i==j and x["id"]==y["id"] and bool(x.get("hit"))==bool(y.get("hit")),(name,i,j)
        stats['marks']+=1
        for style,u,v in zip(('explain','brief'),x['words'],y['words'],strict=True):
            if u==v:continue
            assert u and v and len(u)==len(v)
            assert u.lower()==v.lower() and not any(map(interior_subject,clauses(v))),(name,i,u,v)
            n={'This temporary':0,'The value for':0,'Parameter':0}
            for pos,(a,b) in enumerate(zip(u,v,strict=True)):
                if a==b:continue
                match,=[t for t in n if u[pos:].startswith(t) and v[pos]==a.lower()]
                n[match]+=1
            reason=', '.join(str(k)+' × '+q for q,k in n.items()if k)
            stats[style]+=1
            stats.update(n)
            lines.append([suite,name,i,x["id"],int(bool(x.get("hit"))),style,reason,u,v])
    if lines or not partial:
        for k,h in ((left,old),(right,new)):
            d=get(B/(prefix+k)/rel)
            assert hashlib.sha256(d['timeline_panel'].encode()).hexdigest()==h['hash']
            if k==left:code=d['code_panel']
            else:assert code==d['code_panel']
    assert (old['hash']!=new['hash'])==bool(lines),name
    if lines:
        stats["changed"]+=1
        stats["changed "+suite]+=1
    return stats,lines
if __name__=="__main__":
    jobs=[(prefix,f.relative_to(B/(prefix+right)))for prefix in ("","examples-","generated-")for f in files(prefix+right)]
    if not partial:assert all(len(files(prefix+left))==len(files(prefix+right)) for prefix in ("","examples-","generated-"))
    stats=Counter()
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    w.writerow("suite file element mark hit style reason old new".split())
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)),mp_context=multiprocessing.get_context("fork")) as pool:
        for values,lines in pool.map(check,jobs,chunksize=4):
            stats.update(values)
            w.writerows(lines)
    print(stats,file=sys.stderr)
