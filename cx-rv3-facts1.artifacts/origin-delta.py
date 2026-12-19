"""Check both words, mark order, reachability and source for changes to loan ends."""
from read import *
from collections import Counter
import csv,re,hashlib,multiprocessing
from concurrent.futures import ProcessPoolExecutor
sys.path.insert(0,"scripts")
from rv3_words import clauses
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
    meta=None
    for (i,x),(j,y) in zip(old['list'],new['list'],strict=True):
        assert i==j and x["id"]==y["id"] and bool(x.get("hit"))==bool(y.get("hit")),(name,i,j)
        stats['marks']+=1
        for style,u,v in zip(('explain','brief'),x['words'],y['words'],strict=True):
            if u==v:continue
            assert u and v,(name,i,u,v)
            if meta is None:
                d=get(B/(prefix+right)/rel)
                meta=[r for r in d["audit"]["records"] if r["panel"]=="timeline"]
            tags=[]
            if "ends" in v and "on both paths" in v and "guard" in v:
                tags.append("guard on own field, two exit proofs")
            if re.search(r"When \w+ returns (None|Some), ",v):
                tags.append("receiver result at tested edge")
            if "ends" in v and re.search(r"When [(].+[)] on L[0-9]+ is (true|false), ",v):
                tags.append("deciding comparison")
            if "immutable borrow of " in v:
                if "for the call to " in v:tags.append("receiver method")
                if re.search(r"for \w+ in [\w:]+ ends",v):tags.append("callee and parameter")
                if re.search(r"for \w+\[[^]]+\] ends",v):tags.append("indexed operand")
                if re.search(r"from L[0-9]+ ends",v):tags.append("earlier issue")
            if "ends" in u and u.count("ends")>v.count("ends") and not tags:
                tags.append("loan end moved to its decision")
            if not tags:tags.append("review")
            stats[style]+=1
            stats.update(tags)
            lines.append([suite,name,i,x["id"],int(bool(x.get("hit"))),style,', '.join(tags),u,v])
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
