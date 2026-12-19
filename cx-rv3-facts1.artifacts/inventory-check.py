"""Compare inventory by stable occurrence, without counting renumbered bodies as progress."""
from pathlib import Path
import gzip,os,sys,json,collections
base=Path(os.environ['RUNDIR'])/'big'
def records(name):
    with gzip.open(base/(name+'.gz'))as f:
        for line in f:
            r=json.loads(line)
            yield r['program'],r['events']
def tag(e):
    return e['rule'] or ('direct'if e['stated'] else 'step' if e.get('steps') else 'open')
after={n:i for n,i in records(sys.argv[2])}
c=collections.Counter()
for n,events in records(sys.argv[1]):
    suite=n.split('/')[0]if n.startswith(('book/','combos/')) else 'corpus'
    for a,b in zip(events,after.pop(n),strict=True):
        for k in ('body','index','lane','line','raw'):assert a[k]==b[k],(n,k,a[k],b[k])
        x,y=map(tag,(a,b))
        c[suite,x,y]+=1
        if x=='C8' and y!='C10' and x!=y or x!='open' and y=='open':
            print(n,a['body'],a['index'],a['line'],x,a['detail'],y)
assert not after
for s in ('book','corpus','combos'):
    print(s,sum(v for (t,*_),v in c.items()if s==t),{(a,b):v for (t,a,b),v in c.items()if s==t and a!=b})
