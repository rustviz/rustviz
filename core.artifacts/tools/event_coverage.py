"""Check event certainty without using the drawing's set intersections.

An evaluation has several entries and several exits. Seek an actual witness and
an avoiding path separately, working *backwards* from each exit. Either
path has to encounter this column. The evidence is the table of visits
just before contraction, including the original edge IDs. The observed
facts and words are the ones on the emitted SVG elements.
"""
import re,os,json,gzip,sys
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import xml.etree.ElementTree as ET
sys.path.insert(0,str(Path(__file__).parent))
import evaluations
from drop_paths import intact_field
from next_limits import key, Gaps, verify
from return_evaluation import expressions,identity as expression_id
from event_sentences import check_sentence_set, event, consequence, replacements, sent

LANES={'On each pass','After the last pass','When ? returns early','When ? succeeds',None}
FORMS={'GetsNew','CallerGetsThis','Moves','CopiedTo','CopiedIntoNew','Reads','Changes',
       'ChangesThrough','BorrowMade','BorrowEnds','OutOfScope','ItsDropped','OldDropped'}
write="assign to" if os.environ.get("RV_READER_73") else "change"
MAY=re.compile(rf'\bmay (?:get|move|be (?:assigned|copied|returned|read|(?:re)?borrowed (?:im)?mutably(?! by ))|read|{write}|borrow|reborrow|end|go out)\b|[Ii]f it does, (?:its |the )')

def identity(r,w):
    f=r['fact']
    if 'End' in f:return ('release',w['releases'][f['End']]['loan'])
    ev=r['data']['Event']['what']
    if 'then' in ev.get('Leaves',{}):return ('scope',key(ev['Leaves']['what']))
    if 'Store' in ev:return ('receipt',key(ev['Store']))
    if 'Inspect' in ev:return ('read',key(ev['Inspect']['what']))
    if 'Transfer' in ev:
        (k,m),=ev['Transfer'].items()
        if k=='Result':return ('receipt',key(m['to']['value']))
        if k=='Give':return ('give',key(m['from']['value']),key(m['to']['value']),m['method'])
        if k=='Lend':
            loan=m['from']['value']
            return ('lend',key([loan['what'],*loan.get('also',[])]),loan['how'],key(m['to']['value']),key(m['duration']))
    return ('own',key(ev))

def introduction(w,r,row,j):
    first,arms=(r['row'],r['arms']) if j is None else w['decisions'][j]
    for where in (row,first):
        for a in reversed(arms):
            arm=w['arms'][a]
            if arm['lane'] and where in (arm['row'],arm['end']):
                return arm['lane']

def paths(nodes,exits,sites,without=frozenset(),domain=None):
    # Independent backward search. Require separate witnesses that
    # the column, the named lane and the event were encountered.
    seen=set()
    todo=[(i,False,False,domain is None) for i in exits if any(e not in without for e in nodes[i][3])]
    results=set()
    while todo:
        step=todo.pop()
        if step in seen:continue
        seen.add(step)
        n,live,hit,within=step
        _,_,ins,_,pins=nodes[n]
        hit |= n in sites
        live |= bool(pins)
        within = within or n in domain
        if not ins and live and within:results.add(hit)
        for src,e,on in ins:
            if src is None:
                if (on or live) and within:results.add(hit)
            elif e not in without:todo.append((src,on or live,hit,within))
    return results

def switches(raw):
    # A discriminant read is only evidence of a branch when the
    # temporary actually supplies a switch with distinct targets.
    for event in raw['events']:
        if event.get('op')!='Discriminant':continue
        bb,k=event['at']
        block=raw['blocks'][bb]
        if block['tested']==event['place'] and block['end']==[bb,k+1] and len({*map(tuple,block['targets'])})>1:
            yield event['input']

def payload(w,raw,index,c):
    slot=c['place']
    path=slot['projection']
    if 'discriminants' not in w and 'tested' not in c:
        # Previously recorded artifacts had only the local's tag.
        return (len(path)==2 and 'field' in path[1] and path[0].get('downcast') in set(c['variants'])
                and len(c['variants'])>1)
    tests=w.get('discriminants',{}).get(str(index),c.get('tested',[]))
    tag=False
    projected=[]
    for k,part in enumerate(path):
        if 'field' in part:continue
        if 'downcast' not in part or k+1==len(path) or 'field' not in path[k+1]:return False
        enum={'local':slot['local'],'projection':path[:k]}
        choices=[set(tags) for place,i,tags in tests if place==enum and i==part['downcast']]
        if len(choices)!=1 or part['downcast'] not in choices[0]:return False
        if k==0 and choices[0]!=set(c['variants']):return False
        projected.append(enum)
        if len(choices[0])>1 and enum in switches(raw):tag=True
    return tag and len(projected)==len(tests)

def proofs(w,raw,gaps,note,unplaced=False):
    stopped={tuple(b['end']) for b in raw['blocks'] if b['diverges']}
    def returns(n):
        p,j,_,es,_=n
        return (j is not None or None not in es or p>=len(w['locations'])
                or tuple(w['locations'][p]) not in stopped)
    occ={}
    # A destructor on a holder in just one arm has its own
    # visiting paths, even when another arm joins the lender at
    # the very same brace. Check the destructor, its MIR place
    # and the loan end before using those paths on both ends.
    subjects=set()
    for slot,pins,rows,roles in w['paths']:
        for pin,role in zip(pins,roles):
            if role!='gives':continue
            i=pin['fact']['End']
            rel=w['releases'][i]
            drop=rel['cause']['drop']
            if drop is None:continue
            at=w['locations'][rel['from']]
            evidence=[ev for ev in raw['events'] if ev['at']==at]
            if not (any(ev['k']=='DropSite' and ev['drop_live'] for ev in evidence)
                and any(ev['k']=='LoanEnd' and ev['loan']==rel['loan'] and not ev['imaginary'] for ev in evidence)
                and drop in rel['cause']['last']):
                note('error absent drop behind a release',[slot,i,rel])
            subjects.add(i)
    audit=evaluations.Audit(w,note,raw) if unplaced else None
    for c,(slot,pins,rows,roles) in enumerate(w['paths']):
        if unplaced:
            rows=audit.check(c,w['paths'][c],w['evaluations'][c])
        for row,nodes in rows:
            exits={i:es for i,(_,_,_,es,_) in enumerate(nodes) if es}
            lanes=defaultdict(set)
            groups=defaultdict(set)
            facts=defaultdict(set)
            required=defaultdict(set)
            for i,(p,j,ins,es,ids) in enumerate(nodes):
                for prev,e,on in ins:
                    if e<len(w['edges']):
                        a,b=w['edges'][e]
                        if p<len(w['locations']) and b!=p:note('error input target',[p,e,b])
                        if prev is not None:
                            q=nodes[prev][0]
                            if q<len(w['locations']) and q!=a:note('error input source',[q,e,a])
                at = p if j is None else j
                if unplaced and at<len(w['decisions']):
                    lane=evaluations.lane(w,at,audit)
                    if lane is not None:lanes[lane].add(i)
                elif at<len(w['decisions']):
                    for a in reversed(w['decisions'][at][1]):
                        arm=w['arms'][a]
                        if arm['lane'] and row in (arm['row'],arm['end']):
                            lanes[arm['lane']].add(i)
                            break
                for m in ids:
                    r=pins[m]
                    duty=isinstance(r['fact'],dict) and r['fact'].get('End') in subjects
                    if bool(roles and roles[m]=='gives')!=duty:continue
                    if duty:note('release at a holder drop')
                    if 'Event' not in r['data']:continue
                    if 'UntilDrop' in r['data']['Event']['what']:continue
                    when=evaluations.introduced(w,r,j,audit) if unplaced else introduction(w,r,row,j)
                    if when is not None:lanes[when].add(i)
                    tag=identity(r,w),when
                    groups[tag].add(i)
                    effect=r['fact'].get('Cleanup')
                    c=w['cleanup'][effect] if effect is not None else None
                    # The MIR drop may itself branch. Verify the second
                    # discriminant, the exact projection and a set flag on
                    # every input before allowing this independent bypass.
                    if c and c.get('guarded'):
                        if not (payload(w,raw,effect,c) and c['original']==c['frequency']=='Sometimes'
                                and not c['replaced'] and c['inputs'] and c['blocks']
                                and all(v['present'] and not v['absent'] and not v['partial'] for _,v in c['inputs'])):
                            note('error invalid guarded payload',[p,c])
                        elif c['owner'] is None:
                            # A fact about the payload itself can take
                            # the discriminant's other edge.
                            note('variant bypass',[p,c])
                        else:
                            # The owner's scope is unconditional on
                            # this edge, regardless of the payload.
                            owner=c['owner'][0]
                            if owner!=c['whole'] or owner['projection'] or tag[0][0]!='scope':
                                note('error wrong subject of variant drop',[p,c])
                            required[tag].add(i)
                            note('variable outlives variant test',[p,c])
                    else:required[tag].add(i)
                    facts[tag].add((key(r['fact']),j))
            gate=defaultdict(set)
            # One edge can also lead to a gap on another row. Construct
            # this cut's own boundary, never use all cuts sharing that edge.
            close=evaluations.closing(w,nodes) if unplaced else None
            for ident,(lo,hi,points,ways,analysis) in enumerate(w['cuts']):
                if (ident!=close if unplaced else not lo<=row+1<=hi):continue
                for point in points:
                    before=gaps.pred[point]
                    incoming=before.intersection(ways)
                    if incoming==before:at={'Before':point}
                    elif len(incoming)==1 and not analysis:at={'Along':next(iter(incoming))}
                    else:at={'Entering':[ident,point]}
                    if incoming:gate[key(at)].update(incoming)
            op=evaluations.statement(w,nodes) if unplaced else None
            if unplaced:audit.extend(op,gate)
            continuing={i for i in exits if returns(nodes[i]) and
                (not unplaced or nodes[i][1]!=None or any(audit.escapes(op,e) for e in exits[i]))}
            chosen=continuing if paths(nodes,continuing,set()) else exits
            shared=[at for at,edges in gate.items() if not paths(nodes,chosen,set(),edges)]
            if len(shared)>1:note('error multiple joined gaps',[row,shared])
            reached=shared[0] if shared else None
            if unplaced:
                lanes={arm:evaluations.entries(nodes,seen) for arm,seen in lanes.items()}
            for tag,sites in groups.items():
                _,lane=tag
                got=paths(nodes,exits,sites)
                if True not in got:note('error no witness',[slot,row,tag])
                if tag[0][0]=='release':
                    # Invent an additional possible end on a row without
                    # any such release. All the visits and exits survive.
                    changed=paths(nodes,exits,set())
                    if True in changed:note('error accepted fictitious end',[slot,row,tag])
                    else:note('rejected end on no path')
                label=w["arms"][lane]["lane"] if unplaced and lane is not None else lane
                if lane is not None:
                    note('lane '+(label or "written operand"),[slot,row,tag])
                    if False in got:note('lane limits domain',[slot,row,tag])
                    got=paths(nodes,exits,sites,domain=lanes[lane])
                    if True not in got:note('error missing on named lane',[slot,row,tag])
                    if False in got:note('avoiding path on named lane',[slot,row,tag])
                # A plain release on every continuing visit is certain,
                # even if a failure path has no such release. An operand
                # seen only on a failing path needs that actual witness.
                domain=lanes[lane] if lane is not None else None
                normal=paths(nodes,continuing,sites,domain=domain)
                failure_only=bool(normal and True not in normal)
                if failure_only:
                    if True not in paths(nodes,set(exits)-continuing,sites,domain=domain):
                        note('error missing diverging operand',[slot,row,tag])
                    note('only on a failing path',[slot,row,tag])
                elif normal and normal!=got:
                    note('failure cannot weaken continuation',[slot,row,tag])
                if normal:got=normal
                if required[tag]!=sites:
                    if False in paths(nodes,continuing if normal else exits,required[tag],domain=domain):
                        got.add(False)
                possible=False in got
                if len(sites)>1:note('several instructions '+str(possible),[slot,row,tag])
                if possible:note('avoiding path',[slot,row,tag])
                elif lane is None:note('no avoiding path',[slot,row,tag])
                for link in facts[tag]:
                    out=(possible,label,row,reached,failure_only)
                    if link in occ and occ[link]!=out:note('several meanings',[link,occ[link][:3],out[:3]])
                    occ[link]=out
    return occ

def joined(w,gaps,i,row,at):
    if at is None:return 'no same-row join',[],None
    slot,place=gaps.slots[i]
    pos=(slot,at,row if gaps.positioned else None)
    if pos not in gaps.states:return 'error absent join evidence',[at],None
    label=gaps.states[pos]
    if label is not None:
        words,(said,)=label
        if place and said['claim']['Borrowed']['what'].get('place')==place:
            return 'after join',[at],(words,said)
    return 'no limit behind join',[at],None

def survivors(w,raw,audit,note):
    """Does a way leave this row with the loan still in force? Answer it
    for each release from the visits of a row and the loans on each edge.
    A loan made again on the row is another borrow, and one made by a
    loop test repeated at the end belongs to the row of that loop.
    """
    edges,active=w['edges'],w['active']
    backs=set(w['occurrences']['backs'])
    before,after=defaultdict(set),defaultdict(set)
    for e,(a,b) in enumerate(edges):
        after[a].add(e);before[b].add(e)
    issued={l['loan']:l['at'] for l in raw['loans']}
    escaping={loan for _,loan in raw['region_exits']}
    halts={tuple(b['end']) for b in raw['blocks'] if b['diverges']}
    stopped={n for n,at in enumerate(w['locations']) if tuple(at) in halts}
    found={}
    for c,(slot,pins,rows,_) in enumerate(w['paths']):
        if slot is None:continue
        for row,nodes in rows:
            ends=[(pins[m],k) for k,step in enumerate(nodes) for m in step[4]
                  if isinstance(pins[m]['fact'],dict) and 'End' in pins[m]['fact']]
            if not ends:continue
            linked=list(range(len(nodes)))
            for k,step in enumerate(nodes):
                for prev,_,_ in step[2]:
                    if prev is not None:
                        x,y=linked[prev],linked[k]
                        linked=[x if z==y else z for z in linked]
            drawn={e for _,_,ins,es,_ in nodes for e in [*(i[1] for i in ins),*es] if e is not None}
            def branch(r,j):
                arms=w['decisions'][j][1] if j is not None else r['arms']
                a=evaluations.introduced(w,r,j,audit)
                if a is not None and w['arms'][a]['lane'] is not None:return a
                for a in reversed(arms):
                    q=w['arms'][a];lo,hi=w['tests'][a][1]
                    if q['lane'] is None and lo<hi and q['end']<row and q['first']<=row<=q['last']:return a
            groups=defaultdict(list)
            for r,k in ends:
                i=r['fact']['End']
                a=branch(r,nodes[k][1])
                # Where the arm is still being chosen, others share the row.
                # Code after the arm can share it as well, but no choice.
                if a is not None and w['arms'][a]['lane'] is None:
                    todo=[y for q,y in ends if linked[y]==linked[k]
                          and w['releases'][q['fact']['End']]['loan']==w['releases'][i]['loan']]
                    above=set()
                    while todo:
                        x=todo.pop()
                        if x in above:continue
                        above.add(x);todo+=[prev for prev,_,_ in nodes[x][2] if prev is not None]
                    if any(nodes[x][0]<len(w['decisions']) and a not in w['decisions'][nodes[x][0]][1] for x in above):a=None
                groups[w['releases'][i]['loan'],linked[k],a].append((r,i,k))
            for (loan,part,lane),releases in groups.items():
                alive=lambda e:e<len(edges) and loan in active[e]
                ended={k:w['releases'][i]['edge'] for _,i,k in releases}
                # For each visit, may the old loan or a new one be here?
                here=[]
                left=set()
                placed=lambda n:n<len(w['decisions'])
                within=lambda n,e:lane in (w['decisions'][n][1] if placed(n) else [])+(w['edge_arms'][e] if e is not None and e<len(edges) else [])
                for k,(n,_,ins,es,_) in enumerate(nodes):
                    has=set()
                    if linked[k]==part:
                        for prev,e,_ in ins:
                            # The way goes on behind the arm, with the loan.
                            if lane is not None and prev is not None and alive(e) and placed(n) and within(nodes[prev][0],e) and not within(n,None):
                                left|=here[prev]
                            if alive(e) or ended.get(k,-1)==e:
                                has|=here[prev] if prev is not None else {'old'}
                        if n<len(w['locations']):
                            if any(e in backs and e not in drawn and alive(e) for e in before[n]):has.add('old')
                            if w['locations'][n]==issued[loan]:has={'new'}
                    here.append(has)
                    if linked[k]!=part or not has:continue
                    ways=[(e,has) for e in es]
                    if n<len(w['locations']):ways+=[(e,has-{'new'}) for e in after[n]-drawn]
                    for e,kinds in ways:
                        if lane is not None and not within(n,e):continue
                        if alive(e) if e is not None else loan in escaping and n not in stopped:left|=kinds
                possible=any(here[k]&left for _,_,k in releases)
                note('release with a surviving way' if possible else 'release on every way',[slot,row,loan])
                names=[w['releases'][i]['cause']['last'] for _,i,_ in releases]
                shared=names[0] if len(names[0])==1 and all(n==names[0] for n in names) else None
                for r,i,k in releases:
                    found[c,i,row,nodes[k][1]]=(possible,shared)
    return found

class Uses:
    """Is this variable read, lent, moved or written through from here on?
    Only the events of the compiler and the edges, no account of loans.
    """
    def __init__(self,w,raw):
        self.w=w
        self.after=defaultdict(list)
        for a,b in w['edges']:self.after[a].append(b)
        self.events=defaultdict(list)
        at={tuple(x):n for n,x in enumerate(w['locations'])}
        for ev in raw['events']:
            if tuple(ev['at']) in at and ev.get('place'):self.events[at[tuple(ev['at'])]].append(ev)

    def at(self,n,holder):
        """(used, over) by the instruction itself."""
        path=holder['projection']
        used=over=False
        for ev in self.events[n]:
            q=ev['place']
            if q['local']!=holder['local']:continue
            size=min(len(path),len(q['projection']))
            if q['projection'][:size]!=path[:size]:continue
            whole=len(q['projection'])<=len(path)
            if ev['k'] in ('Copy','Move','Borrow','Reservation') or ev['k']=='Assignment' and not whole:used=True
            elif ev['k'] in ('Assignment','CallResult','ScopeEnd') and whole:over=True
        return used,over

    def later(self,n,holder):
        todo=[n];seen=set()
        while todo:
            n=todo.pop()
            if n in seen:continue
            seen.add(n)
            used,over=self.at(n,holder)
            if used:return True
            if not over:todo.extend(self.after[n])
        return False

def judged(w,uses,asked,release,may,cause):
    """What is wrong with this end, as the page tells it?"""
    faults=[]
    if {x for x,_ in asked}!={may}:faults.append('wrong survival')
    if cause['last']:
        if any(x is None for _,x in asked):faults.append('holder differs between ways')
        place=cause['last'].get('place')
        if place and release['edge'] is not None and uses.later(w['edges'][release['edge']][1],place):
            faults.append('named holder used later')
    return faults

def planted(w,uses,asked,release,row,may,cause,note):
    """Every wrong story about this end has to be refused."""
    def refuse(kind,faults):
        note(('rejected planted ' if faults else 'error accepted planted ')+kind)
    e=release['edge']
    if may:
        refuse('certain end, one way keeps the loan',judged(w,uses,asked,release,False,cause))
        if e is not None:
            a,_=w['edges'][e]
            fresh=[x for x in w['edge_arms'][e] if x not in w['decisions'][a][1]]
            other=[x for x in fresh if w['arms'][x]['lane'] is None and not w['arms'][x]['first']<=row<=w['arms'][x]['last']]
            if other:refuse('arm of another row on the edge',judged(w,uses,asked,release,False,cause))
    else:
        refuse('possible end, no way keeps the loan',judged(w,uses,asked,release,True,cause))
        place=cause['last'] and cause['last'].get('place')
        if place:
            # Tell the end just before each use of the named holder.
            early=[k for k,(_,b) in enumerate(w['edges']) if uses.at(b,place)[0]]
            for k in early[:3]:
                refuse('holder used later',judged(w,uses,asked,dict(release,edge=k),False,cause))

def place(order,told,loan):
    """Two ends on a line can have the same words, but not the same loan."""
    return next((k for k,(*s,loans) in enumerate(order) if tuple(s)==told and (loan is None or loan in loans)),None)

def early(order,steps,w):
    """The certain ends told before a step at which their loan is in force."""
    found=[]
    for end,mine in steps:
        i=end['fact'].get('End')
        if i is None or mine[3]:continue
        release=w['releases'][i]
        a,b=w['locations'][end['at']] if end['at']<len(w['locations']) else (None,0)
        c,m=w['made'][release['loan']]
        # The step makes this borrow anew: another pass made the old one.
        if end.get('way') is not None and a==c and b<m:continue
        for step,told in steps:
            if 'End' in step['fact'] or step.get('piece')==end.get('piece'):continue
            if told[0] in ('OutOfScope','ItsDropped','OldDropped'):continue
            if not any(release['loan'] in w['active'][e] for e in w['before'][w['effect'].get(step['at'],step['at'])]):continue
            x,y=place(order,mine,release['loan']),place(order,told,None)
            if x is None or y is None:continue
            # A value which leaves its scope stays behind the ends before it.
            if x<y and not any(t[0] in ('OutOfScope','ItsDropped','OldDropped') for t in order[x:y]):found.append((end['fact'],step['fact'],x,y))
    return found

def ordered(claims,steps,w,mid,words,note):
    order=[(t,f,s.get('when'),s.get('may',False),s['claim'][t].get('loans',())) for t,f,s in sent(claims)]
    for fault in early(order,steps,w):note('error end before a step with its loan',[mid,fault,words])
    # Tell an end in front of the first step which it has to follow.
    for end,mine in steps:
        if 'End' not in end['fact'] or mine[3]:continue
        x=place(order,mine,w['releases'][end['fact']['End']]['loan'])
        for step,told in steps:
            y=place(order,told,None)
            if x is None or y is None or y>=x:continue
            wrong=[*order[:y],order[x],*order[y:x],*order[x+1:]]
            if any(q==step['fact'] for _,q,*_ in early(wrong,[(end,mine),(step,told)],w)):note('rejected planted end before a step with its loan')
            else:note('an end may stand before a step without its loan')

def sign_events(q,ids,svg):
    # Index by the complete witness, including body, operand and jump,
    # never by the row or the symbol on the sign.
    result=defaultdict(list)
    for node in svg.iter():
        mid=node.get('data-rv-id')
        if mid not in ids or node.get("data-rv-kind") not in ("dot","arrow"):continue
        mark=q['checks']['marks']['list'][ids[mid]]
        for body,part in mark['reason']['parts']:
            for r in part['causes']:
                if r.get("sign") and r["fact"] not in part.get("omitted",()):
                    result[body,key(r)].append((mid,node))
    return result


def sign_check(item,mid,node,said,paired,note):
    # A function sign has only the written name. Its action is read
    # on the corresponding dot or arrow, with exactly the same
    # evidence. A conditional action must be qualified there.
    import html
    details=json.loads(node.get('data-rv-details','{}'))
    names=[x['text'] for x in details.get('items',())]
    proofs=set()
    for body,part in item['reason']['parts']:
        for r in part['causes']:
            sign=r.get('sign')
            if not sign or not sign.get('token'):
                note('error sign without compiler token',[mid,body,r['fact']])
                continue
            proofs.add(sign['name'])
            others=paired.get((body,key(r)),())
            if not others:
                note('error no sign companion',[mid,body,r['fact']])
            elif r['data']['Event']['may']:
                if not any(MAY.search(n.get('data-tooltip-text','')) for _,n in others):
                    note('error missing qualification beside sign',[mid,body,r['fact']])
                else:note('possible sign on companion',[mid,[k for k,n in others]])
            else:note('certain sign on companion')
    text=node.get('data-tooltip-text','')
    if not names or proofs!=set(names) or len(proofs)!=len(names) or html.unescape(text)!='\n'.join(names):
        note('error incorrect sign',[mid,sorted(proofs),names,text])
    if said:note('possible on signed event',[mid,said])


def member_target(w, raw, index, note):
    """Distinguish the field leaving scope from its variant's drop glue."""
    c = w['cleanup'][index]
    if 'intact' not in c:
        return c['place'], c['frequency']
    # The field's paths must all be initialized on every relevant
    # arrival. Also require the actual lowered drop of the payload.
    at = w['locations'][c['at']]
    lowered = any(not d['cleanup'] and d['at'] == at and d['place'] == c['place']
                  and d['runtime'][0] in c['blocks'] for d in raw['runtime'])
    if not lowered or not intact_field(w, raw, index):
        note('error unproved intact member', [w['body'], index, c])
        return c['place'], c['frequency']
    note('confirmed intact member', [w['body'], index])
    return c['intact']['place'], 'Always'


def check(f):
    q=json.load(gzip.open(f))
    d=q['checks']
    counts=Counter()
    examples={}
    def note(what,x=None):
        counts[what]+=1
        if x is not None:examples.setdefault(what,[f.name[:-8],x])
    raw={r['body']:r for r in d['rustc']}
    tables={}
    survive={}
    uses={}
    returned={}
    for w in d['witnesses']:
        returned[w['body']]=expressions(w,d['marks']['list'],note) if 'expression_ends' in w else {}
        uses[w['body']]=Uses(w,raw[w['body']])
        survive[w['body']]=survivors(w,raw[w['body']],evaluations.Audit(w,note,raw[w['body']]),note)
        w['made']={l['loan']:l['at'] for l in raw[w['body']]['loans']}
        # A two-phase borrow is only reserved until its call.
        at={tuple(x):n for n,x in enumerate(w['locations'])}
        w['effect']={at[tuple(l['at'])]:at[tuple(l['activate'])] for l in raw[w['body']]['loans']
                     if l.get('activate') and tuple(l['at']) in at and tuple(l['activate']) in at}
        w['before']=defaultdict(set)
        for e,(_,b) in enumerate(w['edges']):w['before'][b].add(e)
        gaps=Gaps(w,raw[w['body']])
        projection=proofs(w,raw[w['body']],gaps,note)
        if 'evaluations' in w:
            def observed(k,v=None):
                note(k if k.startswith("error") else "evaluation "+k,v)
            operations=proofs(w,raw[w['body']],gaps,observed,True)
            if projection.keys()!=operations.keys():note('error lost witnesses at projection',w['body'])
            for link,(may,lane,group,meeting,failure) in operations.items():
                if link not in projection:continue
                was,prefix,row,old_join,failed=projection[link]
                if was!=may:note('from row '+str(was)+' to operation '+str(may),[link,row,group])
                if prefix!=lane:note('change of lane '+str(prefix)+' to '+str(lane),[link,row,group])
                if old_join!=meeting:note('change of join '+str(bool(old_join))+' to '+str(bool(meeting)),[link,row,group])
                if not os.environ.get('RV_LEGACY'):
                    projection[link]=(may,lane,row,meeting,failure)
        tables[w['body']]=(w,projection,gaps)
    ids=dict(d['marks']['elements'])
    svg=ET.fromstring(q['timeline_panel'])
    paired=sign_events(q,ids,svg)
    for node in svg.iter():
        mid=node.get('data-rv-id')
        if mid not in ids:continue
        words=node.get('data-tooltip-text','')
        if re.search(r'(?:^|\. )(?:When (?!\? (?:succeeds|returns early), )|In the .+ arm, )',words):
            note('error printed condition',[mid,words])
        item=d['marks']['list'][ids[mid]]
        claims=q['claims'].get(mid,[])
        said=0
        for s in claims:
            tag=next(iter(s['claim'])) if isinstance(s['claim'],dict) else s['claim']
            if s.get('when') not in LANES:note('error unknown prefix',[mid,s])
            if s.get('may'):
                if tag in ('ItMovedOut','PartMoved','DroppedIfThere'):
                    note('qualifies a possible scope end '+tag,[mid,words])
                elif tag not in FORMS:note('no separate wording '+tag,[mid,words])
                else:said+=1
                if tag=='BorrowEnds' and (s['claim'][tag]['last'] or s['claim'][tag]['branch']):
                    note('error reason for possible end',[mid,s])
        if node.get('data-rv-kind') in ('call','fn') and 'data-rv-details' in node.attrib:
            sign_check(item,mid,node,said,paired,note)
        elif said!=len(MAY.findall(words)):note('error words disagree',[mid,said,words])
        wanted=[]
        for body,part in item['reason']['parts']:
            if body not in tables:continue
            w,results,gaps=tables[body]
            steps=[]
            # Independently verify the second possible reason for an
            # omission, a part which has no column and drops on some
            # visits only. Keep every replacement check unchanged.
            omissions=part.get('omitted',[])
            hidden={i['Member'] for i in omissions if 'Member' in i}
            rest=dict(part,omitted=[i for i in omissions if 'Member' not in i])
            suppressed=replacements(raw[body],w,rest,claims,lambda label,v=None:note(label,[mid,v]))
            expected=set()
            members={}
            for cause in part['causes']:
                if 'Member' not in cause['fact']:continue
                i=cause['fact']['Member']
                c=w['cleanup'][i]
                members[i]=member_target(w,raw[body],i,note)
                place,_=members[i]
                on=item['on']['Column']['places']
                if place in on:continue
                if c['owner'] is None or c['owner'][0] not in on or not c['in_parts']:
                    note('error member is not on its parent',[mid,c,on])
                if results[(key(cause['fact']),cause.get('jump'))][0]:
                    expected.add(i)
            if expected!=hidden:note('error unwarranted member omission',[mid,sorted(expected),sorted(hidden)])
            for i in expected:
                note('error accepted extra member' if expected==hidden.symmetric_difference({i}) else 'rejected wrong member coverage')
            for r in part['causes']:
                ev=r['data'].get('Event')
                if not ev:continue
                link=key(r['fact']),r.get('jump')
                if link not in results:
                    note('error unaccounted event',[mid,link,words])
                    continue
                may,when,row,exits,failure_only=results[link]
                ref=[mid,link,words,row]
                i=r['fact'].get('End')
                ending=ev['what'].get('End') or ev['what'].get('Transfer',{}).get('Back')
                if i is not None and ending:
                    # The row of the mark, or of the lender's end of an arrow.
                    at=item['rows'][0] if item['kind']=='Dot' else row
                    asked=[answer for (_,release,line,jump),answer in survive[body].items()
                        if (release,line,jump)==(i,at,r.get('jump'))]
                    cause=ending['from']['value'] if 'from' in ending else ending
                    release=w['releases'][i]
                    for fault in judged(w,uses[body],asked,release,ev['may'],cause):note('error '+fault,[*ref,asked])
                    planted(w,uses[body],asked,release,at,ev['may'],cause,note)
                    may,failure_only=ev['may'],False
                # Retain the row evidence. A combined receipt needs
                # independent, exact coverage over the whole expression.
                target=returned[body].get(expression_id(r['fact']))
                if target is not None:
                    note('expression result, row possible '+str(may),ref)
                    may,when,row,exits,failure_only=False,None,target,None,False
                if ev['when']!=when:note('error different lane',ref)
                if ev['may']!=may:note('error wrong certainty',ref)
                if ev['may'] and (not r.get('forks') or r['forks'][0]['failure_only']!=failure_only):
                    note('error wrong reason for uncertainty',ref)
                if 'Leaves' in ev['what']:
                    slot=ev['what']['Leaves']['what'].get('place')
                    if not slot or slot['projection']:
                        note('error part has a scope',ref)
                    else:
                        note('unprojected scope',ref)
                if 'Member' in r['fact']:
                    c=w['cleanup'][r['fact']['Member']]
                    place,frequency=members[r['fact']['Member']]
                    member=ev['what']['Destruction']['Part']
                    if r['at']!=c['at'] or not c['member'] or not c['place']['projection'] or c['replaced'] or c['frequency']=='Never':
                        note('error member without cleanup',[ref,c])
                    if member['of']['place']!=place or member['frequency']!=('Conditional' if may or frequency=='Sometimes' else 'Always'):
                        note('error member with wrong place or condition',[ref,c])
                    note('member destruction',ref)
                tag,fields=event(ev['what'],may)
                if r['fact'].get('Member') in hidden:
                    if not (may and tag=='DroppedIfThere'):note('error unproved member omission',ref)
                    note('omitted conditional part on parent',ref)
                elif key(r['fact']) in suppressed:
                    if not (may and tag=='OldDropped'):note('error hidden event',ref)
                    note('omitted uncertain old value on possible write',ref)
                elif tag=='UntilDrop' and may:
                    note('omitted deadline on possible loan',ref)
                else:
                    # A capture may have several exclusive projections
                    # with the same origin. Require every projection on
                    # its issue and release, with the original loan ID.
                    if 'also' in fields:
                        assert tag in ('BorrowMade','BorrowEnds','UntilDrop')
                        fields=dict(fields)
                        other=fields.pop('also')
                        assert other and all(a['place']==fields['what']['place'] for a in other)
                        for a in other:
                            wanted.append((tag,key(dict(fields,what=a)),when,may))
                            note('additional exclusive projection',[mid,a])
                    wanted.append((tag,key(fields),when,may))
                    steps.append((r,wanted[-1]))
                    # The only scope consequence has exactly the parent's
                    # certainty and case. Demand both claims separately.
                    leaves=ev['what'].get('Leaves')
                    if leaves and (effect:=consequence(leaves,may)):
                        t,v=effect
                        wanted.append((t,key(v),when,may))
                i=r['fact'].get('End')
                if i is not None:
                    if may and ending:
                        # The lines leaving the row tell who goes on (P1).
                        note('possible end, continuation told by its lines')
                        continue
                    reason,stops,label=joined(w,gaps,i,row,exits) if may else gaps.expected(i,row)
                    after=part.get('following',{}).get(str(i))
                    if not verify(stops,label,after) or label and label[0] not in words:
                        note('error continuation '+reason,[*ref,stops,after,label])
                    else:note(('possible ' if may else 'plain ')+reason,ref)
            if item['kind']=='Dot':ordered(claims,steps,w,mid,words,note)
        check_sentence_set(wanted,claims,mid,note)
    return counts,examples

if __name__=='__main__':
    root=Path(sys.argv[1])
    stats=Counter()
    programs=Counter()
    examples=defaultdict(list)
    files=sorted((root/'pages').glob('*.json.gz'))
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for counts,example in pool.map(check,files,chunksize=6):
            stats.update(counts)
            programs.update(counts.keys())
            for k,v in example.items():
                if len(examples[k])<10:examples[k].append(v)
    counts={k:[n,programs[k]] for k,n in stats.items()}
    out={'files':len(files),'counts':counts,'examples':examples}
    print(root.name,'event coverage',counts)
    (root/'event-coverage.json').write_text(json.dumps(out,sort_keys=True,indent=2,ensure_ascii=False)+'\n')
    assert files and not any(k.startswith('error') for k in stats)
