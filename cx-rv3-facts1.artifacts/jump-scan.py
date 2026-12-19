"""Probe placement of compiler-identified exit statements and scope ends."""
from observe_case import *
from rv3_jump_ends import *
from read import files
import json, multiprocessing as mp

def one(pair):
    tag,file=pair
    rb.args.examples=Path(os.environ["A"])/"review51" if tag.startswith("review51-") else base/'examples'
    d=rb.Drawing(base/tag,file)
    targets=list(pointer_targets(d))
    output=[]
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        for n,q in departures(b):
            l=b.events[n]['place']['local']
            name=b.root(l)
            if not b.v[l]['names'] or b.v[l]["source"]["lowering"]:continue
            values=[(m.line,style,p,check_path(b,n,m,p),m.lane)for m,style,p in endings(b,l)]
            exact=[any(row==q[2] and s==style and ok for row,s,p,ok,_ in values)for style in (0,1)]
            result='ok' if all(exact) else 'path' if any(x[0]==q[2] for x in values)else 'row' if values else 'missing'
            output.append([tag,d.name,b.body,n,l,name,q[2],q[-1],result,written_row(b,n),json.dumps(values,ensure_ascii=False)])
    return output
if __name__=='__main__':
    count=Counter()
    with mp.Pool(int(os.getenv('JOBS','3'))) as pool:
        for rows in pool.imap(one,((tag,f) for tag in sys.argv[1:]for f in files(tag)),6):
            for row in rows:
                count[(row[0],row[7],row[8])]+=1
                print(*row,sep="\t")
    print(count,file=sys.stderr)
