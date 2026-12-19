"""Print the deciding source, event place, and exact cited words for changed keys."""
from collections import defaultdict
import csv,gzip,json,os,sys,zlib,hashlib
from pathlib import Path
tag,ledger,diff=sys.argv[1:]
B=Path(os.environ["RUNDIR"])/"big"
required=defaultdict(set)
for q in csv.reader((B/(diff+"-keys.tsv")).open(),delimiter='\t'):
    if q[2]=="stated":
        required[q[3]].add(tuple(map(int,q[4:6])))
out=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
out.writerow(['program','body','keys','MIR','source','reason','target','explain','brief'])
count=0
for line in gzip.open(B/(ledger+'.ledger.gz')):
    doc=json.loads(line)
    name=doc["program"]
    if name not in required:continue
    raw=zlib.decompress((B/tag/(name+".rustc")).read_bytes())
    assert hashlib.sha256(raw).hexdigest()==doc["compiler"]
    bodies={r['body']:r for r in map(json.loads,raw.splitlines())}
    root=Path('rustviz-plugin/tests') if not name.startswith("combos/") else Path(os.environ["RUNDIR"])/'dirs/task/ref/combos/programs'
    source=(root/name.removeprefix("combos/")).read_text().splitlines()
    grouped=defaultdict(list)
    for e in doc["events"]:
        if (e["body"],e["index"]) not in required[name]:continue
        count+=1
        assert e['result']=="stated" and e['links']
        for link in e['links']:
            grouped[link].append(e)
    for link,events in grouped.items():
        claim=doc["claims"][link]
        b=claim["body"]
        evidence=[];rows=[]
        for e in events:
            at='bb%d[%d]' % tuple(e['at'])
            local=e['place']['local']
            v=bodies[b]['vars'][local] if local<len(bodies[b]['vars']) else {}
            desc=v.get('item_path') or next((q["name"] for q in v.get("names",())if not q["place"]["projection"]),None)
            evidence.append(f"{at} {e['k']} _{local} {desc or ''} {e['place']['projection']}"+(" → bb%d[%d]"%tuple(e["to"]) if e["to"] else ""))
            n=e["line"]
            if n not in rows:rows.append(n)
        words=[[],[]];marks=[]
        for ref in claim["cites"]:
            t=doc["targets"][str(ref['target'])]
            assert t["hit"]
            marks.append(t["id"])
            for style,a in enumerate(("explain","brief")):
                start,n=ref[a]
                words[style].extend(t['sentences'][style][start:start+n])
        out.writerow([name,b,','.join(str(e["index"])for e in events),' | '.join(evidence),
            ' '.join(f"L{i} {source[i-1].strip()}" for i in rows),claim["reason"],' '.join(marks),
            *(' '.join(s)for s in words)])
assert count==sum(map(len,required.values()))
print(count,len(required),file=sys.stderr)
