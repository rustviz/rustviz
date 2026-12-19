"""Reject the qualified path label without the call, result or chosen edge.
Exercise the exact current and opposite spellings, in both directions.
"""
from observe_case import *
from rv3_paths import direct_outcome, spelling, fits, qualified_condition
from rv3_calls import call
from rv3_passes import predicate


def test(ex,owner,block,tag):
    root=base/tag
    d=rb.Drawing(root,root/(ex+".rs.z"))
    b=Body(d,d.bodies[owner],list(pointer_targets(d)))
    switch=b.blocks[block]
    slot=switch["tested"]["local"]
    n=only(b.defs[slot])
    result=b.events[n]
    c=call(b,n)
    text=spelling(b,block)
    assert text and text.startswith("std::hint::black_box(")
    for leg in switch["targets"]:
        case=direct_outcome(b,block,leg[0])
        assert case[0]=="bool" and predicate(b,case,text)
        good=f"{text} is {str(case[1]).lower()}"
        bad=f"{text} is {str(not case[1]).lower()}"
        assert fits(b,good,case)
        counts["positive"]+=1

        def deny(ok,what):
            assert not ok,(ex,case,what)
            counts[what]+=1
        deny(fits(b,bad,case),"opposite condition")
        deny(fits(b,good.replace("std::hint::",""),case),"unqualified")
        deny(fits(b,good.replace("hint","wrong"),case),"wrong path")
        deny(fits(b,good.replace("true)","false)") if "true)" in text else good.replace("false)","true)"),case),"opposite argument")
        wrong=tuple([case[0],not case[1],*case[2:]])
        deny(fits(b,bad,wrong),"forged arm")
        deny(qualified_condition(b,case,text.replace("hint","wrong")),"wrong qualified call")
        for container,key,new,reason in (
                (b.applications,c.written[:2],[],"missing call"),
                (b.applications,c.written[:2],[c.written,c.written],"ambiguous call"),
                (b.v[slot],"ty","u8","not bool"),
                (result,"k","Assignment","not a call result"),
                (result,"successor",[9999,0],"normal edge"),
                (c.block,"call_source","OverloadedOperator","desugaring"),
                (b.pred,(block,0),{*b.pred[block,0],(9999,0)},"second incoming edge"),
                (b.defs,slot,[n,n],"duplicate definition"),
                (b.site(n),"macros",["fake!"],"expanded result"),
                (b.site(n),"span",[0,1],"wrong call span")):
            saved=container[key]
            assert saved!=new
            try:
                container[key]=new
                deny(fits(b,good,case),reason)
            finally:
                container[key]=saved
        assert fits(b,good,case)
    assert len(switch['targets'])==2


if __name__=="__main__":
    test("rv3_reference_lender_titles",6,4,sys.argv[1])
    test("identity_closure",3,1,sys.argv[1])
    test("p4_iterator_storage",17,23,sys.argv[1])
    summary()
