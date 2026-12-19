"""Account for every diagnostic from order61.py without suppressing any.
These diagnostic rows come from the producer. Re-find the loan, exact
edges, place, activation, and operand in the independent compiler export.
Also quote the standalone nll dump and complete visible tooltip.
"""
from pathlib import Path
from collections import deque,Counter
import os,json,zlib,sys,re
base=Path(os.environ["RUNDIR"])/"big"
def getraw(x):
    name=x["program"]
    data=(base/x['v']/(name+'.rustc')).read_bytes()
    raw,=[a for a in map(json.loads,zlib.decompress(data).splitlines()) if a["body"]==x['uid'][0]]
    return raw
def cfg(raw):
    def successors(b):
        return [j for j,_ in b["targets"] if not raw["blocks"][j]["cleanup"]]
    return {n:successors(b) for n,b in enumerate(raw["blocks"])}
def route(graph,start,dest):
    q=deque([(start,)])
    seen=set()
    while q:
        s=q.popleft()
        if s[-1]==dest:return s
        if s[-1] in seen:continue
        seen.add(s[-1])
        q.extend((*s,n) for n in graph[s[-1]])
def loc(txt):
    return [list(map(int,m)) for m in re.findall(r"bb(\d+)\[(\d+)\]",txt)]

from read import get

def points(file):
    bb=None
    result={}
    for text in file.read_text().splitlines():
        m=re.fullmatch(r"    bb(\d+)(?: \(cleanup\))?: \{",text)
        if m:
            bb,idx=int(m[1]),0
        elif text=="    }":
            bb=None
        elif bb is not None and re.match(r"^        \S",text):
            op=text.split("//",1)[0].strip()
            if op:
                result[(bb,idx)]=op
                idx+=1
    return result
def unique(seq):
    v,=seq
    return v
def examine(x,root):
    r=getraw(x)
    name=Path(x["program"]).stem
    file=root/(name+"."+r["name"].replace("::","-")+".nll.0.mir")
    pts=points(file)
    graph=cfg(r)
    hits=get(base/("hit-"+x["v"])/(x["program"]+".z"))
    m=unique(t for _,t in hits["list"] if t["id"]==x["mark"])
    assert m["hit"] and 0<=m["words"][0].find(x["a"])<m["words"][0].find(x["b"])
    loan_id=x["uid"][3]
    loan=r["loans"][loan_id]
    issue=loan["at"]
    assert loan["loan"]==loan_id and issue==unique(loc(x["uid"][4]))
    begin=loc(x["begin"])[0]
    end,to=loc(x["end"])
    events=r["events"]
    last=unique(e for e in events if e["k"]=="LoanEnd" and e["at"]==end
                and e["successor"]==to and e["loan"]==loan_id)
    assert not last["imaginary"] and last["place"]==loan["place"]
    if to[0]!=end[0]:
        assert to[0] in graph[end[0]] and to[1]==0 and r["blocks"][end[0]]["end"]==end
    else:
        assert to[1]==end[1]+1
    def path(u,v):
        return route(graph,u[0],v[0])
    important=[issue,end,begin]
    info={}
    if x["kind"]=="Borrow":
        assert "activate" not in loan and issue==begin and loan["kind"]=="Shared"
        assert "stops tracking a possible immutable borrow" in x["a"]
        assert "immutable borrow" in x["b"] and "starts here" in x["b"]
        assert to[0]==issue[0] and to[1]<issue[1] and path(issue,end)
        info["cycle"]=(*path(issue,end),issue[0])
        conclusion="end on entry to next pass precedes that pass's new issue"
    else:
        assert x["kind"]=="Activate" and begin==loan["activate"]
        assert path(issue,begin) and path(issue,end)
        saved=loan["store"]
        use=unique(e for e in events if e["k"]=="Move" and e["at"]==begin and e["place"]==saved)
        info["saved_receiver"]=saved
        info["input"]=use["ordinal"]
        info["to_activation"]=path(issue,begin)
        info["to_end"]=path(issue,end)
        if not path(to,begin):
            assert not path(begin,end)
            assert "?" in x["a"] and "?" in x["b"] and "succeed" in x["b"]
            assert "early exit" in x["a"] or "fails" in x["a"]
            before=info["to_activation"]
            alternative=info["to_end"]
            common=next(j for j,(l,h) in enumerate(zip(before,alternative)) if l!=h)
            fork=before[common-1]
            at=r["blocks"][fork]["end"]
            assert "switch" in r["blocks"][fork] and "switchInt(" in pts[tuple(at)]
            important.append(at)
            info["fork"]=at
            conclusion="argument takes the residual edge or reaches the call on success"
        else:
            assert issue[0]==end[0] and issue[1]<end[1]
            assert not path(begin,end) and "tracking" in x["a"] and "lifetime continues" in x["a"]
            assert "prepared earlier" in x["b"] and loan["place"]["projection"]==["deref"]
            write=unique(e for e in events if e["k"]=="Assignment" and e["at"]==end)
            assert write["place"]==dict(local=loan["place"]["local"],projection=[])
            assert write["place"]["local"]!=saved["local"]
            info["replaced"]=write["place"]
            conclusion="binding overwritten after reservation, call still consumes the saved receiver"
    verify={f"bb{j}[{k}]":pts[j,k] for j,k in important}
    return dict(program=x["program"],body=x["uid"][0],loan=loan_id,mark=x["mark"],hit=m["hit"],
                text=m["words"],reason=conclusion,compiler=file.name,mir=verify,end=(end,to),**info)

rows=Counter()
for item in map(json.loads,(base/sys.argv[1]).open()):
    try:
        data=examine(item,base/(sys.argv[2]+"-order-mir"))
    except Exception:
        print(item["program"],item["uid"],file=sys.stderr)
        raise
    rows[data["reason"]]+=1
    print(json.dumps(data,ensure_ascii=False))
print("judged",sum(rows.values()),rows,file=sys.stderr)
