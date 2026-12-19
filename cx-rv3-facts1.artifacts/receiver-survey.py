"""Survey old and candidate records for staged reads and saved references.
This selects cases to inspect. No observation credit comes from this scan.
"""
from read import *
from collections import Counter
import csv
counts=Counter()
out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
out.writerow("build program body loan mark fact site issue receiver read explain brief witness".split())
for v in sys.argv[1:]:
    for f in files(v):
        records=get(f)["audit"]["records"]
        counts[v,"files"]+=1
        for r in records:
            fact=r["fact"]
            k=fact["kind"]
            if k not in ("Reserve","Activate"):continue
            site=str(fact.get("site",""))
            read="argument read" in r["evidence"] or " before " in r["brief"]
            counts[v,k,site.split("'")[1] if site.startswith("{") else site,read]+=1
            l=fact["loan"]
            out.writerow([v,f.relative_to(Path(os.environ['B'])/v).as_posix()[:-2],r["body"],l["index"],r["mark"],k,site,l["issue"],l["source"]["name"],int(read),r["explain"],r["brief"],r["evidence"]])
for key,count in sorted(counts.items(),key=str):print(key,count,file=sys.stderr)
