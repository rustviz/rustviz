"""Render the six measured phase rows for the checkpoint note."""
import os,sys,subprocess
from pathlib import Path
here=Path(__file__).resolve().parent
tag=sys.argv[1]
records=subprocess.check_output([sys.executable,here/"timing60.py",tag],text=True)
log=Path(os.environ["RUNDIR"])/"big"/(tag+".log")
rss={(t,m):int(q[-1]) for t,m,*q in map(str.split,log.read_text().splitlines())}
rows=[]
for line in records.splitlines():
    if not line.startswith("ticks\t"):continue
    _,version,mode,total,wall,*metrics=line.split()
    cp=version[1:3]
    assert cp in ('45','59','60')
    values=dict(s.split("=") for s in metrics)
    assert values['solves']==('2+0' if cp=='60' or mode=='default' else '2+1')
    times=[f"{float(values[x]):.2f}" for x in ('solve.facts','facts','table','model','paint','solve.tooltip','tooltip','other')]
    assert abs(sum(map(float,times))-float(total)) <= .03
    rows.append((mode,cp,times,total,values["solves"],rss[version,mode]))
assert len(rows)==len(set((mode,cp) for mode,cp,*_ in rows))==6
print('|Mode|CP|Polonius in facts|Other facts|Table|Model|Paint|Polonius in text|Other text|Rest|Total|Solves|Peak KiB|')
print('|---|---|'+'---:|'*11)
for mode,cp,times,total,solves,peak in sorted(rows):
    print('|'+ '|'.join([mode,cp,*times,total,solves,str(peak)])+'|')
