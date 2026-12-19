"""Inventory only synthetic shared temporary columns, never genuine temporaries."""
from read import *
from collections import Counter
import gzip
b=Path(os.environ['B']);m=sys.argv[1]
totals=Counter()
with gzip.open(b/f'{m}-loose.tsv.gz','wt') as out:
 for f in files(m):
    name=str(f.relative_to(b/m))[:-2]
    d=get(f)
    if 'data-rv-temporary=' not in d.get('timeline_panel',''):continue
    a=d['audit']
    loose={int(t.split(':')[0]):n for n in ET.fromstring(d['timeline_panel']).iter() if n.get('data-rv-temporary')!=None for t in n.get('data-rv-proofs','').split()}
    for tag in (['combo'] if name.startswith('combos/') else ['corpus']+['book']*name.startswith('book/')):
        totals[tag,'affected']+=1
        for i,n in loose.items():
            r=a['records'][i];k=r['fact']['kind']
            totals[tag,k]+=1
            if tag!='book':print(name,i,k,r['brief'],r['mark'],r['witness'],r['delivery'],r['evidence'][:320],sep='\t',file=out)
print(totals)
