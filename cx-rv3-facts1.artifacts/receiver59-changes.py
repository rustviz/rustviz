"""Rebuild the program index from the full browser delta, preserving
both surfaces for each affected SVG target. The receipt readers run
separately on the actual installed render."""
import csv,os,re,sys
from pathlib import Path
from collections import Counter,defaultdict

base=Path(os.environ["RUNDIR"])/"big"
prefix=sys.argv[1]
cases=defaultdict(Counter)
explanations={
 "guard": "keep line, type, restriction and duration, replace the line as subject with Rust",
 "assignment": "name the assignment carrying this exact borrow and preserve the restriction",
 "receiver": "identify the saved mutable receiver separately from the later read, label last uses by old and new reference"
}
total=Counter()
for q in csv.DictReader((base/(prefix+"-delta.tsv")).open(),delimiter="\t"):
    assert q["change"]=="words" and q["old_hit"]==q["hit"],q
    before=q["old_explain"]
    after=q["explain"]
    if before.startswith("When L"):
        line,what,how,deny=re.fullmatch(r"When (L\d+) borrows (.+) ((?:im)?mutably), you can’t (.*) until that borrow ends\.",before).groups()
        kind=how[:-1]+"e"
        assert q["old_brief"]==f"During {line}’s {kind} borrow of {what}, you can’t {deny}."
        actor=re.match(r"When the assignment to (\w+) on ",after)
        if actor:
            r=actor.group(1)
            assert after==f"When the assignment to {r} on {line} borrows {what} {how}, you can’t {deny} until that borrow ends."
            via=f" for {r}"
            reason="assignment"
        else:
            assert after==f"When Rust borrows {what} {how} on {line}, you can’t {deny} until that borrow ends."
            via=""
            reason="guard"
        assert q["brief"]==f"During the {kind} borrow of {what}{via} on {line}, you can’t {deny}."
    else:
        reason="receiver"
        assert "can read *" in before and " because push borrows *" in before
        assert "before " in after and " changes." in after and "last direct use of the old reference" in after
        for key in ("explain","brief"):
            assert "The reborrow’s lifetime continues." in q[key] and "The reborrow’s lifetime continues." in q["old_"+key]
    g=cases[q["suite"],q["program"]]
    g["marks"]+=1
    g["reached"]+=int(q["hit"])
    g[reason]+=1
    total[reason,"marks"]+=1
    total[reason,"reached"]+=int(q["hit"])

writer=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
writer.writerow("suite program changed_marks changed_reached reason".split())
for (suite,program),g in sorted(cases.items()):
    writer.writerow([suite,program,g["marks"],g["reached"]," / ".join(txt for k,txt in explanations.items() if g[k])])
    total[suite,"programs"]+=1
print(len(cases),total,file=sys.stderr)
