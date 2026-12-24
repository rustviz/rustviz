"""Read the public wire claims back into events, including joined lists.

The identity used for comparison includes both ends of the passage.
A returned loan's identity is checked separately. The words group
several loans on the same place under a single name.
"""
from next_limits import key


def one(x):
    if isinstance(x, str):
        return x, {}
    (item,) = x.items()
    return item


def event(x, may):
    name, y = one(x)
    if name == 'Transfer':
        name, y = one(y)
        if name == 'Result':
            name, y = 'Store', y['to']['value']
    if name == 'Store':
        t, y = one(y)
        return {'Into': 'GetsNew', 'Caller': 'CallerGetsThis', 'Temporary': 'ResultIsTemporary'}[t], y
    if name == 'Parameter':
        return 'Passed', dict(to=y['to']['value'], noun=y['noun'])
    if name == 'Give':
        a, b = y['from']['value'], y['to']['value']
        if y['method'] == 'Move':
            return 'Moves', dict(what=a, to=b)
        t, v = one(b)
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
        last = y['from']['value'] if name == 'Back' else y['last']
        return 'BorrowEnds', dict(how=loan['how'], what=loan['what'], last=None if may else last,
                                  branch=not may and y['branch'])
    if name == 'Inspect':
        return 'Reads', y
    if name == 'Change':
        if y['through'] is None:
            return 'Changes', dict(what=y['what'])
        return 'ChangesThrough', y
    if name == 'Leaves':
        return 'OutOfScope', y
    if name == 'Destruction':
        t, v = one(y)
        if t == 'Old':
            return 'OldDropped', dict(of=v['of'], conditional=v['frequency'] == 'Conditional')
        return {'Dropped': 'ItsDropped', 'IfPresent': 'DroppedIfThere', 'Moved': 'ItMovedOut'}[t], v
    if name == 'Address':
        return 'RawPointer', dict(what=y['pointer'], to=y['target'])
    if name == 'Guard':
        return 'Guard', y
    if name == 'UntilDrop':
        return 'UntilDrop', dict(y['loan'], holder=y['holder'], line=y['line'])
    raise ValueError(x)


def sent(sentences):
    for s in sentences:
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
                  'BorrowMade', 'BorrowEnds', 'OutOfScope', 'ItsDropped', 'ItMovedOut',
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
