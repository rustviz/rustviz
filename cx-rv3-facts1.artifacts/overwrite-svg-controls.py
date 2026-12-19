"""Mutate the actual two tooltip attributes one at a time. Do not
consult the producer's claims or pass its proof log to the reader."""
import re
from svg_edits import add,change,run

def one(stem,mark,issue,edits):
    for style,(x,y) in enumerate(edits):
        def edit(tag):
            attr=("data-tooltip-text","data-tooltip-brief")[style]
            def f(m):
                assert x in m[0],(x,m[0])
                return m[0].replace(x,y,1)
            return re.sub(r'\b'+attr+r'="[^"]*"',f,tag)
        add(stem,mark,issue,edit,style)

f="edition2024/assignment_review_p4"
m="a@L14:dot:move+acquire"
for x,y in (("After the first","After the second"),("Before the second","Before the first"),
            ("After the second","Before the second"),("After the first reassignment, ",""),
            ("old value in a","old value in b"),("After the first reassignment, a","After the first reassignment, b")):
    change(f,m,"reassignment order",x,y)
one(f,m,"conflicting destructor",[
    ("After the second reassignment, a holds a Token.","After the second reassignment, a holds a Token. This write runs no destructor for a."),
    ("After the second reassignment, a holds a Token.","After the second reassignment, a holds a Token. No destructor for a.")])
one(f,m,"reassignment order",[("This write runs no destructor for a.",""),("No destructor for a.","")])
change("known_bugs/1645_move_then_two_reassigns","s@L7:dot:move+acquire","conflicting destructor",
       "Before the second reassignment, ","Before the first reassignment, ")
change("rv3_issues/1723_five_calls_one_line","s@L3:dot:acquire","reassignment order",
       "Before the fourth","Before the third")
change("edition2024/assignment_replacements_p4","pair.right@L66:dot:acquire+owner_drop_at_reassign",
       "reassignment order","old value in pair.right","old value in pair.left")
for f,m,p,writes in (
    ("known_bugs/1677_drop_holder_rhs","p.h@L87:dot:owner_drop_at_reassign+acquire","p.h",
        ("p.h now holds the new H.","p.h holds the new H.")),
    ("edition2024/assignment_review_p4","place.member@L93:dot:acquire+owner_drop_at_reassign","place.member",
        ("This assignment writes a new value to place.member.","place.member is written here.")),
    ("field_write_through_local_ref","r.inner.v@L23:dot:owner_drop_at_reassign+acquire","r.inner.v",
        ("This assignment writes a new value to r.inner.v.","r.inner.v is written here."))):
    old=("Rust drops the old value in "+p+" before replacing it.","Old value in "+p+" dropped.")
    plain=("Rust drops "+p+" here.",p+" dropped.")
    one(f,m,"write then drop",[(x+" "+y,y+" "+z)for x,y,z in zip(old,writes,plain)])
    one(f,m,"replacement out of order",[(x+" "+y,y+" "+x)for x,y in zip(old,writes)])
one("rv3_issues/1735_deref_deref_write","b@L7:dot:acquire+owner_drop_at_reassign","write then drop",[
    ("Rust drops the old value in **b before replacing it. This assignment writes a new value to **b.",
     "this assignment writes a new value to **b. Rust drops **b here."),
    ("old value in **b dropped. **b is written here.","**b is written here. **b dropped.")])
run()
