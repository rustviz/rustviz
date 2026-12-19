"""Test every Book conclusion against corruption of its evidence.

Change one field across all equivalent alternatives, one style at a time.
If a second pointer mark or another occurrence of the text can carry a
conclusion, repeat on that alternative. The trial fails if a bad mark
still supports the same occurrence, or a bad sentence is still cited.
"""
import sys, os, hashlib, json
from collections import Counter, defaultdict
from dataclasses import replace
from concurrent.futures import ProcessPoolExecutor
from types import SimpleNamespace
from pathlib import Path

sys.path.insert(0, "scripts")
import rv3_readback as rb
from rv3_observe import Body, pointer_targets

run = Path(os.environ["RUNDIR"])
root = run / "big"
rb.args = SimpleNamespace(view=root, work=root/"inspect", tests=Path("rustviz-plugin/tests"),
    combos=run/"dirs/task/ref/combos/programs", generated=root/"generated", examples=root/"examples")
rb.driver = hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer = rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
cache = root / sys.argv[1]
selection = defaultdict(set)
if len(sys.argv)>2:
    for row in Path(sys.argv[2]).read_text().splitlines():
        _,before,after,program,owner,index,*_=row.split("\t")
        if (before=="missing" and after=="stated" or
                sys.argv[3:]==["--also-stated"] and before==after=="stated"):
            selection[program].add((int(owner),int(index)))
    assert selection


def observe(d, raw):
    d.departures = {}
    b = Body(d, raw, list(pointer_targets(d)))
    b.prove()
    return b


def alterations(m, bounds):
    for style, (start, width) in enumerate(bounds):
        for j in range(start, start+width):
            yield ("words",style), j
    for what in ("line","hit","role","lane"):
        yield (what,), None
    if m.binding:
        yield ("owner",), None
    if m.role in ("fn","arrow") and m.endpoints:
        yield ("endpoints",), None
    if m.handle and m.binding:
        yield ("column",), None
    if m.role in ("arrow","fn") and not any(m.endpoints):
        yield ("symbols",), None
        if m.role=="fn":
            yield ("handle",), None


def change(m, key, items):
    if key[0]=="words":
        style=key[1]
        words=list(m.words)
        sentences=rb.clauses(words[style])
        for j in items:
            sentences[j]="Something else happened."
        words[style]=" ".join(sentences)
        return replace(m, words=words)
    return replace(m, **{"line":dict(line=99999999), "hit":dict(hit=None),
        "owner":dict(binding=replace(m.binding,body=9999999) if m.binding else None),
        "symbols":dict(symbols=("unknown","invalid")),"handle":dict(handle="wrong-hash"),
        "endpoints":dict(endpoints=tuple("invalid" for _ in m.endpoints)),
        "column":dict(column="invalid9999"), "role":dict(role="title"),
        "lane":dict(lane="99999999.3")}[key[0]])


def examine(path):
    d = rb.Drawing(cache, path)
    marks = d.marks
    counter = Counter()
    bad = []
    for raw in d.bodies.values():
        if selection and not any(q==raw["body"] for q,_ in selection[d.name]):
            continue
        d.marks = marks
        b = observe(d, raw)
        groups = defaultdict(list)
        for n, row in enumerate(b.rows):
            if selection and (b.body,n) not in selection[d.name]:
                continue
            if (d.name,b.body,n)==("book/x09_static_item.rs",3,0):
                # Keep the strict cross-body control even with the
                # declaration present. Remove its dot before trying L4.
                assert not row["rule"]
                active = bool(raw.get("static_item"))
                assert bool(b.reasons[n]) == active
                use,=(t for t in b.target if t.m.line==4 and t.m.role=="dot" and t.m.column=="g")
                d.marks = [replace(m,hit=None) if m.line==1 else m for m in marks]
                q = observe(d,raw)
                assert not q.reasons[n]
                q.record([n],[(use.target,[0,1],[0,1])],"deliberate cross-body corruption")
                assert not q.reasons[n] and q.refused
                d.marks = marks
                counter["absent static, cross-body rejected"]+=1
                if not active:
                    continue
            if row["rule"]:
                continue
            if not b.reasons[n]:
                bad.append([d.name,b.body,n,"absent"])
                continue
            counter["required"] += 1
            for k in b.reasons[n]:
                groups[k].append(n)
        memo = {}

        def mutated(key, items):
            stamp=(key,tuple(sorted((i,tuple(sorted(js))) for i,js in items.items())))
            if stamp not in memo:
                d.marks=[change(m,key,items[i]) if i in items else m for i,m in enumerate(marks)]
                q=observe(d,raw)
                memo[stamp]= {j:[q.conclusions[k][1:] for k in ks] for j,ks in q.reasons.items() if ks}
                counter["replays"]+=1
            return memo[stamp]

        for k, affected in groups.items():
            indices,cites,why=b.conclusions[k]
            counter["groups"]+=1
            for target,*bounds in cites:
                m=marks[target]
                for key,sent in alterations(m,bounds):
                    changes=defaultdict(set)
                    changes[target].add(sent)
                    while True:
                        claims=mutated(key,changes)
                        leftover=[(j,k2,reason) for j in affected for k2,reason in claims.get(j,())]
                        if not leftover:
                            counter[" ".join(map(str,key))]+=len(affected)
                            break
                        # A complete independent alternative must not use
                        # the corrupted field. If it has one, challenge
                        # that alternative separately as well.
                        choices=[]
                        for j,k2,reason in leftover:
                            reuse=False
                            for alt,*ab in k2:
                                if alt not in changes:
                                    continue
                                if key[0]=="words":
                                    start,width=ab[key[1]]
                                    if not set(range(start,start+width)) & changes[alt]:
                                        continue
                                reuse=True
                            if reuse:
                                bad.append([d.name,b.body,j,key,target,sent,why,reason,k2])
                                choices=[]
                                break
                            anychoice=next(((a,s) for a,*ab in k2
                                            for qual,s in alterations(marks[a],ab) if qual==key),None)
                            if anychoice is None:
                                # The other proof does not need this type
                                # of mark, e.g. a dot and an arrow.
                                counter["distinct carrier"]+=1
                                continue
                            choices.append(anychoice)
                        if not choices:
                            break
                        counter["alternatives"]+=1
                        for a,s in choices:
                            assert s not in changes[a] or choices.count((a,s))>1
                            changes[a].add(s)
    return counter,bad


if __name__ == "__main__":
    total = Counter()
    failures = 0
    if selection:
        paths=sorted(cache/(program+".z") for program in selection)
    else:
        paths=sorted((cache/"book").rglob("*.rs.z"))
        assert len(paths)==127
    with ProcessPoolExecutor(int(os.environ["JOBS"])) as pool:
        for counter,bad in pool.map(examine,paths):
            total.update(counter)
            for item in bad:
                print(json.dumps(item),flush=True)
                failures+=1
    print(len(paths),dict(total),"failures",failures)
    assert total["required"] and not failures
    if selection:
        assert total["required"]==sum(map(len,selection.values()))
