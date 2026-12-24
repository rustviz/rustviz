"""Check the state after the paths of an optional event can meet.

Start from the published identity of each marked gap. Go backwards on
real MIR edges until the most recent move or initialization of this
place. For loans, stop on an issue or a LoanEnd of that loan. Do not read
the product's flow facts, move paths, active sets, limits or gap answers.
Keep positions for which the two edges cannot be identified separately.
"""
from collections import defaultdict, Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'judge'))
from evidence import key, prefix, variant

def matches(s,tag,may):
    return variant(s)==tag and s[tag]['may']==may

def control(s,tag,expected,note,label):
    changed={tag:dict(s[tag],may=not expected)}
    note(('missed ' if matches(changed,tag,expected) else 'rejected ')+label)

class Facts:
    def __init__(self,raw,table):
        self.w=table
        self.events=defaultdict(list)
        self.moves=defaultdict(set)
        self.stores=defaultdict(set)
        self.loans={x['loan']:x for x in raw['loans']}
        self.named=defaultdict(set)
        self.dead=defaultdict(set)
        self.pred=defaultdict(list)
        self.places={}
        self.var=raw['vars']
        self.present=defaultdict(set)
        for row in raw['events']:
            q=tuple(row['at'])
            self.events[q].append(row)
            if row['k']=='LoanEnd' and not row['imaginary']:
                self.dead[row['loan']].add((q,tuple(row['successor'])))
        for block in raw['blocks']:
            if not block['real'] or block['cleanup']:continue
            a,n=block['end']
            for j in range(n):
                self.pred[a,j+1].append((a,j))
            for q in block['targets']:
                if q[0] not in block.get('invalid',()):
                    self.pred[tuple(q)].append((a,n))
        self.incoming=defaultdict(list)
        for i,(a,b) in enumerate(self.w['edges']):
            self.incoming[b].append(i)

    def loc(self,n):
        return tuple(self.w['locations'][n])

    def starts(self,at):
        if 'Before' in at:
            target=self.loc(at['Before'])
            return tuple((p,target)for p in self.pred[target])
        if 'Along' in at:
            ix=[at['Along']]
        else:
            cut,n=at['Entering']
            ix=set(self.w['cuts'][cut][3]).intersection(self.incoming[n])
        return tuple((self.loc(i),self.loc(j))for i,j in (self.w['edges'][e]for e in ix))

    def add(self,r):
        ev=r['data'].get('Event',{})
        if not ev.get('may'):return
        x=ev['what']
        move=x.get('Transfer',{}).get('Give')
        store=x.get('Store') or x.get('Transfer',{}).get('Result',{}).get('to',{}).get('value')
        if move and move['method']=='Move':
            if p:=move['from']['value'].get('place'):
                self.places[key(p)]=p
                self.moves[key(p)].add(self.loc(r['at']))
        if store and 'Into' in store:
            if p:=store['Into']['what'].get('place'):
                self.places[key(p)]=p
                self.stores[key(p)].add(self.loc(r['at']))
        if 'End' in r['fact']:
            e=x.get('End',{}).get('loan') or x['Transfer']['Back']['to']['value']
            self.named[e.get('loan')].add('end')
        if y:=x.get('Transfer',{}).get('Lend'):
            e=y['from']['value']
            self.named[e.get('loan')].add('issue')

    def prior(self,starts,stop):
        todo=list(starts)
        closed=set()
        out=set()
        while todo:
            pair=todo.pop()
            if pair in closed:continue
            closed.add(pair)
            at,to=pair
            if cause:=stop(at,to):
                out.add((cause,at,to))
            elif at==(0,0):
                out.add(('entry',at,to))
            else:
                todo.extend((p,at)for p in self.pred[at])
        return out

    def definitions(self,starts,p):
        def stop(at,to):
            ops=[e for e in self.events[at]if e.get('place') and prefix(e['place'],p)]
            # Evaluate operands before storing the destination.
            for e in ops:
                if e['k'] in ('CallResult','Assignment','Parameter') and (
                       not e.get('successor') or tuple(e['successor'])==to):return 'present'
            for e in ops:
                if e['k']=='Move' and e.get('move_out'):return 'moved'
                if e['k']=='ScopeEnd':return 'exit'
        return self.prior(starts,stop)

    def credit(self,starts,loan):
        issued=tuple(self.loans[loan]['at'])
        dead=self.dead[loan]
        def stop(a,t):
            if (a,t) in dead:return 'released'
            if a==issued:return 'issued'
        options=self.prior(starts,stop)
        seen={k for k,*_ in options}
        return (bool('issued' in seen), seen=={'issued'},options)

    def run(self,mark,r,s,note):
        if 'Line' not in r['fact']:return
        _,at=r['fact']['Line']
        starts=self.starts(at)
        if not starts:return
        cols=mark['on'].get('Column',{}).get('places',[])
        typ=variant(s)
        if typ=='OtherPathBeside':return
        for place,target in self.places.items():
            if not any(prefix(p,target) for p in cols):continue
            choices=self.definitions(starts,target)
            hits={k for k,p,_ in choices if p in (self.moves[place]|self.stores[place])}
            if not hits:continue
            outcomes={k for k,*_ in choices}
            proof=[target,at,sorted(choices),s]
            if not 'present' in outcomes:
                note('move without arriving alternative',proof)
                continue
            if 'moved' in outcomes:
                if matches(s,'MovedOut',True):
                    note('may have moved at join',proof)
                    control(s,'MovedOut',True,note,'definite move at join')
                else:note('review moved join '+typ,proof)
            elif 'entry' in outcomes and not self.var[target['local']]['arg']:
                if matches(s,'NoValue',True):
                    note('may have no value at join',proof)
                    control(s,'NoValue',True,note,'definite absence at join')
                else:note('review uninitialized join '+typ,proof)
            elif 'exit' in outcomes:note('scope ends on one path',proof)
            else:note('receipt on every surviving path',proof)
        if not self.named or typ!='Borrowed':return
        line=s[typ]
        target=line['what'].get('place')
        selected=line.get('loan')
        if target is None:return
        group=[]
        for n,l in self.loans.items():
            if l['place']!=target or not (l['kind']=='Shared' if line['how']=='Shared' else l['kind'].startswith('Mut')):continue
            live,always,evidence=self.credit(starts,n)
            if live:group.append((n,always,sorted(evidence)))
        relevant=[n for n,_,_ in group if n in self.named]
        proof=[target,at,group,s]
        if selected in self.named and selected not in relevant:
            note('review no live origin',proof)
        if not relevant:return
        may=not any(always for _,always,_ in group)
        if not matches(s,'Borrowed',may):
            note('review limit '+('missing may' if may else 'extra may'),proof)
        elif may:
            note('possible loan remains at join',proof)
            for kind in {k for n in relevant for k in self.named[n]}:
                note('loan remains after possible '+kind,proof)
            control(s,typ,True,note,'definite loan at join')
        else:note('one loan reaches every way',proof)

def one(file):
    doc=json.load(gzip.open(file))
    d=doc['checks']
    marks=d['marks']
    counts=Counter()
    trials=[]
    if not any(s.get('may')for group in doc['claims'].values() for s in group):
        return counts,trials
    body={x['body']:x for x in d['rustc']}
    graph={w['body']:Facts(body[w['body']],w)for w in d['witnesses']}
    states=[]
    for mid,i in marks['elements']:
        mark=marks['list'][i]
        for b,part in mark['reason']['parts']:
            if b not in graph:continue
            for r in part['causes']:
                if mark['kind']=='Dot':graph[b].add(r)
                if 'Line' in r['fact'] and 'Here' in r['data'].get('State',{}):
                    states.append((mid,b,mark,r))
    for g in graph.values():
        if None in g.named:counts['possible loan without local index']+=1
    for mid,b,mark,r in states:
        def note(label,proof=None):
            counts[label]+=1
            if proof:trials.append([label,file.name[:-8],b,mid,proof])
        said=doc['claims'].get(mid,[])
        if len(said)!=1:
            note('review several claims',[r,said]);continue
        graph[b].run(mark,r,said[0]['claim'],note)
    return counts,trials

if __name__=='__main__':
    root=Path(sys.argv[1])
    pages=sorted((root/'pages').glob('*.json.gz'))
    total=Counter()
    files=Counter()
    examples=defaultdict(list)
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,gzip.open(root/'after-events.jsonl.gz','wt') as out:
        for nums,rows in pool.map(one,pages,chunksize=6):
            total.update(nums)
            files.update(nums.keys())
            for row in rows:
                if len(examples[row[0]])<4:examples[row[0]].append(row[1:])
                out.write(json.dumps(row,ensure_ascii=False)+'\n')
    report=dict(files=len(pages),counts={k:[n,files[k]]for k,n in total.items()},examples=examples)
    (root/'after-events.json').write_text(json.dumps(report,ensure_ascii=False,indent=1)+'\n')
    print(root.name,'states following possible events',report['counts'])
    assert pages and not any(k.startswith('missed')for k in total)
