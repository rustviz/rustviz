"""Both styles and rows for every change in the replacement pass.
The attachment/word audit and svg controls run separately. This is
a comparison only and uses the producer's log to account for evidence."""
from read import *
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import csv,re,hashlib,multiprocessing
left,right=sys.argv[1:3]
partial=sys.argv[3:]==["--partial"]
B=Path(os.environ["RUNDIR"])/"big"
def facts(d):
    return Counter((q["panel"],q["node"],q["body"],q["mark"],q["witness"],
                    json.dumps(q["fact"],sort_keys=True))for q in d['audit']['records'])
def check(p):
    prefix,rel=p
    suite=prefix[:-1]or(rel.parts[0] if rel.parts[0]in("book","combos")else "corpus")
    name=str(rel)[:-2]
    old,new=[get(B/("hit-"+prefix+k)/rel)for k in (left,right)]
    stats=Counter(programs=1)
    rows=[]
    for (i,x),(j,y) in zip(old['list'],new['list'],strict=True):
        assert i==j and x["id"]==y["id"] and bool(x.get("hit"))==bool(y.get("hit")),(name,i,j)
        stats['marks']+=1
        for style,u,v in zip(('explain','brief'),x['words'],y['words'],strict=True):
            if u==v:continue
            assert u and v,(name,i,u,v)
            tags=[]
            if "reassignment, "in v:
                tags.append("ordered reassignments")
            if "Box destructor for the old value" in v:
                tags.append("old Box")
            if "holds the new " in v:
                tags.append("new field value")
            if "old value in" in v.lower() and "old value in" not in u.lower() and not tags:
                tags.append("old occupant")
            if not tags:
                tags.append("drop before write")
            stats[style]+=1
            stats.update(tags)
            rows.append([suite,name,i,x["id"],int(bool(x.get("hit"))),style,', '.join(tags),u,v])
    if rows or not partial:
        for k,h in ((left,old),(right,new)):
            d=get(B/(prefix+k)/rel)
            assert hashlib.sha256(d['timeline_panel'].encode()).hexdigest()==h['hash']
            if k==left:
                code=d['code_panel']
                if rows:before=facts(d)
            else:
                assert code==d['code_panel']
                if rows:
                    after=facts(d)
                    assert before==after,(name,list((before-after).elements())[:2],list((after-before).elements())[:2])
                    stats["compared records on changed programs"]+=before.total()
    assert (old['hash']!=new['hash'])==bool(rows),name
    if rows:
        stats["changed"]+=1
        stats["changed "+suite]+=1
    return stats,rows

if __name__=="__main__":
    prefixes=("","generated-")if partial else("","examples-","generated-")
    jobs=[(prefix,f.relative_to(B/(prefix+right)))for prefix in prefixes for f in files(prefix+right)]
    if not partial:assert all(len(files(prefix+left))==len(files(prefix+right)) for prefix in prefixes)
    stats=Counter()
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    w.writerow("suite file element mark hit style reason old new".split())
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)),mp_context=multiprocessing.get_context("fork"))as pool:
        for values,lines in pool.map(check,jobs,chunksize=4):
            stats.update(values)
            w.writerows(lines)
    print(stats,file=sys.stderr)
