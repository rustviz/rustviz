"""Require exact field, binding, words and edge in the independent certainty test."""
import copy,sys
from read import *
sys.path.insert(0,"scripts")
import rv3_attachment_words as check
p=Path(os.environ["RUNDIR"])/"big"/('generated-'+sys.argv[1])/'generated/seed97001_002219.rs.z'
a=get(p)
b={row['body']:row for row in map(json.loads,zlib.decompress(p.with_suffix('.rustc').read_bytes()).splitlines())}
nodes={t.get('data-rv-id'):t for t in ET.fromstring(a["timeline_panel"]).iter()}
rec=next(q for q in a["audit"]["records"] if q["mark"]=="o@L53-54:branch_line:full_privilege_uninit")
r=b[rec["body"]]
node=nodes[rec["mark"]]
words=[rec[k]for k in ("explain","brief")]
parent=rec["fact"]["place"]["id"]
assert "Moved" in rec["fact"]["access"]
at=[(p,check.local_state(r,parent)[p])for p in check.entries(r,rec["witness"])]
assert all(bit&1 for _,bit in at)
print('merged state',at)
def prove(record=rec,body=r,shown=words,n=node):
    return check.payload_on_arrival(body,n,record,shown,parent,at)
assert prove()
# For all negative controls, the joined whole-use test above still
# refuses a definite move. Only the independent field proof is altered.
controls={}
for i in range(2):
    v=words.copy()
    v[i]=v[i].replace('The String in o','o')
    controls['whole-'+str(i)]=prove(shown=v)
    v=words.copy()
    v[i]=v[i].replace('in o','in s')
    controls['binding-'+str(i)]=prove(shown=v)
p2=copy.deepcopy(rec)
p2['real_partial']['id']['projection'][1]["field"]=1
controls['projection']=prove(p2)
controls['wrong edge']=prove(dict(rec,witness=rec['witness'].replace('bb8[1]','bb8[0]')))
controls['trunk']=prove(n=ET.Element("line",{'data-rv-kind':'line'}))
controls['no move']=prove(body=dict(r, events=[e for e in r['events']if e['at']!=[7,1]]))
controls['write back']=prove(body=dict(r, events=r['events']+[
    dict(k="Assignment",at=[8,0],place=parent)]))
for name,accepted in controls.items():
    print(name,'FAIL' if accepted else 'killed')
assert not any(controls.values())
