"""Compile the integrity review's faults in an isolated copy. No hooks in the product.
Usage: python3 scripts/rv3_attachment_mutants.py WORK
Run the installed driver from WORK/target/debug with RV_ATTACHMENT_FAULT=Mxx.
A kill requires a successful render and a new diagnostic on that program.
"""

import os
from pathlib import Path
import shutil
import subprocess
import sys

scratch = Path(sys.argv[1]).resolve()
scratch.mkdir(parents=True)
for name in ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "clippy.toml"):
    shutil.copy2(name, scratch)
for f in (
    "rustviz-plugin",
    "rustviz-lib",
    "rustviz-cli",
    "rustviz",
    "mdbook-rustviz",
    "playground",
    "xtask",
):
    shutil.copytree(
        f, scratch / f, ignore=shutil.ignore_patterns("target", "node_modules", ".git")
    )
v = scratch / "rustviz-plugin/src/text_oracle/v2"


def sub(file, old, new):
    p = v / (file + ".rs")
    s = p.read_text()
    assert s.count(old) == 1, (file, old, s.count(old))
    p.write_text(s.replace(old, new))


def fault(n):
    return f'std::env::var("RV_ATTACHMENT_FAULT").as_deref()==Ok("M{n:02d}")'


sub(
    "verify",
    "&& !region.contains(&loc(to))",
    f"&& ({fault(1)} || !region.contains(&loc(to)))",
)
for n, index in [(11, "paths[0]"), (12, "root")]:
    s = f"possible: self.init.get().contains({index}),"
    sub("verify/state", s, "possible: (" + fault(n) + ") ^ " + s[10:])
sub(
    "templates",
    'format!("{p} may have been moved out on an earlier path, so you can’t read it here.")',
    "if "
    + fault(18)
    + ' { format!("{p} was moved out, so you can’t read it here.") }else{format!("{p} may have been moved out on an earlier path, so you can’t read it here.")}',
)
sub(
    "templates",
    "let (noun,how)=match kind{",
    "let kind=if "
    + fault(17)
    + "{match kind{LoanKind::Shared=>LoanKind::Mutable,LoanKind::Mutable=>LoanKind::Shared,k=>k}}else{kind};let (noun,how)=match kind{",
)
sub(
    "plan",
    "Some((b.parse().ok()?, i.parse().ok()?))",
    """
            let id:u32=i.parse().ok()?;
            let shift=match std::env::var("RV_ATTACHMENT_FAULT").as_deref(){
                Ok("M15")=>true,Ok("M23")=>id%5==2,Ok("M24")=>id%13==7,_=>false};
            Some((b.parse().ok()?, id+u32::from(shift)))""",
)
# Negative controls for predicates that normally agree with the producer.
# Send a bad candidate through the real function on that compilation's MIR.
# Only the shadow candidate changes. Require an actual successful render.
sub(
    "verify",
    "if *b == START_BLOCK.start_location() || self.prev.get(b)?.len() != 1 {",
    "if *b == START_BLOCK.start_location() || (!("
    + fault(8)
    + ") && self.prev.get(b)?.len() != 1) {",
)
sub(
    "verify/recheck",
    "if self.condition_chain(p,last,cue,&switches).is_some(){return true}",
    "if "
    + fault(16)
    + " || self.condition_chain(p,last,cue,&switches).is_some(){return true}",
)
sub(
    "verify/runtime",
    "if has_flag!=flag || matches!(how,Lowering::Flag) && !flag ||",
    "if (!("
    + fault(13)
    + ") && has_flag!=flag) || matches!(how,Lowering::Flag) && !flag ||",
)
sub(
    "verify/runtime",
    "let stop=BasicBlock::from_u32(block);",
    "if " + fault(14) + "{return Some(true)} let stop=BasicBlock::from_u32(block);",
)
# The other review edits exercise the predicate itself on rustc MIR.
# Do not substitute a failed pin, a crash, or an empty output.
sub("verify", "&& k.is_some_and(|i| self.raw.killed.contains(&(i as u32, loc(prev))))",
    f"&& !({fault(2)}) && k.is_some_and(|i| self.raw.killed.contains(&(i as u32, loc(prev))))")
sub("verify", "if p == START_BLOCK.start_location() || !region.contains(&loc(p)) {",
    "if p == START_BLOCK.start_location() || (!(" + fault(10) + ") && !region.contains(&loc(p))) {")
sub("verify", "if self.live.get().contains(l) {\n            return None;\n        }\n        Some(Fact::LastUse",
    "if !(" + fault(3) + ") && self.live.get().contains(l) {\n            return None;\n        }\n        Some(Fact::LastUse")
sub("verify", "// Backwards analysis. Before applying the use is the live-out set.\n        self.live.seek_before_primary_effect(at);",
    "if " + fault(4) + "{self.live.seek_after_primary_effect(at)}else{self.live.seek_before_primary_effect(at)}")
sub("verify", "ty::Ref(_, _, m) if m.is_mut() => Category::MutRef,",
    "ty::Ref(_, _, m) if m.is_mut() ^ (" + fault(5) + ") => Category::MutRef,")
sub("verify", "&& self.next.get(pred)?.len() > 1",
    "&& (" + fault(6) + " || self.next.get(pred)?.len() > 1)")
sub("verify", "&& !matches!(self.term(a),Some(TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}) if real_target.start_location()!=b)",
    "&& (" + fault(7) + " || !matches!(self.term(a),Some(TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}) if real_target.start_location()!=b))")
sub("verify", "BorrowKind::Shared => LoanKind::Shared,",
    "BorrowKind::Shared => if " + fault(9) + "{LoanKind::Mutable}else{LoanKind::Shared},")
sub("verify", "[d] if *d != at => format!(" + '"{d:?}"),',
    '[d] if *d != at => format!("{d:?}"), [d,..] if ' + fault(19) + '=>format!("{d:?}"),')
sub("verify", "if self.exposed.contains(&l) || self.mir.local_decls[l].mutability.is_mut() {",
    "if !(" + fault(20) + ") && (self.exposed.contains(&l) || self.mir.local_decls[l].mutability.is_mut()) {")
# M21 classifies every fact as cleanup-only. The cleanup classifier
# now returns the origin of that path when present.
sub("verify", "fn cleanup_origin(&self,p:&Proven)->Option<Location>{",
    "fn cleanup_origin(&self,p:&Proven)->Option<Location>{if " + fault(21)
    + "{return Some(START_BLOCK.start_location())}")
sub("verify", "let pred = incoming.next()?;\n            if incoming.next().is_some() {",
    "let pred = incoming.next()?;\n            if !(" + fault(22) + ") && incoming.next().is_some() {")
with (v / "verify.rs").open("a") as dst:
    dst.write(Path(__file__).with_name("rv3_attachment_challenges.rs").read_text())
anchor = "    c.check_conditions(&mut out,gaps);"
sub(
    "verify",
    anchor,
    r"""
    if let Ok(test)=std::env::var("RV_ATTACHMENT_CHALLENGE"){
        challenge_review(&mut c,&out,&test);
        if test=="M08"{
            for (&a,targets) in &c.next{
                let [z]=targets.as_slice() else{continue};
                if *z!=START_BLOCK.start_location() && c.prev[z].len()>1 &&
                   c.reachable.contains(&a) && c.real_edge(a,*z) {
                    eprintln!("GUARD M08 {a:?}->{z:?} rejected={}",c.straight(a,*z).is_none());
                    break
                }
            }
        }
        if test=="M16"{
            for idx in 0..out.len() {
                let p=&out[idx];
                let Some((source,to))=p.arm else{continue};
                if p.cue.is_none(){continue}
                let Some(other)=c.next[&source].iter().find(|&&a|a!=to) else{continue};
                let mut bad=out.remove(idx);
                bad.cue=Some(Cue::Route{choices:vec![(format!("{source:?}"),format!("{other:?}"))]});
                let mut sample=vec![bad];
                c.check_conditions(&mut sample,&mut vec![]);
                eprintln!("GUARD M16 {source:?}->{other:?} instead of {to:?} rejected={}",sample.is_empty());
                break
            }
        }
        if test=="M13" || test=="M14"{
            if let Some(rt)=runtime::Replay::new(&c){
                for p in &out{
                    let Fact::Drop{block,decision:DropDecision::Runtime{how,tests,..},flag,..}=&p.fact else{continue};
                    let MarkWitness::Point(Cut::At(at))=p.domain.witness else{continue};
                    if rt.check_strength(at,*block,how,tests,*flag)!=Some(true){continue}
                    // Invert only the flag on a mandatory drop. Separately,
                    // offer an unconditional drop at a bypassable destructor.
                    let answer=if test=="M13" {
                        let Some(&gate)=tests.iter().find(|&&b|
                            rt.check_strength(at,b,&Lowering::Whole,&[],false)==Some(true)) else{continue};
                        rt.check_strength(at,gate,&Lowering::Whole,&[],true)
                    }else if test=="M14" && matches!(how,Lowering::Flag|Lowering::Discriminant|Lowering::ConditionalParts|Lowering::ConditionalAllocation){
                        rt.check_strength(at,*block,&Lowering::Whole,&[],false)
                    }else{continue};
                    eprintln!("GUARD {test} {at:?} block={block} rejected={}",answer==Some(false));
                    break
                }
            }
        }
    }
""" + anchor,
)

subprocess.run(
    ["cargo", "build", "--locked", "-p", "rustviz-plugin", "-j4"],
    cwd=scratch,
    check=True,
    env=dict(
        os.environ,
        CARGO_PROFILE_DEV_DEBUG="0",
        CARGO_TARGET_DIR=os.getenv("CARGO_TARGET_DIR", str(scratch / "target")),
    ),
)
