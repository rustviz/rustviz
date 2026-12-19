"""Replay CP56 controls whose search terms have new names. The received
files stay unchanged. Test those separately on the CP56 reader + links,
and compare both styles and both physical citations on this build."""
import sys
from pathlib import Path
A=Path(__file__).parent
sys.path[:0]=[str(A/"links"),str(A/"links-o")]
from observe_case import Trial as Original, counts

class IndependentEnds(Original):
    def check_production(self, b, name, owner, index):
        ids,targets,reason=self.claim
        assert reason=="sibling storage ends, one sentence each"
        if (owner,index)==(5,62):
            return super().check_production(b,name,owner,index)
        assert (owner,ids) in ((10,(96,104)),(6,(66,69)),(8,(94,106)),(3,(51,53)))
        assert len(set((m,a[0],q[0]) for m,a,q in targets))==2
        for i,target in zip(ids,targets,strict=True):
            claim,=[b.conclusions[n] for n in b.reasons[i]]
            n=2 if owner==10 and i==104 else 1
            assert claim==[(i,),[target]*n,"lexical end on each arrival"],(i,target,claim)

def prepare(source):
    if source.startswith("iterators"):
        old='"On this path", "After the loop"'
        slot=source.endswith("controls")
        anchor='trial("try_block_drops_1656", 6, 157, ' if slot else '(residual, 6, 157, 1, [('
        return [(anchor+old,anchor+'"When next? fails", "After the loop"')]
    if source=="scopes-controls":
        return [('from observe_case import Trial, replace, summary',
                 'from observe_case import replace, summary\nTrial=IndependentEnds'),
                ('a.wording("On this path, w", "w")\na.wording(", w ", ", q ")',
                 'a.wording("After three ? operations succeed, w", "w")\na.wording(", w ", ", q ")'),
                ('a.wording("On this path, w", "w")\n\n# Return',
                 'a.wording("When (w.len() > 2) evaluates to false, w", "w")\n\n# Return'),
                ('a.wording("On this path, s", "s")',
                 'a.wording("When s.parse::<usize>().ok()? succeeds, s", "s", 0)\n'
                 'a.wording("When s.parse::<usize>().ok()? fails, s", "s", 1)')]
    assert source=="scopes-svg"
    return [
            ('("On this path, w", "w")','("After three ? operations succeed, w", "w")'),
            ('("On this path, s", "s")','("When s.parse::&amp;lt;usize&amp;gt;().ok()? fails, s", "s")'),
            ('949", 6, 69, 1','949", 6, 69, 0'),('leg", 8, 106, 1','leg", 8, 106, 0'),
            ('binding", 3, 53, 1','binding", 3, 53, 0')]

name=sys.argv.pop(2)
f=A/("links" if name.startswith("iterators-") else "links-o")/(name+".py")
code=f.read_text()
for old,new in prepare(name):
    assert code.count(old)==1,old
    code=code.replace(old,new)
exec(compile(code,str(f),"exec"),globals())
