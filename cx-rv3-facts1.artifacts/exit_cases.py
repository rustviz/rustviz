"""Challenge the lexical placement and condition checks on their own."""
from observe_case import *
from rv3_short_circuit import inspect as short, candidates
from rv3_lexical_ends import inspect as lexical, later

def inspect(d):
    d.receipts=(short(d) or [])+(lexical(d) or [])

def totals(d):
    return tuple(d.stats[k] for k in ("short-circuit test","checked later failure",
                                      "lexical block result","lexical tail result"))

def cases(tags):
    main,chain,gen,extra,stress=tags
    rb.args.examples=Path(__file__).parent/"question-extra"
    # Match unmodified readings by words and printed mark, never by the producer log.
    for tag,src,target,words,wrong in [
        (main,"guard_with_at_binding_copy_range","req.1@L4:dot:static_reacquire",
         "When allow_redirect is true and (code != 304) is false, ",
         ["When allow_redirect is false and (code != 304) is false, ","When (code != 304) is false, "]),
        (gen,"seed97001_000058","r@L39:dot:hold_end","When (x.len() > 1) evaluates to false, ",
         ["When (x.len() > 1) evaluates to true, ","When (x.len() > 2) evaluates to false, "]),
        (gen,"seed97001_001888","o2@L34:dot:static_reacquire","When (x3.len() > 1) evaluates to false, ",
         ["When (x3.len() > 1) evaluates to true, "]),
        (gen,"seed97001_002726","m@L40:dot:ref_go_out_of_scope","When o.is_some() on L36 returns false, ",
         ["When o.is_some() on L37 returns false, ","When o.is_some() on L34 returns false, ",
          "When o.is_some() on L36 returns true, "]),
        (main,"enum_guard_before_range_arm","score>tag@L9:arrow:","When bonus is true and p >= 50, ",
         ["When bonus is false and p >= 50, ","When p >= 50, ","When bonus is true and p <= 50, "]),
        (main,"enum_guard_before_range_arm","score@L9:dot:","When bonus is true and (p >= 50) is false, ",
         ["When bonus is false and (p >= 50) is false, ","When (p >= 50) is false, "]),
        (main,"stored_borrow_end_in_arms_997","n@b12_p2@L83:dot:","When c is true and va.len() > 3, ",
         ["When c is false and va.len() > 3, ","When c is true and vb.len() > 3, "]),
        (main,"stored_borrow_end_in_arms_997","n@b12_p2@L86:dot:","When c is true and (va.len() > 3) is false, ",
         ["When c is true and va.len() > 3, "]),
        (main,"arm_local_ref_caller_end_1502","x@b3_p0@L11:dot:","In the (Some, None) arm, ",
         ["In the (None, Some) arm, "]),
        (main,"cr_p06_async","n@L8:dot:","While polling run’s future, when .await completes, ",
         ["While polling take’s future, when .await completes, "]),
        (main,"chain_assigns_ref_603","_n@L8:dot:","When matching Some and r.len() > 3, ",
         ["When matching Some and r.len() > 4, "]),
        (main,"p4_conditional_joins","_observed@L31:dot:","When c is false, ",["When c is true, "]),
        (main,"unused_arm_binding_move_1503","x@b6_p2@L42:dot:","When o is Some, ",["When p is Some, "]),
        (chain,"if_let_chain_else_write_through","n@b4_p1@L20:dot:",later,
         ["When the second Some matches but a later test fails, ","","When a later test succeeds, "]),
        (gen,"seed97001_002954","x2@L64:dot:","When (v.len() > 1) on L60 evaluates to false, ",
         ["When (v.len() > 1) evaluates to false, ","When (v.len() > 1) on L65 evaluates to false, "]),
        (extra,"fall","y@L6:dot:","When x.is_empty() returns false, ",
         ["When x.is_empty() returns true, ","When v.is_empty() returns false, ","When x.is_empty() on L7 returns false, "]),
        (extra,"fall","y@L6:dot:","When (v.len() > 1) on L3 evaluates to false, ",
         ["When (v.len() > 1) on L3 evaluates to true, ","When (v.len() > 1) on L7 evaluates to false, "]),
        (extra,"join","x@L5:dot:","When (x.len() > 1) evaluates to false, ",
         ["When (x.len() > 1) evaluates to true, ","When (x.len() < 1) evaluates to false, "]),
        (extra,"join","o@L3:dot:","When (x.len() > 1) evaluates to true, ",
         ["When (x.len() > 1) evaluates to false, "]),
        (stress,"seed97001_001858","o@L51:dot:","When (x4.len() > 1) evaluates to false, ",
         ["When (x4.len() > 1) evaluates to true, "]),
    ]:
        root=base/tag
        f,=root.rglob(src+".rs.z")
        d=rb.Drawing(root,f)
        inspect(d)
        assert not d.issues,(d.name,d.issues[:1])
        chosen=[i for i,m in enumerate(d.marks) if m.id.startswith(target)
                and m.hit and all(words in text for text in m.words)]
        assert len(chosen)==1,(target,words,[(m.id,m.words) for m in d.marks if m.id.startswith(target)])
        assert {s for key,s,p,*_ in d.receipts if key==d.marks[chosen[0]].id and p==words}=={0,1},target
        yield f,d,chosen[0],words,wrong
