"""Challenge the inherited path on the ten observed storage ends.
No CP56 panels, occurrence numbers from any plugin census, or pins
are needed. These indices are in the raw compiler export."""
from observe_case import *
from rv3_paths import scope_context,scope_headings
from rv3_departures import routes
import json

items=[
    ("edition2024/progen_1906_2711_42_oracle_borrowed",11,138),
    ("edition2024/progen_1906_2711_44_oracle_usable",9,117),
    ("fub3_reserved_end",4,76),("known_bugs/1715_nested_downgrade",7,135),
    ("one_line_arms_review_1871",6,110),("rv3_1935_53",8,185),("rv3_1935_53",8,187),
    ("rv3_issues/1760_try_in_push_str_arg",3,84),("try_reassign_1151",11,92),("try_reassign_1151",12,100)]
v=base/sys.argv[1]
problems=[]
for f,owner,n in items:
    d=rb.Drawing(v,v/(f+".rs.z"))
    def reader():
        b=Body(d,d.bodies[owner],list(pointer_targets(d)))
        b.prove()
        return b
    b=reader()
    e=b.events[n]
    assert e["k"]=="ScopeEnd"
    dep,=routes(d,b.raw).origins(e["at"])
    assert dep.residual
    marker,=b.reasons[n]
    ids,refs,why=b.conclusions[marker]
    assert ids==(n,) and why=="lexical end on each arrival"
    (pos,_,_),=refs
    m=d.marks[pos]
    title=scope_context(m)
    assert title and "?" in title and m.line==dep.line
    assert len(set(tuple(x) for x in scope_headings(m)))==1
    print(json.dumps([f,owner,n,e["at"],dep.write,m.id,m.words],ensure_ascii=False))
    counts["original"]+=1
    for damage in ("removed","inverted","two","elsewhere","generic","after"):
        for modes in [(0,),(1,),(0,1)]:
            def change(words):
                start,rest=words.split(title)
                if damage=="after":
                    return start+rest+" "+title+"this is different."
                shift={"removed":"","inverted":title.replace("fails","succeeds").replace(
                    "takes the early exit","succeeds"),"two":title+"Test. "+title,
                    "elsewhere":"When ? returns early on L1, ","generic":"On this path, "}
                return start+shift[damage]+rest
            alt=[change(w) if i in modes else w for i,w in enumerate(m.words)]
            assert alt!=m.words
            try:
                d.marks[pos]=replace(m,words=alt)
                q=reader()
                if q.reasons[n]:
                    problems.append([f,owner,n,damage,modes,q.reasons[n]])
                counts[damage]+=1
            finally:
                d.marks[pos]=m

print(dict(counts),len(problems))
for p in problems:print("FAILED",p)
assert not problems
