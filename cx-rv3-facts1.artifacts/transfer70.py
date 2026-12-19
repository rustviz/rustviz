"""Conserve both original proofs when a loan and its release are
on different triggers. Check chronological interpretation separately
against standalone rustc MIR and actual pointer targets.
"""
import hashlib,os,re
from pathlib import Path

def helper(env):
    root=Path(os.getenv(env, "."))
    return hashlib.sha256((root/"rustviz-lib/src/helpers.js").read_bytes()).hexdigest()

def check_helper(v,left):
    if not hasattr(check_helper,"pair"):
        check_helper.pair=helper("LEFT_DIR"),helper("RIGHT_DIR")
    assert v["helperHash"]==check_helper.pair[0 if left else 1]

def plan(text):
    positions=[]
    extra=[]
    for k in text.split():
        m=re.fullmatch(r"(a?)(\d+)",k)
        if m:
            assert not extra
            positions.append((int(m[2]),bool(m[1])))
        else:
            assert re.fullmatch(r"(?:-\d+|@\d+|\+\d+:\d+)",k),k
            extra.append(k)
    assert positions
    return positions,extra

def placement(a,z,order,i,j,name,note):
    f,g=a[i],z[j]
    left,right=f.get('before_dot'),g.get('before_dot')
    assert left and right,(name,i,j,left,right)
    one,old=plan(left)
    two,new=plan(right)
    assert old==new and len(one)==len(two),(name,left,right)
    prev=[(order.get(p,p),post) for p,post in one]
    if prev==two:
        if left!=right:note("same insertion proof renumbered",mark=f["mark"],old=left,new=right)
        return
    assert g['role']=='call' and g['fact']['kind']=='Borrow'
    actions=[r for r in z if r['node']==g['node'] and r['panel']=='timeline']
    assert len(two)==len(actions) and actions[0]["id"]==j,(name,left,right)
    nodes={z[n]["node"] for n,_ in prev+two}
    assert len(nodes)==1 and g['node'] not in nodes
    dot=[r for r in z if r['node']in nodes and r['panel']=='timeline']
    assert dot and all(r['role']=='dot' and r['column_hash']==g['column_hash'] for r in dot)
    n,= [r['id'] for r in dot if r["body"]==g["body"] and r['fact']['kind']=='End'
         and r["fact"]["loan"]==g["fact"]["loan"]]
    assert not two[0][1] and two[0][0]<=n
    for slot,post in two:
        assert any(r['id']==slot for r in dot)
        if post:
            assert len(two)==2 and slot==dot[-1]['id'] and slot>=n
            assert two[1]==(slot,True)
            q=actions[1]
            assert q['fact']['kind']=='Relay' and q['witness']==z[n]['witness']
            assert q['fact']['mode']['Method']['how']=='Move'
            assert q['fact']['mode']['Method']['source']['id']==g['fact']['loan']['source']['id']
            assert q['route'][0]==g['fact']['loan']['issue']
            assert q['route'][-1]!=q['route'][-2] and q['witness'].startswith("Edge("+q['route'][-2]+", ")
    note("change insertion",body=g["body"],mark=g["mark"],anchor=dot[0]["mark"],issue=j,release=n,
         old=left,new=right,old_positions=prev,new_positions=two,
         sequence=[(r["id"],r["fact"]["kind"],r["witness"])for r in dot])
