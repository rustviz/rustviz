"""Check all default debug invocations, including deliberate refusals.
Require the CP16 diagnostics byte for byte and a stderr per case."""
from read import *
from collections import Counter
from hashlib import sha256
import re

root=Path(os.environ["RUNDIR"])/"big"
build=sys.argv[1]
expected={p.relative_to(root/"off-start") for p in files("off-start")}
seen={p.relative_to(root/build) for p in files(build)}
assert expected and expected==seen,(len(expected),len(seen))
totals=Counter()
for k in sorted(seen):
    obj=get(root/build/k)
    stdout="timeline_panel" in obj
    err=(root/build/k).with_suffix(".stderr").read_bytes()
    old=get(root/"off-start"/k)
    case="shapes" if k.parts[0]=="shapes" else k.parts[0] if k.parts[0] in ("combos","book") else "other corpus"
    tests=[s for s in (b"missing mixed witnesses",b"differential.rs",b"internal error at",b"panicked at") if s in err]
    assert not tests,(k,tests)
    if not stdout:
        assert obj==old and "rustviz: unsupported:" in obj["stderr"],(k,obj,old)
        print("refusal",k,obj["error"],sha256(err).hexdigest(),obj["stderr"].splitlines()[0])
    else:
        assert "timeline_panel" in old,k
    totals[case,stdout]+=1
print(len(seen),sorted(totals.items()))
