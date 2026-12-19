"""Cross-check a branch label independently using the call result,
the split, the selected leg, and the reachable witness in -Zdump-mir.
For a shared receipt the incoming value, not the store, must be unique
to the leg. Also check any new Copy qualification against the rustc move.
"""
from observe_case import *
from rv3_paths import direct_outcome, spelling, fits
from rv3_passes import predicate
from rv3_transfers import noncopy
import json,re,runpy
from functools import lru_cache
S = runpy.run_path(str(Path(__file__).with_name("order67-mir.py")))
label = S["label"]
bb = S["D"]["bb"]


@lru_cache(4)
def inputs(file,owner,tag):
    path = S["D"]["locate"](file,tag)
    d = rb.Drawing(base/path.relative_to(base).parts[0],path)
    b = Body(d,d.bodies[owner],list(pointer_targets(d)))
    _, f = S["fetch"](dict(file=file,body=owner), tag)
    return b,f,S["successors"](f)


def certify(file,q,tag):
    b,f,edges = inputs(file,q["body"],tag)
    cue = q["cue"]
    if "CallTest" in cue:
        test = cue["CallTest"]
        heading = "When {} is {}, ".format(test["written"],str(test["value"]).lower())
    else:
        cue = cue["ExitBranch"]
        test = cue["condition"]["CallTest"]
        assert cue["written"] == test["written"] and cue["chain"] is None and test["value"]
        heading = "In the if "+test["written"]+" branch, "
    written = test["written"]
    assert "::" in written
    split,leg = map(bb,q["arm"].split(" -> "))
    case = direct_outcome(b,split[0],leg[0])
    assert split[1]==leg[1]==0 and case[:2]==("bool",test["value"])
    assert spelling(b,split[0])==written and predicate(b,case,written)
    assert fits(b,heading[5:-2],case) if heading.startswith("When ") else True
    call = bb(test["call"])
    slot = b.blocks[split[0]]["tested"]["local"]
    result, = b.defs[slot]
    assert b.events[result]["at"]==list(call)
    assert f.code[call].startswith(f"_{slot} = ") and f.code[call].split(" = ")[1].startswith(written.split("(")[0]+"::")
    assert edges[call]==[split]
    flag = re.fullmatch(fr"switchInt\(move _{slot}\) -> \[0: bb(\d+), otherwise: bb(\d+)\];",f.code[split])
    assert flag and int(flag[1+int(test["value"])])==leg[0]
    other, = [p for p in edges[split] if p!=leg]
    loc = S["location"](q)
    trace = [loc]
    fact = q["fact"]
    extra = {}
    if loc==split:
        assert q["witness"] == "Edge("+label(split)+", "+label(leg)+")"
    else:
        # A write common to both paths needs the defining assignment
        # for the value on this one, before any meeting of the paths.
        if S["path"](edges,other,loc,(split,)):
            assert fact["kind"]=="Handoff" and not fact["delivery"]["source_side"]
            trace = list(map(bb,q["route"]))
            assert trace[-1]==loc and len(trace)>=2
            src = fact["delivery"]["input"]["local"]
            assert f.code[trace[-2]].startswith(f"_{src} = ")
            assert f.code[loc].endswith(f" = move _{src};")
            for a,z in zip(trace,trace[1:]):
                chain = S["path"](edges,a,z,(split,))
                assert chain and all(len(edges[n])==1 for n in chain[:-1])
                assert not any(f.code[n].startswith(f"_{src} = ") for n in chain[1:-1])
        assert S["path"](edges,leg,trace[0],(split,))
        assert not S["path"](edges,other,trace[0],(split,))
    if fact["kind"]=="CopyBehavior":
        n, = [n for n in b.peers(list(loc),"Move") if noncopy(b.events[n])
              and b.events[n]["place"]==fact["subject"]["id"]]
        var = b.events[n]["place"]["local"]
        assert not fact["copy"] and b.v[var]["needs_drop"]
        assert fact["ty"]==b.v[var]["ty"].split("<")[0]
        assert f" = move _{var};" in f.code[loc]
        assert q["label"] is None
        extra = {"move":n,"type":b.v[var]["ty"],"copy_type":b.events[n]["copy_type"]}
    else:
        assert q["label"]==heading,(q["label"],heading)
    return dict(program=file,body=q["body"],record=q["id"],mark=q["mark"],kind=fact["kind"],
                heading=heading,at=q["witness"],span=b.site(result)["span"],source=b.source(result),
                mir={label(p):f.code[p] for p in [call,split,*trace]},**extra)


if __name__=="__main__":
    from read import get
    counts=Counter()
    for x in map(json.loads,open(base/sys.argv[2])):
        name=x.get("file") or x["program"]
        d=get(S["D"]["locate"](name,sys.argv[1]))
        for q in d['audit']['records']:
            text=str(q.get("cue"))
            if "CallTest" not in text or "::" not in text:continue
            proof=certify(name,q,sys.argv[1])
            print(json.dumps(proof,ensure_ascii=False))
            counts[proof["kind"]]+=1
    print(sum(counts.values()),counts,file=sys.stderr)
    assert counts
