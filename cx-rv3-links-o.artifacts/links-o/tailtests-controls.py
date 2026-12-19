"""The condition names the block's result, not an earlier comparison."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import issue_store, loan_key
from rv3_link_o_tailtests import run, selection, span

SCOPE = "scope on one result of the block comparison"
START = "formatting borrow after the block comparison"
END = "loan ends on call return after the block comparison"
LAST = "final direct formatting read after the block comparison"


def check(program, body, n, reason):
    x = Trial(run, "edition2024/" + program, body, n, expect=reason)
    b = x.b
    a, z, arm, path, steps = only(selection(b, n))
    first, disc, second, op = steps
    x.reject([(x.d.hir, "test", [])], "no test")
    x.reject([(x.d.hir, "tail", [])], "no tail")
    x.reject([(x.d.hir, "block", [])], "no block")
    x.reject([(x.d.hir, "operation", [r for r in x.d.hir["operation"]
                                     if r[:2] != tuple(b.site(op)["span"])])], "other operation")
    x.reject([(x.d.legs, key, (*arm[:9], arm[9] + 1, *arm[10:])) for key, h in x.d.legs.items()
              if h == arm], "outside if condition")
    x.change(first, "ordinal", 3)
    x.change(second, "ordinal", 3)
    x.change(disc, "input", None)
    x.change(op, "operator", "Add")
    x.reject([(b.site(op), "span", list(span(b, z)))], "block is not the tail")
    x.reject([(b.blocks[a[2]], "switch", [])], "unproved first outcome")
    x.reject([(b.blocks[z[2]], "switch", [])], "unproved comparison outcome")
    x.reject([(b.blocks[z[2]], "targets", [v for v in b.blocks[z[2]]["targets"] if v[0] != z[3]])],
             "no such leg")
    for j, (t, *_) in enumerate(x.claim[1]):
        m = x.d.marks[t]
        x.detach(j)
        x.reject([(x.d.marks, t, replace(m, role="call"))], "role")
        x.reject([(x.d.marks, t, replace(m, end=m.end + 1))], "other extent")
        x.wording("matching Some", "matching None", j)
        x.wording(" > ", " < ", j)
    if reason == SCOPE:
        x.reject([(b.site(n), "ends_slot", 0)], "other storage")
        other = only(j for j in b.kind["ScopeEnd"] if j != n and b.events[j]["place"] == b.events[n]["place"])
        x.reject([(b.site(other), "ends_slot", 0)], "missing partner")
        x.wording("scope", "loop")
        return x
    if reason == LAST:
        x.change(n, "also_defines", True)
        x.wording("last direct use", "next direct use", 0)
        i = only(b.peers(b.events[n]["at"], "Borrow", b.events[n]["place"]))
    elif reason == START:
        i = n
    else:
        i = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(b.events[n]))
        x.wording("ends", "continues", 0)
    x.change(i, "kind", "Fake")
    x.change(issue_store(b, i), "op", "Use")
    q = b.events[i]
    x.reject([(x.raw["loans"][q["loan"]], "store", dict(local=0, projection=[]))], "other issuance")
    if reason in (START, LAST):
        x.wording("immutably", "mutably", 1 if reason == LAST else 0)
        x.reject([(b.site(i), "macros", [])], "no expansion")
    end = only(j for j in b.kind["LoanEnd"] if loan_key(b.events[j]) == loan_key(q)
               and (leg := only(selection(b, j))) and leg[3] == path)
    x.change(end, "successor", [0, 0])
    x.reject([(x.raw, "region_exits", [r for r in x.raw["region_exits"] if r !=
                                       [b.events[end]["successor"], q["loan"]]])], "not a region exit")
    return x


A = "chain_assigns_call_ref_1068"
check("chain_block_if_1287", 4, 27, SCOPE)
x = check("chain_block_if_1287", 4, 28, SCOPE)
x.wording("a > 3", "a > 2", 0)
check(A, 4, 107, SCOPE)
check(A, 4, 59, START)
check(A, 4, 61, LAST)
check(A, 4, 97, END)
check(A, 6, 93, END)
check("chain_assigns_mut_ref_603", 3, 34, END)
summary()
