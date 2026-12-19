"""Both styles and rows for every change in the replacement pass.
The attachment/word audit and svg controls run separately. This is
a comparison only and uses the producer's log to account for evidence."""
from read import *
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import csv,re,hashlib,multiprocessing
left,right=sys.argv[1:3]
partial=sys.argv[3:]==["--partial"]
origins=sys.argv[3:]==["--origins"]
B=Path(os.environ["RUNDIR"])/"big"
def facts(d,changed=None):
    rows=d["audit"]["records"]
    def identity(q,f):
        return (q["panel"],q["node"],q["body"],q["mark"],q["witness"],
                json.dumps(f,sort_keys=True))
    def key(q):
        f=q["fact"]
        if changed and identity(q,f) in changed:
            related=f["label"]["Related"]
            i=related["original"]
            target=rows[i]
            assert target["id"]==i and target["body"]==q["body"] and target["fact"]["kind"]!="Caption"
            # The previous and new sequence can assign different indices.
            # Compare the exact target and the contextual prefix. Resolve
            # the original text of *each* copy on both sides.
            changes=[]
            for style in ["explain","brief"]:
                text=related[style]
                tail=target[style]
                assert text==q[style]
                assert text.casefold().endswith(tail.casefold()),(q["mark"],text,tail)
                assert text[-len(tail)+1:]==tail[1:]
                changes.append(text[:-len(tail)])
            f={"derived":key(target),"prefix":changes,"reason":related["reason"]}
        return identity(q,f)
    return Counter(map(key,rows))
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
                if rows:
                    before=facts(d)
                    prior=d
            else:
                assert code==d['code_panel']
                if rows:
                    after=facts(d)
                    if origins and before!=after:
                        # Never ignore an unmatched fact. Only derived
                        # captions may differ, with identical parent proof.
                        minus,plus=before-after,after-before
                        assert minus.total()==plus.total()
                        for row in (minus+plus):
                            f=json.loads(row[-1])
                            assert f["kind"]=="Caption" and "Related" in f["label"]
                        assert facts(prior,minus)==facts(d,plus),name
                        stats["changed related captions"]+=minus.total()
                        stats["files with changed related captions"]+=1
                        print("Related",name,list(minus.elements()),list(plus.elements()),file=sys.stderr)
                    else:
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
