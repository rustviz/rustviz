"""Fixed, independent draws without replacement within the two open-row populations."""
from pathlib import Path
from collections import Counter
import gzip,os,random,sys
import tarfile
p=Path(os.environ['RUNDIR'])
ledger,cp,stage=sys.argv[1:]
stage=Path(stage)
stage.mkdir(parents=True,exist_ok=True)
with gzip.open(p/'big'/(ledger+'.open.gz'),'rt')as f:
    raw=sorted(f)
assert len(raw)==len({tuple(s.split('\t',3)[:3])for s in raw})
chosen=set()
with open(stage/'draw.tsv','w')as out:
    for idx,(name,n) in enumerate((('corpus',400),('combos',100)),1):
        pop=[s for s in raw if not s.startswith('book/') and s.startswith("combos/")== (idx==2)]
        seed=9700000+100*int(cp)+idx
        picked=random.Random(seed).sample(pop,n)
        names={s.split('\t')[0]for s in picked}
        print(name,ledger,'population',len(pop),'seed',seed,'sample',n,'programs',len(names),
              'events',Counter(x.split('\t')[4]for x in picked))
        chosen.update(names)
        for i,s in enumerate(picked,1):
            print(('C'if idx==1 else 'X')+str(i).zfill(3),s,sep='\t',end='',file=out)
with tarfile.open(stage/'programs.tar.gz','w:gz')as arc:
    for key in sorted(chosen):
        file=(p/'dirs/task/ref/combos/programs'/key[7:] if key.startswith('combos/') else Path('rustviz-plugin/tests')/key)
        arc.add(file,arcname=key,recursive=False)
