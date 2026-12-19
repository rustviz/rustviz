"""Independently require the layout at a named Box, including the fallback drop rule."""
from collections import Counter
from observe_case import *
from rv3_box_layout import inspect,payload_size
from rv3_destruction import drops
from rv3_link_o_boxonly import run


def check(d,owner,i):
    results=[]
    for proof in (drops,run):
        b=Body(d,d.bodies[owner],list(pointer_targets(d)))
        proof(b)
        results.append(len(b.reasons[i]))
    return results


for file,owner,event,size in [("rv3_owner_lines_1852",16,16,0),("box_contents_move_string",3,50,24)]:
    folder=base/sys.argv[1]
    d=rb.Drawing(folder,folder/(file+".rs.z"))
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    place=b.events[event]["place"]
    b.prove()
    hit,=b.reasons[event]
    claim=b.conclusions[hit]
    assert claim[0]==(event,)
    pos=claim[1][0][0]
    mark=d.marks[pos]
    key=mark.binding
    assert mark.hit
    print(file,event,size,claim)
    assert check(d,owner,event)==[1,1]
    assert payload_size(b,place)==size
    inspect(d)
    assert not d.issues
    counts["positive"]+=1

    def reject(edits,label):
        originals=[]
        try:
            for src,k,val in edits:
                assert val!=src[k],label
                originals.append((src,k,src[k]))
                src[k]=val
            assert check(d,owner,event)==[0,0],(file,event,label)
            d.issues.clear()
            inspect(d)
            assert any(x["mark"]==mark.id and x["issue"]=="Box layout"for x in d.issues),label
            full=Body(d,d.bodies[owner],list(pointer_targets(d)))
            full.prove()
            assert not full.reasons[event],(file,event,label,full.reasons[event])
            counts[label]+=1
        finally:
            for src,k,val in reversed(originals):src[k]=val

    records=d.hir["box_size"]
    row=only(k for k,x in enumerate(records) if x[0:2]==(key.start,key.stop)and x[4]==owner)
    assert row is not None
    witness=records[row]
    for k,replacement in ((0,key.start+1),(1,key.stop+2),(4,999),(5,0 if size else 24),(6,"other")):
        nd=list(witness)
        nd[k]=replacement
        reject([(records,row,tuple(nd))],"box_size "+str(k))
    if size:
        reject([(records,row,(*witness[:5],"unknown",witness[-1]))],"unsolved layout")
    reject([(d.hir,"box_size",[])],"layout missing")
    reject([(d.hir,"box_size",records+[witness])],"ambiguous layout")
    reject([(d.hir,"definition",[])],"definition missing")
    reject([(b.v[key.local],"ty","not_a_box")],"receiver type")
    if size:
        before=["Rust frees the Box allocation for b without dropping its contents.","Only the Box allocation for b is freed."]
        after=["The contents of b aren’t dropped.","No drop of b’s contents."]
    else:
        before=["The contents of b aren’t dropped.","No drop of b’s contents."]
        after=["Rust frees the Box allocation for b without dropping its contents.","Only the Box allocation for b is freed."]
    for styles in [(0,),(1,),(0,1)]:
        text=list(mark.words)
        for s in styles:
            assert before[s] in text[s]
            text[s]=text[s].replace(before[s],after[s])
        reject([(d.marks,pos,replace(mark,words=text))],"opposite "+str(styles))
        text=list(mark.words)
        for s in styles:
            text[s]=text[s].replace(before[s],before[s].replace(" b "," another ").replace(" b’"," other’"))
        reject([(d.marks,pos,replace(mark,words=text))],"subject "+str(styles))
summary()
