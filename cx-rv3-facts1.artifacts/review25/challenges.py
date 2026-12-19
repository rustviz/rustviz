"""Adversarial inputs to guards whose upstream producer supplies valid data.

Applied only to the temporary mutation driver. In each pair, only the
predicate changes. Require the guard to reject the same bad input in
the control and to pass it in the weakened version.
"""
def replace(file,anchor,replacement):
    path=base/file
    src=path.read_text()
    assert src.count(anchor)==1,anchor
    path.write_text(src.replace(anchor,replacement))

with (base/'verify.rs').open('a') as out:
    out.write('''
fn challenge(m:&str)->bool{std::env::var("RV3_PREDICATE").is_ok_and(|s|s==m)}
fn result(m:&str,ok:bool,at:Location){
    eprintln!("UNIT {m} {} {at:?}",if ok{"passed"}else{"failed"});
}
''')
# Direct assignment is normally split into two statements by MIR
# construction. Supply the final destination to the first statement.
replace('verify/consequences.rs','            let replaced = !','''            let final_place=Place::from(local);
            let dest=if challenge("M02"){Some(&final_place)}else{dest};
            let replaced = !''')
replace('verify/consequences.rs','            let recipient = dest\n','''            if challenge("M02"){result("M02",replaced,at)}
            let recipient = dest
''')
# Place the test probe between the declaration gate and the separate
# debug-info gate. An expansion-local must fail the first one too.
anchor=next(x for x in (base/'verify/consequences.rs').read_text().splitlines() if '("M24")' in x)
replace('verify/consequences.rs',anchor,'''            let excluded=decl.is_user_variable() && decl.source_info.span.from_expansion();
'''+anchor.replace('{continue}', '{if excluded && challenge("M24"){result("M24",true,at)} continue}')+'''
            if excluded && challenge("M24"){result("M24",false,at)}''')
# Feed a touched slot to the scope test. A second access at an
# intermediate location must disqualify it even if Return follows.
replace('verify/recheck.rs','''                if self
                    .uses
                    .touches
                    .get(&l)
                    .is_some_and(|s| s.contains(&cursor)) && !''','''                let touched=self.uses.touches.get(&l).is_some_and(|s|s.contains(&cursor)) || challenge("M16");
                if touched && !''')
replace('verify/recheck.rs','            if checked {','''            if challenge("M16") && cursor!=target.start_location() || challenge("M16") &&
                !self.uses.storage.contains(&(l,target.start_location())) &&
                !matches!(self.term(target.start_location()),Some(TerminatorKind::Return)){
                result("M16",!checked,at)
            }
            if checked {''')
# Challenge the second permission pass *after* interval construction,
# so the interval constructor doesn't reject our negative input first.
replace('verify/state.rs','            for &cut in avoid {\n                let at=origin(cut);','''            let mut avoid=avoid.clone();
            if challenge("M11"){
                if let Some(&p)=run.first(){avoid.insert(0,Cut::Before(p));}
            }
            for &cut in &avoid {
                let at=origin(cut);''')
replace('verify/state.rs','                if !crate::text_oracle::v2::rvm("M11") { return deny(gaps,"crossed a competing mark",at) }','''                if !crate::text_oracle::v2::rvm("M11") {
                    if challenge("M11"){result("M11",true,at)}
                    return deny(gaps,"crossed a competing mark",at)
                }
                if challenge("M11"){result("M11",false,at)}''')
replace('verify/state.rs','                    if !crate::text_oracle::v2::rvm("M25") && !c.reachable.contains(&point){return false}', '''                    let point=if challenge("M25"){
                        c.mir.basic_blocks.indices().map(|b|b.start_location())
                          .find(|p|!c.reachable.contains(p)).unwrap_or(point)
                    }else{point};
                    if !crate::text_oracle::v2::rvm("M25") && !c.reachable.contains(&point){
                        if challenge("M25"){result("M25",true,point)}
                        return false
                    }
                    if challenge("M25") && !c.reachable.contains(&point){result("M25",false,point);return false}''')
# For a disabled classifier + guard pair, also check the cursor
# backstop in isolation before the independent search removes the claim.
replace('verify.rs','    c.check_claims(&mut out,gaps);','''    if challenge("M10"){
        let mut issues=vec![];
        state.check_permissions(&mut c,&mut out,&mut issues);
        if !out.is_empty(){
            result("M10",issues.iter().any(|g|g["reason"]=="recheck: outstanding borrow in gap"),Location::START);
        }
    }
    c.check_claims(&mut out,gaps);''')

# Exercise the macro name *before* constructing the record. A direct,
# single bang expansion must retain the name from rustc's hygiene data.
# This is distinct from the check for a missing record in the log.
replace('verify/consequences.rs','            let (expansion_input, route) = macro_name\n','''            if challenge("M22") {
                use rustc_span::hygiene::{ExpnKind, MacroKind};
                let mut frames=self.mir.source_info(at).span.macro_backtrace();
                if let (Some(data),None)=(frames.next(),frames.next()) {
                    if let ExpnKind::Macro(MacroKind::Bang,name)=data.kind {
                        result("M22",macro_name.as_deref()==Some(name.as_str()),at);
                    }
                }
            }
            let (expansion_input, route) = macro_name
''')
