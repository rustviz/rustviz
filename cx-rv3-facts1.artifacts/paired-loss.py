"""All credits lost when a fixed reader is run on two sets of panels.
Compare citations to current targets independently of what got credit.
Keep the entire old claim, both old and current styles and new locations.
This is an audit of differences. It never changes a coverage decision.
"""
import gzip,json,sys
from collections import Counter
from links.evidence import records,citations
from observe_case import rb,base,pointer_targets

before,after,tag,save=sys.argv[1:]
cnt=Counter()
programs=set()
reasons=Counter()
def context(cite,targets):
    same=[]
    near=[]
    exact=[]
    for m in targets:
        data=dict(id=m.id,column=m.column,role=m.role,line=m.line,hit=m.hit,lane=m.lane,
                  binding=m.binding and (m.binding.body,m.binding.local),text=m.words)
        if m.id==cite["id"]:same.append(data)
        elif m.line==cite["at"] and m.column==cite["column"]:near.append(data)
        if all(all(q in text for q in quotes) for text,quotes in zip(m.words,cite["quotes"],strict=True)):
            exact.append(data)
    return dict(same_id=same,same_line_column=near,exact_quotes=exact)

root=base/tag
with gzip.open(base/(save+".jsonl.gz"),"wt") as out:
    for a,b in zip(records(before),records(after),strict=True):
        name=a["program"]
        assert name==b["program"] and a["compiler"]==b["compiler"]
        cnt["files"]+=1
        targets=None
        for old,new in zip(a["events"],b["events"],strict=True):
            cnt["events"]+=1
            assert all(old[k]==new[k] for k in ("body","index","k","place","at","to","line","lane"))
            if old["result"]==new["result"]:continue
            if old["result"]=="missing" and new["result"]=="stated":
                cnt["newly stated"]+=1
                continue
            assert old["result"]=="stated" and new["result"]=="missing",(name,old,new)
            cnt["newly missing"]+=1
            programs.add(name)
            if targets is None:
                d=rb.Drawing(root,root/(name+".z"))
                targets=[t.m for t in pointer_targets(d) if t.m.hit]
            diff=[]
            for claim in citations(a,old):
                reasons[claim["reason"]]+=1
                changes=[context(c,targets) for c in claim['cites']]
                cnt["links"]+=1
                if all(c["exact_quotes"] for c in changes):cnt["links with all old quotes somewhere"]+=1
                if all(c["same_id"] for c in changes):cnt["links with all old IDs"]+=1
                diff.append(dict(before=claim,now=changes))
            assert diff
            print(json.dumps(dict(program=name,event=old,delta=diff),ensure_ascii=False),file=out)
cnt["affected programs"]=len(programs)
print(dict(cnt))
print(reasons.most_common())
