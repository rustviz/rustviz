"""Diagnostic only. Join a text scan to a proof trace to sort cases for repair."""
from read import *
from collections import defaultdict, Counter
import csv, re
sys.path.insert(0,"scripts")
from rv3_words import clauses

base=Path(os.environ['RUNDIR'])/'big'
tag,table=sys.argv[1:3]
pending=defaultdict(list)
for row in csv.DictReader(open(base/(table+'.tsv')),delimiter='\t'):
    v={"examples":"examples-","generated":"generated-"}.get(row['suite'],'')
    pending[v+tag,row['file']].append(row)

w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
w.writerow("suite file element hit style kind proof witness count phrase".split())
by=defaultdict(Counter)
def detail(r):
    f=r["fact"]
    k=f["kind"]
    v={"Caption":"label","Drop":"decision","Access":"access","Store":"origin","Handoff":"delivery",
       "Result":"via","Borrow":"usage","End":"link","Copy":"to","Move":"to"}.get(k)
    if k=="Handoff":
        z=f[v]
        k+=">src" if z["source_side"]else ">dest"
        z=z.get("origin")
    elif v:z=f.get(v)
    else:z=None
    if isinstance(z,dict):k+="."+next(iter(z),"-")
    if isinstance(z,str):k+="."+z
    return k

for (tag,file),rows in pending.items():
    f=base/tag/(file+'.z')
    data=get(f)
    nodes=[(j,q)for j,q in enumerate(ET.fromstring(data['timeline_panel']).iter())
           if any(x in q.attrib for x in ('data-rv-id','data-tooltip-text','data-tooltip-brief'))]
    for row in rows:
        j,node=nodes[int(row['element'])]
        assert node.get('data-rv-id')==row['mark']
        style=row['style']
        group=[r for r in data['audit']['records'] if r['panel']=='timeline' and r['node']==j]
        phrases=[r for r in group if row['text']in clauses(r[style])]
        sig="+".join(sorted(set(map(detail,phrases)))) or "joined"
        wit=" / ".join(str(r['body'])+":"+r['witness'] for r in phrases)
        flags=[]
        if len(phrases)<2:flags.append("internal")
        elif len(set(r["witness"]for r in phrases))==1:flags.append("same")
        else:flags.append("different")
        if len({r['arm']for r in phrases})>1:flags.append("arms")
        category=row['kind']+" "+style
        by[category][sig]+=1
        w.writerow([row['suite'],file,row['element'],row['hit'],style,row['kind'],sig,wit,row['copies'],row['text']])
for key,c in by.items():
    print(key,sum(c.values()),c.most_common(),file=sys.stderr)
