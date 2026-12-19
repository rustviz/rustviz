"""Locate remaining flag-off wording in files with zero or unknown payload layouts.
Use the independent compiler query on the displayed declarations, never a
display string or type name to infer layout. Includes unsized payloads whose
layout minimum is zero. The scan is of raw attributes, not browser hits.
"""
from collections import Counter,defaultdict
from pathlib import Path
import os,re,json,html,sys
base=Path(os.environ["RUNDIR"])/"big"
hir=base/"inspect"/"hirlog"
data=defaultdict(list)
for item in map(json.loads,open(sys.argv[1])):
    data[item["program"]].append(item)
stats=Counter()
for name in sorted(data):
    boxes=[line.split()[1:]for line in (hir/name).read_text().splitlines() if line.startswith("box_size ")]
    if all(b[-2]not in ("0","unknown")for b in boxes):continue
    stats["programs with possible ZST and allocation/heap string"]+=1
    for m in data[name]:
        for style,raw in enumerate(m["words"]):
            text=html.unescape(re.sub(r'<[^>]+>','',raw))
            for word in re.finditer(r"\ballocation\b",text):
                a,z=word.span()
                conditional=text[z:].startswith(", if it has one,") or text[:a].endswith(("any Box ","any "))
                stats["qualified" if conditional else "check binding"]+=1
                print(json.dumps(dict(program=name,box_layouts=boxes,id=m["id"],style=style,
                                      conditional=conditional,words=text[max(0,a-150):z+66]),ensure_ascii=False))
print(dict(stats),file=sys.stderr)
