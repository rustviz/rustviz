"""Look in Chromium's actual joined Brief tooltip, once per paired call."""
from read import *
import re,sys,os
from pathlib import Path
from collections import Counter
B=Path(os.environ['RUNDIR'])/'big'
sep=re.compile(r"(?<=\.)\s+|\n+")
for tag in sys.argv[1:]:
  c=Counter()
  for f in files("hit-"+tag):
    if os.environ.get("BOOK") and f.parent.name!="book":continue
    c["files"]+=1
    d=get(f)
    for idx,obs in d['list']:
        if ":call:" not in obs["id"] or not obs.get('hit'): continue
        c['calls']+=1
        words=obs["words"][1]
        clauses=sep.split(words)
        for s in clauses:
            if not s.endswith(".") or not re.search(r'\b[Mm]utable borrow of ',s):continue
            bigger=[t for t in clauses if t!=s and (t.startswith(s[:-1]+" (requires mut on ") or t==s[:-1]+" until return.")]
            if bigger:
                print(tag,str(f.relative_to(B/("hit-"+tag))),idx,obs["id"],s,bigger,sep="\t")
                c["duplicates"]+=1
  print(tag,dict(c),file=sys.stderr)
