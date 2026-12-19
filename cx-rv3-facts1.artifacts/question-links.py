"""Check every CP57 transition between old stated citations and the
new ones, using changed-claims.py on complete final SVG ledgers.
An actual loss must be explicit. This script can never grant credit."""
from collections import Counter,defaultdict
import json,re,sys

events=defaultdict(set)
totals=Counter()
lost=[]
groups=defaultdict(set)
stem=lambda text:re.sub(r"(#occ-\d+-)\d+$",r"\1",text)
arrival="lexical end on each arrival"

def compare(file,body,n,left,right):
    p,ids,words=left
    entries,=right
    q,newids,newwords=entries
    a,b=p["cites"],q["cites"]
    for claims,evidence,phrases in [(a,ids,words),(b,newids,newwords)]:
        assert claims and len(claims)==len(evidence)==len(phrases)
        for x,full in zip(claims,phrases,strict=True):
            assert x["hit"] and len(x["quotes"])==len(full)==2 and all(x["quotes"])
            assert all(s in w for sub,w in zip(x["quotes"],full) for s in sub)
    assert p["body"]==body==q["body"] and n in p["indices"] and n in q["indices"]
    fields={k for k in p if p[k]!=q[k]}
    if p["reason"]=="sibling storage ends, one sentence each" and q["reason"]==arrival:
        assert fields=={"indices","cites","reason"} and q["indices"]==[n]
        assert len(a)==len(p["indices"])==2
        # Under the original rule the nth sentence pair goes with
        # the nth sibling. Under the new rule each path into that end
        # has its own citation. Require the very same physical target.
        from_group=a[p["indices"].index(n)]
        groups[file,body,tuple(p["indices"])].add(n)
        for z in b:
            if z["position"]=="return ending storage":
                assert from_group["source"]==z["source"]==[]
            else:
                assert z["position"]=="instruction"
                assert from_group["source"]==p["indices"] and z["source"]==[n]
            assert {k for k in z if from_group[k]!=z[k]}<={"source","quotes","explain","brief"}
        return "split shared scope by arrival"
    if p["reason"]=="lexical end at a distinct exit" and q["reason"]==arrival:
        assert fields=={"reason","cites","via"} and len(a)==2 and len(b)==1
        assert [c["at"] for c in a]==[22,12] and p["via"]==[21,78] and n==74
        assert a[0]["binding"]==a[1]["binding"] and a[0]["binding"]
        assert {k for k in a[0] if a[0][k]!=b[0][k]}=={"quotes"}
        assert b[0]["quotes"][0]==["When ? succeeds, o goes out of scope."]
        return "scope separated from return by success label"
    assert fields=={"cites"}
    diff={k for l,r in zip(a,b,strict=True) for k in l if l[k]!=r[k]}
    if diff=={"id"}:
        assert all(stem(l["id"])==stem(r["id"]) for l,r in zip(a,b))
        return "occurrence suffix"
    if diff<={"quotes","explain","brief"}:
        assert diff
        return "+".join(sorted(diff))
    assert p["reason"]==arrival and n==695
    assert [c["at"] for c in a]==[4,19,9,12,14] and [c["at"] for c in b]==[4,6,9,12,14]
    for i,(l,r) in enumerate(zip(a,b)):
        if i==1:
            assert r["quotes"][0]==["When w.first()? fails, t goes out of scope."]
            assert l["source"]==[n] and not r["source"] and r["position"]=="return ending storage"
            assert l["binding"]==r["binding"] and l["bindings"]==r["bindings"]
            assert l["column"]==r["column"]=="t" and l["role"]==r["role"]=="dot"
        else:
            assert {k for k in l if l[k]!=r[k]}<={"quotes"}
    return "explicit return at L6 replaces shared brace at L19"


for line in open(sys.argv[1]):
    d=json.loads(line)
    key=d["program"],d["body"],d["index"]
    if "claim" in d:
        assert d["before"]!=d["after"]
        reason="adjacent words"
    elif not d["after"]:
        p=d["before"][0]
        assert p["reason"]==arrival and p["indices"]==[103]
        assert key==("try_after_fnonce_call_1136.rs",6,103)
        lost.append(key)
        totals["stated to missing"]+=1
        continue
    else:
        reason=compare(*key,d["before"],d["after"])
    totals[reason]+=1
    events[key].add(reason)
assert len(lost)==1
assert all(set(indices)==value for (_,_,indices),value in groups.items())
for (file,body,n),what in sorted(events.items()):
    family=file.split("/")[0] if file.startswith(("book/","combos/")) else "corpus"
    print(family,"stated","stated",file,body,n," / ".join(sorted(what)),sep="\t")
print("affected events",len(events),"claims",sum(totals.values()),"groups",len(groups),dict(totals),file=sys.stderr)
