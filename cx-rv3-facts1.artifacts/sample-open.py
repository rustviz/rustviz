"""Draw an unweighted random sample of distinct open *operations*."""
from pathlib import Path
import gzip,os,random,sys
p=Path(os.environ["RUNDIR"])/"big"/(sys.argv[1]+".open.gz")
with gzip.open(p,"rt") as f:
    population=sorted(s for s in f if not s.startswith(("book/","combos/")))
assert len({tuple(s.split("\t",3)[:3])for s in population})==len(population)
seed=int(sys.argv[2]) if len(sys.argv)>2 else 9702301
print("population",len(population),"seed",seed,file=sys.stderr)
for i,s in enumerate(random.Random(seed).sample(population,200),1):
    print("%03d"%i,s,sep="\t",end="")
