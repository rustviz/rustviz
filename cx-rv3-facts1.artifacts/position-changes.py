"""Account for every changed panel byte, changed pointer sentence and
repaired position on the ordinary sets. Requires jump-delta and position-replay."""
from observe_case import *
from read import files,get
from rv3_calls import call
from rv3_positions import inputs,inspect
from concurrent.futures import ProcessPoolExecutor
import csv,html,json,re,xml.etree.ElementTree as ET

before,after,delta,examination=sys.argv[1:]
strip=re.compile(r' data-tooltip-(?:text|brief)="[^"]*"')
proofs=re.compile(r' data-rv-proofs="([^"]*)"')


def checked_ids(doc):
    records=doc["audit"]["records"]
    panels=list(ET.fromstring(doc["timeline_panel"]).iter())
    for i,e in enumerate(panels):
        data=e.get("data-rv-proofs","")
        for q in data.split():
            rid,*spans=q.split(":")
            assert len(spans)==2
            r=records[int(rid)]
            assert r["node"]==i and r["mark"]==e.get("data-rv-id")
            for span,attr,name in zip(spans,("text","brief"),("explain","brief"),strict=True):
                a,z=map(int,span.split("-"))
                words=html.unescape(e.get("data-tooltip-"+attr)).encode()
                assert words[a:z].decode()==r[name] and 0<=a<z<=len(words)
    return proofs.sub(lambda m:"["+ " ".join(v.split(":")[0] for v in m[1].split())+"]",
                      strip.sub("",doc["timeline_panel"]))


def panels(pair):
    a,b=pair
    assert a.name==b.name
    for suffix in (".map",".rustc"):
        assert a.with_suffix(suffix).read_bytes()==b.with_suffix(suffix).read_bytes(),(suffix,a)
    left,right=map(get,pair)
    assert left["code_panel"]==right["code_panel"]
    x,y=left["timeline_panel"],right["timeline_panel"]
    if x!=y:
        # The ranges after a changed phrase can shift even if the
        # mark and the order of the cited proofs stay identical.
        assert checked_ids(left)==checked_ids(right),a
    return x!=y


def why(old,slot,total,build,fn):
    if slot is None:
        return old.replace("argument 1 of "+fn,"the receiver of "+fn)
    if build and total==2:
        return old.replace(" as argument 2.",".")
    return re.sub(r"([Aa]rgument )"+str(slot+1)+r"\b",lambda m:m[1]+str(slot),old)


if __name__=="__main__":
    wanted=Counter()
    reports={}
    for line in open(examination):
        q=json.loads(line)
        if q["build"]==before:
            assert q["issue"]=="method input position" and q["reached"]
            k=(q["file"],q["mark"],q["style"])
            assert k not in reports
            reports[k]=q
        else:
            assert q["build"] not in (after,"generated-"+after,"examples-"+after)
    pairs=list(csv.DictReader(open(delta),delimiter="\t"))
    with ProcessPoolExecutor(int(os.getenv("JOBS",2))) as workers:
        for prefix in ("","examples-","generated-"):
            items=[[f.relative_to(base/(prefix+t)) for f in files(prefix+t)] for t in (before,after)]
            assert items[0]==items[1] and items[0]
            paths=[tuple(base/(prefix+t)/f for t in (before,after)) for f in items[0]]
            for (f,_),different in zip(paths,workers.map(panels,paths,chunksize=16),strict=True):
                counts[prefix+"checked"]+=1
                if different:
                    assert not prefix,f
                    wanted[str(f.relative_to(base/before))[:-2]]+=1
    assert set(wanted)=={e["program"] for e in pairs}
    out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    out.writerow("program mark body call input location method ordinal written arguments application expression".split())
    for e in pairs:
        file=e["program"]
        assert e["change"]=="words" and e["old_hit"]==e["hit"]=="1" and not e["details"]
        d=rb.Drawing(base/after,base/after/(file+".z"))
        inspect(d)
        assert not d.issues
        args=[]
        for style,k in enumerate(["explain","brief"]):
            q=reports.pop((file,e["mark"],style))
            fn,old,build,via,proved=q["why"]
            (owner,result,n,slot,total),=proved
            assert old==(slot or 0)+1
            assert e["old_"+k]==q["words"][style] and e["old_"+k]!=e[k]
            assert why(e["old_"+k],slot,total,build,fn)==e[k],e
            args.append((owner,result,n,slot,total,fn))
        assert args[0]==args[1]
        b=Body(d,d.bodies[owner],[])
        c=call(b,result)
        number,source=inputs(c)[n]
        event=b.events[n]
        assert number==slot and c.function==fn and event["ordinal"]==old and c.written[-1]=="method"
        text=lambda span:" ".join(d.source[span[0]:span[1]].decode().split())
        out.writerow([file,e["mark"],owner,result,n,"bb%d[%d]"%tuple(event["at"]),fn,
                      old,slot or "receiver",total-1,text(c.written),text(source)])
        counts[e["suite"],"targets"]+=1
    assert not reports
    print(counts,wanted,file=sys.stderr)
