"""Check every new holder on an end against a fresh -Znll-facts dump.
Check issue → release edge → gap and gap → use without redefinition,
and the actual origin chain from the issue to the live holder.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,sys,os
sys.path.insert(0,str(Path(__file__).resolve().parent))
from nll_ties import facts,facts_tuple,loc
import subprocess

root=Path(sys.argv[1]).resolve()
sources=json.load(open(root/"sources.json"))

def walk(starts,links,kill=()):
    reached=set(starts)
    todo=list(starts)
    while todo:
        src=todo.pop()
        if src in kill:continue
        for dst in links[src]:
            if dst in reached:continue
            todo.append(dst)
            reached.add(dst)
    return reached

def proof(p,b,w,requests):
    issues = {int(k[2:]): (region, pt) for region,k,pt in facts(p, "loan_issued_at")}
    links=defaultdict(list)
    for l,r in facts(p,"cfg_edge"):links[l].append(r)
    subset=defaultdict(list)
    for l,r,_ in facts(p,"subset_base"):subset[l].append(r)
    kills=defaultdict(set)
    for s,x in facts(p,"var_defined_at"):kills[s].add(x)
    last=defaultdict(set)
    for v,x in facts(p,"loan_killed_at"):last[int(v[2:])].add(x)
    for here,i in b["region_exits"]:last[i].add(loc(here,"Start"))
    references=defaultdict(set)
    uses=defaultdict(set)
    for action,operation in [("use","used"),("drop","dropped")]:
        for v,region in facts(p,action+"_of_var_derefs_origin"):references[v,action].add(region)
        for s,x in facts(p,"var_"+operation+"_at"):uses[s,action].add(x)
    raw={l["loan"]:l for l in b["loans"]}
    table={(s,json.dumps(a,sort_keys=True)):ls for s,a,_,ls,*_ in w["gap_table"]["states"]}
    point=lambda n:loc(w["locations"][n],"Start")
    result=[]
    for mid,i,a in requests:
        edge=w["releases"][i]["edge"]
        start,end=w["edges"][edge]
        before=point(start)
        after=point(end)
        for g in a["gaps"]:
            gap=point(g["Before"] if "Before"in g else g["Entering"][1] if "Entering" in g else w["edges"][g["Along"]][1])
            origin=table[a["slot"],json.dumps(g,sort_keys=True)]
            issues_here={}
            reason=a["limit"]
            for j in origin:
                region,issued=issues[j]
                assert issued==loc(raw[j]["at"],"Mid")
                if before in walk([issued],links,last[j]) and gap in walk([after],links,last[j]) and after in links[loc(w["locations"][start],"Mid")]:
                    issues_here[j]=walk([region],subset)
            justified=set()
            for by in reason["by"]:
                at=by.get("place",{}).get("local")
                name="_"+str(at)
                live={}
                reach=walk([gap],links,kills[name])
                available={}
                for job in ["use","drop"]:
                    paths={j:sorted(regions&references[name,job]) for j,regions in issues_here.items() if regions&references[name,job]}
                    to=sorted(uses[name,job]&reach)
                    if paths:available[job]=paths
                    if to:live[job]=to
                if not issues_here:verdict="path"
                elif not live:verdict="no live use"
                elif not set(live)&set(available):verdict="unrelated origin"
                else:verdict="verified"
                for job in set(live)&set(available):justified.update(available[job])
                result.append([verdict,b["name"],mid,by["text"],name,reason["loan"]["what"]["text"],
                        origin,before,after,gap,live,available])
            assert justified==set(origin),(b["name"],mid,justified,origin)
    return result

def one(key):
    check=json.loads(gzip.decompress((root/"pages"/(key+".json.gz")).read_bytes()))["checks"]
    marks=check["marks"]
    requests=defaultdict(list)
    for mid,j in marks["elements"]:
        for body,part in marks["list"][j]["reason"]["parts"]:
            for release,after in part.get("following",{}).items():
                requests[body].append((mid,int(release),after))
    if not requests:return key,[]
    d=root/"nll"/key
    if not (d/"libuser_code.rmeta").is_file():
        d.mkdir(exist_ok=True,parents=True)
        cmd = [str(Path(os.environ["TC"])/"bin/rustc"), "--edition=2024","--crate-type=lib","--emit=metadata",
               "--crate-name=user_code", "-Znll-facts","-Awarnings",sources[key]]
        subprocess.run(cmd,cwd=d,env={**os.environ,"CARGO_MANIFEST_DIR":str(d)},check=True,timeout=90)
    v={b["body"]:b for b in check["rustc"]}
    results=[]
    for w in check["witnesses"]:
        bid=w["body"]
        if bid not in requests:continue
        b=v[bid]
        p=d/"nll-facts"/b["name"]
        if not p.is_dir():
            choices=[x for x in p.parent.iterdir() if x.name.endswith("-"+b["name"].split("::")[-1])]
            if len(choices)==1:p=choices[0]
        if not p.is_dir():results.extend([["missing",b["name"],mid] for mid,_,_ in requests[bid]])
        else:results.extend(proof(p,b,w,requests[bid]))
    return key,results

if __name__=="__main__":
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as ex:
        rows={k:x for k,x in ex.map(one,sorted(sources),chunksize=7) if x}
    counts=Counter(r[0] for x in rows.values() for r in x)
    print(root.name,"separate nll runs",len(rows),dict(counts))
    (root/"limit-holders.json.gz").write_bytes(gzip.compress(json.dumps(rows,separators=(",",":")).encode(),mtime=0))
    for status in counts:
        if status!="verified":print(next((k,x) for k,rs in rows.items() for x in rs if x[0]==status))
    assert set(counts)=={"verified"},counts
