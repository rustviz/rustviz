"""Require each review ID to have run. Report distinct families separately."""
from collections import Counter
from pathlib import Path
import re,sys
for path,limit,double in [(Path(sys.argv[1]),24,[]),(Path(sys.argv[2]),36,["M36,M10"])]:
    lines=path.read_text().splitlines()
    assert not any(re.search("SURVIVED|Traceback|^error:|dormant",line) for line in lines)
    keys=[s.split()[0] for s in lines if re.match(r"^M\d\d",s) and re.search(r"\bkilled\b",s)]
    assert Counter(keys)==Counter([f'M{k:02}' for k in range(1,limit+1)]+double),keys
    if limit==36:
        assert lines[-1]=='all survivors []'
        for m in ('M22','M35'):
            assert any(s.startswith(m+' compiler premise ') and ' True ' in s for s in lines)
    print(path.name,"expected",limit,"distinct faults",len(set(keys)-set(double)),"compound checks",len(double))
