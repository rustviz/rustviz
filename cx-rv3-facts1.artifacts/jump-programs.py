"""Select written jump probes by HIR including non-leading labels."""
from observe_case import *
from read import files
import multiprocessing as mp
def one(pair):
    tag,file=pair
    rb.args.examples=Path(os.environ["A"])/"review51" if tag.startswith("review51-") else base/'examples'
    d=rb.Drawing(base/tag,file)
    points=[(x,y,lo,owner,target,kind) for x,y,lo,_,owner,_,target,kind in d.hir['jump']
            if any(c[4]==owner and target==c[5] and c[0]<=x<y<=c[1] and c[:2]!=(x,y) for c in d.hir['cycle'])]
    return tag,str(file.relative_to(base/tag))[:-2],points
if __name__=='__main__':
    count=Counter()
    with mp.Pool(int(os.getenv('JOBS','3'))) as pool:
        for tag,name,jumps in pool.imap(one,((tag,f) for tag in sys.argv[1:]for f in files(tag)),8):
            count[tag,"files"]+=1
            if not jumps:continue
            count[tag,"selected"]+=1
            count.update((tag,q[-1])for q in jumps)
            print(tag,name,jumps,sep="\t")
    print(count,file=sys.stderr)
