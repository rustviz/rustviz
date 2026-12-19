"""CP58 audit of changed claims in two observed ledgers.

Do not count a new event or permit a new credit here. Validate each
surviving quote, including alternatives, and emit a replay selection.
"""
from collections import Counter,defaultdict
import json,sys
events=defaultdict(set)
totals=Counter()
changes=Counter()
lost=set()

def check(key,proof):
    file,owner,index=key
    c,ids,words=proof
    assert index in c['indices'] and owner==c["body"]
    assert c["cites"] and len(c["cites"])==len(ids)==len(words)
    for hit,text in zip(c['cites'],words,strict=True):
        assert hit["hit"] and hit["role"] and hit['at'] and len(text)==2
        for pos,(quote,s) in enumerate(zip(hit["quotes"],text,strict=True)):
            assert len(quote)==hit[("explain","brief")[pos]][1] and quote
            assert all(x in s for x in quote)
    return c

for line in open(sys.argv[1]):
    q=json.loads(line)
    key=q["program"],q["body"],q["index"]
    if 'claim' in q:
        assert q['before']!=q['after']
        why="adjacent words"
    else:
        p=check(key,q['before'])
        if not q["after"]:
            print("lost claim",key,p['reason'],file=sys.stderr)
            lost.add(key)
            totals["stated to missing"]+=1
            continue
        options=[check(key,proof) for proof in q["after"]]
        keep=[c for c in options if c['reason']==p['reason'] and c["indices"]==p["indices"]]
        if keep:
            z,=keep
            assert {k for k in z if p[k]!=z[k]}=={"cites"}
            diff={k for x,y in zip(p["cites"],z["cites"],strict=True) for k in x if x[k]!=y[k]}
            assert diff and diff<={"quotes","explain","brief"},(key,diff)
            why="+".join(sorted(diff))
        else:
            z,=options
            transition=p['reason'],z['reason']
            changes[transition]+=1
            if transition in (("drop whole, rival siblings stated separately","drop whole"),
                ("lexical end on each arrival, rival siblings stated separately","lexical end on each arrival")):
                why="direct condition replaces reliance on the sibling"
            elif transition in (("scope end at written break","lexical end at a distinct exit"),
                                ("retained drop at written break","retained drop at a distinct exit")):
                assert len(z["cites"])>len(p["cites"])
                why="also identify the fallthrough end"
            elif transition==("lexical end on each arrival","scope end at written continue"):
                why="explicit continue end"
            elif transition==("selected field into pattern binding","transfer and source no longer usable"):
                why="source and transfer sufficient after attaching pattern"
            elif transition==("guard reference restricts the scrutinee","shared reference for selected guard binding"):
                assert sorted(p["indices"])==sorted(z["indices"])
                before,=p["cites"]
                after,=z["cites"]
                assert before["id"]==after["id"] and before["at"]==after["at"]
                for a,b in zip(before["quotes"],after["quotes"],strict=True):
                    assert a[1:]==b[1:]
                    assert b[0].lower().endswith(a[0].lower()) and b[0].startswith(("In the ","When Rust matches "))
                why="same guard and restriction, match the named binding on its path"
            elif z["reason"]=="formatting a pattern reference until the same return":
                assert p["reason"] in ("last direct use of current reference","formatting borrow to macro call return")
                why="joint end of formatting borrows"
            else:
                raise AssertionError((key,transition))
    totals[why]+=1
    events[key].add(why)

for (name,b,i),reasons in sorted(events.items()):
    family=name.split("/")[0] if name.startswith(("book/","combos/")) else "corpus"
    print(family,"stated","stated",name,b,i," / ".join(sorted(reasons)),sep="\t")
assert not lost.intersection(events)
print("affected",len(events),"lost",len(lost),"claims",sum(totals.values()),dict(totals),file=sys.stderr)
print(dict(changes),file=sys.stderr)
