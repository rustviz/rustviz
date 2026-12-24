#!/usr/bin/env python3
"""Convert the page data to the strict checker’s input shapes.

No joining with checks, interpreting source, or looking up loans. Each
assertion goes out at least once on its own mark with its own condition.
Claims outside the judge’s language stay in place and count as unread.
"""
import argparse
from collections import Counter
import gzip
import json
from pathlib import Path


def parts(tag, v):
    if tag == 'BorrowMade' and isinstance(v['by'], dict) and 'AsyncBlock' in v['by']:
        # This reader accepts the binding of any holder. Its Closure
        # and Holder arms both use name(w), and AsyncBlock is not in
        # the old enum. Preserve identity, duration, place and loan.
        yield {tag: dict(v, by={'Holder': v['by']['AsyncBlock']})}
    elif tag == 'Borrowed':
        # May applies to this holder. The limitation applies on the whole line.
        claim = {'Borrowed': v}
        yield {'May': claim} if v['may'] else claim
        limit = {'Shared': 'Read', 'Mutable': 'NoUse'}[v['how']]
        yield {'Restricted': dict(what=v['what'], limits=limit, line=v['line'])}
    elif tag == 'IsReference':
        noun = {'Shared': 'immutable reference', 'Mutable': 'mutable reference'}[v['how']]
        yield {tag: dict(what=v['what'], noun=noun, to=v['to'], into=False)}
    elif tag == 'Reserved':
        yield {tag: v}
        yield {'BorrowMade': dict(by=v['by'], what=v['what'], how=v['how'], then='Made')}
    elif tag == 'UntilDrop':
        # A carrier and an explicit last row. The judge does not check Drop.
        yield {'Borrowed': dict(what=v['what'], how=v['how'], by=[v['holder']])}
        yield {'MayComeFrom': dict(who=v['holder'], what=v['what'],
                                   until={'Dropped': dict(what=v['holder'], line=v['line'])})}
    elif tag == 'Passed':
        yield {tag: dict(v, moves=False, caller='OfFunction')}
    elif tag == 'NoValue':
        if v['may']:
            yield {'MayLack': dict(what=v['what'], ways=['Value'], surely=False)}
        else:
            yield {tag: dict(v, yet=True)}
    elif tag == 'OldDropped':
        yield {'Old': 'IfAny' if v['conditional'] else {'ValueOf': {'what': v['of']}}}
    elif tag == 'Declared' and isinstance(v['rule'], dict) and 'ImmutableReference' in v['rule']:
        yield {'OnlyReads': {'because': v['what']}}
    else:
        yield tag if v is None else {tag: v}


def evidence(sentences):
    """Expand every cause of a single printed sentence with its own claim."""
    for s in sentences:
        more = s.get('also', [])
        if not more:
            yield s
            continue
        rest = dict(s)
        del rest['also']
        assert s['claim'] not in more
        for i, claim in enumerate(more):
            assert claim not in more[:i]
        yield rest
        for claim in more:
            yield dict(rest, claim=claim)


def translate(page, before, after):
    converted = {}
    for mid, sentences in page['claims'].items():
        claims = []
        for s in evidence(sentences):
            c = s['claim']
            (tag, v), = c.items() if isinstance(c, dict) else [(c, None)]
            before[tag] += 1
            n = len(claims)
            for item in parts(tag, v):
                # May is the strict checker's wrapper for a possible
                # event. It already receives it on uncertain holders.
                if s.get('may'):
                    item = {'May': item}
                code = item if isinstance(item, str) else next(iter(item))
                after[code] += 1
                claims.append(dict(s, claim=item))
            assert len(claims) > n
        converted[mid] = claims
    return dict(timeline_panel=page['timeline_panel'], claims=converted)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('root', type=Path)
    a = p.parse_args()
    folder = a.root / 'translated'
    folder.mkdir(exist_ok=True)
    sources = json.loads((a.root / 'sources.json').read_text())
    before, after = Counter(), Counter()
    for tag in sources:
        path = tag + '.json.gz'
        with gzip.open(a.root / 'pages' / path) as f:
            doc = translate(json.load(f), before, after)
        data = json.dumps(doc, ensure_ascii=False, separators=(',', ':')).encode()
        (folder / path).write_bytes(gzip.compress(data, compresslevel=1, mtime=0))
    counts = dict(programs=len(sources), before=before, after=after,
                  originals=sum(before.values()), translated=sum(after.values()))
    (a.root / 'translation.json').write_text(json.dumps(counts, sort_keys=True, indent=2)+'\n')
    print(counts)


if __name__ == '__main__':
    main()
