"""Exercise L129 on both independent ways of identifying a reused e.

The old test changes the bracket used by the fallback when the
declaration is not linked. The new token at the e of Some(e) is a
separate proof, even when that bracket is absent. Test both. No
changes to the worker suite or the production ledger.
"""
from pathlib import Path
import runpy,sys
root=Path(__file__).resolve().parent
sys.path.insert(0,str(root/'links'))
import svg_replays as svg
from svg_replays import rb,base

case="same_name_bindings_1400"
claims=[[(30,31),[(602,[0,1],[0,2]),(603,[0,2],[0,2])],
         "mutable reference moved from Some into its binding"]]
defs={(428,429),(506,507)}
uses={(445,446),(523,524)}

def check():
    b=svg.read(base/sys.argv[1],case,3)
    assert b.events[30]['at']==b.events[31]['at']==[9,1]
    assert b.events[30]['place']==dict(local=11,projection=[])
    assert b.events[31]['place']==dict(local=5,projection=[dict(downcast=1),dict(field=0)])
    assert all([b.conclusions[k] for k in b.reasons[i]]==claims for i in (30,31))
    d=b.d
    assert [(v.body,v.local,v.start,v.stop) for v in d.declared['3']]==[(3,11,428,429),(3,20,506,507)]
    assert d.tokens['3']==defs|uses
    assert d.source[423:430]==d.source[501:508]==b'Some(e)'
    assert d.marks[532].role=='bracket'
    assert d.marks[603].role=='dot' and d.marks[603].binding==d.declared['3'][0]
    assert d.marks[545].role=='arrow' and d.marks[545].line==9
    return d.source

if __name__=='__main__':
    source=check()
    # Re-dispatch the direct dot and arrow with each of the two
    # structural changes. Mutating either mandatory location must
    # withdraw the credit even with the other one intact.
    view=rb.args.view
    file=str(root/"links/option-references-svg.py")
    direct=[]
    original=svg.run
    try:
        svg.run=direct.extend
        runpy.run_path(file,run_name="__main__")
    finally:
        svg.run=original
    # Exercise all unrelated cases with the true production tokens as
    # well. Only the bracket case has a second independent route.
    bracket=(case,3,31,(1,[532]),["role","source"],532)
    assert direct.count(bracket)==1
    direct.remove(bracket)
    svg.run(direct+[(case,3,31,1,["role","source","hidden","column"]),
                    (case,3,31,(1,[545]),["role","source","destination"],545),
                    (case,3,31,1,["hidden"],545)])
    rb.args.view=view
    rows=rb.rows
    def no_declaration(code,text):
        physical,tokens,offsets=rows(code,text)
        if text==source:
            assert tokens["3"]==defs|uses
            tokens["3"]-=defs
        return physical,tokens,offsets
    try:
        rb.rows=no_declaration
        # Run the complete unchanged worker suite including both
        # edits at bracket 532, keeping the independent HIR uses.
        runpy.run_path(str(root/"links/option-references-svg.py"),run_name="__main__")
    finally:
        rb.rows=rows
