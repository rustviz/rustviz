"""Check the range of the fact, even on an arrow with no other operands.

Use the span at the instruction that reads or borrows the input and
rustc's separate spans for the call and all the arguments. A single
complete input can use the call. Operands of the argument itself, or
one of several arguments, have their own places in the program.
"""
import gzip, json, os, sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path


def inside(inner,outer):
    return bool(inner and outer and outer[0]<=inner[0]<inner[1]<=outer[1])


def at(body,loc):
    return body["sites"].get("bb%d[%d]"%tuple(loc),{})


def matches(actual,expected,links):
    return actual==expected and bool(links)


def inspect(path):
    doc=json.load(gzip.open(path))
    c=doc["checks"]
    marks=c["marks"]
    raw={b["body"]:b for b in c["rustc"]}
    blocks={i:{tuple(x["end"]):x for x in b["blocks"]} for i,b in raw.items()}
    points={w["body"]:w["locations"] for w in c["witnesses"]}
    stats=Counter()
    issues=[]
    for mid,i in marks["elements"]:
        mark=marks["list"][i]
        kind=mark["kind"]
        if kind not in ("Dot","Arrow"):
            continue
        for p,(b,part) in enumerate(mark["reason"]["parts"]):
            for j,r in enumerate(part["causes"]):
                transfer=r["data"].get("Event",{}).get("what",{}).get("Transfer",{})
                move=transfer.get("Give") or transfer.get("Lend")
                if not move:
                    continue
                dest=move["to"]["at"]
                if not isinstance(dest,dict) or "Call" not in dest:
                    continue
                mode=move.get("method") or ("Reserved" if move["duration"]=="Reserved" else "Borrow")
                stats[kind+" call inputs"]+=1
                body=raw[b]
                loc=points[b]
                step=loc[r["at"]]
                consume=loc[dest["Call"]]
                block=blocks[b].get(tuple(consume),{})
                args=[arg.get("span") for arg in block.get("arguments",[])]
                site=at(body,step)
                call=at(body,consume)
                arg=site.get("span")
                token=r.get("sign",{}).get("token")
                expression=call.get("callsite")
                piece=r.get("piece")
                if not inside(arg,expression) or expression==arg or not token or (token[0]<arg[1] and arg[0]<token[1]):
                    stats[kind+" no separate input"]+=1
                    continue
                covers=[a for a in args if inside(arg,a)]
                if not covers:
                    stats[kind+" no enclosing argument"]+=1
                    continue
                if site.get("callsite")!=arg:
                    why="macro argument"
                elif len(args)>1:
                    why="several arguments"
                elif arg!=covers[0]:
                    why="inside argument"
                else:
                    stats[kind+" one entire input"]+=1
                    continue
                stats[kind+" require exact"]+=1
                stats[why]+=1
                linked=[n for n,refs in enumerate(c["steps"][str(i)]) if [p,j] in refs]
                if matches(piece,arg,linked):
                    assert not matches(expression,arg,linked)
                    stats[kind+" refused widening"]+=1
                else:
                    stats[kind+" review"]+=1
                    stats[mode+" review"]+=1
                    issues.append(dict(program=path.name[:-8],mark=mid,cause=[p,j],kind=kind,method=mode,
                        instruction=step,call=consume,reason=why,actual=arg,arguments=args,expression=expression,
                        token=token,piece=piece,sentences=linked))
    return stats,issues


def run(root):
    files=sorted((root/"pages").glob("*.json.gz"))
    stats=Counter(pages=len(files))
    issues=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for numbers,findings in pool.map(inspect,files,chunksize=4):
            stats.update(numbers)
            issues.extend(findings)
    stats["pages to review"]=len({x["program"] for x in issues})
    stats["marks to review"]=len({(x["program"],x["mark"]) for x in issues})
    (root/"call-selection.json").write_text(json.dumps(stats,indent=2,sort_keys=True)+"\n")
    with gzip.GzipFile(root/"call-selection.json.gz","wb",mtime=0) as f:
        f.write(json.dumps(issues,ensure_ascii=False).encode())
    print(root.name,stats,flush=True)
    return bool(issues) or not files


if __name__=="__main__":
    sys.exit(run(Path(sys.argv[1])))
