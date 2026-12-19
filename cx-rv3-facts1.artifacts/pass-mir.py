"""Print rustc's locations rather than looking for them in RustViz."""
from pathlib import Path
import os,sys,re
m=Path(os.environ["RUNDIR"])/"big/pass-mir"
for name in sys.argv[1:]:
    file=next(m.glob(name+".renumber.0.mir"))
    print(file.name)
    block=None
    for row in file.read_text().splitlines():
        line=row.split("// scope ")[0].strip()
        if g:=re.fullmatch(r"    (bb\d+)(?: \(cleanup\))?: \{",row):
            block=g[1]
            index=0
        if block and row=="    }":
            block=None
        if not block or not re.match(r"^        [a-zA-Z_(]",row) or not line.endswith(";"):
            continue
        print(f"{block}[{index}]",line)
        index+=1
