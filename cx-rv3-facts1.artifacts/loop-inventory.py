"""Locate displayed iteration and anonymous path conditions using HIR extents."""
import sys
sys.path.insert(0,"scripts")
from rv3_inventory import loc
from observe_case import *
from read import files
import csv, re, multiprocessing, zlib, json
labels=re.compile(r'On this path|runs? out|each pass|After (?:the|both) loop|another (?:ends|iterator)|both loops|iterator ends')
def one(pair):
    tag,f=pair
    audit=zlib.decompress(f.read_bytes())
    if not any(word in audit for word in [b'On this path',b'run out',b'runs out',b'each pass',b'After the loop',b'another ends',b'another iterator',b'both loops',b'iterator ends']):return []
    rows=[r for r in json.loads(audit)["audit"]["records"] if labels.search(r['explain']+' '+r['brief'])]
    if not rows:return []
    rb.args.examples=Path(os.environ['A'])/'review51' if tag.startswith('review51-') else base/'examples'
    d=rb.Drawing(base/tag,f)
    result=[]
    for r in rows:
        owner=r['body'];b=d.bodies[owner]
        cycles=[a for a in d.hir['cycle'] if a[4]==owner]
        loops=[(x,y,h,k) for x,y,h,k,*_ in cycles]
        splits=set(re.findall(r'bb(\d+)\[\d+\] ->',str(r['arm'])))
        splits.update(re.findall(r"'test': 'bb(\d+)\[",str(r['cue'])))
        tests=[]
        nested='none'
        for k in sorted(map(int,splits)):
            t=b['blocks'][k]
            site=b['sites'][loc(t['end'])]
            x,y=site['callsite']
            inside=[(l,m) for a,z,l,m in loops if a<=x<y<=z and (x,y)!=(a,z)]
            if 'Desugaring(ForLoop)' in site['lowering']:
                nested='inner' if inside else 'outer'
                if (x,y) not in [q[:2] for q in loops]:nested+='?'
            tests.append((k,site['line'],inside,site['lowering']))
        result.append([tag,str(f.relative_to(base/tag))[:-2],owner,r['mark'],r['fact']['kind'],r['witness'],r['arm'],str(r.get('cue')),nested,len(loops),[(l,m) for a,z,l,m in loops],tests,r['explain'],r['brief']])
    return result
if __name__=="__main__":
    out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    with multiprocessing.Pool(int(os.getenv('JOBS',3))) as pool:
        pairs=[(tag,f) for tag in sys.argv[1:] for f in files(tag)]
        count=Counter(t for t,f in pairs)
        incidents=Counter()
        for records in pool.imap(one,pairs,8):
            for row in records:
                label=labels.search(row[-2]+' '+row[-1]).group()
                incidents[row[0],label,row[8]]+=1
                out.writerow(row)
        print(count,incidents,file=sys.stderr)
