"""Account for each changed widget and match the selected loan to the
raw loan set. This is a change audit, separate from the independent ledger.
"""
from observe_case import base, rb, Body, pointer_targets, only
from read import files, get, ET, html
from rv3_receivers import receivers
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import csv,json,multiprocessing,os,sys,re


def location(p):
    return "bb{}[{}]".format(*p)


def native(d,records,links):
    kinds=Counter()
    loans={}
    for r in records:
        owner=r["body"]
        raw=d.bodies[owner]
        f=r["fact"]
        key=f["kind"]
        spec=None
        if key in ("Activate","Reserve"):
            spec=f["loan"]["index"]
        elif key in ("Relay","Result") and (link:=r.get("interval")) and "Receiver"in link["limit"] and link["loan"]["kind"]=="Mutable":
            spec=link["loan"]["index"]
            assert any(w==owner and n==spec for w,n in links[r["mark"]]),(r["mark"],links)
            key="next on iterator" if "Iterator" in link["limit"]["Receiver"]["on"] else "method on result"
        elif key=="Access" and "Pending"in f["access"]:
            spec=f["access"]["Pending"]["loan"]
        elif key=="Access" and f["access"].get("CheckedLoan",{}).get("reserved"):
            spec=f["access"]["CheckedLoan"]["loan"]
        elif key=="Handoff" and (parcel:=f["delivery"]["parcel"]) and set(parcel)&{"Invocation","Writer"}:
            h=f["delivery"]
            if not isinstance(h["origin"],dict) or "Borrow" not in h["origin"]:
                continue
            candidates=[v for v in raw["loans"] if location(v["at"]) in (h["read"],h["reborrow"]) and v.get("activate")]
            if len(candidates)!=1:
                continue
            spec=candidates[0]["loan"]
            key=next(iter(parcel))
        else:
            continue
        t=only(x for x in raw["loans"] if x["loan"]==spec)
        assert t and "TwoPhaseBorrow"in t["kind"],(d.name,r["mark"],t)
        loc=t.get("activate")
        if loc:
            call=raw["blocks"][loc[0]]
            name=call.get("callee") if call.get("end")==loc else None
        else:
            name=None
        if key in ("Activate","Reserve"):
            assert location(t["at"])==f["loan"]["issue"],(t,f)
        loans[owner,spec]=[owner,spec,t["at"],loc,t["place"],t["store"],name]
        kinds[key]+=1
    return sorted(kinds),list(loans.values())


def measure(job):
    old,new,name=job
    a,b=[get(base/tag/name) for tag in [old,new]]
    if a["timeline_panel"]==b["timeline_panel"] and a["code_panel"]==b["code_panel"]:
        return old,False,[]
    assert a["code_panel"]==b["code_panel"],(old,name)
    x,y=[rb.Drawing(base/tag,base/tag/name) for tag in [old,new]]
    assert x.name==y.name and x.source==y.source and x.bodies==y.bodies
    links=defaultdict(set)
    targets=list(pointer_targets(y))
    for owner,raw in y.bodies.items():
        body=Body(y,raw,targets)
        receivers(body)
        for occurrences,citations,reason in body.conclusions:
            for q in citations:
                for i in occurrences:
                    if "loan"in body.events[i]:
                        links[y.marks[q[0]].id].add((owner,body.events[i]["loan"]))
    groups=defaultdict(list)
    for r in b["audit"]["records"]:
        groups[r["node"]].append(r)
    slots=defaultdict(list)
    for i,q in enumerate(y.marks):
        slots[q.id].append(i)
    def words(e):
        return [html.unescape(e.get(k,"")) for k in ("data-tooltip-text","data-tooltip-brief")]
    rows=[]
    for n,(p,q) in enumerate(zip(x.panel.iter(),y.panel.iter(),strict=True)):
        mid=q.get("data-rv-id")
        assert p.get("data-rv-id")==mid
        if words(p)==words(q):
            continue
        kinds,evidence=native(y,groups[n],links)
        assert kinds,(x.name,n,mid,words(p),words(q),list((r["fact"]["kind"],r["explain"])for r in groups[n]))
        assert all(r["mark"]==mid for r in groups[n])
        placements=[y.marks[i] for i in slots[mid] if y.marks[i].words==words(q)]
        hits=[m.hit for m in placements if m.hit]
        reason="+".join(kinds)
        rows.append([old,new,x.name,",".join(map(str,sorted({z[0] for z in evidence}))),q.get("data-rv-line",""),n,mid,
                     len(placements),*(hits[0] if hits else ["",""]),reason,
                     json.dumps(evidence,ensure_ascii=False,separators=(',',':')),
                     *words(p),*words(q)])
    assert rows,(x.name,len(rows))
    return old,True,rows


if __name__=="__main__":
    out,old,new=sys.argv[1:]
    jobs=[]
    for prefix in ("","examples-","generated-"):
        a,b=prefix+old,prefix+new
        names=[f.relative_to(base/a) for f in files(a)]
        assert names and names==[f.relative_to(base/b) for f in files(b)]
        jobs.extend((a,b,name)for name in names)
    counts=Counter()
    with Path(out).open("w") as f,ProcessPoolExecutor(
            int(os.getenv("JOBS",4)),mp_context=multiprocessing.get_context("fork")) as pool:
        w=csv.writer(f,delimiter="\t",lineterminator="\n")
        w.writerow(["old","new","file","body","line","node","id","placements","x","y",
                    "reason","events","old Explain","old Brief","Explain","Brief"])
        for tag,changed,rows in pool.map(measure,jobs,chunksize=5):
            counts[tag,"figures"]+=1
            counts[tag,"changed"]+=int(changed)
            counts[tag,"marks"]+=len(rows)
            for row in rows:
                counts[tag,row[10]]+=1
                w.writerow(row)
    for key,n in sorted(counts.items()):
        print(*key,n)
