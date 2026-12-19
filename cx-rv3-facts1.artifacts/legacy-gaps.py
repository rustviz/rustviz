"""Diagnostic grouping, never input to the reader or a coverage judgement."""
from collections import Counter,defaultdict
import json,os,sys,zlib,gzip
from pathlib import Path

base=Path(os.environ['RUNDIR'])/'big'
tag=sys.argv[1]
gaps=[]; classes=defaultdict(Counter); rs=Counter(); sample={}; count=Counter()
with gzip.open(base/('old-'+tag+'.gz'),'rt') as legacy:
    for line in legacy:
        r=json.loads(line)
        name=r['program']
        suite=name.split('/')[0] if name.startswith(('book/','combos/'))else 'corpus'
        bodies=None
        count[suite,'programs']+=1
        for item in r['events']:
            e=item['raw']; l=e['place']['local']; op=e['k']; count[suite,'total']+=1
            if rule:=item['rule']:
                if rule=='C8':
                    rs[item.get('detail')]+=1
                    sample.setdefault(item.get('detail'),(name,item['body'],item['index']))
                count[suite,rule]+=1
            if item['stated'] or item['rule'] or item.get('steps'):continue
            if bodies is None:
                bodies={b['body']:b for b in map(json.loads,zlib.decompress((base/tag/(name+'.rustc')).read_bytes()).splitlines())}
            d=bodies[item['body']]; v=d['vars'][l] if l<len(d['vars'])else {}
            own=op=='RuntimeDrop' or bool(v.get('needs_drop'))
            wrote=op in ('Assignment','CallResult')
            deps=[q for q in d['events'] if q['place']['local']==l and q['k'] in (('Copy','Move','Borrow','DropSite','LoanEnd','ReferentWrite','Activation') if wrote else ('Assignment','CallResult','Borrow'))]
            def what(x):
                return 'constant' if x.get('constant') else (x.get('aggregate') or {}).get('kind') or x.get('operator') or x.get('op') or x['k']
            tier= 'own' if own else ('pointer' if v.get('ref') or e.get("repr",{}).get('plain')==False else 'other')
            shape='field' if e['place']['projection'] else 'root'
            group=(tier,item['owner'].split('-')[0],op, what(e),shape,','.join(sorted(set(what(c) for c in deps))))
            classes[suite][group]+=1
            sample.setdefault((suite,group),(name,item['body'],item['index'],item['line'],v.get('ty')))
            count[suite,'gap']+=1
            gaps.append(dict(program=name,suite=suite,group=group,ty=v.get('ty'),**item))
with (base/('lg-'+tag+'.jsonl')).open('w') as out:
    for g in gaps:print(json.dumps(g,ensure_ascii=False,separators=(',',':')),file=out)
with (base/('lg-'+tag+'.c8')).open('w') as out:
    for rule,n in rs.most_common():print(n,rule,*sample[rule],file=out)
for suite in ('book','corpus','combos'):
    print('suite',suite,dict((k,v)for (s,k),v in count.items()if s==suite))
    for tier in ('own','pointer','other'):
        print('tier',tier,sum(n for g,n in classes[suite].items()if g[0]==tier))
        for g,n in classes[suite].most_common():
            if g[0]==tier:print(n,*g,*sample[suite,g])
