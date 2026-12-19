"""Display nearby hovers and MIR on the blind reading sheet.
Request full scope with FULL=1 or lines with LINES=4,7. The input JSONL
retains the complete unfiltered evidence for each decision."""
import os,sys,json
from pathlib import Path
path=Path(sys.argv[1])
sel=set(sys.argv[2:])
prior=path.with_name("prior.tsv")
notes=dict(s.split("\t",1)for s in prior.read_text().splitlines()) if prior.exists()else {}
for i,line in enumerate(path.open(),1):
    row=json.loads(line)
    num=row['num']
    if sel and num not in sel and not any(x[0]=='#' and int(x[1:].split('-')[0])<=i<=int(x.split('-')[-1]) for x in sel):
        continue
    print('\n',num,row['name'],row['body'],'L'+str(row['line']),row['description'],row['source'])
    if num in notes:print(notes[num])
    if not os.getenv('HIDE'):
        print(*row['related'],sep=' / ')
        if os.getenv('FULL')or os.getenv('MIR'):
            print(*row['neighbors'],sep=' / ')
    marks={}
    rows=set(map(int,os.getenv('LINES',str(row['line'])).split(',')))
    for m in row["marks"]:
        if not (os.getenv('FULL') or m['line']in rows or (m["on_slot"]and os.getenv("SLOT"))):continue
        if os.getenv("IDS")and str(m['target']) not in os.getenv("IDS").split(","):continue
        index=(m['line'],m['lane'],*m['words'])
        marks.setdefault(index,[]).append(str(m['target'])+":"+m["id"].split("@")[0])
    for (l,arm,a,b),ids in marks.items():
        if os.getenv('BRIEF'):print(l,arm,",".join(ids),b)
        elif os.getenv('EXPLAIN'):print(l,arm,",".join(ids),a)
        else:print(l,arm,",".join(ids),a, "|",b)
