"""Follow every stated event to the original drawing, using body-qualified keys.
Write all cross-row or cross-binding evidence and all keys changing status.
"""
import os,sys,gzip,json,hashlib,collections,re,zlib
from pathlib import Path

Counter=collections.Counter
B=Path(os.getenv("RUNDIR"))/"big"
tag,after=sys.argv[1:3]
prior=sys.argv[3] if len(sys.argv)>3 else None

def read(name):
    if name:
        with gzip.open(B/(name+".ledger.gz")) as f:
            for line in f:
                yield json.loads(line)
    else:
        while True:yield None

def put(f,*items):
    print(*items,sep="\t",file=f)

def group(n):
    return n.split("/")[0] if n.startswith(("book/","combos/")) else "corpus"

def static_note(doc,claim,cite,t):
    # Re-open the compiler file for the using body and resolve the
    # note to its own item, not a local of the same spelling.
    data=zlib.decompress((B/tag/(doc["program"]+".rustc")).read_bytes())
    assert hashlib.sha256(data).hexdigest()==doc["compiler"]
    raw={x["body"]:x for x in map(json.loads,data.splitlines())}
    (q,l),=cite["bindings"]
    assert q==claim["body"] and t["role"]=="note" and not t["lane"]
    addr=raw[q]["vars"][l]
    decl=raw[addr["item_body"]]["static_item"]
    assert addr["static"] and not addr["thread_local"]
    assert t["symbols"]==[addr["item"],""] and decl["name"]==addr["item"]
    # Inventory indices include NLL boundaries. Join back to the
    # rustc events by body, instruction, role and complete place.
    cites=[e for e in doc["events"] if e["body"]==q and e["index"] in claim["indices"]]
    events=[x for x in raw[q]["events"] if any(e["at"]==x["at"] and e["k"]==x["k"]
            and e["place"]==x["place"] for e in cites)]
    assert len([x for x in events if x["place"]=={"local":l,"projection":[]}
               and x.get("static_address")==addr["item_body"]])==1
    assert any(x["place"]["local"]==l and x["place"]["projection"][:1]==["deref"] for x in events)


def review(doc,before):
    assert doc['schema']==2
    n=doc["program"]
    suite=group(n)
    count=totals[suite]
    count["figures"]+=1
    count["refused"]+=len(doc["refused"])
    if before:
        assert before["program"]==n and before['compiler']==doc['compiler']
        assert len(doc['events'])==len(before['events'])
    mask={}
    for pos,event in enumerate(doc['events']):
        q=event['body'];i=event['index'];line=event['line']
        assert (q,i) not in mask
        mask[q,i]=event
        if before:
            old=before['events'][pos]
            assert all(event[k]==old[k] for k in ("body","index","at","k","place","to","line"))
            if event["result"]!=old["result"]:
                why=old["reason"]
                if old["links"]:
                    if before.get("schema")==2:
                        why=[before["claims"][key]["reason"] for key in old["links"]]
                    else:
                        proofs,=(b['statements'] for b in before['bodies'] if b['id']==q)
                        why=[proofs[k][-1] for k in old["links"]]
                put(diff,suite,n,q,i,line,event['k'],old["result"],event["result"],why)
                count[old["result"]+" to "+event["result"]]+=1
        assert bool(event['links'])==(event['result']=='stated')
    for num,t in doc["targets"].items():
        assert t["hit"] and t["at"]
        for s in range(2):
            sentences=t['sentences'][s]
            assert sentences and ' '.join(' '.join(sentences).split())==' '.join(t['text'][s].split())
            count["quoted macro name"]+=sum(1 for x in sentences if re.search(r"\w+!\s",x))
            if any(x.endswith("!") for x in sentences):
                put(trouble,'bang',n,t['id'],sentences)
                count["ends !"]+=1
    statements=doc["claims"]
    owners={}
    pairs=collections.defaultdict(set)
    seen=collections.defaultdict(set)
    for (q,i),e in mask.items():
        if not e['links']:continue
        count['stated']+=1
        flags=set()
        for key in e["links"]:
            claim=statements[key]
            assert key.startswith("b%d/"%q) and claim['body']==q and i in claim['indices']
            assert all((q,j) in mask for j in claim["via"]+claim["indices"])
            count["links"]+=1
            for cite in claim['cites']:
                target=cite['target']
                t=doc["targets"][str(target)]
                assert all((q,j) in mask for j in cite["source"])
                if t["role"]=="note":
                    assert cite["connection"]=="static accessed in this body"
                    static_note(doc,claim,cite,t)
                fresh=set()
                if t['at']!=e['line']:fresh.add("different row")
                if any(v[0]!=q for v in cite["bindings"]):
                    assert cite["connection"]=="captured binding in closure body"
                    fresh.add("outer column")
                if cite["connection"]=="related binding":
                    slots={mask[q,j]["place"]["local"] for j in claim["via"]}|set(claim["related"])
                    assert any(s[0]==q and s[1] in slots for s in cite["bindings"])
                    fresh.add("related binding")
                if not cite['bindings']:
                    assert t["role"] in ("fn","arrow")
                    fresh.add("no local")
                if fresh:
                    put(witness,suite,n,q,i,e['k'],e['line'],claim["reason"],t['id'],t['at'],
                        cite["position"],cite["connection"],cite['source'],cite["bindings"],sorted(fresh))
                flags.update(fresh)
                for style,mode in enumerate(("explain","brief")):
                    start,width=cite[mode]
                    sentences=t["sentences"][style]
                    assert 0<=start and 0<width and start+width<=len(sentences)
                    for j in range(start,start+width):
                        cell=(target,style,j)
                        assert owners.setdefault(cell,q)==q
                        if "outer column" in fresh:assert sentences[j].startswith("Inside the closure, ")
                        seen[cell].add((claim["reason"],key))
                pairs[target,tuple(cite["explain"]),tuple(cite["brief"]),e["k"]].add(i)
        for flag in flags:count[flag]+=1
    for (target,full,brief,kind),events in pairs.items():
        if len(events)>1:
            t=doc["targets"][str(target)]
            put(multi,suite,n,owners[(target,0,full[0])],kind,sorted(events),t["id"],
                ' '.join(t["sentences"][0][full[0]:sum(full)]))
            count["same citation and kind"]+=1
    count["claims"]+=len(statements)
    count["sentence positions"]+=len(owners)

def out(name):
    return (B/(after+"-"+name+".tsv")).open("w")

totals=collections.defaultdict(Counter)
with out("witness") as witness,out("diff") as diff,out("multis") as multi,out("warnings") as trouble:
    if prior:
        for a,b in zip(read(after),read(prior),strict=True):review(a,b)
    else:
        for a in read(after):review(a,None)
for suite,c in sorted(totals.items()):print(suite,dict(c))
