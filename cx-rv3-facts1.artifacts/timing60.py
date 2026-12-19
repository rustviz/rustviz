#!/usr/bin/env python3
"""Disjoint process CPU by phase, for temporary Linux builds in phase60.py."""
from collections import Counter
import hashlib,os,pathlib,statistics,sys
P=pathlib.Path
B=P(os.environ["RUNDIR"])/"big"
hz=os.sysconf("SC_CLK_TCK")
observed={}
for log in sys.argv[1:]:
    for record in (B/(log+".log")).read_text().splitlines():
        tag,mode,cpu,wall,digest,size,*rest=record.split()
        directory=B/log/(tag+"-"+mode)
        assert digest==hashlib.sha256((directory/"render.json").read_bytes()).hexdigest()
        assert observed.setdefault(mode,digest)==digest
        phases=directory/"phases"
        if not phases.is_file():
            print(f"plain\t{tag}\t{mode}\t{cpu}\t{wall}\t{digest}")
            continue
        samples=[s.split(" ",2) for s in phases.read_text().splitlines()]
        assert len({k for k,t,s in samples})==1 and samples[0][2]=="facts" and samples[-1][2]=="done",samples
        slots={"facts":"facts","table":"table","bodies":"other","model":"model","post-model":"other",
               "paint":"paint","freeze":"other","v2":"tooltip","legacy":"tooltip","state":"tooltip",
               "occupancy":"tooltip","post-occupancy":"tooltip"}
        times=Counter();solves=Counter()
        for (_,t,key),(_,end,after) in zip(samples,samples[1:]):
            if key.startswith("solve "):
                assert after==key.replace("solve ","solved ",1)
                group="solve."+stage
                solves[group]+=1
            else:
                if not key.startswith("solved "):
                    stage=slots[key]
                group=stage
            times[group]+=(int(end)-int(t))/hz
        phases_s=sum(times.values())
        assert abs((int(samples[-1][1])-int(samples[0][1]))/hz-phases_s)<0.0001
        times["other"]+=float(cpu)-phases_s
        assert any(k==("v2" if mode=="v2" else "legacy") for _,_,k in samples)
        assert solves["solve.facts"]==2,solves
        print(f"ticks\t{tag}\t{mode}\t{cpu}\t{wall}\t"+
              "\t".join(f"{k}={times[k]:.3f}" for k in ("solve.facts","facts","table","model","paint","solve.tooltip","tooltip","other"))+
              f"\tsolves={solves['solve.facts']}+{solves['solve.tooltip']}")
print("Hash by mode",observed)
