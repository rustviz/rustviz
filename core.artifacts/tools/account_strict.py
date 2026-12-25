"""Explain the strict checker's raw count. Retain every original verdict.

Measurement findings have explicit evidence, kept beside each case. The
remaining groups are by the decision in the table or drawing that should
be reviewed. Multiple questions about one reason are counted separately.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,re,sys
root=Path(sys.argv[1])
evidence=Path(sys.argv[2]) if len(sys.argv)>2 else root
trace='trace-test' if '--test' in sys.argv else 'trace'
instructions='--check-instructions' in sys.argv
if json.loads((root/(trace+'-differences.json')).read_bytes()):
    raise RuntimeError('unreconciled raw verdicts')
def variant(d):
    if isinstance(d,str):return d
    return next(iter(d),'') if isinstance(d,dict) else ''

def cases(r):
    for b,p in (r.get('proof') or {}).get('parts',[]):
        for c in p.get('causes',[]):yield b,c

def back_no_reason(r):
    if r['cause']!='one end' or ':arrow:' not in r['id']:return
    loans=[]
    for b,c in cases(r):
        a=c['data'].get('Event',{}).get('what',{}).get('Transfer',{}).get('Back')
        if not a:return
        val=a['from']['value']
        last=val['last'] if isinstance(val,dict) and 'last' in val else val
        if last is not None:return
        src,dst=a['from']['at'],a['to']['at']
        if not ('Column' in src and 'Column' in dst):return
        loans.append([b,c['fact'],src,dst])
    said=r['page']
    if loans and said and all('BorrowEnds' in s['claim'] and s['claim']['BorrowEnds']['last'] is None for s in said):
        return loans

def back_facts(r,compiler,tables,mark):
    """Verify the exceptional wording by the visible ends, the
    independent BorrowSet entry and the live-to-dead transition."""
    if not mark or not all(isinstance(x,dict) and 'Column' in x for x in (mark['on'],mark['to'])):return False
    origins=[]
    for b,c in cases(r):
        i=c['fact']['End']
        end=tables[b]['releases'][i]
        loan=end['loan']
        info=compiler[b]['loans'][loan]
        kind='Shared' if info['kind']=='Shared' else 'Mutable'
        if not end['before'] or end['after']:return False
        origins.append((loan,kind,info['place']))
    for s in r['page']:
        claim=s['claim']['BorrowEnds']
        if not claim['of'] or not claim.get('loans'):return False
        for l in claim['loans']:
            if not any((l,claim['how'],name.get('place')) in origins for name in claim['of']):return False
        for name in claim['of']:
            if not any((l,claim['how'],name.get('place')) in origins for l in claim['loans']):return False
    return True

def declared(table,local,label):
    vs=table['vars']
    if local>=len(vs):return False
    return any(n.get('name')==label for n in vs[local].get('names',[]))

def wrong_declaration(r,b,locations):
    how=r.get('judged',[])
    if r.get('body') not in how:return
    ix=how.index(r['body'])
    for field,(x,p,chosen) in r.get('parts',{}).items():
        if field!='x0' or not p or not chosen[ix]:continue
        name=re.match(r'\**(\w+)',x)
        if not name or not declared(b,p[0],name[1]):continue
        locals={q[0] for q in chosen[ix]}
        if p[0] not in locals and all(declared(b,l,name[1]) for l in locals):
            # The judge chose a different variable. Also require that
            # the page's variable did take part in the stated action.
            # This settles only the identity of the source. Placement
            # at the receiving row is audited separately.
            if instructions:
                claim=r['translated'][r['translated_index']]['claim']
                if not any(q['claim']==claim for q in r['page']):continue
                tag=variant(claim)
                method={'Moves':'Move','CopiedTo':'Copy'}.get(tag)
                if not method:continue
                source=claim[tag]['what'].get('place')
                if not source or source['local']!=p[0]:continue
                if not any(body==b['body'] and e['k']==method and
                           e['at']==locations[body][c['at']] and e['place']==source
                           for body,c in cases(r) for e in b['events']):continue
            return [x,p,chosen[ix]]

def same_read_write(r,compiler,locations):
    if not (r['cause']=='act' and r['form']=='reads' and 'is written on' in r['why']):return
    row=r['position'][1] # the source row, including any lines hidden from the panel
    cs=r.get('page') or []
    for x in cs:
        claim=x['claim']
        if 'Reads' not in claim: continue
        p=claim['Reads']['what'].get('place')
        if p is None:continue
        if not any('Changes' in y['claim'] and y['claim']['Changes']['what'].get('place')==p and y.get('when')==x.get('when') for y in cs): continue
        found=defaultdict(dict)
        for b,c in cases(r):
            if b not in locations:continue
            what=c['data'].get('Event',{}).get('what',{})
            v=variant(what)
            if v not in ['Change','Inspect'] or what[v]['what'].get('place')!=p:continue
            at=locations[b][c['at']]
            if compiler[b]['sites']['bb%d[%d]'%tuple(at)]['line']!=row:continue
            for e in compiler[b]['events']:
                if e.get('place')!=p or e['at']!=at: continue
                if (v=='Change' and e['k']=='Assignment') or (v=='Inspect' and e['k']=='Copy'):
                    found[b][v]=[b,e['k'],at]
        for body,facts in found.items():
            if len(facts)==2:return [p,facts,row]

def discriminant_and_move(r,compiler,locations):
    """A discriminant is read before the selected payload moves out.
    Require both actual operations on the same mark and in the MIR."""
    if (r['form'],r['cause'])!=('reads','mode') or ' moves on L' not in r['why']:return
    row=r['position'][1]
    c=r['translated'][r['translated_index']]['claim'].get('Reads',{})
    if not c.get('discriminant'):return
    enum=c['what'].get('place')
    if not enum:return
    page=[q['claim'] for q in r['page'] if isinstance(q['claim'],dict)]
    moved=[q['Moves']['what'].get('place') for q in page if 'Moves' in q]
    if not moved or not any(q.get('Reads')==c for q in page):return
    here=defaultdict(dict)
    for b,a in cases(r):
        events=compiler[b]['events']
        at=locations[b][a['at']]
        if compiler[b]['sites']['bb%d[%d]'%tuple(at)]['line']!=row:continue
        event=a['data'].get('Event',{}).get('what',{})
        if event.get('Inspect',{}).get('discriminant') and any(
                e['at']==at and e.get('input')==enum and e.get('op')=='Discriminant' for e in events):
            here[b]['read']=at
        give=event.get('Transfer',{}).get('Give',{})
        if give.get('method')!='Move':continue
        part=give['from']['value'].get('place')
        if not part or part not in moved or part['local']!=enum['local']:continue
        prefix=enum['projection']
        if part['projection'][:len(prefix)]!=prefix:continue
        if any(e['at']==at and e.get('place')==part and e['k']=='Move' for e in events):
            here[b]['move']=[part,at]
    for b,facts in here.items():
        if len(facts)==2:return [b,row,enum,facts]

def reference_instruction(r,compiler,locations,tables):
    """Use the Rvalue::Ref itself. A guard reference is a real store,
    and a shared reborrow can have no tracked BorrowIndex at all."""
    form,cause=r['form'],r['cause']
    if (form,cause) not in (('lend','state'),('lend','holder'),('ends','holder')):return
    raw=r['translated'][r['translated_index']]['claim']
    if not isinstance(raw,dict) or not any(q['claim']==raw for q in r['page']):return
    row=r['position'][1]
    if form=='lend':
        c=raw.get('BorrowMade',{})
        if not c:return
        if cause=='state' and not re.fullmatch(r'rustc makes no borrow of .+ on L\d+',r['why']):return
        if cause=='holder' and not re.fullmatch(r'.+ gets no borrow of .+ by its type',r['why']):return
        place=c['what'].get('place')
        holder=c['by'].get('Holder') if isinstance(c.get('by'),dict) else None
        loan=c.get('loan')
    else:
        if ' never has a borrow of ' not in r['why']:return
        c=raw.get('BorrowEnds',{})
        if len(c.get('of',[]))!=1 or len(c.get('loans',[]))!=1:return
        place=c['of'][0].get('place')
        holder=c.get('last')
        loan=c['loans'][0]
    if not place:return
    for b,q in cases(r):
        body=compiler[b]
        if body['name'] not in r.get('judged',[]):continue
        at=locations[b][q['at']]
        if form=='lend':
            source=q['data'].get('Event',{}).get('what',{}).get('Transfer',{}).get('Lend',{})
            if not source or source['from']['value']['what']!=c['what']:continue
            if body['sites']['bb%d[%d]'%tuple(at)]['line']!=row:continue
            origin=at
        else:
            if 'End' not in q['fact']:continue
            release=tables[b]['releases'][q['fact']['End']]
            if release['loan']!=loan or not release['before'] or release['after']:continue
            origin=body['loans'][loan]['at']
        for e in body['events']:
            if e['k']!='Borrow' or e['at']!=origin or e['place']!=place or e['loan']!=loan:continue
            if c['how']!=('Shared' if e['kind']=='Shared' else 'Mutable'):continue
            dest=e['store']
            if not dest or not any(d['at']==origin and d['k']=='Assignment' and
                                   d['place']==dest and d['op']=='Ref' for d in body['events']):continue
            evidence=[b,origin,loan,place,dest,e['kind']]
            is_guard=body['vars'][dest['local']].get('guard_ref')
            if cause=='holder':
                if not is_guard or not holder or holder.get('place')!=dest:continue
                if not declared(body,dest['local'],holder['text']):continue
                if form=='ends' and dest['local'] not in release['last']:continue
                return 'direct guard store to the named holder',evidence
            if is_guard:return 'reference made for a guard',evidence
            if loan is None:return 'untracked reference instruction',evidence
            return 'tracked reference instruction',evidence

def type_correct(r,b):
    if r['cause']!='type' or 'raw pointer' not in r['text']:return
    for s in (r.get('page') or []):
        tag=variant(s['claim'])
        if tag not in ['Holds','GetsNew']:continue
        v=s['claim'][tag]
        p=v.get('what',{}).get('place')
        if not p or p.get('projection') or v.get('noun')!='raw pointer':continue
        t=b['vars'][p['local']]['ty']
        if re.match(r'\*(?:mut|const) ',t):return [p,t]

def tracked(r,compiler):
    seen=[]
    for b,c in cases(r):
        state=c['data'].get('State',{}).get('Here',{})
        if 'Lent' not in state:continue
        loan=state['Lent']['loan']
        if 'loan' not in loan:continue
        actual=compiler[b]['loans'][loan['loan']]
        if actual['place']!=loan['what'].get('place'):
            seen.append([b,loan['loan'],loan['what'],actual['place']])
    return seen

def entry_transition(r,tables,compiler):
    # The last arrow/dot in the predecessor can be the first mark of
    # the arm. A test for loans still active *inside* the arm misses
    # exactly the ones killed by the incoming edge. Require a second
    # rustc dump entry for the exact edge and the complete place.
    if r['form']!='ends':return
    if r['cause']=='place' and re.fullmatch(r"rustc has no loan of .+ on L\d+",r['why']):
        predecessors=None
    elif instructions and r['cause']=='until' and re.fullmatch(
            r'no borrow of .+ ends on L\d+: it ends on L[\d, L]+',r['why']):
        predecessors=list(map(int,re.findall(r'L(\d+)',r['why'].split('it ends on ')[-1])))
    else:return
    row=r['position'][1]
    said=(r.get('translated') or [])[r['translated_index']]['claim']
    if 'BorrowEnds' not in said:return
    claim=said['BorrowEnds']
    if len(claim['of'])!=1 or len(claim['loans'])!=1:return
    loan=claim['loans'][0]
    what=claim['of'][0]['place']
    for b,c in cases(r):
        if 'End' not in c['fact'] or c['row']!=row or c['way'] is None:continue
        table=tables[b]
        raw=compiler[b]
        if raw['name'] not in r.get('judged',[]):continue
        event=table['releases'][c['fact']['End']]
        if event['loan']!=loan or not event['before'] or event['after'] or event['joined']:continue
        if c['at']!=event['to'] or c['way']!=event['edge'] or not event['surviving']:continue
        if not c['arms']:continue
        from_at,to_at=(table['locations'][event[k]] for k in ('from','to'))
        site=raw['sites']['bb%d[%d]'%tuple(to_at)]
        if site['line']!=row:continue
        if predecessors is not None and raw['sites']['bb%d[%d]'%tuple(from_at)]['line'] not in predecessors:continue
        bh=raw['loans'][loan]
        if bh['place']!=what or claim['how']!=('Shared' if bh['kind']=='Shared' else 'Mutable'):continue
        if not any(e['k']=='LoanEnd' and not e['imaginary'] and
                   e['loan']==loan and e['place']==what and e['at']==from_at and e['successor']==to_at for e in raw['events']):continue
        return [b,loan,what,from_at,to_at,row,c['arms']]


def decide(r,compiler,locations,eligible,tables):
    form,cause,kind=r['form'],r['cause'],r['kind']
    parts=list(cases(r))
    names={compiler[b]['name'] for b,c in parts if b in compiler}
    judged=r.get('judged',[])
    proof=back_no_reason(r)
    if proof and r['id'] in eligible and (not instructions or back_facts(r,compiler,tables,eligible[r['id']])):
        return 'measurement','kind 13 names no unused holder',proof
    if names and judged and not names.intersection(judged) and names.issubset(r.get('available',[])):
        return 'measurement','different body',[sorted(names),judged]
    if len(names)==1 and len(parts)>0 and parts[0][0] in compiler:
        b=compiler[parts[0][0]]
        proof=wrong_declaration(r,b,locations)
        if proof:return 'measurement','different declaration',proof
        proof=type_correct(r,b)
        if proof:return 'measurement','compiler raw pointer type',proof
    proof=same_read_write(r,compiler,locations)
    if proof:return 'measurement','read and write on one mark',proof
    if instructions:
        proof=discriminant_and_move(r,compiler,locations)
        if proof:return 'measurement','discriminant and move on one mark',proof
        proof=reference_instruction(r,compiler,locations,tables)
        if proof:return 'measurement',*proof
    proof=entry_transition(r,tables,compiler)
    if proof:return 'measurement',('judge names predecessor' if r['cause']=='until' else 'no longer live at entry of arm'),proof
    subject=tracked(r,compiler)
    if subject:return 'review','name of the loan place',subject
    facts=sorted({variant(c['fact']) for b,c in parts})
    subject=r.get('translated_tag','')
    if kind=='arrow':group='passage endpoints'
    elif form=='ends':group='release of a loan'
    elif form=='reads':group='operand classified as read'
    elif form=='scope':group='placement of scope exit'
    elif form in ('dropped','old','before','remaining','left'):group='destruction and remaining value'
    elif form=='lend':group='origin and destination of a borrow'
    elif form in ('points','borrows','keeps','also','borrowed'):group='target and holders of a loan'
    elif form in ('moves','copy','copied','comes','newvalue','passed','packed','callergets'):group='destination of an operand'
    elif 'Junction' in facts:group='state at geometric junction'
    elif 'Entry' in facts:group='state when a parameter arrives'
    elif 'Line' in facts:group='state at insertion on line'
    elif kind=='when':group='branch condition'
    elif kind=='drop':group='destruction and remaining value'
    elif kind=='until':group='duration of a loan'
    else:group=kind+' '+form
    return 'review',group,[subject,facts]

def context(d):
    checks=d['checks']
    compiler={b['body']:b for b in checks['rustc']}
    tables={b["body"]:b for b in checks["witnesses"]}
    locs={b['body']:b['locations'] for b in checks.get('witnesses',[])}
    marks=checks['marks']
    eligible={}
    for mid,j in marks['elements']:
        if ':arrow:' not in mid:continue
        mark=marks['list'][j]
        if mark.get('on') and mark.get('reason',{}).get('parts'):eligible[mid.replace('\ue000','')]=mark
    return compiler,locs,eligible,tables

def analyze(job):
    key,items=job
    d=json.loads(gzip.decompress((evidence/'pages'/(key+'.json.gz')).read_bytes()))
    args=context(d)
    out=[]
    for r in items:
        kind,why,proof=decide(r,*args)
        out.append([kind,why,key,r['id'],r['kind'],r['form'],r['cause'],r['why'],proof])
    return out

def main():
    items=defaultdict(list)
    for line in (root/(trace+'.jsonl')).open():
        r=json.loads(line)
        items[r['file']].append(r)
    names=defaultdict(set)
    counts=Counter()
    examples={}
    label='instruction-proof' if instructions else 'accounted'
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(root/(label+'.jsonl')).open('w') as f:
        for group in pool.map(analyze,items.items(),chunksize=5):
            for record in group:
                domain,cause,key,*_=record
                for tag in (domain,domain+' '+cause,'all'):
                    names[tag].add(key)
                    counts[tag]+=1
                examples.setdefault(domain+' '+cause,record)
                print(json.dumps(record,separators=(',',':'),ensure_ascii=False),file=f)
    stats={k:[n,len(names[k])] for k,n in counts.most_common()}
    (root/(label+'.json')).write_text(json.dumps(dict(cases=stats,examples=examples),indent=2,ensure_ascii=False)+'\n')
    for tag in ['all','measurement','review']:
        groups={n[len(tag)+1:]:s for n,s in stats.items() if n.startswith(tag+' ')}
        print(root.name,tag,stats.get(tag),len(groups),'groups (cases/programs)',', '.join(f'{k} {n}/{p}' for k,(n,p) in groups.items()))
if __name__=='__main__':main()
