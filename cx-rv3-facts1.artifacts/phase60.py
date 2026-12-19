#!/usr/bin/env python3
"""Compile-time probes for copied checkpoints ONLY. Per-process CPU ticks on this Linux host."""
import os, pathlib, subprocess, sys, re
P=pathlib.Path
root=P(os.environ["RUNDIR"])
dest=root/"big"/(sys.argv[1]+"-src")
patch=P(sys.argv[2]).resolve()
base=sys.argv[2]=="-"
assert base or patch.is_file()
dest.mkdir()
subprocess.run(["git","archive", "894e054a2a5f60bde60e627982c9189f71c7ec98"],stdout=(dest/"src.tar").open("wb"),check=True)
subprocess.run(["tar","xf","src.tar"],cwd=dest,check=True)
if not base:
    subprocess.run(["git","apply",str(patch)],cwd=dest,check=True)
src=dest/"rustviz-plugin/src"
def step(fn,m,label):
    p=src/fn
    s=p.read_text()
    assert s.count(m)==1,(fn,m,s.count(m))
    p.write_text(s.replace(m,'crate::plugin::record_phase("'+label+'");\n'+m))
with (src/"plugin.rs").open("a") as f:
    f.write(r'''
pub(crate) fn record_phase(label: &str) {
    use std::io::Write;
    let Ok(path) = std::env::var("PERF60_LOG") else { return };
    let text = std::fs::read_to_string("/proc/self/stat").unwrap();
    let ticks:u64 = text.rsplit_once(") ").unwrap().1.split_whitespace()
        .skip(11).take(2).map(|s|s.parse::<u64>().unwrap()).sum();
    let mut file=OpenOptions::new().append(true).create(true).open(path).unwrap();
    writeln!(&mut file, "{} {} {}", std::process::id(),ticks,label).unwrap();
}
''')
for marker,label in [
 ("  let mut crate_facts = crate::facts::collect_crate(","facts"),
 ("  let state_table = crate::facts::table::StateTable::from_facts(", "table"),
 ("  let body_facts = |def_id:", "bodies"),
 ("        let mut single_body = crate::svg_generator", "model"),
 ("        single_body.closure_drops = ", "post-model"),
 ("    match testing_helper.render_vis(", "paint"),
 ("      if let Some(facts) = &mut rv.facts {","freeze"),
 ("          let audit = crate::text_oracle::v2::finish(", "v2"),
 ("          let compiler: Vec<_> = ctx.bodies", "legacy"),
 ("        crate::facts::write_dump(facts);","done"),
]:
    step("plugin.rs",marker,label)
for p in src.rglob("*.rs"):
    s=p.read_text()
    if "Output::compute(" not in s: continue
    def inst(m):
        loc=f"{p.relative_to(src)}@"+str(s.count("\n",0,m.start())+1)
        return '{crate::plugin::record_phase("solve '+loc+'");let v='+m[0]+';crate::plugin::record_phase("solved '+loc+'");v}'
    updated=re.sub(r"Output::compute\([^()]*\)",inst,s)
    assert updated.count("record_phase(\"solved ")==s.count("Output::compute("),p
    p.write_text(updated)
v="text_oracle/v2/verify.rs"
step(v, "    let mut state = state::State::new(", "state")
for m,label in [
 ("    state.occupancy(&c,requests,&mut out,nodes,extra.rows);","occupancy"),
]:
    p=src/v
    if m in p.read_text():
        step(v,m,label)
        p.write_text(p.read_text().replace(m,m+'\n    crate::plugin::record_phase("post-occupancy");'))
print(dest)
