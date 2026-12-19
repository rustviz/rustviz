"""Positive readings for loop and branch challenges, chosen by the
public SVG words only. Setup uses the compiler export and dispatched
panels. No log, record index or census is an input to these checks."""
from observe_case import *
from rv3_passes import inspect as review
import re


def inspect(d):
    d.receipts=review(d)


def totals(d):
    return tuple(d.stats["pass condition - "+name] for name in
                 ("loop assignment","entry comparisons","numbered item","numbered end",
                  "lazy operands","either test","otherwise"))


def source_for(f):
    kind="review51" if re.match(r"a\d\d_",f.name) else "pass-extra"
    if f.name.startswith("seed"):
        rb.args.examples=base/"examples"
    else:
        rb.args.examples=Path(__file__).parent/kind


def cases(tags):
    main,suite,extras,regular,gen=tags
    def terms(tag,src,marks,prefix,*wrong):
        for name in marks.split():
            yield tag,src,name,prefix,wrong
    pair="On each pass where i starts at neither 2 nor 4, "
    both="When matching Some and s.len() == 1 and kept.is_none(), "
    drain="On each pass where s.len() == 1 and saved.is_none() is true, "
    drop="When (s.len() == 1) is false or kept.is_none() returns false, "
    skip="On each pass where (n == 2) is false, "
    leave="When Some matches but keep and s.is_empty() are false, "
    item="When the loop on L9 gets an item, "
    end="When the loop on L9 runs out of items, "
    within="In the _ arm, "
    beyond="When the _ arm runs, "
    for tag,src,target,prefix,wrong in [
        *terms(suite,"a15_while_two_exits","i@L8:dot: t@L9:call: t@L10:dot:",pair,
               pair.replace("2","3"),pair.replace("nor 4","nor 2"),pair.replace("i starts","t starts")),
        *terms(main,"temporary_drop_early_exit","s@b4_p0@L20:dot:",
               "On each pass where n starts at neither 0 nor 1, ",
               "On each pass where n starts at neither 0 nor 2, ",
               "On each pass where i starts at neither 0 nor 1, "),
        *terms(suite,"a26_assign_in_loop","s@L8:dot:","On each pass, ",
               "On each pass where i == 1, ","On each pass where (i == 1) is false, "),
        *terms(suite,"a33_match_in_loop","s@L8:dot: s@L8:call:",within,beyond),
        *terms(suite,"a42_loop_while_let_and","kept@L6:dot: s@L6:dot: s@L7:dot:",both,
               both.replace("Some","None"),both.replace("1","2"),both.replace("is_none","is_some")),
        *terms(suite,"a42_loop_while_let_and","s@L10:dot:",drop,
               drop.replace("returns false","returns true"),drop.replace("is false","is true")),
        *terms(extras,"skip","s@L9:dot:",skip,"On each pass, ",skip.replace("2","1")),
        *terms(extras,"lazy","s@L7:dot:",drain,drain.replace("1","0"),drain.replace("is_none","is_some")),
        *terms(extras,"lazy","s@L10:dot:",drop.replace("kept","saved"),
               drop.replace("kept","s"),drop.replace("kept","saved").replace("==","!=")),
        *terms(extras,"either","s@L6:dot: s@L7:dot:",leave,
               leave.replace("keep","other"),leave.replace("Some","None"),leave.replace("s.is_empty","s.is_ascii")),
        *terms(extras,"either","s@L10:dot:","When keep is true or s.is_empty() returns true, ",
               "When keep is false or s.is_empty() returns true, ","When keep is true or s.is_empty() returns false, "),
        *terms(extras,"third","last@L9:dot: last@L10:call: last@L11:dot:",item,
               item.replace("L9","L10"),item.replace("L9","L6")),
        *terms(extras,"third","a@L11:dot: a@L12:dot:",end,item,end.replace("L9","L6")),
        *terms(main,"join_after_early_exit","m@L54:call:",beyond,within),
        *terms(main,"loop_var_name_reuse","y@L27:dot: y@L28:dot:",item.replace("L9","L26"),
               item.replace("L9","L30"),item.replace("L9","L27")),
        *terms(main,"return_in_loop_1020","g@b6_p3@L49:dot:",end.replace("L9","L46"),
               end.replace("L9","L44"),item.replace("L9","L46")),
        *terms(main,"v13_s39_big150","item@b16_p4.tags@L95:dot:",end.replace("L9","L92"),
               end.replace("L9","L91"),item.replace("L9","L92")),
        *terms(regular,"p4_loop_continuation","payload@L16:dot:","When matching Some and stop() is true, ",
               "When matching None and stop() is true, ","When matching Some and swap() is true, "),
        *terms(gen,"seed97001_003045","r2@L39:dot:","When r.is_empty() returns false or r3.is_empty() returns false, ",
               "When r3.is_empty() returns false or r.is_empty() returns false, ",
               "When r.is_empty() returns false or r3.is_empty() returns true, "),
    ]:
        root=base/tag
        f,=root.rglob(src+".rs.z")
        source_for(f)
        d=rb.Drawing(root,f)
        inspect(d)
        assert not d.issues, (d.name,d.issues[:1])
        choices=[i for i,m in enumerate(d.marks) if m.id.startswith(target) and m.hit
                 and all(prefix in s for s in m.words)]
        assert len(choices)==1,(d.name,target,prefix)
        mark=choices[0]
        seen={s for key,s,p,*_ in d.receipts if key==d.marks[mark].id and p==prefix}
        assert seen=={0,1},(d.name,target,prefix,seen)
        yield f,d,mark,prefix,wrong

if __name__=="__main__":
    print(sum(1 for _ in cases(sys.argv[1:])))
