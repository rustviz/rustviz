"""Read the public wire claims back into events, including joined lists.

The identity used for comparison includes both ends of the passage.
A returned loan's identity is checked separately. The words group
several loans on the same place under a single name.
"""
from next_limits import key
from translate import evidence


def one(x):
    if isinstance(x, str):
        return x, {}
    (item,) = x.items()
    return item


def only(data, field):
    # Keep the earlier format readable for replay comparisons.
    return {field:data[field]} if field in data else {}


def consequence(leaves, may):
    end = leaves['then']
    if end == 'None':
        return None
    tag, data = one(end)
    if tag == 'Partial':
        assert data['lines'] and not leaves['part']
        return None
    if tag == 'Moved' and leaves.get('part') is not None:
        return 'PartMoved', dict(what=leaves['part'], lines=data['lines'])
    t, v = event({'Destruction':end}, may)
    if tag in ('Moved','IfPresent'):
        v = dict(v, **only(leaves,'noun'))
    return t, v


def event(x, may):
    name, y = one(x)
    if name == 'Transfer':
        name, y = one(y)
        if name == 'Result':
            name, y = 'Store', y['to']['value']
    if name == 'Store':
        t, y = one(y)
        if t == 'Moved':
            return 'Moves', dict(what=y['from'],to={'Place': y['what']})
        if t == 'Borrow':
            by = {'Holder': y['what']}
            return 'BorrowMade', dict(y['loan'], by=by, then='Made',
                    **({'reborrow': True} if y['reborrow'] else {}))
        return {'Into': 'GetsNew', 'Caller': 'CallerGetsThis', 'Temporary': 'ResultIsTemporary'}[t], y
    if name == 'Parameter':
        return 'Passed', dict(to=y['to']['value'], noun=y['noun'], **only(y, 'passing'))
    if name == 'Give':
        a, b = y['from']['value'], y['to']['value']
        if y['method'] == 'Move':
            return 'Moves', dict(what=a, to=b)
        t, v = one(b)
        if t == 'Caller':
            return 'CopiedTo', dict(what=a, to=dict(text='the caller'), into=False,
                                **({'to_caller':True} if v else {'caller':True}))
        if t == 'New':
            return 'CopiedIntoNew', dict(what=a, noun=v['noun'])
        return 'CopiedTo', dict(what=a, to=dict(text=v) if t == 'Into' else v, into=t == 'Into')
    if name == 'Lend':
        loan = dict(y['from']['value'], by=y['to']['value'])
        if y['duration'] == 'Reserved':
            return 'Reserved', loan
        b = y['duration']['Borrow']
        return 'BorrowMade', dict(loan, then=b['then'], **({'reborrow': True} if b['reborrow'] else {}))
    if name in ('Back', 'End'):
        loan = y['to']['value'] if name == 'Back' else y['loan']
        if name == 'Back':
            cause = y['from']['value']
            last, branch = (cause['last'], cause['branch']) if isinstance(cause, dict) and 'last' in cause else (cause, y['branch'])
        else:
            last, branch = y['last'], y['branch']
        return 'BorrowEnds', dict(how=loan['how'], what=loan['what'], last=None if may else last,
                                  branch=not may and branch,**({'also':loan['also']} if 'also' in loan else {}))
    if name == 'Inspect':
        return 'Reads', y
    if name == 'Change':
        if y['through'] is None:
            return 'Changes', dict(what=y['what'], **only(y, 'noun'))
        return 'ChangesThrough', y
    if name == 'Leaves':
        return 'OutOfScope', dict(what=y['what'])
    if name == 'Destruction':
        t, v = one(y)
        if t == 'Part' and v.get('named'):
            assert v['of']['place']['projection'] and v['of']['text'] and v['noun']
            return 'OldDropped', dict(of=v['of'], conditional=v['frequency'] == 'Conditional', noun=v['noun'])
        if t == 'Part':
            return ('DroppedIfThere',only(v, 'noun')) if v['frequency']=='Conditional' else ('ItsDropped',dict(noun=v['noun']))
        if t == 'Old':
            return 'OldDropped', dict(of=v['of'], conditional=v['frequency'] == 'Conditional',**only(v,'noun'))
        return {'Dropped': 'ItsDropped', 'IfPresent': 'DroppedIfThere', 'Moved': 'ItMovedOut'}[t], v
    if name == 'Address':
        return 'RawPointer', dict(what=y['pointer'], to=y['target'])
    if name == 'Guard':
        return 'Guard', y
    if name == 'UntilDrop':
        return 'UntilDrop', dict(y['loan'], holder=y['holder'], line=y['line'])
    raise ValueError(x)


def sent(sentences):
    for s in evidence(sentences):
        t, v = one(s['claim'])
        if t == 'BorrowEnds':
            for what in v['of']:
                yield t, key(dict(how=v['how'], what=what, last=v['last'], branch=v['branch'])), s
        else:
            yield t, key(v), s


def check_sentence_set(expected, sentences, mid, note):
    # Do not count the unprinted copies of a grouped sentence.
    observed = list(sent(sentences))
    required = set(expected)
    kinds = {t for t, _, _, _ in required}
    kinds.update(('Moves', 'CopiedTo', 'CopiedIntoNew', 'GetsNew', 'Passed', 'CallerGetsThis',
                  'BorrowMade', 'BorrowEnds', 'OutOfScope', 'ItsDropped', 'ItMovedOut', 'PartMoved',
                  'DroppedIfThere', 'OldDropped', 'Reads', 'Changes', 'ChangesThrough',
                  'RawPointer', 'UntilDrop', 'ResultIsTemporary'))
    wire = {(t, fields, s.get('when'), s.get('may', False)) for t, fields, s in observed if t in kinds}
    if required != wire:
        note('error wrong wire event', [mid, sorted(required-wire,key=repr), sorted(wire-required,key=repr)])
    for t, fields, s in observed:
        if t not in kinds:
            continue
        # Mutate the serialized data, retaining the place, lane, and all
        # other words. A plain end with a surviving path is a real test
        # even if that end was on an otherwise valid arrow.
        changed = dict(s,may=not s.get('may',False))
        old = t, fields, s.get('when'), s.get('may',False)
        new = t, fields, changed.get('when'), changed['may']
        if wire - {old} | {new} == required:
            note('error accepted flipped flag', [mid, new])
        else:
            note('rejected added may' if changed['may'] else 'rejected lost may')
            if t=='BorrowEnds' and not changed['may']:
                note('rejected definite end on some paths')


def replacements(raw, w, part, claims, note):
    old=[]
    writes={}
    for cause in part['causes']:
        data=cause['data'].get('Event')
        if not data:continue
        what=data['what']
        if 'Old' in what.get('Destruction',{}) and data['may']:
            old.append(cause)
        elif 'Store' in what or 'Change' in what or 'Result' in what.get('Transfer',{}):
            to=what.get('Transfer',{}).get('Result',{}).get('to',{})
            point=to.get('at',{}).get('Column') if isinstance(to.get('at'),dict) else None
            loc=w['locations'][point[1] if point else cause['at']]
            tag,v=event(what,data['may'])
            writes[tuple(loc)]=(tag,key(v))
    if not old:
        if part.get('omitted'):note('error omission without possible replacement',part['omitted'])
        return set()

    # Each replacing drop terminator has a unique normal target. Use
    # the raw drop-flag analysis and all competitors for that receipt.
    drops={tuple(e['at']):e for e in raw['events']if e['k']=='DropSite' and e['replace']}
    incoming={tuple(e['normal']):e for e in drops.values() if e['normal']}
    hidden=set()
    for cause in old:
        drop=drops[tuple(w['locations'][cause['at']])]
        at=tuple(drop['normal'])
        receipt=writes.get(at)
        mates=[incoming.get(loc) for loc,claim in writes.items() if claim==receipt]
        # Inactive subfields do not make destruction of the identified
        # place itself conditional.
        possible=bool(mates) and all(e and e['place'] not in e['absent'] for e in mates)
        if not possible:
            hidden.add(key(cause['fact']))
            if len(mates)>1:note('several writes behind the receipt',receipt)
            continue
        said=list(sent(claims))
        def positions(sequence):
            i=next((i for i,(t,v,s) in enumerate(sequence) if (t,v)==receipt and s.get('may')),None)
            j=next((i for i,(t,v,s) in enumerate(sequence) if t=='OldDropped' and s.get('may') and
                    s['claim'][t]['of']==cause['data']['Event']['what']['Destruction']['Old']['of']),None)
            return i,j
        i,j=positions(said)
        if i is None or j!=i+1:
            note('error consequence separated from receipt',[i,j,claims,at])
        else:
            note('consequence directly after receipt',receipt)
            said[i],said[j]=said[j],said[i]
            a,b=positions(said)
            note('error accepted reversed receipt' if a is not None and b==a+1 else 'rejected reversed receipt')
    observed=set(map(key,part.get('omitted',[])))
    if observed!=hidden:note('error unwarranted omission',[part,sorted(hidden)])
    for cause in old:
        test=key(cause['fact'])
        changed=observed.symmetric_difference({test})
        note('error accepted wrong drop coverage' if changed==hidden else 'rejected wrong drop coverage')
    return hidden
