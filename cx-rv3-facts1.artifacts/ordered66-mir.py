"""For every dot in the indirect write/end scan, check the literal
assignment (including projections), region/borrow issuer and outgoing edge
in a separate rustc dump. Then compare both readings at the physical dot.
No claim about completeness is made from the selecting proof records.
"""
from read import *
import runpy,re
from collections import Counter,defaultdict
D=runpy.run_path(str(Path(__file__).with_name("nll65-trace.py")))
B=Path(os.environ['B'])
bb=D['bb']

def steps(f,start,target):
    seen={}
    at=start
    while at not in seen and at in f.code:
        op=f.code[at]
        seen[f"bb{at[0]}[{at[1]}]"]=op
        if at==target:return seen
        k,i=at
        if (k,i+1) in f.code:
            at=k,i+1
        else:
            m=re.search(r" -> (?:\[(?:return|success|real): )?bb(\d+)\b",op)
            if not m:return
            at=int(m[1]),0

def inspect(x,tag):
    name=x["file"]
    p=D["locate"](name,tag)
    owners={v["body"]:v for v in map(json.loads,zlib.decompress(p.with_suffix('.rustc').read_bytes()).splitlines())}
    b=owners[x['body']]
    proofs=defaultdict(list)
    for r in get(p)["audit"]["records"]:proofs[r["mark"]].append(r)
    mark=x['subject']
    store,=[r for r in proofs[mark] if r['fact']['kind']=='IndirectWrite'and r['witness']==x['at']and r['body']==x['body']]
    assert store['fact']==x['fact']
    write=bb(re.search(r"bb\d+\[\d+\]",x["at"])[0])
    ptr=store["fact"]["slot"]
    assignment,=[e for e in b['events'] if e['k']=='Assignment'and tuple(e['at'])==write and e['place']==ptr]
    assert ptr["projection"] and not b['blocks'][write[0]]['cleanup']
    dumps=D['load'](name)
    method=b["name"].replace("::","-")
    if method not in dumps:
        method,=[k for k,source in dumps.items() if k.endswith("-"+method.split("-")[-1])
                 and D['reconcile'](b,name,source)]
    f=dumps[method]=D['Dump'](dumps[method])
    samples=[]
    separate=[]
    for q in proofs[mark]:
        if q["fact"]["kind"]!="End"or q["body"]!=x["body"]:continue
        edges=re.findall(r"Edge\((bb\d+\[\d+\]), (bb\d+\[\d+\])\)",q["witness"])
        assert edges
        # A single earlier read may have two explanations (e.g. one
        # on the unused path). Reject either if its edge follows the
        # store too. Do not resolve ambiguity by choosing loan numbers.
        steps_on_run=[steps(f,write,bb(a))for a,z in edges]
        if not any(steps_on_run):
            separate.append(dict(where=q["witness"],words=q["brief"],starts=[f.code[bb(a)]for a,z in edges]))
            continue
        assert len(edges)==1 and q["witness"].startswith('Edge(')
        e=q["fact"]["loan"]
        info,status=D["inspect"](dict(x,loan=e,marks=[mark,mark]),proofs,owners,dumps)
        if status not in ('indexed NLL','region only'):
            raise AssertionError((name,status,info))
        assert f is dumps[info["method"] if "dump"not in info else info["dump"]]
        a,z=map(bb,re.findall(r"\bbb\d+\[\d+\]",q["witness"]))
        flow=steps(f,write,a)
        assert flow
        store_text=f.code[write]
        assert re.search(rf"\b_{ptr['local']}\b",store_text.split(" = ")[0]) and " = " in store_text,(name,store_text,ptr)
        previous=store['fact']['via']
        if 'ReplacedElement'in previous:
            old=bb(previous['ReplacedElement']['drop'])
            assert re.search(rf"^drop\(\(\*_{ptr['local']}\)\) -> \[return: bb{write[0]}\b",f.code[old])and write[1]==0
            flow=steps(f,old,a)
        samples.append((q,dict(nll=info,proof=status,write=assignment["at"],slot=ptr,through=flow)))
    last,ev=next(iter(samples))
    assert len(samples)==1,(name,len(samples))
    view=get(B/('hit-'+p.parents[len(Path(name).parts)-1].name)/(name+'.z'))
    targets=[(k,q)for k,q in view["list"]if q["id"]==mark and q.get('hit')]
    assert len(targets)==1,(name,mark,targets)
    k,t=targets[0]
    ev.update(target=k,xy=t['hit'],words=t['words'],order=[],separate=separate)
    for s,field in enumerate(["explain","brief"]):
        w=t['words'][s]
        a,z=store[field],last[field]
        assert w.count(a)==w.count(z)==1,(name,field,w,a,z)
        ev['order'].append([w.index(a),w.index(z)])
    return ev

def main(tag):
    counts=Counter()
    for x in map(json.loads,open(B/(sys.argv[2] if len(sys.argv)>2 else 'v65b-try66.jsonl'))):
        if x["category"]!="writes":continue
        counts["writes"]+=1
        try:
            ev=inspect(x,tag)
            counts[ev["proof"]]+=1
            counts["in order"]+=sum(a<z for a,z in ev["order"])
            print(json.dumps(ev,ensure_ascii=False))
        except Exception as e:
            print(x["file"],type(e).__name__,str(e)[:360],file=sys.stderr)
            counts["inconclusive"]+=1
    print(tag,counts,file=sys.stderr)
    assert not counts['inconclusive']
    if len(sys.argv)>2:
        assert counts["writes"] and counts["in order"]==2*counts["writes"]
if __name__=='__main__':main(sys.argv[1])
