"""Classify M4a reports by the indexed place in overload_headers output."""
from pathlib import Path
from collections import Counter
import sys,json,gzip
root,report,destination=map(Path,sys.argv[1:])
rows=json.load(gzip.open(root/"projections.json.gz"))
cases=[]
for l in report.read_text().splitlines():
 a=json.loads(l)
 if a["property"]!="M4a_missing_index_rule":continue
 p=json.load(gzip.open(root/"pages"/(a["program"]+".json.gz")))
 m=p["checks"]["marks"]
 headers={i:m["list"][idx]["on"]["Column"] for i,idx in m["elements"] if m["list"][idx]["kind"]=="Header"}
 name=a["mark"]
 base=headers[name]
 col=base["places"][0]
 uses=[x for x in rows if x["operator"]=="index" and x["body"]==base["body"] and x["name"]==a["program"]+".json.gz" and x["target"]==a["elem_ty"] and x["header"] and headers[x["header"]]["places"][0]["local"]==col["local"]]
 assert uses,(name,a["program"])
 group=set()
 for x in uses:
    h=headers[x["header"]]
    if x["header"]==name:
        assert not x["index_rule"]
        group.add("missing")
    else:
        assert x["index_rule"] and any("field" in part for part in h["places"][0]["projection"])
        group.add("field")
 assert len(group)==1
 cases.append(dict(program=a["program"],mark=name,ty=a["ty"],elem=a["elem_ty"],group=group.pop(),selected=sorted({x["header"] for x in uses}),at=sorted({x['line'] for x in uses})))
seen={(a["program"],a["mark"]) for a in cases}
for x in rows:
 if x["operator"]!="index" or not x["header"] or x["group"]!="other" or x["index_rule"]:continue
 k=x["name"][:-8]
 if (k,x["header"]) in seen:continue
 seen.add((k,x["header"]))
 cases.append(dict(program=k,mark=x["header"],elem=x["target"],group="additional",at=[x["line"]]))
print(Counter(a['group'] for a in cases))
destination.write_text(json.dumps(cases,indent=1)+"\n")
for c in cases:
 if c['group']!='field':print(c['program'],c['mark'],c['at'])
