"""Use one reader and the same rustc export on both sets of actual SVGs.

Never make the old checker responsible for new proofs. CP16's event
format predates typed call operands, fields, etc. Establish equal raw
operations before pairing the old panels and CP16 browser captures with
the new rustc metadata, produced on the same inputs and toolchain. No
field of either original export is edited. Fail on any unknown delta.
"""
from pathlib import Path
from collections import Counter
import json,os,sys,zlib

base=Path(os.environ["RUNDIR"])/"big"
old, fresh, name = sys.argv[1:]
assert name.endswith("-start") and name!=old
dst=base/name
counts=Counter()
allow=set("""events.fields events.type events.bool events.usize events.unsize_ref
events.static_address runtime_graph.dispatch runtime_graph.flag blocks.arguments
blocks.callee runtime.fields runtime.type blocks.panic_target blocks.failure_macro
vars.item_path vars.thread_local static_item""".split())

def verify(left, right, here=""):
    if left==right:
        return
    if isinstance(left, list) and isinstance(right, list):
        for x,y in zip(left,right,strict=True):
            verify(x,y,here)
        return
    if isinstance(left,dict) and isinstance(right,dict):
        assert left.keys()<=right.keys(),(rel,here,left.keys()-right.keys())
        for k,v in right.items():
            key=here+"."+k if here else k
            if k not in left:
                assert key in allow,(rel,key)
                counts[key]+=1
            elif key=="events.operator" and left[k] is None and v=="PtrMetadata":
                # The unary operation on the same MIR input is now named.
                assert left.get("k")=="Assignment" and left.get("op")=="Operator",(rel,left)
                counts[key]+=1
            else:
                verify(left[k],v,key)
        return
    raise ValueError((rel,here,left,right))

def raw(file):
    return list(map(json.loads,zlib.decompress(file.read_bytes()).splitlines()))

def group(tag):
    folder=base/tag
    return sorted(p.relative_to(folder) for p in folder.rglob("*.rs.z"))

files=group(old)
assert files==group(fresh)==group("hit-"+old)==group("hit-"+fresh)
assert len(files)==2896,len(files)
assert not dst.exists() and not (base/("hit-"+name)).exists()
for rel in files:
    before=raw((base/old/rel).with_suffix(".rustc"))
    after=raw((base/fresh/rel).with_suffix(".rustc"))
    verify(before,after)
    counts["files"]+=1
    for b in before:
        counts["bodies"]+=1
        for k in ("events","runtime","runtime_graph"):
            counts[k]+=len(b[k])
print(dict(sorted(counts.items())))
for rel in files:
    (dst/rel).parent.mkdir(parents=True,exist_ok=True)
    (dst/rel).symlink_to(base/old/rel)
    (dst/rel).with_suffix(".rustc").symlink_to((base/fresh/rel).with_suffix(".rustc"))
(base/("hit-"+name)).symlink_to(base/("hit-"+old),target_is_directory=True)
print("Panels and pointer data",old,"rustc metadata",fresh,"destination",name)
