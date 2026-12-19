"""Account for panel and pointer changes separately."""
from read import *
from collections import Counter
import re,hashlib,csv,multiprocessing
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
left,right=sys.argv[1:3]
parts=sys.argv[3:]==["--parts"]

def projected(a,b,y):
    st=b['stored']
    payload=st['source']['Payload']
    assert payload['iterator'] and payload['variant']=='Some' and not payload['question']
    assert st["mode"] in ("Copy","Move") and st["input"]==payload["selected"]
    path=st["input"]["projection"]
    assert path[:2]==[dict(downcast=1),dict(field=0)]
    words=[y[k] for k in ("explain","brief")]
    if payload.get('pair'):
        index,behind=payload['pair']
        assert index in (0,1) and not behind and path[2:]==[dict(field=index)]
        if a.get('stored'):
            assert a==b and st["mode"]=="Copy"
            reason="state the type of the field copied"
        else:
            reason="pair binding and "+st["mode"]
        assert all(("the pair’s "+("first","second")[index]+" field.") in s for s in words)
    elif payload.get('nested'):
        assert not a.get("stored")
        assert path[2:]==[dict(field=i)for i in payload["nested"]]
        reason="nested pair and "+st["mode"]
        assert all(" field of the pair’s " in s for s in words)
    else:
        assert not a.get("stored")
        assert 'pointee' in payload and st["mode"]=="Copy" and path[2:]==['deref']
        reason="read through the reference"
        assert all("copied through the iterator’s next reference." in s for s in words)
    assert all(("copied" if st["mode"]=="Copy" else "moved") in s for s in words)
    return reason,st

old_cue="When one iterator ends and another yields an item, "
new_cue="When this iterator yields an item after another ends, "
def explain(x,y):
    assert x['mark']==y['mark'] and x['fact']['kind']==y['fact']['kind']
    if all(x[k].replace(old_cue,new_cue)==y[k] for k in ('explain','brief')):
        return 'order of the two loops',None
    a=x['fact'];b=y['fact']
    if b['kind']=='Caption' and 'Related' in b['label']:
        return 'companion field caption',b['label']
    assert a['kind']=='Store' and a['dest']==b['dest'] and a['origin']==b['origin'],(x['mark'],x['explain'],y['explain'])
    if parts:
        return projected(a,b,y)
    st=b['stored']
    payload=st['source']['Payload']
    assert payload['iterator'] and payload['variant']=='Some' and not payload.get('pair') and not payload['question']
    assert all('iterator’s next ' in y[k] for k in ('explain','brief'))
    if not a.get('stored'):
        return 'loop binding and '+st['mode'],st
    assert a==b,(x['mark'],a,b)
    if b['origin']=='OwnedString' and st['mode']=='Move':
        assert all('String moved' in y[k]for k in ('explain','brief')) and 'owns' in y['explain']
        return 'state the owned String',st
    assert st['mode']=='Copy' and all('copy of the iterator’s next '+y['result_type'] in y[k] for k in ('explain','brief'))
    return 'state the type copied',st

def sha(s):
    return hashlib.sha256(s.encode()).hexdigest()
def read_mode(k,rel):
    d=get(B/k/rel)
    h=get(B/('hit-'+k)/rel)
    assert sha(d["timeline_panel"])==h['hash'],k
    return d,h
def check(p):
    family,rel=p
    name=str(rel)[:-2]
    (u,a),(v,b)=(read_mode(family+k,rel) for k in (left,right))
    stats=Counter(files=1)
    lines=[]
    if u["timeline_panel"]!=v["timeline_panel"] or u['code_panel']!=v['code_panel']:
        stats["panel"]=1
        assert u["code_panel"]==v["code_panel"]
        def group(d):
            out=collections.defaultdict(list)
            for r in d['audit']['records']:
                out[r["body"],r["witness"],r["fact"]["kind"],r["mark"]].append(r)
            return out
        old,new=group(u),group(v)
        for key in sorted(old.keys()|new.keys(),key=str):
            if key[2]=='Handoff' and not new[key]:
                x,=old[key]
                store=key[:2]+('Store',key[3])
                y,=new[store]
                assert x['explain']=='This copies the yielded immutable reference into x.'
                assert all('immutable reference copied from the iterator’s next item.' in y[k]for k in ('explain','brief'))
                why='copy folded into the receipt on this very occurrence'
                stats[why]+=1
                lines.append([name,"merged",*key,why,x["explain"],y["explain"],x["brief"],y["brief"],json.dumps(x["fact"],ensure_ascii=False,separators=(",",":"))])
                continue
            assert len(old[key])==len(new[key]),(name,key,len(old[key]),len(new[key]))
            for x,y in zip(old[key],new[key],strict=True):
                if (x['explain'],x['brief'])==(y['explain'],y['brief']):continue
                why,proof=explain(x,y)
                stats[why]+=1
                lines.append([name,"record",*key,why,x["explain"],y["explain"],x["brief"],y["brief"],json.dumps(proof,ensure_ascii=False,separators=(",",":"))])
        if not lines:stats["metadata only"]+=1
    for (i,x),(j,y) in zip(a["list"],b["list"],strict=True):
        assert i==j and x["id"]==y["id"] and bool(x.get("hit"))==bool(y.get("hit")),(name,i,j,x,y)
        if x['words']==y['words']:continue
        assert all(y['words'])
        stats["hover program"]=1
        assert all("iterator’s next " in w or new_cue in w or parts and "the pair’s " in w for w in y["words"]),(name,x,y)
        why="ordered loop cue" if all(old.replace(old_cue,new_cue)==new for old,new in zip(x['words'],y['words'])) else "operation on yielded item"
        stats[why]+=1
        lines.append([name,"reachable" if x.get("hit") else "overlay","","","",x["id"],why,
            x["words"][0],y["words"][0],x["words"][1],y["words"][1],""])
    assert bool(stats["panel"])==bool(lines),(name,stats)
    return stats,lines
if __name__=='__main__':
    jobs=[(base,f.relative_to(B/(base+left)))for base in ("","examples-","generated-")for f in files(base+left)]
    c=Counter()
    w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    w.writerow(["program","view","body","cut","kind","mark","reason","explain before","explain after","brief before","brief after","proof"])
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)),mp_context=multiprocessing.get_context("fork")) as pool:
        for stats,lines in pool.map(check,jobs,chunksize=5):
            w.writerows(lines)
            c.update(stats)
    print(c,file=sys.stderr)
