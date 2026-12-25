"""Compare every cause of every changed mark with the visit audit.

The exception for a let with no initializer requires the actual declaration
in the source of this binding. Retain these cases for manual review. Faults
are injected into the expected set too: losing one still-valid exit must
trip the same comparison as keeping an exit from another path.
"""
from collections import Counter
from pathlib import Path
import gzip
import json
import re
import sys


def key(program, body, kind, slot, jump, at):
    return (program,body,kind,slot,jump,tuple(at))


def expected(before, sources):
    counts, bad, records = Counter(), Counter(), []
    for name, cases in json.load(gzip.open(before/"scope-visits.issues.json.gz")).items():
        lines = Path(sources[name]).read_text().splitlines()
        for case in cases:
            src = case["source"]
            line = lines[src["line"]-1].strip()
            # Deliberately narrow. More complex patterns go to review.
            bare = re.fullmatch(r"let\s+(?:mut\s+)?" + re.escape(case["name"]) +
                                r"(?:\s*:[^=;]+)?\s*;",line) is not None
            counts[case["reason"] + (" bare" if bare else " review")] += 1
            records.append(dict(name=name, line=line, bare=bare, case=case))
            if not bare:
                bad[key(name,case["body"],case["kind"],case["slot"],case["jump"],case["at"])] += 1
    return counts,bad,records


def changed(path):
    lhs, rhs = Counter(), Counter()
    for row in gzip.open(path/"mark-pairs.jsonl.gz"):
        name,changes = json.loads(row)
        raw = json.load(gzip.open(path/"pages"/(name+".json.gz")))["checks"]
        locations = {b["body"]:b["locations"] for b in raw["witnesses"]}
        for _,x,_,y in changes:
            for mark,counts in ((x,lhs),(y,rhs)):
                if not mark:
                    continue
                for body, part in mark[0]["reason"]["parts"]:
                    for c in part["causes"]:
                        end = c["data"].get("Event",{}).get("what",{}).get("Leaves")
                        if end and end["what"].get("place"):
                            slot = end["what"]["place"]["local"]
                            kind = next(iter(c["fact"]))
                            counts[key(name,body,kind,slot,c.get("jump"),locations[body][c["at"]])] += 1
    return lhs, rhs


def diff(want, old, new):
    return {k:list(v.elements()) for k,v in [
        ("extra removals",old-new-want),("new exits",new-old),("retained",want-(old-new))] if v}


def check(before, after):
    sources = json.load(open(after/"sources.json"))
    counts,bad,records = expected(before,sources)
    lhs,rhs = changed(after)
    left,new,remaining = expected(after,sources)
    failures = diff(bad,lhs,rhs)
    if bad:
        item = Counter([next(iter(bad))])
        assert diff(bad,bad,item).get("retained")
        assert diff(bad,bad+item,Counter()).get("extra removals")
        assert diff(bad,bad,Counter()) == {}
    result = dict(counts=counts,after=left,affected=len({k[0] for k in bad}),
                  expected=bad.total(),removed=(lhs-rhs).total(),added=(rhs-lhs).total(),
                  review=new.total(),failures=failures)
    print(after.name, {**result,"failures":{k:len(v) for k,v in failures.items()}},flush=True)
    result.update(before=records,remaining=remaining)
    (after/"scope-changes.json").write_text(json.dumps(result,indent=1,ensure_ascii=False)+"\n")
    return bool(failures or new)


if __name__=="__main__":
    sys.exit(check(*map(Path,sys.argv[1:])))
