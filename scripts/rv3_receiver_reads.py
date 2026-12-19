"""Check receiver explanations against MIR and the visible call chain.

The reader gets only rustc's inputs, the HIR spans and actual pointer
targets. A method on a temporary needs an unbroken chain of definitions.
"""
import re
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import column, on_site, qualifier, ref_kind
from rv3_link_phases import reservation
from rv3_observe import Body, only, pointer_targets, quote
from rv3_receivers import origin
from rv3_results import nested
from rv3_transfers import noncopy


def compact_iterator(b):
    """A mutable iterator borrow ending on return from next, before
    another method moves its result and hands out a mutable reference."""
    for i in b.kind["Reservation"]:
        loan=b.events[i]
        source=loan["place"]
        if source["projection"] or loan["kind"]!="Mut { kind: TwoPhaseBorrow }":
            continue
        phase=reservation(b,i)
        if not phase or not phase.method() or phase.end is None:
            continue
        use=phase.invoke
        maker=b.definition(i)
        if (maker is None or b.events[maker]["k"]!="CallResult" or not use.argument(0)
                or use.function!="next" or use.block.get("lang")!="IteratorNext"
                or b.events[maker]["place"]!=source or b.site(maker)["macros"]
                or b.site(i)["span"]!=b.site(maker)["span"]
                or list(use.argument(0)[:2])!=b.site(i)["span"]):
            continue
        def typename(s):
            return s.partition("<")[0].split("::")[-1]
        ty=typename(b.v[source["local"]]["ty"])
        if not ty.isidentifier() or ty!=typename(b.events[maker]["type"]):
            continue
        moved=sole(b,use.result,{"Move"})
        if moved is None or not noncopy(b.events[moved]) or b.definition(moved)!=use.result:
            continue
        outer=call(b,moved)
        if (not outer or not outer.written or outer.written[-1]!="method"
                or not outer.block.get("method") or outer.block.get("call_source")!="Normal"
                or outer.target()!=outer.function or not outer.argument(0)
                or outer.args.get(1)!=moved or outer.site["macros"]
                or list(outer.argument(0)[:2])!=use.site["span"]
                or outer.block["arguments"][0]["span"]!=use.site["span"]
                or not any(q[:5]==(1,use.result,moved,"next",False) for q in nested(b,outer))):
            continue
        dest=b.events[outer.result]["place"]
        l=dest["local"]
        if (dest["projection"] or ref_kind(b.v[l])!="mutable" or b.v[l]["copy_type"]
                or not all(re.match(r"&(?:'[^ ]+ )?mut ",ty) for ty in
                           (b.v[l]["ty"],b.events[outer.result]["type"]))):
            continue
        ids=[maker,*phase.cuts(),phase.end,use.result,moved,outer.result]
        for target in b.overlays[1,l]:
            m=target.m
            label=column(b,l,m,1)
            if (not label or not m.hit or m.role!="arrow" or m.line!=m.end
                    or m.symbols[0]!=outer.function or m.symbols[1].split("@")[0]!=label
                    or not origin(b,outer,m) or not all(on_site(b,j,m) for j in ids)):
                continue
            pair=[quote(f"next borrows {ty} mutably until returning."),
                  quote(f"Move next’s result into {outer.function} for {label}’s mutable reference.")]
            proof=target.match(pair,pair,context=qualifier(b,outer.result,distinguish=True))
            if proof:
                yield target.target,b.body,ids


def inspect(d):
    pending={i for i,m in enumerate(d.marks)
             if any(" mutably until returning." in s or
                    "Move next’s result into " in s and "’s mutable reference." in s
                    for s in m.words)}
    if not pending:
        return
    targets=list(pointer_targets(d))
    found={}
    for raw in d.bodies.values():
        for i,body,ids in compact_iterator(Body(d,raw,targets)):
            found.setdefault(i,[]).append((body,ids))
    for i in sorted(pending):
        if only(found.get(i,())) is None:
            d.flag(d.marks[i],"iterator result","unconfirmed receiver or transfer")
        else:
            d.stats["recipient after iterator return"]+=1
