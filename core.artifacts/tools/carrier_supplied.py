"""Check lender lists in receipts, including arrows and calls on dots.

Identify a receipt through its typed claim. Look up its MIR call result by
the cause and replay each potential dependency at that store. Use distinct
states for paths reaching one call through different arguments. Neither
loan liveness elsewhere nor a use of the same name proves an argument.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import gzip
import json
import os
from pathlib import Path
import sys
import traceback

sys.path.insert(0,str(Path(__file__).resolve().parent))
from carrier_inputs import Inputs, overlap
from carrier_paths import path, canonical


def lists(o):
    if isinstance(o,list):
        for v in o:
            yield from lists(v)
    elif isinstance(o,dict):
        if isinstance(o.get("supply"),dict) and "Reference" in o["supply"]:
            yield o["what"],o["supply"]["Reference"]["lenders"]
        for v in o.values():
            yield from lists(v)


def inspect(file):
    page=json.load(gzip.open(file))
    checks=page["checks"]
    tables={b["body"]:b for b in checks["rustc"]}
    points={w["body"]:w["locations"] for w in checks["witnesses"]}
    marks=checks["marks"]
    outcomes,issues,cache=Counter(),[],{}
    for mid,i in marks["elements"]:
        claims=list(lists(page["claims"].get(mid)))
        if not claims:
            continue
        mark=marks["list"][i]
        outcomes["marks"]+=1
        outcomes["claims"]+=len(claims)
        outcomes["names"]+=sum(len(names) for what,names in claims)
        seen=[]
        for body,part in mark["reason"]["parts"]:
            for c in part["causes"]:
                for what,names in lists(c["data"]):
                    seen.append((what,names))
                    outcomes["causes"]+=1
                    result=c["data"]["Event"]["what"].get("Transfer",{}).get("Result",{})
                    point=result.get("from",{}).get("Call",c["at"]) if isinstance(result.get("from"),dict) else c["at"]
                    loc=tuple(points[body][point])
                    try:
                        table=tables[body]
                        store,=[e for e in table["events"]
                                if e["k"] in ("CallResult","Assignment") and tuple(e["at"])==loc]
                        # A single store can receive from several producing
                        # calls. Retain a separate count for each situation.
                        # Only an exact, unique compiler expression qualifies.
                        if store["k"]=="Assignment":
                            def span(e):
                                b,i=e["at"]
                                return table["sites"][f"bb{b}[{i}]"]["callsite"]
                            sites=[e for e in table["events"]
                                   if e["k"]=="CallResult" and c["piece"] and span(e)==c["piece"]]
                            if len(sites)==1:
                                store=sites[0]
                                loc=tuple(store["at"])
                                outcomes["unique call before store"]+=1
                            else:
                                outcomes["store only"]+=1
                        dest=store["place"]
                        for lender in names:
                            place=lender["place"]
                            ways={}
                            types=[]
                            for g in ("targets","checked_targets"):
                                k=body,path(place),g
                                if k not in cache:
                                    cache[k]=Inputs(tables[body],place,g)
                                flow=cache[k]
                                found={}
                                for fields,route in flow.after[loc].items():
                                    reached=any(overlap(path(dest),p) for p in fields if p[0]!="@")
                                    found.setdefault(reached,route)
                                ways[g]=dict(origins=flow.origins,covered=sorted(found.items()))
                                types.append("unknown" if not found or not flow.origins else
                                             "opposite" if len(found)==2 else "all" if True in found else "missing")
                            status="/".join(types)
                            outcomes[status]+=1
                            if status!="all/all":
                                issues.append(dict(body=body,fn=tables[body]["name"],mark=mid,loc=loc,
                                                   lender=lender,holder=what,status=status,ways=ways))
                    except Exception:
                        outcomes["exceptions"]+=1
                        issues.append(dict(mark=mid,body=body,loc=loc,why=traceback.format_exc().splitlines()[-4:]))
        if set(map(canonical,claims))!=set(map(canonical,seen)):
            outcomes["different"]+=1
            issues.append(dict(mark=mid,claims=claims,actual=seen))
    return file.name[:-8],outcomes,issues


def collect(root):
    totals,pages,problems=Counter(),Counter(),{}
    data=sorted((root/"pages").glob("*.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k,counts,issues in pool.map(inspect,data,chunksize=10):
            totals.update(counts)
            pages.update(label for label,n in counts.items() if n)
            if issues:
                problems[k]=issues
    summary=dict(files=len(data),counts=totals,pages=pages,review=len(problems))
    (root/"supplied.json").write_text(json.dumps(summary,indent=1,sort_keys=True)+"\n")
    with gzip.GzipFile(root/"supplied.issues.json.gz","wb",mtime=0) as dest:
        dest.write(json.dumps(problems,ensure_ascii=False,separators=(",",":")).encode())
    print(root.name,totals,len(problems),flush=True)
    return bool(problems)


if __name__=="__main__":
    sys.exit(any([collect(Path(p)) for p in sys.argv[1:]]))
