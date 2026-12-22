#!/usr/bin/env python3
"""Check each Explain and Brief caption for repeated sentences.

Use the packets from rv3_hovers.mjs, including marks that were covered
at the tested viewport. Check the original SVG strings separately since
the viewer can combine several marks. Keep the two inventories separate.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import html
import json
from pathlib import Path
import re
import sys
import xml.parsers.expat
import zlib

from rv3_words import clauses


def repeats(text):
    """Report the source sentence numbers, including nonadjacent repeats.

    Preserve Rust name case, path conditions and projections. A generic
    path introduction can hide a copy of the same unconditional sentence.
    Keep those cases separate from exact matches.
    """
    seen = {}
    plain = {}
    for i, sentence in enumerate(clauses(text), 1):
        sentence = ' '.join(sentence.split())
        body = re.sub(r'^On this path(?:,|:) ', '', sentence)
        if sentence in seen:
            yield ('exact', seen[sentence], i, sentence)
        elif body in plain:
            yield ('path', plain[body], i, body)
        seen.setdefault(sentence, i)
        plain.setdefault(body, i)


def svg_words(svg):
    # Don't require a visible ID, a witness or pointer reachability here.
    rows = []

    def start(_, attrs):
        pair = [attrs.get('data-tooltip-' + mode, '') for mode in ('text', 'brief')]
        if any(pair):
            rows.append((attrs.get('data-rv-id'), [html.unescape(s) for s in pair]))

    parser = xml.parsers.expat.ParserCreate()
    parser.StartElementHandler = start
    parser.Parse(svg, True)
    return rows


def digest(data):
    return hashlib.sha256(data).hexdigest()


def inspect(root, out, viewer):
    manifest = (root / 'sources.tsv').read_bytes()
    meta = json.loads((root / 'render.json').read_bytes())
    names = [line.split('\t')[1] for line in manifest.decode().splitlines()]
    if (not names or len(names) != len(set(names)) or meta['n'] != len(names)
            or meta['sources'] != digest(manifest)
            or json.loads((root / 'failures.json').read_bytes())):
        raise ValueError('incomplete or stale inputs')
    for folder in ('panels', 'hit-panels'):
        base = root / folder
        if {str(p.relative_to(base))[:-2] for p in base.rglob('*.rs.z')} != set(names):
            raise ValueError(f'incomplete {folder}')
    out.mkdir(parents=True, exist_ok=False)
    helper = digest(viewer.read_bytes())
    counts = defaultdict(Counter)
    programs = defaultdict(set)
    with (out / 'repeats.jsonl').open('w') as log:
        def check(surface, index, mark, pair, hit=None):
            c = counts[surface]
            c['marks'] += 1
            bad = False
            for mode, words in zip(('explain', 'brief'), pair, strict=True):
                if not words:
                    continue
                c['captions'] += 1
                found = list(repeats(words))
                if not found:
                    continue
                bad = True
                c['flagged_captions'] += 1
                c[mode] += 1
                for kind in {row[0] for row in found}:
                    c[kind] += 1
                if any(s.endswith((' goes out of scope.', ' leaves scope.')) for _, _, _, s in found):
                    c['scope'] += 1
                if hit:
                    c['reached_captions'] += 1
                print(json.dumps(dict(file=name, surface=surface, mark=mark, index=index,
                                      reached=hit, mode=mode, words=words, repeats=found),
                                 ensure_ascii=False), file=log)
            if bad:
                c['flagged_marks'] += 1
                programs[surface].add(name)

        for name in sorted(names):
            def packet(folder):
                return json.loads(zlib.decompress((root / folder / (name + '.z')).read_bytes()))

            doc = packet('panels')
            hits = packet('hit-panels')
            if (hits['hash'] != digest(doc['timeline_panel'].encode())
                    or hits['helperHash'] != helper):
                raise ValueError(f'stale viewer output {name}')
            for surface in ('code', 'timeline'):
                for i, (mark, pair) in enumerate(svg_words(doc[surface + '_panel'])):
                    check(surface, i, mark, pair)
            indices = set()
            for i, entry in hits['list']:
                if (i in indices or entry.get('other') or len(entry['words']) != 2
                        or not all(entry['words'])):
                    raise ValueError(f'bad browser record {name} {i}')
                indices.add(i)
                check('browser', i, entry['id'], entry['words'], entry.get('hit') is not None)

    for surface in ('code', 'timeline', 'browser'):
        c = counts[surface]
        c['flagged_files'] = len(programs[surface])
        for k in ('marks', 'captions', 'flagged_marks', 'flagged_captions', 'exact', 'path', 'scope'):
            c.setdefault(k, 0)
    if not counts['browser']['marks']:
        raise ValueError('no browser words')
    report = dict(files=len(names), driver=meta['driver'], manifest=meta['sources'],
                  viewer=helper, counts=counts)
    (out / 'summary.json').write_text(json.dumps(report, sort_keys=True, indent=2) + '\n')
    print(json.dumps(report, sort_keys=True))
    return any(c['flagged_captions'] for c in counts.values())


def self_test():
    for text, expected in [
        ('s goes out of scope. s goes out of scope.', [('exact', 1, 2, 's goes out of scope.')]),
        ('On this path, s goes out of scope. s goes out of scope.', [('path', 1, 2, 's goes out of scope.')]),
        ('s leaves scope. t moves. On this path: s leaves scope.', [('path', 1, 3, 's leaves scope.')]),
        ('p.0 moves. x leaves scope.' + '\n' + 'p.0  moves.', [('exact', 1, 3, 'p.0 moves.')]),
        ('When ? returns early on L2, s goes out of scope. If s is bound and the condition finishes without returning early, s goes out of scope.', []),
        ('On this path, T moves. t moves.', []),
        ('In one arm, p.0 moves. In the other arm, p.0 moves.', []),
        ('When x? succeeds, x leaves scope. When x? fails, x leaves scope.', []),
    ]:
        if list(repeats(text)) != expected:
            raise ValueError(text)
    sample = '<svg><g data-tooltip-text="A." data-tooltip-brief="p&amp;lt;q. p&amp;lt;q."/></svg>'
    [(mark, (a, b))] = svg_words(sample)
    if mark is not None or list(repeats(a)) or list(repeats(b)) != [('exact', 1, 2, 'p<q.')]:
        raise ValueError('SVG Brief decoding')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--root', type=Path)
    p.add_argument('--out', type=Path)
    p.add_argument('--viewer', type=Path, default=Path('rustviz-lib/src/helpers.js'))
    p.add_argument('--self-test', action='store_true')
    args = p.parse_args()
    self_test()
    if args.self_test and not args.root and not args.out:
        print('repeated sentence controls passed')
    elif args.root and args.out:
        sys.exit(int(inspect(args.root, args.out, args.viewer)))
    else:
        p.error('provide --root and --out, or --self-test')
