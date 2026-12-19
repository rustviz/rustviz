#!/usr/bin/env python3
"""Temporary counters on a no-exit shape. Plus a differential against the original ever-initialized predicate."""
from pathlib import Path
import re,sys
src=Path(sys.argv[1])/'rustviz-plugin/src'
prefix="facts/draw_model/"
p=src/"plugin.rs"
text=p.read_text()
m='    writeln!(&mut file, "{} {} {}", std::process::id(),ticks,label).unwrap();'
assert text.count(m)==1
p.write_text(text.replace(m,m+r'''
    if label=="done" {
        let counts = COUNTERS.get();
        writeln!(&mut file, "counts {:?}",counts).unwrap();
    }''')+r'''
thread_local! {
    static COUNTERS: std::cell::Cell<[usize;9]>=const { std::cell::Cell::new([0;9]) };
}
pub(crate) fn counter(i:usize,n:usize) {
    let mut c=COUNTERS.get();
    c[i]+=n;
    COUNTERS.set(c);
}
''')
for f,fn,i,amt in [(prefix+'place.rs','build_place',0,'1'),(prefix+'place.rs','build_place',1,'input.samples.len()'),
                   (prefix+'place.rs','drawn_row',2,'1'),(prefix+'place.rs','place_cells',3,'1'),
                   ('facts/table.rs','row_plan_cell',4,'1')]:
    p=src/f
    text=p.read_text()
    text,n=re.subn(r'\bfn '+fn+r'\([^{}]*\{',lambda m:m[0]+'\n    crate::plugin::counter('+str(i)+','+amt+');',text)
    assert n==1,(f,fn,n)
    p.write_text(text)
p=src/'facts/body/initialization.rs'
text=p.read_text()
if 'self.md.init_path_map[path]' in text:
    m="s.part_may_init = !sub_init.is_empty();"
    assert text.count(m)==1
    text=text.replace(m,r'''let slow=locs.iter().any(|&l|{
            let cut=Cut::new(self.body,l,after,self.unwind_from.is_some());
            cut.seek(&mut self.ever);
            self.ever.get().iter().any(|i|{
                let path=self.md.inits[i].path;
                anc.contains(&path) || desc.contains(&path)
            })
        });
        assert_eq!(slow,s.ever_init);
        crate::plugin::counter(5,1);
        '''+m)
    p.write_text(text)
# Compare each local slice against a full scan at every queried point.
p=src/'facts/flow.rs'
text=p.read_text()
if "entry.partition_point" in text:
    marker="        Ok(self.through_statements(at.block, state, at.statement_index, Some(local)))"
    assert text.count(marker)==1
    text=text.replace(marker,r'''        let slow = entry.iter().filter(|(d, _)| self.defs[*d].place.local == local).cloned().collect::<BTreeSet<Reach>>();
        assert_eq!(state,slow);
        crate::plugin::counter(6,1);
'''+marker)
    p.write_text(text)
# Compare the complete use and store maps, including cyclic predecessors,
# with CP16's literal traversal. Keep the counter separate from the old walk.
p=src/'facts/nll_uses.rs'
text=p.read_text()
if "pending.remove(&at)" in text:
    import subprocess
    baseline=subprocess.check_output(["git","show","894e054a2a5f60bde60e627982c9189f71c7ec98:rustviz-plugin/src/facts/nll_uses.rs"],text=True)
    assert text.count("pending.remove(&at);")==2
    text=text.replace("pending.remove(&at);","pending.remove(&at); crate::plugin::counter(7,1);")
    for key,end in [("live_after","        // (From every point"),("stored_by","        let stored_before =")]:
        start="        let mut "+key+":"
        old=baseline[baseline.index(start):baseline.index(end,baseline.index(start))]
        old=old.replace("while let Some(at) = work.pop() {","while let Some(at) = work.pop() { crate::plugin::counter(8,1);")
        assert len(old)<1600 and text.count(end)==1 and old.count("counter(8,1)")==1
        text=text.replace(end,"        let slow = {\n"+old+"\n"+key+"\n};assert_eq!("+key+",slow);\n"+end)
    p.write_text(text)
