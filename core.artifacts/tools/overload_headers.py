"""Use hidden MIR reference results to cross-check headers at written projections.

The product has HIR types. Here the independent route starts at the result
of a compiler trait call. Follow its receiver's address through Borrow
operands and intermediate dereferences. Keep separate totals for input
without an identified column and for calls from methods and conversions.
"""
import json,sys,os,gzip,re
from collections import defaultdict,Counter
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from xml.etree.ElementTree import fromstring


def key(p):
    return json.dumps(p,sort_keys=True)


def inputs(b):
    operands=defaultdict(list)
    addresses=defaultdict(list)
    access={}
    for e in b["events"]:
        if e["k"]=="Borrow":
            addresses[key(e["store"])].append(e["place"])
        elif e["k"] in ("Copy","Move") and e.get("ordinal")==1 and e.get("place"):
            operands[tuple(e["at"])].append(e["place"])
        elif e["k"]=="CallResult" and e.get("callee") in {
                "std::ops::Deref::deref","std::ops::DerefMut::deref_mut",
                "std::ops::Index::index","std::ops::IndexMut::index_mut"}:
            access[key(e["place"])]=e
    return access,addresses,operands


def origin(e,b,headers,access,addresses,operands):
    depth=1
    seen=set()
    while tuple(e["at"]) not in seen:
        point=tuple(e["at"])
        seen.add(point)
        args=operands[point]
        if len(args)!=1:break
        receivers=addresses[key(args[0])]
        if len(receivers)!=1:break
        q=receivers[0]
        while (b["body"],key(q)) not in headers:
            if not q["projection"] or q["projection"][-1]!="deref":break
            depth+=1
            q=dict(q,projection=q["projection"][:-1])
        col=headers.get((b["body"],key(q)))
        if col:return col,depth
        if key(q) not in access:break
        e=access[key(q)]
    return None,None


def written_star(code):
    """Look only at the leading token, past grouping and nested comments."""
    while code:
        code=code.lstrip()
        if code.startswith("("):
            code=code[1:]
        elif code.startswith("//"):
            code=code.partition("\n")[2]
        elif code.startswith("/*"):
            depth,i=1,2
            while depth and i<len(code):
                pair=code[i:i+2]
                depth+=int(pair=="/*")-int(pair=="*/")
                i+=2 if pair in ("/*","*/") else 1
            code=code[i:]
        else:return code.startswith("*")
    return False


def review(job):
    src,page=job
    text=Path(src).read_bytes()
    p=json.load(gzip.open(page))
    c=p["checks"]
    headers={}
    rules=Counter()
    indices=set()
    counts=Counter(pages=1)
    issues=[]
    rows=[]
    for name,i in c["marks"]["elements"]:
        m=c["marks"]["list"][i]
        if m["kind"]!="Header":continue
        col=m["on"]["Column"]
        for place in col["places"]:
            headers[col["body"],key(place)]=name
        fact_depths=Counter()
        for _,part in m['reason']['parts']:
            for z in part['causes']:
                args=z['data'].get('Rule',{})
                if not isinstance(args,dict) or 'Declaration' not in args:continue
                rule=args['Declaration']['rule']
                if isinstance(rule,dict) and 'ThroughDeref' in rule:
                    d=rule['ThroughDeref']
                    fact_depths.update([d['depth'],*d.get('further',[])])
        for j,claim in enumerate(p["claims"].get(name,[])):
            args=claim["claim"].get("Declared")
            if not args or not isinstance(args["rule"],dict):continue
            if "ThroughIndex" in args["rule"]:indices.add(name)
            if "ThroughDeref" not in args["rule"]:continue
            d=args["rule"]["ThroughDeref"]
            depth=d["depth"]
            steps=[depth,*d.get("further",[])]
            for n in steps:rules[name,n]+=1
            if steps!=sorted(set(steps)) or depth<1 or (depth==1 and len(steps)!=1):
                issues.append(["invalid group",name,steps])
            holder=args["what"]["text"]
            target=f"What {holder} "+("transitively " if depth>1 else "")+"points to"
            causes=m["reason"]["parts"]
            proof=[causes[part][1]["causes"][z]["data"]["Rule"]["Declaration"]
                   for part,z in c["steps"][str(i)][j]] if j<len(c["steps"][str(i)]) else []
            if proof!=[args]:
                issues.append(["rule evidence",name,proof,args])
            expected=f"{target} can’t be moved out through {holder}."
            items=next(json.loads(n.get("data-rv-details"))["items"]
                       for n in fromstring(p["timeline_panel"]).iter() if n.get("data-rv-id")==name)
            linked=[items[k]["text"] for k,v in enumerate(c["bullets"][str(i)]) if j in v]
            if linked!=[expected] or args["what"]["place"]!=col["places"][0]:
                issues.append(["text or place",name,expected,linked])
        stated=Counter({n:v for (h,n),v in rules.items() if h==name})
        if fact_depths!=stated:
            issues.append(["wrong depth or count",name,dict(fact_depths),dict(stated)])
    found=set()
    for b in c["rustc"]:
        access,addresses,operands=inputs(b)
        targets={key(v):r for v,r,_ in b["copy_targets"]}
        for out,e in access.items():
            t=targets[out]
            assert t
            point=tuple(e["at"])
            info=b["sites"].get("bb%d[%d]"%point)
            code=text[slice(*info["span"])].decode("utf8","replace").strip() if info and not (info["macros"] or info["lowering"]) else ""
            if "Index" in e["callee"]:op="index"
            elif written_star(code):op="star"
            elif re.fullmatch(r"(?:r#)?\w+(?:\.\w+)+",code):op="field"
            else:op="auto" if code else "lowered"
            output=re.sub(r"^&(?:'[^ ]+ +)?(?:mut +)?","",e["type"])
            group="copy" if t[1] else "slice" if output.startswith("[") and ";" not in output else "str" if output=="str" else "other"
            hidden=not b["vars"][e["place"]["local"]].get("names")
            name,depth=origin(e,b,headers,access,addresses,operands)
            named=" named" if name else " no label"
            counts["calls "+t[0]]+=1
            if hidden:
                counts["hidden "+t[0]]+=1
                counts[op+" "+group+named]+=1
            shown=rules[name,depth]
            if shown:found.add((name,depth))
            if op in ("star","field") and hidden and name:
                if shown!=int(not t[1]):
                    issues.append(["wrong depth or count",name,depth,shown,code,point,output])
                else:counts["correct "+op]+=1
            if op=="index" and hidden and name and group=="other" and name not in indices:
                counts["review index"]+=1
            rows.append(dict(name=page.name,body=b["body"],at=point,group=group,operator=op,target=output,
                             header=name,depth=depth,kind=t[0],line=info.get("line") if info else None,
                             code=code[:85],anon=hidden,shown=shown,index_rule=name in indices))
    counts["matched rules"]=len(found)
    counts["rules"]=sum(rules.values())
    counts["pages with rules"]=bool(rules)
    for name,depth in rules.keys()-found:
        issues.append(["untraced rule",name,depth])
    counts["issues"]=len(issues)
    counts["pages with issues"]=bool(issues)
    return counts,issues,rows


def run(root,dest):
    src=json.load(open(root/"sources.json"))
    counts=Counter()
    problems=[]
    rows=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        jobs=((v,root/"pages"/(k+".json.gz")) for k,v in sorted(src.items()))
        for k,(s,issues,entries) in zip(sorted(src),pool.map(review,jobs,chunksize=8),strict=True):
            counts.update(s)
            problems.extend([[k,*x] for x in issues])
            rows.extend(entries)
    for title,data in (("projections",rows),("problems",problems)):
        with gzip.GzipFile(dest/(title+".json.gz"),"wb",mtime=0) as f:
            f.write(json.dumps(data,ensure_ascii=False).encode())
    (dest/"overloads.json").write_text(json.dumps(counts,indent=1,sort_keys=True)+"\n")
    print(root.name,counts["rules"],counts["matched rules"],Counter(i[1] for i in problems),flush=True)
    return bool(problems) or not rows


if __name__=="__main__":
    root=Path(sys.argv[1])
    sys.exit(run(root,Path(sys.argv[2]) if len(sys.argv)>2 else root))
