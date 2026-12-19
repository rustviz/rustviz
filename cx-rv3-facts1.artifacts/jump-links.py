"""Reconcile changed claims by MIR occurrence and actual cited binding.

Keep alternatives with the same occurrence separate. Emit the set to
replay against book-controls.py --also-stated. This script grants no
credit and makes no changes to the ledger.
"""
from collections import Counter, defaultdict
import json,sys,re

events=defaultdict(set)
counts=Counter()
normalized=lambda s: re.sub(r"(#occ-\d+-)\d+$",r"\1",s)
for line in open(sys.argv[1]):
    d=json.loads(line)
    if "claim" in d:
        assert d["before"]!=d["after"]
        why="adjacent words"
    else:
        p=d['before'][0]
        matches=[q for q,_,_ in d["after"] if p["indices"]==q["indices"]]
        if len(matches)>1:
            matches=[q for q in matches if q["reason"]==p["reason"]]
        q,=matches
        fields=set(k for k in p if p[k]!=q[k])
        assert fields<={"reason","cites","via"} and d["index"] in q["indices"]
        for c in p["cites"]+q["cites"]:
            assert c["hit"] and all(c["quotes"])
        if p["reason"]==q["reason"]:
            assert fields=={"cites"}
            changed={k for t,h in zip(p["cites"],q["cites"],strict=True) for k in t if t[k]!=h[k]}
            if changed=={"id"}:
                assert all(normalized(t["id"])==normalized(h["id"])
                           for t,h in zip(p["cites"],q["cites"],strict=True))
                why="occurrence suffix"
            else:
                assert changed<={"explain","brief","quotes"} and changed
                why=" + ".join(sorted(changed))
        else:
            assert fields=={"cites","reason","via"}
            first,=p["cites"]
            assert first["bindings"]
            for after in q["cites"]:
                for k in ("role","binding","bindings","symbols","column","connection"):
                    assert first[k]==after[k],(d["program"],k,first,after)
            why=p["reason"]+" -> "+q["reason"]
    counts[why]+=1
    events[d["program"],d["body"],d["index"]].add(why)
for (name,b,i),what in sorted(events.items()):
    suite=name.partition("/")[0] if name.startswith(("book/","combos/")) else "corpus"
    print(suite,"stated","stated",name,b,i," / ".join(sorted(what)),sep="\t")
print("affected events",len(events),"links",sum(counts.values()),file=sys.stderr)
for k,n in sorted(counts.items()):print(n,k,file=sys.stderr)
