"""Compare an integrated pass to independently exported additions.

The aggregate ledger numbers proofs in execution order. Validate and
remove only those array offsets, after resolving all pointer citations.
Never remove event numbers, target numbers, source or compiler digests.
"""
from collections import Counter
from pathlib import Path
import gzip, json, os, re, sys

root=Path(os.environ["B"])
out=root/sys.argv[1]
inputs=[Path(p) for p in sys.argv[2:]]


def evidence(file):
    resolved={}
    with gzip.open(file) as stream:
        for line in stream:
            item=json.loads(line)
            event=item["event"]
            key=item["program"],event["body"],event["index"]
            links=event.pop("links")
            assert links and len(links)==len(set(links))==len(item["claims"])
            assert all(re.fullmatch("b"+str(event["body"])+r"/\d+",k) for k in links)
            assert event["result"]=="stated" and item["before"]=="missing"
            assert key not in resolved
            resolved[key]=item
    return resolved


def keys(file):
    with (gzip.open(file,"rt") if file.suffix==".gz" else file.open()) as f:
        return Counter(f)


expected={}
expected_rows=Counter()
for source in inputs:
    new=evidence(source/"evidence.jsonl.gz")
    gain=keys(source/"keys.tsv.gz")
    assert len(new)==sum(gain.values())
    common=set(expected).intersection(new)
    print(source.name,len(new),"overlap",len(common))
    for key in sorted(common):
        print("DUPLICATED",key)
    assert not common
    expected.update(new)
    expected_rows.update(gain)
local=evidence(Path(str(out)+"-evidence.jsonl.gz"))
observed=keys(Path(str(out)+"-keys.tsv"))
disagree=0
for k in sorted(set(expected)|set(local)):
    if expected.get(k)!=local.get(k):
        print("DIFFERENT",k)
        disagree+=1
print("combined",len(local),"expected",len(expected),"changed evidence",disagree,
      "lost key rows",sum((expected_rows-observed).values()),
      "extra key rows",sum((observed-expected_rows).values()))
assert local==expected and observed==expected_rows
