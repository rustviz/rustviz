"""Describe all 16 changes and inspect every new question in the three growing groups.
The frozen verdicts and proof membership are inputs only. Match multiplicities
by the full question. For the increases, compare the underlying instruction,
using its local body id and MIR location in both versions, not a caption.
"""
from collections import Counter,defaultdict
from pathlib import Path
import gzip,json,re,sys

old,new,out=map(Path,sys.argv[1:4])
sources=json.loads((new/'sources.json').read_bytes())
targets=['origin and destination of a borrow','move building','reason changes']
def records(path):
    with (path/'instruction-proof.jsonl').open() as f,(path/'trace.jsonl').open()as t:
        for a,b in zip(f,t,strict=True):
            cat,g,k,mid,kind,form,q,why,proof=json.loads(a)
            if cat=='review':yield (g,k,mid,kind,form,q,why),b

def read(folder,k):
    with gzip.open(folder/'pages'/(k+'.json.gz')) as f:return json.load(f)['checks']

def witness(cs):
    return {b['body']:b for b in cs['witnesses']}

def key(ws,b,c):
    if not isinstance(c['fact'],dict)or'Access'not in c['fact']:return None
    z=c['fact']['Access']
    return b,tuple(ws[b]['locations'][z['at']]),z['index']

def index(cs):
    ws=witness(cs)
    ix=defaultdict(list)
    for mid,num in cs['marks']['elements']:
        for b,part in cs['marks']['list'][num]['reason']['parts']:
            for c in part['causes']:
                s=key(ws,b,c)
                if s is not None:ix[s].append([mid,c['row'],c['data']])
    return ix

def reconstruct(k,items):
    before=read(old,k)
    after=read(new,k)
    ix=index(before)
    ws=witness(after)
    raw={b['body']:b for b in after['rustc']}
    src=Path(sources[k]).read_bytes()
    def info(b,loc):
        c=raw[b]['sites']['bb%d[%d]'%tuple(loc)]
        start,end=c['callsite']
        return dict(at=loc,line=c['line'],scope=[1+src[:start].count(b'\n'),1+src[:end].count(b'\n')],
                    code=src[start:end].decode(errors='replace')[:175],
                    events=[e for e in raw[b]['events']if e['at']==list(loc)])
    for item,x in items:
        group,_,mid,kind,form,q,why=item
        line=int(re.search(r'@L(\d+)',mid)[1])
        claim=x['translated'][x['translated_index']]['claim']
        core=next(iter(claim.values()))
        matches=[]
        for b,part in x['proof']['parts']:
            for c in part['causes']:
                event=c['data'].get('Event',{}).get('what',{})
                trans=event.get('Transfer',{})
                source=key(ws,b,c)
                if not source:continue
                if group==targets[2] and 'Change'in event:
                    if core.get('what')!=event['Change']['what']:continue
                elif group==targets[1]and'Give'in trans:pass
                elif group==targets[0]and'Lend'in trans:
                    value=trans['Lend']['from']['value']
                    if value['what']!=core['what'] or value.get('loan')!=core.get('loan'):continue
                else:continue
                _,loc,operand=source
                row=info(b,loc)
                row.update(body=b,name=raw[b]['name'],source=c,operand=operand,before=ix.get(source,[]))
                if trans:
                    give=next(iter(trans.values()))
                    target=give['to']['at']
                    if isinstance(target,dict)and'Call'in target:
                        row['call']=info(b,ws[b]['locations'][target['Call']])
                    if isinstance(target,dict)and'Column'in target:
                        row['receipt']=info(b,ws[b]['locations'][target['Column'][1]])
                    i=core.get('loan')
                    if i is not None:
                        loan=raw[b]['loans'][i]
                        row['store']=loan
                        row['guard']=raw[b]['vars'][loan['store']['local']]['guard_ref']
                        row['type']=raw[b]['vars'][loan['place']['local']]['ty']
                        row['releases']=[r for r in raw[b]['events']if r['k']=='LoanEnd'and r['loan']==i]
                matches.append(row)
        assert len(matches)==1,(item,claim,len(matches))
        selected=matches[0]
        route=selected['source']['data']['Event']['what']
        if selected.get('guard'):
            why_new='guard local'
        elif 'call'in selected:
            why_new='call spanning rows'
        elif 'Change'in route:
            why_new='write on another row'
        elif 'receipt'in selected:
            why_new='value from another row'
        else:why_new='other'
        yield dict(file=k,group=group,question=q,cause=why_new,mark=mid,row=line,text=x['text'],
                   why=why,claim=claim,proof=selected)

base=Counter(i for i,_ in records(old))
stats=defaultdict(lambda:defaultdict(Counter))
def note(g,what,k):stats[g][what][k]+=1
jobs=defaultdict(list)
for i,raw in records(new):
    g,k=i[:2]
    if base[i]:
        base[i]-=1
        note(g,'same',k)
    else:
        note(g,'new',k)
        if g in targets:jobs[k].append((i,json.loads(raw)))
for (g,k,*_),n in base.items():
    if n:stats[g]['gone'][k]+=n
facts=[]
cols=Counter()
for k,items in jobs.items():
    for x in reconstruct(k,items):
        cols[(x['group'],x['question'],x['cause'])]+=1
        facts.append(x)
assert len(facts)==sum(stats[n]['new'].total() for n in targets)
res={g:{k:[v.total(),len(v)]for k,v in records.items()}for g,records in stats.items()}
out.mkdir(exist_ok=True,parents=True)
(out/'changes.json').write_text(json.dumps(res,indent=2)+'\n')
(out/'increases.json.gz').write_bytes(gzip.compress(json.dumps(facts,ensure_ascii=False,separators=(',',':')).encode(),mtime=0))
for cat,n in cols.items():print(*cat,n)
print('total',len(facts),'programs',len(jobs))
