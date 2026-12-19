"""Cases where compiler drop-liveness and initialization disagree with erasure."""
from pathlib import Path
import json,gzip,sys,os,collections
root=Path(os.environ['RUNDIR'])/'big'
c=collections.Counter()
with open(root/('carve-detail-'+sys.argv[1]+'.jsonl'),'w')as out:
 for doc in map(json.loads,gzip.open(root/('old-'+sys.argv[1]+'.gz'))):
    for row in doc["events"]:
        e=row["raw"]
        if row["rule"]=="C7":
            c[e.get("drop_live"),bool(e.get("initialized")),bool(e.get("drop_origins")),row["detail"].split(":")[0]]+=1
            if e["drop_live"] or e["initialized"]:
                print(json.dumps({"name":doc["program"],**row}),file=out)
for k,n in c.most_common():print(n,k)
