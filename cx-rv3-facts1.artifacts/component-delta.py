"""Compare all text, mark membership and logged fact changes for the
component pass. The independent words and compiler checks run separately.
This comparison reports all changes, even an addition or a deletion.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import csv,hashlib,multiprocessing
B=Path(os.environ["RUNDIR"])/"big"
before,after=sys.argv[1:3]
partial=sys.argv[3:]==["--partial"]
inventory=sys.argv[3:]==["--inventory"]

def tags(row,doc):
    out=[]
    f=row['fact']
    if f["kind"]=="Caption":
        ref=f["label"].get("Related")
        if not ref:
            return ["caption"]
        q=doc[ref["original"]]
        assert q["id"]==ref["original"] and q["body"]==row["body"] and q["fact"]["kind"]!="Caption"
        out.append("same underlying event")
        row=q
        f=row["fact"]
    if f["kind"]!="Access":
        out.append(f["kind"])
    elif row.get("one_moved"):
        out.append("exclusive pattern binding")
    elif row.get("retained_box"):
        out.append("field move retains Box allocation")
    elif "labelled block" in row["evidence"]:
        out.append("labeled block exit")
    elif row.get("exclusive_moves"):
        out.append("alternative reaching moves")
    elif row.get("conditional_field"):
        out.append("conditional second move")
    elif row.get("moved_elements"):
        out.append("multiple component moves")
    elif row.get("real_partial"):
        out.append("component moved on this path")
    elif "BoxContents" in f.get("access",{}):
        out.append("Box contents on this path")
    elif "ArmValue" in f.get("access",{}):
        out.append("intact value on this arm")
    elif f.get("readable_fields"):
        out.append("readable components")
    elif "Partial" in f.get("access",{}):
        out.append("definite component")
    elif "PartMoved" in f.get("access",{}):
        out.append("possible component")
    elif "Read" in f.get("access",{}):
        out.append("value retained")
    else:
        out.append(str(f["access"])[:65])
    return out

def summarize(rec):
    return tuple((x["body"],x["node"],x["panel"],x["mark"],x["witness"],
                 json.dumps(x["fact"],sort_keys=True)) for x in rec)

def trial(job):
    pre,rel=job
    name=str(rel)[:-2]
    suite=pre[:-1]or(rel.parts[0] if rel.parts[0]in("book","combos")else "corpus")
    roots=[pre+tag for tag in (before,after)]
    a,b=[get(B/("hit-"+tag)/rel)for tag in roots]
    stats=Counter(programs=1)
    changed=[]
    old_hits,new_hits=map(lambda h:dict(h["list"]),(a,b))
    assert len(old_hits)==len(a["list"]) and len(new_hits)==len(b["list"])
    for i in sorted(old_hits.keys()|new_hits.keys()):
        u=old_hits.get(i)
        v=new_hits.get(i)
        if u is None or v is None:
            assert inventory,(name,i,u,v)
            stats["newly worded" if u is None else "silenced"]+=1
            empty={"id":(u or v)["id"],"words":["",""]}
            u=u or empty
            v=v or empty
        else:
            assert u["id"]==v["id"],(name,i,u["id"],v["id"])
            assert bool(u.get("hit"))==bool(v.get("hit")),(name,i,u,v)
        stats["marks"]+=1
        if u["words"]!=v["words"]:
            changed.append((i,u,v))
    records=[]
    receipts=[]
    if changed or a['hash']!=b['hash'] or not partial:
        docs=[get(B/tag/rel)for tag in roots]
        assert docs[0]["code_panel"]==docs[1]["code_panel"],name
        for h,d in zip((a,b),docs):
            assert hashlib.sha256(d["timeline_panel"].encode()).hexdigest()==h["hash"]
    if a['hash']!=b['hash'] and not changed:
        stats["only proof attributes"]+=1
        receipts.append(("no text change",name))
    if changed:
        if new_hits.keys()!=old_hits.keys():
            for doc,hits,extra in [(docs[0],old_hits,new_hits),(docs[1],new_hits,old_hits)]:
                absent={extra[i]["id"] for i in extra.keys()-hits.keys()}
                absent_nodes=[n for n in ET.fromstring(doc["timeline_panel"]).iter()
                              if n.get("data-rv-id") in absent]
                assert len(absent)==len(absent_nodes)==len(extra.keys()-hits.keys()),(name,absent)
                assert not any(n.get("data-tooltip-text") or n.get("data-tooltip-brief")
                               for n in absent_nodes),(name,absent)
        stats["changed"]+=1
        stats["changed "+suite]+=1
        old,new=[d["audit"]["records"]for d in docs]
        stats["old records"]+=len(old)
        stats["new records"]+=len(new)
        ci,cj=Counter(summarize(old)),Counter(summarize(new))
        for direction,lost in (("-",ci-cj),("+",cj-ci)):
            for item in lost.elements():
                k=json.loads(item[-1])["kind"]
                stats[direction+k]+=1
                receipts.append((direction,name,*item))
        table=defaultdict(list)
        for q in new:
            table[q['mark']].append(q)
        for i,u,v in changed:
            matched=table[v["id"]]
            sig=sorted({tag for r in matched for tag in tags(r,new)})
            if not sig:
                sig=["missing record"]
            stats.update(sig)
            for style,left,right in zip(("explain","brief"),u["words"],v["words"],strict=True):
                if left==right:continue
                stats[style]+=1
                if not left or not right:
                    stats["addition" if not left else "removal"]+=1
                records.append((suite,name,i,v["id"],int(bool(v.get("hit"))),style,", ".join(sig),left,right))
    return stats,records,receipts

if __name__=="__main__":
    prefixes=("","generated-") if partial else ("","examples-","generated-")
    jobs=[(prefix,file.relative_to(B/(prefix+after)))for prefix in prefixes for file in files(prefix+after)]
    if not partial:
        assert all(len(files(p+before))==len(files(p+after))for p in prefixes)
    stats=Counter()
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    w.writerow("suite file element mark hit style reason old new".split())
    with (B/(after+"-components-receipts.jsonl")).open("w")as details:
        with ProcessPoolExecutor(int(os.environ.get("JOBS",3)),mp_context=multiprocessing.get_context("fork"))as pool:
            for data,rows,changes in pool.map(trial,jobs,chunksize=4):
                stats.update(data)
                w.writerows(rows)
                for item in changes: print(json.dumps(item,ensure_ascii=False),file=details)
    print(stats,file=sys.stderr)
    assert not stats["silenced"] and not stats["removal"] and not stats["missing record"]
