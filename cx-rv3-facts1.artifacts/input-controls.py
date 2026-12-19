"""Erase or swap one necessary part of an observed staged transfer."""
import os, sys, hashlib
from collections import Counter
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, "scripts")
import rv3_readback as rb
import rv3_paths as paths
from rv3_observe import Body, pointer_targets, only

rd = Path(os.environ["RUNDIR"])
root = rd/"big"
rb.args = SimpleNamespace(view=root, work=root/'inspect', tests=Path('rustviz-plugin/tests'),
    combos=rd/'dirs/task/ref/combos/programs', generated=root/'generated', examples=root/'examples')
rb.driver = hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer = rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
counts = Counter()


class DrawingCheck:
    def __init__(self, name, index, where=1):
        directory = root/sys.argv[where if where < len(sys.argv) else 1]
        self.d = rb.Drawing(directory, directory/(name+".rs.z"))
        self.marks = self.d.marks
        self.raw = self.d.bodies[index]
        self.b = self.replay()

    def replay(self, marks=None):
        self.d.marks = self.marks if marks is None else marks
        self.d.departures = {}
        b = Body(self.d, self.raw, list(pointer_targets(self.d)))
        b.prove()
        return b

    def positive(self, index, why):
        k = only(j for j in self.b.reasons[index] if self.b.conclusions[j][2] == why)
        assert k is not None, (self.d.name, index, self.b.reasons[index])
        self.site = index
        self.claim = self.b.conclusions[k]
        print(self.d.name, index, self.claim, flush=True)
        counts["positive"] += 1

    def reject(self, reason, marks=None):
        b = self.replay(marks)
        assert not b.reasons[self.site], (reason, [b.conclusions[j] for j in b.reasons[self.site]])
        counts[reason] += 1

    def change(self, i, key, value):
        item = only(x for x in self.raw["events"] if x == self.b.events[i])
        old = item[key]
        assert old != value
        item[key] = value
        try:
            self.reject(key)
        finally:
            item[key] = old

    def replace(self, old, new, j=0):
        m = self.marks[self.claim[1][j][0]]
        for style in (0,1):
            assert old in m.words[style]
            trial = []
            for x in self.marks:
                if x.line == m.line and old in x.words[style]:
                    words = list(x.words)
                    words[style] = words[style].replace(old, new)
                    x = replace(x, words=words)
                trial.append(x)
            self.reject("words "+str(style), trial)

    def detach(self):
        for j, *_ in self.claim[1]:
            m = self.marks[j]
            for key, value in (("lane","99999.1"), ("line",99999), ("hit", None)):
                trial = [replace(x, **{key:value}) if x.line==m.line else x for x in self.marks]
                self.reject(key, trial)


a = DrawingCheck("rv3_owner_lines_1852",10)
a.positive(2, "aggregate argument with every supplied slot")
a.replace("first","second")
a.replace("Box::new’s argument", "Box::new")
a.change(3,"ordinal",1)
a.change(6,"ordinal",0)
a.change(1,"callee","invented::String::new")
a.detach()

a = DrawingCheck("known_bugs/1632_extend_field_loan",10)
a.positive(11, "aggregate argument with every supplied slot")
a.replace("first","second")
a.replace("e.0","e.1")
a.replace("e.1","e.0",1)
a.replace("extend’s argument","extend",1)
a.change(10,"ordinal",1)
a.change(16,"ordinal",1)
a.change(7,"kind","Shared")
a.detach()

a = DrawingCheck("arm_join_boundaries_1966",12,2)
a.positive(6, "call result moved to assignment target")
a.replace("String::from","String::new")
a.replace("saved","other")
a.change(49,"move_out",[])
a.change(48,"op","Cast")
a.detach()

a = DrawingCheck("block_break_and_tail_move_1504",7,2)
def consumed(why):
    a.positive(15, why)
    a.replace("drop","other")
    a.replace("s4","s5",1)
    a.change(18,"ordinal",0)
    a.change(16,"move_out",[])
    a.detach()

consumed("move passed in call slot 1")
# Keep the earlier test too. The actual dot now repeats the call name.
# Removing just that repetition still leaves the exact receiving arrow.
j = a.claim[1][1][0]
assert all(" moved into drop." in w for w in a.marks[j].words)
a.marks[j] = replace(a.marks[j], words=[w.replace(" moved into drop."," moved.")
                                       for w in a.marks[j].words])
a.b = a.replay()
consumed("call argument with separate move consequence")

a = DrawingCheck("edition2024/progen_1906_2711_01_late_copy",11,3)
seq = next(t.words for t in a.b.lines[26] if t.m.id.startswith("x2>v@L26:arrow"))
for style in (0,1):
    term = seq[style][0][0].split(" and ")[0].removeprefix("When ")
    def ok(b, claim):
        return any(paths.fits(b, claim, k) for k in paths.outcomes(b,17))
    assert ok(a.b, term)
    for wrong in (term.replace("L23","L26"),term.replace("nonempty","empty"),"the comparison is true"):
        assert not ok(a.b, wrong)
        counts["wrong slice label"] += 1
    for i,key,x in ((34,"operator","Neg"),(38,"usize",2),(39,"operator","Eq")):
        op = only(x for x in a.raw["events"] if x == a.b.events[i])
        previous = op[key]
        op[key] = x
        assert not ok(a.replay(), term)
        op[key] = previous
        counts["wrong length evidence"] += 1
# Path controls added with the more explicit headings and call destinations.
a = DrawingCheck("combos/nested_match_diverging_inner_inits_outer",3)
a.positive(10,"new contents from transfer")
a.replace("Some(s)","Some(1)")
a.replace("Some(s)","Some(z)")
a.detach()

a = DrawingCheck("edition2024/chain_block_if_1287",4)
a.positive(12,"move passed in call slot 1")
a.replace("matching Some","matching None",1)
a.replace("a > 2","a > 4",1)
a.change(14,"ordinal",0)
a.detach()

a = DrawingCheck("vfix14c_nc14_expr_tree_eval",15)
a.positive(20,"new contents from transfer")
a.replace("In the other arm","In the Expr::Neg(inner) arm")
a.replace("In the other arm","In the Expr::Neg(x) arm")
a.detach()

a = DrawingCheck("rv3_review_value_arguments",12)
a.positive(64,"no direct parameter use after this edge")
a.replace("In the _ arm","In the other arm")
a.replace("In the _ arm","In the Ok arm")
a.change(64,"imaginary",True)
a.detach()

a = DrawingCheck("temporary_drop_early_exit",7)
a.positive(31,"drop whole")
if a.marks[a.claim[1][0][0]].words[0].startswith("When the _ arm runs, "):
    a.replace("When the _ arm runs","When the (_, 0) arm runs")
    a.replace("When the _ arm runs","When the 0 arm runs")
    a.replace("When the _ arm runs","In the _ arm")
else:
    a.replace("In the _ arm","In the (_, 0) arm")
    a.replace("In the _ arm","In the 0 arm")
a.detach()

a = DrawingCheck("one_line_nested_fork_1278",10)
a.positive(10,"transfer and source no longer usable")
a.replace("m != 0","m == 0")
a.replace("n != 0","n == 0")
a.replace("n != 0","m != 0")
a.detach()

print(dict(counts), "negative trials", sum(counts.values()) - counts["positive"])
