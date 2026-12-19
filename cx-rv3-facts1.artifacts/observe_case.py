"""Replay one local inference with a controlled change in one of its premises."""
from collections import Counter
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace
import hashlib
import os
import sys

sys.path.insert(0,"scripts")
import rv3_readback as rb
from rv3_observe import Body, only, pointer_targets
from rv3_placement import separate

rd = Path(os.environ["RUNDIR"])
base = rd/"big"
rb.args = SimpleNamespace(view=base, work=base/'inspect', tests=Path('rustviz-plugin/tests'),
    combos=rd/'dirs/task/ref/combos/programs', generated=base/'generated', examples=base/'examples')
rb.driver = hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer = rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
counts = Counter()


class Trial:
    def __init__(self, rule, name, owner, index, *, tag=None, expect=None, carrier=None):
        directory = base/(tag or sys.argv[1])
        self.d = rb.Drawing(directory,directory/(name+".rs.z"))
        self.raw = self.d.bodies[owner]
        self.index = index
        self.rule = rule
        self.b = self.read()
        claims = [self.b.conclusions[k] for k in self.b.reasons[index]]
        if expect is not None:
            claims = [q for q in claims if q[2]==expect]
        if carrier is not None:
            claims=[q for q in claims if self.d.marks[q[1][0][0]].role==carrier]
        assert len(claims)==1,(name,owner,index,claims)
        self.claim = claims[0]
        print(name,owner,index,self.claim,flush=True)
        all_rules = Body(self.d,self.raw,list(pointer_targets(self.d)))
        all_rules.prove()
        self.check_production(all_rules, name, owner, index)
        counts["positive"]+=1

    def check_production(self, all_rules, name, owner, index):
        assert self.claim in all_rules.conclusions,(name,owner,index,all_rules.reasons[index])

    def read(self):
        self.d.departures = {}
        b = Body(self.d,self.raw,list(pointer_targets(self.d)))
        self.rule(b)
        separate(b)
        return b

    def reject(self, edits, why):
        undo = []
        try:
            for container,attr,change in edits:
                original = container[attr]
                assert change!=original,(attr,original)
                undo.append((container,attr,original))
                container[attr]=change
            assert undo
            b=self.read()
            found = [b.conclusions[k] for k in b.reasons[self.index]]
            assert not found,(self.d.name,b.body,self.index,why,found)
            counts[why]+=1
        finally:
            for container,attr,original in reversed(undo):
                container[attr] = original

    def change(self, n, prop, val):
        data = only(x for x in self.raw["events"] if x==self.b.events[n])
        assert data is not None,(self.d.name, n, self.b.events[n])
        self.reject([(data,prop,val)],prop)

    def wording(self, old, new, j=None):
        for style in (0,1):
            edits=[]
            for pos,m in enumerate(self.d.marks):
                if j is not None and pos!=self.claim[1][j][0]:
                    continue
                if old in m.words[style]:
                    words=list(m.words)
                    words[style]=words[style].replace(old,new)
                    edits.append((self.d.marks,pos,replace(m,words=words)))
            self.reject(edits,"wording "+str(style))

    def equivalent(self, j, old, new):
        """Check independent carriers separately, then damage all of them."""
        marks = self.d.marks
        first = self.claim[1][j][0]
        copies = {k for k,m in enumerate(marks) if m.line==marks[first].line and
                  m.words==marks[first].words and m.hit}
        assert len(copies)>1
        for style in (0,1):
            edits = []
            for n in sorted(copies):
                m = marks[n]
                words = list(m.words)
                words[style] = words[style].replace(old,new)
                assert words!=m.words
                edits.append((marks,n,replace(m,words=words)))
            for n in sorted(copies):
                try:
                    restore = []
                    for _,k,fake in edits:
                        if k!=n:
                            restore.append((k,marks[k]))
                            marks[k]=fake
                    b = self.read()
                    choices = [{t for t,*_ in b.conclusions[r][1]}&copies
                               for r in b.reasons[self.index]]
                    assert choices and all(x=={n} for x in choices),choices
                finally:
                    for k,original in restore:
                        marks[k]=original
            self.reject(edits,"equivalent carriers "+str(style))

    def detach(self, j):
        n = self.claim[1][j][0]
        marks = self.d.marks
        m = marks[n]
        for attr,new in (("lane","99999.1"),("line",99999),("hit",None)):
            self.reject([(marks,n,replace(m,**{attr:new}))],attr)
        binding = self.b.by_target[n].m.binding
        if binding:
            for attr,new in (("body",-1),("local",0)):
                if getattr(binding,attr)==new:
                    continue
                different=replace(binding,**{attr:new})
                self.reject([(marks,n,replace(m,binding=different))],"binding "+attr)
            self.reject([(marks,n,replace(m,column="OTHER"))],"column")
        if not m.binding:
            for j,endpoint in enumerate(m.endpoints):
                if endpoint is not None:
                    ends=list(m.endpoints)
                    ends[j]="missing"
                    self.reject([(marks,n,replace(m,endpoints=tuple(ends)))],"endpoint")


def summary():
    pos=counts.pop("positive")
    print(pos,sum(counts.values()),dict(sorted(counts.items())))
    assert pos and counts
