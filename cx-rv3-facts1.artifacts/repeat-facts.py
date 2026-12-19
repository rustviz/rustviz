"""Investigate the evidence underlying each repeated sentence by exact offsets.
This is diagnostic work on the producer. It grants no credit in the ledger."""
from read import *
from collections import defaultdict,Counter
import csv,re
sys.path.insert(0,'scripts')
from rv3_words import clauses
B=Path(os.environ['RUNDIR'])/'big'
tag,table=sys.argv[1:3]
rows=defaultdict(list)
for row in csv.DictReader(open(B/(table+'.tsv')),delimiter='\t'):
    if row['kind']!='duplicate':continue
    prefix={'examples':'examples-','generated':'generated-'}.get(row['suite'],'')
    rows[prefix,row['file']].append(row)
def detail(p):
    f=p['fact']
    k=f['kind']
    v={'Caption':'label','Drop':'decision','Access':'access','Store':'origin','Handoff':'delivery','Result':'via','Borrow':'usage','End':'link','Copy':'to','Move':'to'}.get(k)
    if k=='Handoff':
        z=f[v]
        k+='>src' if z['source_side']else '>dest'
        z=z.get('origin')
    elif v:z=f.get(v)
    else:z=None
    if isinstance(z,dict):k+='.'+next(iter(z),'-')
    if isinstance(z,str):k+='.'+z
    return k
def original(p):
    return rec[p['fact']['label']['Related']['original']] if detail(p)=='Caption.Related' else p
def loan(p):
    q=original(p)
    l=q['fact'].get('loan')
    if not isinstance(l,dict):return None
    return q['body'],l['issue'],l.get('index'),l['region']
def what(p):
    if not p:return '-'
    w=p.get('written','')
    if isinstance(w,dict):return next(iter(w))
    return w or detail(p)
def issue(p):return sorted(set(what(q)for q in starts.get(loan(p),()))) or ['-']
keys=defaultdict(Counter)
for (prefix,name),group in rows.items():
    f=B/(prefix+tag)/(name+'.z')
    data=get(f)
    rec=data['audit']['records']
    starts=defaultdict(list)
    bynode=defaultdict(list)
    for p in rec:
        if p['panel']!='timeline':continue
        bynode[p['node']].append(p)
        if p['fact']['kind']in ('Borrow','Reserve') and loan(p):starts[loan(p)].append(p)
    nodes=[(j,q)for j,q in enumerate(ET.fromstring(data['timeline_panel']).iter())
           if any(x in q.attrib for x in ('data-rv-id','data-tooltip-text','data-tooltip-brief'))]
    for row in group:
        n,node=nodes[int(row['element'])]
        assert node.get('data-rv-id')==row['mark']
        ps=bynode[n]
        s=row['style']
        k='brief_range' if s=='brief'else 'range'
        full=' '.join(p[s]for p in ps)
        i=0;copies=[]
        for sentence in clauses(full):
            j=full.index(sentence,i);i=j+len(sentence)
            if sentence!=row['text']:continue
            lo,hi=len(full[:j].encode()),len(full[:i].encode())
            t=[p for p in ps if p[k][0]<hi and lo<p[k][1]]
            assert t
            copies.append(t)
        if len(copies)!=int(row['copies'])+1:
            # The viewer may join a sibling dot and call at one point.
            # Count those observations apart from the emitting node.
            keys[s]['viewer','-','-','-','-','-']+=1
            print(json.dumps(dict(file=name,slug=prefix+tag,node=n,element=int(row['element']),mark=row['mark'],style=s,text=row['text'],messages=full,sig=['viewer'],where='joined',proofs=[]),ensure_ascii=False))
            continue
        flat=[p for cp in copies for p in cp]
        def shape(p):
            q=original(p)
            return [p['id'],q['id'],q['body'],q['witness'],q['arm'],q.get('cue'),detail(q),q[s],loan(p),issue(p)]
        same=lambda key:len(set(key(original(p))for p in flat))==1
        identical=all(flat[0][s]==p[s]for p in flat)
        roles=' & '.join(sorted(set(' + '.join(map(detail,cp))for cp in copies)))
        facts=' & '.join(sorted(set(' + '.join(detail(original(p))for p in cp)for cp in copies)))
        kind='quote' if facts!=roles else 'original'
        cue='same path' if same(lambda p:(p['arm'],str(p.get('cue'))))else 'paths differ'
        wid='same location' if same(lambda p:p['witness'])else 'several locations'
        eq='same messages' if identical else 'partial'
        src='-' if not any(map(loan,flat))else 'one loan' if same(loan)else 'loans differ'
        why='/'.join(sorted(set(z for p in flat for z in issue(p))))
        sig=(facts,src,cue,eq,kind,why)
        keys[s][sig]+=1
        print(json.dumps(dict(file=name,slug=prefix+tag,node=n,element=int(row['element']),mark=row['mark'],style=s,text=row['text'],messages=full,sig=sig,where=wid,proofs=[[shape(p)for p in cp]for cp in copies]),ensure_ascii=False))
for style,c in keys.items():
    for k,n in c.most_common():print(style,n,*k,sep='\t',file=sys.stderr)
