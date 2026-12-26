"""Inventory the input format of the issue reader before changing it."""

from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import json,sys,os


def count(path):
    stats=Counter(programs=1)
    examples=[]
    case=path.name.split(".")[0]
    for b in json.load(open(path))["bodies"]:
        stats["bodies"]+=1
        for pair in b["routes"]:
            inp,rs=pair
            n,i=inp["at"],inp["index"]
            use=b["steps"][n]["uses"][i]
            op=use["op"]
            stats["pairs"]+=1
            stats["list" if type(rs)==list else "object"]+=1
            if type(rs)!=list:
                rs=[rs]
            stats[op+(" single" if len(rs)==1 else " multiple" if rs else " none")]+=1
            for r in rs:
                sink=r["to"]
                typ=sink if type(sink)==str else next(iter(sink))
                stats[op+" to "+typ]+=1
                if op not in ("Move","Copy") or typ not in ("Place","Call"):
                    continue
                dest=sink[typ]
                place=b["places"][use["slot"]]
                name=place["label"]
                if typ=="Place":
                    target=b["places"][dest]
                    target_name=target["label"]
                    if target.get("storage") not in ("Binding","Argument","Static","Capture") or not (
                        target.get("parent") is None or target.get("field")==True or target.get("captured")==dest
                    ):
                        continue
                else:
                    target_name=b["steps"][dest]["call"]["name"]+"()"
                stats["named"]+=1
                if len(r["via"])>1:
                    stats["forwarded"]+=1
                if case.startswith(("1704_","1705_","1779_")):
                    examples.append([case,b["name"],b["sites"][n]["row"],name,op,target_name,r["via"]])
    return stats,examples


if __name__=="__main__":
    stats=Counter()
    records=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for s,ex in pool.map(count,sorted(Path(sys.argv[1]).glob("*.facts.json"))):
            stats.update(s)
            records.extend(ex)
    print(stats,flush=True)
    Path(sys.argv[2]).write_text(json.dumps(dict(stats=stats,records=records),ensure_ascii=False,indent=1,sort_keys=True)+"\n")
    assert stats["programs"] and stats["pairs"]
