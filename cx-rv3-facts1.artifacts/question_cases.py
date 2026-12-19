"""Examples selected by the written question and actual MIR test block.
The proof checker itself receives none of these keys."""
from observe_case import *
from rv3_question_paths import inspect, branches


def cases(tags):
    common,more,extra=tags
    rb.args.examples=Path(__file__).parent/"question-extra"
    for tag,key,owner,switch,mark,label in [
        (common,"1660_try_after_returning",3,17,"o@L12:dot:","When o? succeeds, "),
        (common,"1660_try_after_diverging",4,19,"value@L27:dot:","When value? fails, "),
        (common,"1724_try_in_if_cond",3,17,"p@L3:dot:","When p? succeeds, "),
        (common,"1724_try_if_condition",4,54,"b@L19:dot:","When b? on L19 fails, "),
        (common,"1724_try_if_condition",4,63,"a@L19:dot:","After five ? operations succeed, "),
        (common,"1736_try_call_arguments",5,21,"text@L19:dot:","After three ? operations succeed, "),
        (common,"1699_try_projected",9,24,"nested_copy@L46:dot:","When three ? operations succeed and the next fails, "),
        (common,"try_op_in_destr_assign",8,8,"a@L8:dot:","After two ? operations succeed, "),
        (common,"try_op_in_destr_assign",8,8,"b@L8:dot:","After two ? operations succeed, "),
        (common,"fx5_try_in_heads",3,31,"last>n@L9:fn:","When v.last()? fails, "),
        (common,"try_block_drops_1656",5,15,"middle@L28:dot:","When second? succeeds, "),
        (more,"progen_1906_2711_42_oracle",11,20,"len_opt>n2@L28:fn:","When len_opt(&x3)? fails, "),
        (more,"progen_1906_2711_remaining_02",10,11,"len_opt>n@L19:fn:","When len_opt(longest(&s, &s2))? fails, "),
        (extra,"join.rs",3,6,"x@L5:dot:","When o? succeeds, "),
        (extra,"join.rs",3,6,"x@L5:dot:","When o? returns early on L3, "),
        (extra,"line.rs",4,11,"p@L3:dot:","When p? on L3 succeeds, "),
        (extra,"line.rs",4,17,"p@L4:dot:","When p? on L4 fails, "),
        (extra,"parsed.rs",3,12,"ok>n@L5:fn:","When s.parse::<usize>().ok()? fails, "),
        (extra,"quoted.rs",4,6,"maybe>name@L4:fn:",'When maybe(String::from("hi"))? fails, '),
        (extra,"retires.rs",3,4,"tp@L9:dot:","When o? returns early on L4, "),
    ]:
        root=base/tag
        f,=root.rglob(key+"*.z")
        d=rb.Drawing(root,f)
        inspect(d)
        assert not d.issues,(key,d.issues[:2])
        i,= [i for i,m in enumerate(d.marks)
             if m.hit and m.id.startswith(mark) and all(label in w for w in m.words)]
        b=Body(d,d.bodies[owner],list(pointer_targets(d)))
        t,= [x for x in branches(b) if x.split==switch and x.success==("succeed" in label and "fails" not in label)]
        yield f,d,b,i,t,label
