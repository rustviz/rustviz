"""Compare raw compiler binding sites with columns, before consulting any words.

Report an indirect match separately. A guard can introduce an anonymous
pointer to the tentative binding whose target shares the column.
"""
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from unicodedata import normalize
import json,gzip,os,sys

def classify(pair):
 src,path=pair
 s=Counter(pages=1)
 text=Path(src).read_bytes()
 page=json.load(gzip.open(path))
 c=page["checks"]
 positions=set()
 for m in c["marks"]["list"]:
    kind=m["kind"]
    if kind=="Header":
        col=m["on"]["Column"]
        for p in col["places"]:
            positions.add((m["body"],p["local"],json.dumps(p["projection"],sort_keys=True)))
 for b in c["rustc"]:
    for v in b["vars"]:
        for n in v.get("names",[]):
            s["names"]+=1
            site=n.get("source")
            if not site or site["macros"] or site["lowering"]:continue
            a,b1=site["span"]
            raw=text[a:b1].decode(errors='replace')
            p=n['place']
            label=n["name"]
            word=raw.removeprefix("r#")
            if normalize("NFC",word)!=label:
                s["different span"]+=1
                continue
            has=(b["body"],p["local"],json.dumps(p["projection"],sort_keys=True)) in positions
            group="decomposed" if word!=label else "match"
            s[group]+=1
            if not has:
                s[group+" without header"]+=1
                indirect=(b["body"],p["local"],json.dumps(p["projection"]+["deref"],sort_keys=True))
                if indirect in positions:s[group+" with indirect header"]+=1
            if not word.isascii():s["non ascii"]+=1
            if raw!=word:s["raw"]+=1
 return s

if __name__=="__main__":
 for r in sys.argv[1:]:
    root=Path(r)
    cases=json.loads((root/"sources.json").read_text())
    counts=Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for stats in pool.map(classify,((v,root/"pages"/(k+".json.gz")) for k,v in cases.items()),chunksize=6):
            counts.update(stats)
    print(root.name,counts,flush=True)
    (root/"normalization.json").write_text(json.dumps(counts,indent=1,sort_keys=True)+"\n")
