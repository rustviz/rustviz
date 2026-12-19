from read import *
from collections import Counter,defaultdict
import gzip
counts=defaultdict(Counter)
missing=Counter()
errors=Counter()
roles=Counter()
rows=Counter()
m=sys.argv[1]
root=Path(os.environ['B'])/m
strict=bool(os.getenv("WITHHOLD"))
withheld=set()
if strict:
    for sf in ['risks','visibility','loose','icons']:
        with gzip.open(root.parent/(m+'-'+sf+'.tsv.gz'),'rt') as g:
            for line in g:
                name,i,*_=line.split('\t')
                withheld.add((name,int(i)))
outfile=m+('-strict' if strict else '')+'-gaps.tsv.gz'
with gzip.open(root.parent/outfile,'wt') as out:
 for f in files(m):
    name=str(f.relative_to(root))[:-2]
    d=get(f)
    tags=['combo'] if name.startswith('combos/') else ['corpus']+(['book'] if name.startswith('book/') else [])
    for tag in tags:rows[tag]+=1
    if not d.get('audit'):
        print('failed',name)
        continue
    a=d['audit']
    errors.update(a['errors'])
    for o in a['obligations']:
        role=o['role'] or '?'
        disp=o['disposition']
        rule={'exempt:operator':'C2','exempt:constant':'C3','exempt:not_runtime':'C4'}.get(disp)
        if o.get('c1'):rule='C1'
        if not rule and o.get('c5'):rule='C5'
        if not rule and o.get('c6'):rule='C6'
        # An inferred &*r through a named reference is covered by C8
        # even when its referent came from a literal. C3 concerns only
        # literal and constant operands.
        if o.get('c8') and (not rule or rule=='C3' and o['c8'].get('unindexed_shared')):rule='C8'
        if 'carve_out' in o:
            rule=o['carve_out']
            assert rule in (None,'C1','C2','C3','C4','C5','C6','C7','C8'),o
            assert disp==('stated' if o['proof'] is not None else rule or 'missing'),o
            assert not str(o['placement']).startswith('exempt:') or o['placement'] in ('exempt:operator','exempt:not_runtime','exempt:constant'),o
        if disp.startswith('exempt:'):roles[role,disp]+=1
        r=a['records'][o['proof']] if o['proof'] is not None else None
        x='missing' if r is None else 'margin' if '#extra-' in r['mark'] or ':fn:result' in r['mark'] else 'proof'
        if (name,o['proof']) in withheld:x='review'
        if rule and x!='proof':x=rule
        if x in ['missing','margin','review']:
            print(name,role,x,disp,o['stmt'],r['mark'] if r else '',r['explain'] if r else '',sep='\t',file=out)
            missing[role,disp,x]+=1
        for tag in tags:
            counts[tag,role][x]+=1
            if role in 'Move Copy Borrow Reservation BorrowEnd CallerBoundary Drop TempDrop'.split():counts[tag,'CORE'][x]+=1
print(rows,'audit',errors,'old exemptions',roles)
print('Universe Role Total Proof C1 C2 C3 C4 C5 C6 C8 NoProof Hidden Review Missing')
for k,c in sorted(counts.items()):print(*k, sum(c.values()),*[c[key] for key in ['proof','C1','C2','C3','C4','C5','C6','C8','missing','margin','review']],c['missing']+c['margin']+c['review'])
