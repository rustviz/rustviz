"""New adversarial set, separate from default-diff.sh and the published program set."""
import importlib, json, sys
from read import *

diff = importlib.import_module("compare-paint")
before, after = sys.argv[1:3]
summary = collections.Counter()
for a,b in [(left,'off-'+after) for left in sys.argv[3:]] + [(before,after)]:
    previous = sorted(f.relative_to(diff.B/a) for f in files(a))
    assert len(previous)==88 and previous==sorted(f.relative_to(diff.B/b) for f in files(b))
    for name in previous:
        if str(name)=='generated/macro.rs.z' and b.startswith("off-"):
            l,r = [get(diff.B/t/name) for t in (a,b)]
            assert l==r and l["error"]==101 and l["stderr"].startswith("error: rustviz: unsupported:")
            print(json.dumps([a,b,str(name),'same diagnostic',r],ensure_ascii=False))
            summary[a,'unsupported']+=1
            continue
        old,new,stem,changed,details = diff.check((a,b,name))
        summary[a,'rendered']+=1
        if changed:
            summary[a,'changed']+=1
            if details:summary[a,'paint']+=1
            print(json.dumps([old,new,stem,details],ensure_ascii=False))

print(summary,file=sys.stderr)
