"""Display a compact view of selected rows for manual grading. Always retain IDs and both styles."""
import json,sys,re,os
from pathlib import Path
names=set()
for group in sys.argv[2:]:
    a,_,z=group.partition('-')
    for i in range(int(a[1:]),int(z or a[1:])+1):names.add(a[0]+str(i).zfill(3))
pattern=os.environ.get('FILTER')
for s in open(sys.argv[1]):
    d=json.loads(s);n=d['num']
    if n not in names:continue
    print(n,d["name"].split('/')[-1][:-3],d["body"],'L'+str(d['line']),d['description'],'|',d['source'])
    if not os.getenv("HIDE"):
        print(" / ".join(x for x in d["related"] if not os.getenv("SHORT")or x.split()[-1]not in ("C1","C6","C7","C8","C10")))
    groups={}
    for m in d['marks']:
        same=m['line']==d['line']
        if pattern:
            if not re.search(pattern,str(m['line'])+" "+m["id"]+" "+m['words'][0],re.I):continue
        elif not (same or (os.getenv("SLOT") and m["on_slot"]) or os.getenv("FULL")):continue
        a,b=m['words']
        if not os.getenv("FULL") and a.startswith(("Gray lines skip","This line tracks")):continue
        if os.getenv("SHORT") and not pattern and not os.getenv("FULL") and re.fullmatch(r"(?:[\w.]+ (?:owns its [\w]+(?: here)?|holds (?:an? [\w]+|a value of (?:type \w+|a Copy type)) here|is an? (?:immutable|mutable) reference|is a field of .*?)\.|While the (?:im)?mutable borrow of .*? lasts, .*|[\w.]+ is borrowed immutably(?: through [\w.]+)?\. You can read .*)",a):continue
        key=(m['line'],m["lane"],a,b)
        if key in groups:continue
        groups[key]=m
    for (l,arm,a,b),m in groups.items():
        marker=m["id"].split("@")[0] if not m['column']else m['column']
        print(' '+(''if l==d["line"]else str(l)+'/')+str(m['target'])+':'+marker,
              (str(arm)+' 'if arm else '')+a+(' | '+b if b!=a else ' ='))
