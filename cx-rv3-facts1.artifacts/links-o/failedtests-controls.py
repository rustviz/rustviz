"""A readable negative test belongs to precisely one implicit alternative."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_inventory import loc
from rv3_link_o_failedtests import check, run


def probe(name, owner, n, i, change, group):
    x = Trial(run, name, owner, n, expect="loan ends when an if condition fails without a written else")
    b = x.b
    e, q = b.events[n], b.events[i]
    assert e["loan"] == q["loan"]
    case, (read, test, *_) = check(b, n)
    bb = b.blocks[e["at"][0]]
    t = x.claim[1][0][0]
    m = b.by_target[t].m
    x.detach(0)
    x.wording(*change, 0)
    for old, new in (("borrow of", "loan to"), (" ends", " starts"), ("mutable", "exclusive")):
        x.wording(old, new, 0)
    for prop, val in (("lane", ""), ("lane", m.lane[:-1]+"0"), ("end", m.end+1),
                      ("endpoints", m.endpoints[::-1]), ("role", "title")):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    for style in (0, 1):
        for text in ("On this path, " + m.words[style].split(", ", 1)[1], m.words[style] * 2, ""):
            words = list(m.words)
            words[style] = text
            x.reject([(x.d.marks, t, replace(m, words=words))], "heading " + str(style))
    x.reject([(x.d.stroke_lanes, m.id, "other")], "different branch")
    for key in ("leg", "if", "definition", group):
        x.reject([(x.d.hir, key, [])], "missing " + key)
    wrong = dict(local=0, projection=[])
    x.change(n, "place", wrong)
    x.change(n, "successor", next(dest for dest in bb["targets"] if dest != e["successor"]))
    x.change(n, "imaginary", True)
    x.change(i, "region", 999999)
    x.change(i, "store", wrong)
    x.change(issue_store(b, i), "op", "Use")
    x.reject([(b.raw["loans"][e["loan"]], "place", wrong)], "BorrowSet source")
    x.reject([(b.raw, "region_exits", [c for c in b.raw["region_exits"]
                                      if c != [e["successor"], e["loan"]]])], "missing region exit")
    if q["k"] == "Reservation":
        x.reject([(b.raw["loans"][e["loan"]], "activate", e["at"])], "displaced activation")
    x.change(read, "op", "Use")
    x.change(read, "copy_type", False)
    x.change(test, "type", "Other")
    x.reject([(bb, "checked_targets", [])], "unchecked edge")
    x.reject([(bb, "tested", wrong)], "other test")
    x.reject([(b.blocks[e["successor"][0]], "real", False)], "imaginary successor")
    site = b.sites[loc(e["successor"])]
    x.reject([(site, "span", [0, 1]), (site, "callsite", [0, 1])], "wrong successor span")
    x.reject([(b.site(n), "callsite", [0, 1])], "other condition")
    if case in ("slice", "length"):
        x.change(test, "operator", "Lt")
    if case == "length":
        x.change(test, "usize", 99999)
    if case == "constant":
        x.change(test, "bool", True)
    if case == "None":
        x.change(test, "input", wrong)
        x.change(test, "variants", [])


both = "edition2024/progen_1906_2711_38_event_on_dead_column"
empty = ("slice is empty", "slice is nonempty")
none = ("matches None", "matches Some")
probe(both, 5, 27, 4, empty, "test")
probe(both, 5, 28, 12, empty, "test")
probe(both, 5, 43, 4, ("flag is false", "flag is true"), "use")
probe("borrow_struct_moved_holder", 22, 24, 2, ("w.len() > 1", "w.len() > 2"), "operation")
probe("else_if_holder_copy_1421", 8, 32, 1, ("u.len()", "other.len()"), "operation")
probe("write_after_reborrow_1516", 8, 20, 4, ("r.len() > k", "r.len() > t"), "operation")
probe("fubatch2_if_false_skipped_path", 3, 5, 1, ("false", "true"), "literal")
probe("rv3_v2_iterator_contents", 4, 244, 213, none, "test")
probe("shapes/v13b_f15_get_mut_maybe_move", 4, 40, 24, none, "test")
summary()
