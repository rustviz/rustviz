"""Replay the removed hovers on both styles and test the message-bearing hovers."""
from observe_case import *
from rv3_panic_paths import inspect
import csv
old,new=sys.argv[1:3]
files=set()
oldmarks=set()
for row in csv.DictReader(open(base/'iteration-delta.tsv'),delimiter='\t'):
    if row["change"] in ("silenced","removed generated mark"):
        assert int(row["old_hit"]) and not (row["explain"] or row["brief"])
        counts["retired"]+=1
    elif row["change"]=="words" and "this assert! fails" in row["old_explain"]:
        assert int(row['old_hit']) and int(row['hit']) and row['brief'] and row['explain']
        assert "this assert! fails" not in row["explain"]+row["brief"]
        counts["mixed"]+=1
    else:
        continue
    if row["old_id"]:
        oldmarks.add((row["program"],row["old_id"]))
        files.add(row["program"])
files.update(("macro_format_args_borrow.rs","shapes/cr_p28_assert_leg.rs"))
matched=set()
for tag in (old,new):
    for name in sorted(files):
        d=rb.Drawing(base/tag,base/tag/(name+".z"))
        inspect(d)
        if tag==new:
            assert not d.issues,d.issues[:1]
        for issue in d.issues:
            assert issue["issue"]=="generated assertion failure narrated" and issue["reached"]
            matched.add((name,issue["mark"],issue["style"]))
        counts[tag,"inputs"]+=1
        for m in d.marks:
            if not m.hit:continue
            for i,w in enumerate(m.words):
                if 'this assert! fails' in w and (tag==new or (name,m.id) not in oldmarks):
                    assert 'borrow' in w or 'immutable reference' in w,(tag,m.id,w)
                    counts[tag,"kept",i]+=1
                    print(tag,name,m.id,i,w,sep="\t")
expected={(n,m,i) for n,m in oldmarks for i in [0,1]}
print('old issues',len(matched),'expected',len(expected),counts,file=sys.stderr)
assert expected==matched,(sorted(expected-matched)[:7],sorted(matched-expected)[:7])
