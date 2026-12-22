//! Negative checks on completed certificates. In particular a prefix
//! omitted by a backwards walk is discoverable by walking forwards
//! from the entry and attempting to bypass the named switch. These
//! checks run before either style can print or earn a contract credit.
use super::*;
use rustc_hir::intravisit::Visitor;

mod arms;

type Edge = (Location, Location);

#[derive(Default)]
struct WhileChecks(Vec<(rustc_span::Span, rustc_span::Span)>);

impl<'a> Visitor<'a> for WhileChecks {
    fn visit_expr(&mut self, e: &'a rustc_hir::Expr<'a>) {
        use rustc_hir::{ExprKind, LoopSource};
        if let ExprKind::Loop(block, _, LoopSource::While, _) = e.kind {
            if let Some(ExprKind::If(test, yes, Some(_))) = block.expr.map(|x| x.kind) {
                let condition = match test.kind {
                    ExprKind::DropTemps(inner) => inner,
                    _ => test,
                };
                let span = match condition.kind {
                    ExprKind::Let(binding) => binding.pat.span,
                    _ => condition.span,
                };
                if !e.span.from_expansion() && e.span.contains(yes.span) {
                    self.0.push((span, yes.span));
                }
            }
        }
        rustc_hir::intravisit::walk_expr(self, e)
    }
}

// All real continuations must enter the next test. A cycle
// avoiding it or a return is a counterexample. Use a forward
// traversal of MIR blocks, independent of entering_cuts and of
// the renderer’s selection of predecessors.
pub(super) fn must_visit(mir: &Body<'_>, start: BasicBlock, test: BasicBlock) -> bool {
    must_visit_except(mir, start, test, |_, _| false)
}

fn must_visit_except(mir: &Body<'_>, start: BasicBlock, test: BasicBlock,
    except: impl Fn(BasicBlock, BasicBlock) -> bool) -> bool {
    let mut seen = BTreeMap::new();
    let mut work = vec![(start, false)];
    while let Some((bb, exit)) = work.pop() {
        if bb == test {
            continue;
        }
        if exit {
            seen.insert(bb, true);
            continue;
        }
        match seen.get(&bb) {
            Some(true) => continue,
            Some(false) => return false,
            None => {}
        }
        seen.insert(bb, false);
        work.push((bb, true));
        let term = mir[bb].terminator();
        let mut has_next = false;
        for to in term.successors() {
            if mir[to].is_cleanup || except(bb,to)
                || matches!(term.kind,
                TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..} if real_target!=to)
            {
                continue;
            }
            has_next = true;
            work.push((to, false));
        }
        if !has_next {
            return false;
        }
    }
    true
}

impl Compiler<'_, '_> {
    pub(super) fn forces_test(&self, start: BasicBlock, test: BasicBlock) -> bool {
        must_visit(self.mir, start, test)
    }

    // Recheck the failing edge against independent MIR successors.
    // For assert! the test can be the original source expression.
    // For assert_eq!/assert_ne! it must be in the reporter expansion.
    fn check_report(&self, (test, leg): Edge, mac: &str, failure: Option<&str>) -> Option<()> {
        let split = self.mir[test.block].terminator();
        let TerminatorKind::SwitchInt { discr, targets } = &split.kind else { return None };
        if !discr.ty(self.mir, self.tcx).is_bool() || leg.statement_index != 0 ||
            targets.all_targets().len() != 2 || self.mir.terminator_loc(test.block) != test {
            return None;
        }
        let mut choices = targets.all_targets().iter().copied().filter(|&to| to != leg.block);
        let other = choices.next()?;
        if choices.next().is_some() { return None }
        let mut block = if failure.is_some() { other } else { leg.block };
        let passing = if failure.is_some() { leg.block } else { other };
        let mut seen = BTreeSet::new();
        while seen.insert(block) && block != passing && !self.mir[block].is_cleanup {
            let t = self.mir[block].terminator();
            if let TerminatorKind::Call { target: None, func, .. } = &t.kind {
                let (id, _) = func.const_fn_def()?;
                let lang = self.tcx.lang_items();
                let diagnostic = match mac {
                    "assert" if [lang.panic_fn(),lang.panic_fmt(),lang.panic_display()].contains(&Some(id)) =>
                        rustc_span::Symbol::intern("assert_macro"),
                    "assert_eq" => rustc_span::sym::assert_eq_macro,
                    "assert_ne" => rustc_span::sym::assert_ne_macro,
                    _ => return None,
                };
                if mac != "assert" && (self.tcx.crate_name(id.krate).as_str() != "core"
                    || !self.tcx.opt_item_name(id).is_some_and(|s|s.as_str()=="assert_failed")) {
                    return None;
                }
                let entry = t.source_info.span.macro_backtrace().find(|m|
                    m.macro_def_id.is_some_and(|d|self.tcx.is_diagnostic_item(diagnostic,d)))?;
                let actual = format!("{:?}",self.mir.terminator_loc(block));
                if failure.is_some_and(|f| f != actual) { return None }
                let test_span = split.source_info.span;
                return (if mac == "assert" {
                    entry.call_site.source_callsite().contains(test_span.source_callsite())
                } else {
                    t.source_info.span.ctxt().outer_expn() == test_span.ctxt().outer_expn()
                }).then_some(());
            }
            let mut real = t.successors().filter(|&to| !self.mir[to].is_cleanup &&
                !matches!(t.kind,TerminatorKind::FalseEdge{real_target,..}|
                    TerminatorKind::FalseUnwind{real_target,..} if real_target != to));
            block = real.next()?;
            if real.next().is_some() { return None }
        }
        None
    }

    // Earlier checks can be on one side of a completed if-let, or
    // there may be more of them than fit in a short conjunction.
    // Never modify the CFG used for ownership. For a *heading* only,
    // check that every bypass is a certified assertion reporter or
    // the impossible, empty switch target of an exhaustive match.
    pub(super) fn assertion_continuations(&self, proofs: &mut [Proven]) {
        let mut checks = BTreeMap::new();
        let mut must = BTreeMap::new();
        let mut failures = None;
        for p in proofs {
            if p.cue.is_some() || p.contrast.is_some() || p.both.is_some() { continue }
            let Some(edge @ (test, leg)) = p.arm else { continue };
            let Some(cue) = checks.entry(edge).or_insert_with(|| {
                let cue = self.single_cue(test,leg)?;
                if !matches!(cue,Cue::AssertSuccess{..}|Cue::AssertFailure{..}) { return None }
                self.test_label(edge,&cue)?;
                Some(cue)
            }) else { continue };
            if self.selected_operation(p,edge).is_none() { continue }
            let omitted = failures.get_or_insert_with(|| {
                let mut edges = BTreeSet::new();
                for (bb,block) in self.mir.basic_blocks.iter_enumerated() {
                    let TerminatorKind::SwitchInt{targets,..} = &block.terminator().kind else {continue};
                    if targets.all_targets().len() != 2 {continue}
                    let split = self.mir.terminator_loc(bb);
                    for &to in targets.all_targets() {
                        let leg = to.start_location();
                        if matches!(self.single_cue(split,leg),Some(Cue::AssertFailure{ref mac})
                            if self.check_report((split,leg),mac,None).is_some()) {
                            edges.insert((bb,to));
                        }
                    }
                }
                edges
            });
            let forced = must.entry(test).or_insert_with(|| must_visit_except(self.mir,
                START_BLOCK,test.block, |from,to| omitted.contains(&(from,to)) ||
                matches!(self.mir[from].terminator().kind,TerminatorKind::SwitchInt{..})
                    && self.invalid_choice(to.start_location())));
            if *forced {
                p.cue = Some(cue.clone());
                p.evidence.push_str(&format!("; all normal paths to {test:?}, assertion exits {omitted:?}"));
            }
        }
    }

    // Cross-check the implicit MIR comparison against the written
    // pattern. The fixed slots on either side of '..' give the minimum
    // length. Without a rest pattern the same count is exact.
    fn pattern_length(&self, at: Location, size: &SliceLength) -> Option<()> {
        use rustc_hir::{Pat, PatKind, intravisit::{self, Visitor}};
        struct Slices(rustc_span::Span, Vec<(usize, bool)>);
        impl<'v> Visitor<'v> for Slices {
            fn visit_pat(&mut self, p: &'v Pat<'v>) {
                if let PatKind::Slice(left, rest, right) = p.kind {
                    if !p.span.from_expansion() && self.0.source_equal(p.span) {
                        self.1.push((left.len() + right.len(), rest.is_some()));
                    }
                }
                intravisit::walk_pat(self, p);
            }
        }
        let span = self.mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion() ||
            self.tcx.sess.source_map().lookup_char_pos(span.lo()).line != size.line {
            return None;
        }
        let body = self.tcx.hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?;
        let mut check = Slices(span, Vec::new());
        check.visit_body(body);
        (check.1.as_slice() == [(size.count, size.minimum)]).then_some(())
    }

    // Re-read SwitchInt, independently of the classifier's symbol
    // table. For primitive integers there are just three orderings.
    // Compare the truth set of the proposed relation with the actual
    // edge taken by each of them, including the otherwise successor.
    fn test_label(&self,(test,to):Edge,cue:&Cue)->Option<()>{
        let value=match cue{
            Cue::Enum { tested: Some(input), .. } =>
                return self.check_pattern_subject(test, to, cue, input),
            Cue::AssertSuccess{mac,failure}=>return self.check_report((test,to),mac,Some(failure)),
            Cue::AssertFailure{mac}=>return self.check_report((test,to),mac,None),
            Cue::Boolean{value,..}|Cue::LiteralTest{value,..}|Cue::CallTest{value,..}|
            Cue::Comparison{value,..}=>*value,
            _=>return Some(())
        };
        let TerminatorKind::SwitchInt{discr,targets,..}=&self.mir[test.block].terminator().kind else{return None};
        if targets.target_for_value(value as u128)!=to.block ||
            targets.target_for_value(!value as u128)==to.block{return None}
        if let Cue::CallTest {expression,call,written,..}=cue {
            return self.check_call_test(test,*call,*expression,written)
        }
        if let Cue::Boolean { tested, .. } = cue {
            if !tested.id.projection.is_empty() {
                let before = Location { block: test.block, statement_index: test.statement_index.checked_sub(1)? };
                let (dst, Rvalue::Use(Operand::Copy(src))) = self.assignment(before)? else { return None };
                if let Some(binding) = self.names.get(&src.local) {
                    let [ProjectionElem::Deref, ProjectionElem::Field(field, ty)] = &src.projection[..] else { return None };
                    let ty::Ref(_, base, access) = self.mir.local_decls[src.local].ty.kind() else { return None };
                    let def = base.ty_adt_def()?;
                    if access.is_mut() || !def.is_struct() || !ty.is_bool()
                        || discr.place()? != *dst || PlaceId::new(self.tcx, *src) != tested.id {
                        return None;
                    }
                    let ident = def.non_enum_variant().fields[*field].name;
                    let span = self.mir.source_info(test).span;
                    return (tested.name == format!("{binding}.{ident}")
                        && !span.from_expansion() && span.source_equal(self.mir.source_info(before).span)
                        && self.tcx.sess.source_map().span_to_snippet(span).ok()? == tested.name).then_some(());
                }
                if !self.raw.mir.closure_body || src.local.index() != 1 { return None }
                let mut path = src.projection.iter();
                if self.mir.local_decls[src.local].ty.is_ref() && path.next()? != ProjectionElem::Deref {
                    return None
                }
                let ProjectionElem::Field(slot, _) = path.next()? else { return None };
                let field = self.tcx.closure_captures(self.mir.source.def_id().as_local()?).get(slot.index())?;
                if matches!(field.info.capture_kind, ty::UpvarCapture::ByRef(_))
                    && path.next()? != ProjectionElem::Deref { return None }
                if path.next().is_some()
                    || !field.place.projections.is_empty() || !src.ty(self.mir, self.tcx).ty.is_bool()
                    || discr.place()? != *dst || PlaceId::new(self.tcx, *src) != tested.id
                    || tested.name != format!("the captured {}", crate::expr_visitor_utils::display_text(
                        &self.binding_names.binding_name(&self.tcx, field.get_root_variable())))
                { return None }
            }
        }
        if let Cue::Comparison { slice: Some(size), definition, .. } = cue {
            let &[point] = self.definitions.get(&discr.place()?.as_local()?)?.as_slice() else {
                return None;
            };
            if &format!("{point:?}") != definition { return None }
            return self.pattern_length(point, size);
        }
        let Cue::Comparison{definition,condition:Some((named,sign,constant)),..}=cue else{return Some(())};
        let point=Location{block:test.block,statement_index:test.statement_index.checked_sub(1)?};
        if &format!("{point:?}")!=definition{return None}
        let StatementKind::Assign(a)=&self.mir[point.block].statements[point.statement_index].kind else{return None};
        let Rvalue::BinaryOp(op,operands)=&a.1 else{return None};
        if Some(a.0)!=discr.place() || constant!=&operands.1.constant()?.const_.try_to_scalar_int()?.to_bits_unchecked().to_string(){return None}
        let lhs=operands.0.place()?;
        if PlaceId::new(self.tcx,lhs)!=named.id{
            let previous=&self.mir[point.block].statements[point.statement_index.checked_sub(1)?];
            let StatementKind::Assign(tmp)=&previous.kind else{return None};
            if tmp.0!=lhs || !matches!(tmp.1,Rvalue::Use(Operand::Copy(q)) if PlaceId::new(self.tcx,q)==named.id){return None}
        }
        for x in [-1,0,1]{
            let actual=match op{
                BinOp::Eq=>x==0,BinOp::Ne=>x!=0,BinOp::Lt=>x<0,
                BinOp::Gt=>x>0,BinOp::Le=>x<=0,BinOp::Ge=>x>=0,_=>return None,
            };
            let claimed=match *sign{
                "=="=>x==0,"!="=>x!=0,"<"=>x<0,">"=>x>0,"<="=>x<=0,">="=>x>=0,_=>return None,
            };
            if (targets.target_for_value(actual as u128)==to.block)!=claimed{return None}
        }
        Some(())
    }

    // A student's message can have its own observable actions before
    // assert_failed. Establish equality from the actual definition, then
    // check which side of the specific assertion evaluates the message.
    fn assertion_comparison(&self, (test, leg): Edge, cue:&Cue) -> Option<(&'static str, Location, bool)> {
        let (mac,passed) = match cue {
            Cue::AssertFailure{mac} => (mac.as_str(),false),
            Cue::AssertSuccess{mac,..} => (*mac,true),
            _ => return None,
        };
        let mac = match mac {
            "assert_eq" => "assert_eq",
            "assert_ne" => "assert_ne",
            _ => return None,
        };
        self.test_label((test,leg),cue)?;
        let TerminatorKind::SwitchInt{discr,targets}=self.term(test)? else{return None};
        let slot=discr.place()?.as_local()?;
        let &[op]=self.definitions.get(&slot)?.as_slice() else{return None};
        if self.exposed.contains(&slot) || !op.dominates(test,self.mir.basic_blocks.dominators()) {
            return None;
        }
        let same=targets.target_for_value(1)==leg.block;
        if same==(targets.target_for_value(0)==leg.block) || same!=(passed==(mac=="assert_eq")){
            return None;
        }
        let fail=targets.target_for_value(u128::from(mac=="assert_ne"));
        // A direct failure without a message evaluation has no extra
        // action to distinguish from the successful continuation.
        if matches!(self.mir[fail].terminator().kind,TerminatorKind::Call{target:None,..}) {
            return None;
        }
        if self.mir.source_info(op).span.ctxt().outer_expn()!=self.mir.source_info(test).span.ctxt().outer_expn(){
            return None;
        }
        match self.assignment(op) {
            Some((to,Rvalue::BinaryOp(BinOp::Eq,_))) if to.as_local()==Some(slot)=>{},
            None=>{
                let TerminatorKind::Call{func,destination,target:Some(to),..}=self.term(op)? else{return None};
                let (id,_)=func.const_fn_def()?;
                if destination.as_local()!=Some(slot) || *to!=test.block ||
                    self.tcx.item_name(id)!=rustc_span::sym::eq ||
                    self.tcx.trait_of_assoc(id)?!=self.tcx.lang_items().eq_trait()? {
                    return None;
                }
            }
            _=>return None,
        }
        Some((mac,op,same))
    }

    pub(super) fn distinguish_assertions(&self,out:&mut [Proven]){
        for p in out{
            let (Some(edge),Some(cue))=(p.arm,p.cue())else{continue};
            if matches!(cue,Cue::AssertSuccess{..}) && !matches!(p.fact(),
                    Fact::End{..} | Fact::Consumed{..} | Fact::Move{..}){continue}
            if let Some((mac,op,same))=self.assertion_comparison(edge,cue){
                p.execution.asserted_equality=Some((mac,op,same));
                p.evidence.push_str(&format!("; {mac}! tests equality at {op:?}, outcome {same} on {edge:?}"));
            }
        }
    }

    // Check a local ? arm in the opposite direction. Resolve the
    // written expression independently, then follow Try::branch's
    // result through its discriminant and the actual switch targets.
    fn check_question(&self, edge: Edge, at: Location, cue: &Cue) -> Option<()> {
        use crate::row_space::RowOf;
        use rustc_hir as hir;
        let &Cue::Question { expression: site, call, ref written, line, success, .. } = cue
            else { return None };
        let owner = self.tcx.local_def_id_to_hir_id(self.mir.source.def_id().as_local()?).owner;
        let hir::Node::Expr(expr) =
            self.tcx.hir_owner_nodes(owner).nodes.get(hir::ItemLocalId::from_u32(site))?.node
        else { return None };
        if !matches!(expr.kind, hir::ExprKind::Match(_, _, hir::MatchSource::TryDesugar(_))) {
            return None;
        }
        let span = self.mir.source_info(call).span;
        let source = expr.span.source_callsite();
        let text = self.tcx.sess.source_map().span_to_snippet(source).ok()?;
        if !span.is_desugaring(rustc_span::DesugaringKind::QuestionMark)
            || !span.source_callsite().source_equal(source)
            || &text != written
            || line.is_some_and(|n| self.rows.get(&self.tcx.row_of(source).0).map(|v|v.0)!=Some(n)) {
            return None;
        }
        let TerminatorKind::Call { func, destination, target: Some(normal), .. } =
            self.term(call)? else { return None };
        let id = func.const_fn_def()?.0;
        if !self.tcx.is_lang_item(id, hir::LangItem::TryTraitBranch) { return None }
        let (split, leg) = edge;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else { return None };
        let &[def] = self.definitions.get(&discr.place()?.as_local()?)?.as_slice() else { return None };
        let (tested, Rvalue::Discriminant(place)) = self.assignment(def)? else { return None };
        if tested!=&discr.place()? || place!=destination
            || self.definitions.get(&place.as_local()?)?.as_slice()!=[call]
            || !self.forces_test(*normal, def.block) || !self.forces_test(def.block, split.block)
            || !self.forces_test(leg.block, at.block) { return None }
        let ty::Adt(adt, _) = place.ty(self.mir, self.tcx).ty.kind() else { return None };
        let mut reached = false;
        for (variant, value) in adt.discriminants(self.tcx) {
            let expected = if success { hir::LangItem::ControlFlowContinue } else { hir::LangItem::ControlFlowBreak };
            let enters = targets.target_for_value(value.val)==leg.block;
            if enters!=self.tcx.is_lang_item(adt.variant(variant).def_id, expected) { return None }
            reached |= enters;
        }
        reached.then_some(())
    }

    fn condition_chain(
        &self,
        p:&Proven,
        last: Edge,
        cue: &Cue,
        switches: &BTreeMap<(String, String), Edge>,
    ) -> Option<()> {
        let mut here = START_BLOCK;
        let mut verify = |a: &str, b: &str| {
            let &(test, to) = switches.get(&(a.to_owned(), b.to_owned()))?;
            if !self.forces_test(here, test.block) {
                return None;
            }
            here = to.block;
            Some((test, to))
        };
        self.test_label(last,cue)?;
        match cue {
            Cue::Evaluated { expression, line, chain } => {
                use crate::row_space::RowOf;
                use rustc_hir as hir;
                self.condition_chain(p,last,chain,switches)?;
                let Cue::All(terms) = chain.as_ref() else { return None };
                let id = self.mir.source.def_id().as_local()?;
                let owner = self.tcx.local_def_id_to_hir_id(id).owner;
                let hir::Node::Expr(right) = self.tcx.hir_owner_nodes(owner).nodes
                    .get(hir::ItemLocalId::from_u32(*expression))?.node else { return None };
                let at=self.selected_operation(p,last)?;
                if !self.forces_test(last.1.block,at.block) || right.span.from_expansion()
                    || !self.mir.source_info(last.0).span.source_equal(right.span)
                    || line.is_some() && self.rows.get(&self.tcx.row_of(right.span).0).map(|r|r.0)!=*line {
                    return None
                }
                if let Cue::CallTest {expression:q, value:false,..}=&terms.last()?.2 {
                    return (expression==q).then_some(())
                }
                let Cue::Comparison { definition, written:Some(text), .. } = &terms.last()?.2 else {return None};
                let hir::Node::Expr(e)=self.tcx.parent_hir_node(right.hir_id) else {return None};
                let hir::ExprKind::Binary(op,_,right)=e.kind else {return None};
                let TerminatorKind::SwitchInt{discr,..}=self.term(last.0)? else {return None};
                let &[def] = self.definitions.get(&discr.place()?.as_local()?)?.as_slice() else {return None};
                // A comparison of references can call PartialOrd
                // or PartialEq. Prove which operation ran, which
                // result was tested and its exact normal successor.
                let hir::ExprKind::Binary(comparison,_,_) = right.kind else {return None};
                let (primitive, name, equality) = match comparison.node {
                    hir::BinOpKind::Eq => (BinOp::Eq, "eq", true),
                    hir::BinOpKind::Ne => (BinOp::Ne, "ne", true),
                    hir::BinOpKind::Gt => (BinOp::Gt, "gt", false),
                    hir::BinOpKind::Ge => (BinOp::Ge, "ge", false),
                    hir::BinOpKind::Lt => (BinOp::Lt, "lt", false),
                    hir::BinOpKind::Le => (BinOp::Le, "le", false),
                    _ => return None,
                };
                let dst = match (self.assignment(def), self.term(def)) {
                    (Some((dest, Rvalue::BinaryOp(bin,_))), _) if *bin == primitive => dest,
                    (_, Some(TerminatorKind::Call{func, destination, args, target:Some(to),..})) => {
                        let (method, _) = func.const_fn_def()?;
                        let tr = if equality { self.tcx.lang_items().eq_trait()? }
                            else { self.tcx.lang_items().partial_ord_trait()? };
                        if self.tcx.trait_of_assoc(method) != Some(tr)
                            || self.tcx.item_name(method).as_str() != name
                            || args.len() != 2 || to.start_location() != last.0
                            || !self.real_edge(def,last.0) || !self.mir.local_decls[destination.local].ty.is_bool() {
                            return None;
                        }
                        destination
                    }
                    _ => return None,
                };
                return (matches!(op.node,hir::BinOpKind::And | hir::BinOpKind::Or)
                    && right.hir_id.local_id.as_u32()==*expression
                    && !e.span.from_expansion() && !right.span.from_expansion()
                    && format!("{def:?}")==*definition && self.mir.source_info(def).span.source_equal(right.span)
                    && self.tcx.sess.source_map().span_to_snippet(right.span).ok()?==*text
                    && *dst==discr.place()? && self.straight(def,last.0)==Some(1)
                    && !self.exposed.contains(&dst.local)).then_some(())
            }
            Cue::Question { prior, .. } => {
                if let Some(previous)=prior { self.condition_chain(p,last,previous,switches)?; }
                return self.check_question(last,self.selected_operation(p,last)?,cue)
            }
            Cue::ExitBranch{branch,written,condition,chain}=>{
                if let Some(prior)=chain { self.condition_chain(p,last,prior,switches)?; }
                self.test_label(last,condition)?;
                return self.check_exit_branch(last,*branch,written,self.selected_operation(p,last)?)
            }
            Cue::SourceArm{label,branch,arm,anchor,inside}=>{
                return self.check_source_arm(last,self.selected_operation(p,last)?,*anchor,(*branch,*arm),*inside,label)
            }
            Cue::LoopPass{header,branch,condition}=>{
                self.test_label(last,condition)?;
                return self.check_loop_pass(last,*header,*branch,self.selected_operation(p,last)?)
            }
            Cue::ForPass{test,arrival,item,condition}=>{
                if let Some(Cue::All(chain))=condition.as_deref() {
                    // A second test on this pass may run only when
                    // the first takes its specified leg. Replay both
                    // decisions in order from the actual next() result.
                    let [(a,b,x),(c,d,y)]=chain.as_slice() else{return None};
                    let first=*switches.get(&(a.clone(),b.clone()))?;
                    if switches.get(&(c.clone(),d.clone()))!=Some(&last) || first.0==last.0
                        || !self.forces_test(last.1.block,self.selected_operation(p,last)?.block)
                        || !matches!(y,Cue::Comparison{written:Some(_),..}|Cue::Boolean{..})
                    {return None}
                    self.check_pass(first,last.0,(*test,*arrival),*item,Some(x))?;
                    self.test_label(first,x)?;
                    return self.test_label(last,y)
                }
                self.check_pass(last,self.selected_operation(p,last)?,(*test,*arrival),*item,condition.as_deref())?;
                if let Some(c)=condition {self.test_label(last,c)?}
                return Some(())
            }
            Cue::WrittenArm{label,operation,path}=>{
                self.condition_chain(p,last,path,switches)?;
                if !self.forces_test(last.1.block,operation.block){return None}
                let point=self.mir.source_info(*operation).span;
                let test=self.mir.source_info(last.0).span;
                let source=self.tcx.sess.source_map();
                // Re-read pattern and guard separately. A witnessed
                // operation must lie in the selected source arm, and
                // may never be a subexpression of the guard itself.
                let mut hits=0;
                use rustc_utils::BodyExt;
                let id=self.mir.location_to_hir_id(*operation);
                for (_,node) in std::iter::once((id,self.tcx.hir_node(id))).chain(self.tcx.hir_parent_iter(id)){
                    let rustc_hir::Node::Expr(expr)=node else{continue};
                    let rustc_hir::ExprKind::Match(_,arms,rustc_hir::MatchSource::Normal)=expr.kind else{continue};
                    if !expr.span.contains(test){continue}
                    for a in arms{
                        if !a.body.span.contains(point) && !a.pat.span.contains(point){continue}
                        let mut pattern=source.span_to_snippet(a.pat.span).ok()?;
                        if let Some(guard)=a.guard {
                            if guard.span.contains(point) || !guard.span.source_equal(test){continue}
                            pattern.push_str(" if ");
                            pattern.push_str(&source.span_to_snippet(guard.span).ok()?);
                        }
                        if &pattern==label {hits+=1}
                    }
                }
                return (hits==1).then_some(())
            },
            Cue::Route { choices } => {
                let mut end = None;
                for (a, b) in choices {
                    end = Some(verify(a, b)?)
                }
                return (end == Some(last)).then_some(());
            }
            Cue::All(v) => {
                let mut end = None;
                for (i, (a, b, label)) in v.iter().enumerate() {
                    let edge=verify(a,b)?;
                    self.test_label(edge,label)?;
                    if let Cue::Enum { subjects: Some(pair), .. } = label {
                        if i != 1 || v.len() != 2 || **pair != self.separate_subjects(&v[0].2, edge.0)? {
                            return None;
                        }
                        // Re-select the ADT and its sole variant for the actual
                        // edge, independent of the annotation on the chain.
                        let mut actual = self.cue(edge.0, edge.1)?;
                        let Cue::Enum { subjects, choice: Choice::Variant(_), .. } = &mut actual else {
                            return None;
                        };
                        *subjects = Some(pair.clone());
                        if &actual != label { return None }
                    }
                    end = Some(edge)
                }
                return (end == Some(last)).then_some(());
            }
            Cue::Enum {
                choice:
                    Choice::Tuple {
                        first: Some((_, a, b)),
                        ..
                    },
                ..
            } => {
                // A tuple discriminator can itself mention an earlier
                // test. Require it only when it qualifies the final arm.
                if !self.forces_test(START_BLOCK, last.0.block) {
                    verify(a, b)?;
                }
            }
            // These identify a source arm, a completed merge or
            // a loop exit. None claim to list tests leading to it.
            Cue::Wildcard { .. }
            | Cue::Frontier { .. }
            | Cue::AfterJoin { .. }
            | Cue::LoopExit { .. } => return Some(()),
            _ => {}
        }
        self.forces_test(here, last.0.block).then_some(())
    }

    // Replay forward from this pass's header. The first
    // successful alternative skips the second test. The other edge
    // must reach that test, and failure of both must bypass this end
    // altogether until a *new* pass. Check the primitive comparisons
    // independently, including their inverses.
    pub(super) fn check_alternatives(
        &self,
        p: &Proven,
        cue: &Cue,
        first: Edge,
        second: Option<Edge>,
    ) -> Option<()> {
        let Cue::PassExits {
            test,
            arrival,
            arms,
        } = cue
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(end)) = p.domain.witness else {
            return None;
        };
        if p.arm.is_some()
            || arms.len() != 1 + usize::from(second.is_some())
            || second.is_some_and(|edge| first.0 == edge.0)
        {
            return None;
        }
        let other = |(at, to): Edge, label: &Cue| {
            if !self.real_edge(at, to) || !self.forces_test(to.block, end.block) {
                return None;
            }
            self.test_label((at, to), label)?;
            let TerminatorKind::SwitchInt { discr, targets } = self.term(at)? else {
                return None;
            };
            if !self.mir.local_decls[discr.place()?.as_local()?]
                .ty
                .is_bool()
            {
                return None;
            }
            let opposite = match label {
                Cue::Comparison {
                    condition: Some((name, _, _)),
                    value,
                    ..
                } if name.id.projection.is_empty()
                    && matches!(
                        self.mir.local_decls[name.id.local].ty.kind(),
                        ty::Int(_) | ty::Uint(_)
                    ) =>
                {
                    !value
                }
                Cue::Comparison {
                    condition: None,
                    written: Some(s),
                    value,
                    definition,
                    ..
                } => {
                    let &[point] = self
                        .definitions
                        .get(&discr.place()?.as_local()?)?
                        .as_slice()
                    else {
                        return None;
                    };
                    if *definition != format!("{point:?}")
                        || self.written_comparison(point).as_ref() != Some(s)
                        || !self
                            .mir
                            .source_info(point)
                            .span
                            .source_equal(self.mir.source_info(at).span)
                    {
                        return None;
                    }
                    !value
                }
                Cue::Boolean { value, .. } | Cue::CallTest { value, .. } => !value,
                _ => return None,
            };
            let next = targets
                .target_for_value(u128::from(opposite))
                .start_location();
            (next != to && self.real_edge(at, next)).then_some(next)
        };
        if self.checked_next((*test, *arrival), true).is_some() {
            self.check_pass(first, end, (*test, *arrival), true, Some(&arms[0].2))?;
        } else {
            // Require the actual header of a while or while let and
            // the unique body edge, never an interior loop switch.
            if second.is_none() || !self.real_edge(*test, *arrival)
                || self.beyond_loop(*test, *arrival)
                || !self.setup_dominates(*arrival, first.0)
                || !self.forces_test(arrival.block, first.0.block)
                || !self.setup_dominates(*arrival, end)
            {
                return None;
            }
            let mut others = self.next.get(test)?.iter().copied()
                .filter(|&q| q != *arrival && self.real_edge(*test, q));
            if !self.beyond_loop(*test, others.next()?) || others.next().is_some() {
                return None;
            }
            let at = self.mir.source_info(*test).span;
            let owner = self.mir.source.def_id().as_local()?;
            let mut headers = WhileChecks::default();
            headers.visit_body(self.tcx.hir_maybe_body_owned_by(owner)?);
            let mut bodies = headers.0.iter().filter(|(head, _)| head.source_equal(at));
            let (_, block) = bodies.next()?;
            if bodies.next().is_some() || at.from_expansion()
                || !block.contains(self.mir.source_info(first.0).span)
                || !block.contains(self.mir.source_info(second?.0).span)
                || !block.contains(self.mir.source_info(end).span)
            {
                return None;
            }
        }
        let cont = other(first, &arms[0].2)?;
        let avoids = |from: Location, until: Location, blocked: Location| {
            let mut visited = BTreeSet::new();
            let mut todo = vec![from];
            while let Some(at) = todo.pop() {
                if at == blocked {
                    return false;
                }
                if at == until || !visited.insert(at) {
                    continue;
                }
                todo.extend(
                    self.next
                        .get(&at)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|&to| !self.mir[to.block].is_cleanup && self.real_edge(at, to)),
                );
            }
            true
        };
        if !avoids(*arrival, first.0, *test) || !avoids(*arrival, first.0, end) {
            return None;
        }
        let Some(second) = second else {
            return (avoids(first.1, end, *test) && avoids(cont, *test, end)).then_some(());
        };
        let skip = other(second, &arms[1].2)?;
        if !self.forces_test(cont.block, second.0.block) || !avoids(cont, second.0, *test) {
            return None;
        }
        (avoids(first.1, end, second.0)
            && avoids(cont, second.0, end)
            && avoids(second.1, end, *test)
            && avoids(first.1, end, *test)
            && avoids(skip, *test, end))
        .then_some(())
    }

    // Two failed tests can share the same StorageDead in an
    // if-let chain. Replay the discriminants and all normal paths
    // forward. Neither failure is by itself a necessary condition.
    pub(super) fn check_chain_end(&self,p:&Proven,condition:u32,[a,b,c]:[Edge;3])->Option<()> {
        use rustc_hir as hir;
        let Fact::StorageEnd{place,parameter:false,initialized:Some(true)}=p.fact() else{return None};
        let MarkWitness::Point(Cut::At(end))=p.domain.witness else{return None};
        let local=place.id.local;
        let owner=self.tcx.local_def_id_to_hir_id(self.mir.source.def_id().as_local()?).owner;
        let hir::Node::Expr(e)=self.tcx.hir_owner_nodes(owner).nodes
            .get(hir::ItemLocalId::from_u32(condition))?.node else{return None};
        let hir::ExprKind::Binary(and,ab,z)=e.kind else{return None};
        let hir::ExprKind::Binary(both,x,y)=ab.kind else{return None};
        let (hir::ExprKind::Let(u),hir::ExprKind::Let(v))=(x.kind,y.kind) else{return None};
        if !place.id.projection.is_empty() || p.arm.is_some() || e.span.from_expansion()
            || and.node!=hir::BinOpKind::And || both.node!=and.node
            || !u.pat.span.contains(self.mir.local_decls[local].source_info.span)
            || !z.span.source_equal(self.mir.source_info(c.0).span)
            || !matches!(self.mir[end.block].statements.get(end.statement_index)?.kind,
                StatementKind::StorageDead(l) if l==local) {return None}
        // Read the target for std::option::Option::Some, independent
        // of the producer's spelling of the enum or of its variant.
        let some=|(split,to):Edge,pat:&hir::Pat<'_>,passed:bool| {
            let TerminatorKind::SwitchInt{discr,targets}=self.term(split)? else{return None};
            let slot=discr.place()?.as_local()?;
            let &[at]=self.definitions.get(&slot)?.as_slice() else{return None};
            let (dst,Rvalue::Discriminant(value))=self.assignment(at)? else{return None};
            let ty::Adt(adt,_)=value.ty(self.mir,self.tcx).ty.kind() else{return None};
            if self.exposed.contains(&slot) || dst.as_local()!=Some(slot)
                || !pat.span.source_equal(self.mir.source_info(split).span)
                || !self.real_edge(split,to) || to.statement_index!=0
                || adt.variants().len()!=2 {return None}
            self.straight(at,split)?;
            let target=|name|adt.discriminants(self.tcx)
                .find(|(index,_)|self.tcx.is_lang_item(adt.variant(*index).def_id,name))
                .map(|(_,d)|targets.target_for_value(d.val));
            let yes=target(hir::LangItem::OptionSome)?;
            let no=target(hir::LangItem::OptionNone)?;
            (yes!=no && if passed {yes==to.block} else {no==to.block}).then_some(yes)
        };
        some(a,u.pat,true)?;
        let to_test=some(b,v.pat,false)?;
        let TerminatorKind::SwitchInt{discr,targets}=self.term(c.0)? else{return None};
        let tested=discr.place()?.as_local()?;
        let &[op]=self.definitions.get(&tested)?.as_slice() else{return None};
        let (result,Rvalue::BinaryOp(..))=self.assignment(op)? else{return None};
        let success=targets.target_for_value(1);
        let ends=scope_exit::storage_ends(self.mir,local);
        if ends.len()!=2 || !ends.contains(&end) {return None}
        let other=ends.iter().find(|&&q|q!=end)?;
        let &[bind]=self.definitions.get(&local)?.as_slice() else{return None};
        self.run(bind,b.0)?;
        (self.mir.local_decls[tested].ty.is_bool() && !self.exposed.contains(&tested)
            && result.as_local()==Some(tested) && self.straight(op,c.0)==Some(1)
            && self.mir.source_info(op).span.source_equal(z.span)
            && targets.target_for_value(0).start_location()==c.1 && success!=c.1.block
            && self.real_edge(c.0,c.1)
            && end.block!=other.block && self.mir.source_info(end).span.source_equal(self.mir.source_info(*other).span)
            && self.forces_test(a.1.block,bind.block)
            && self.forces_test(b.1.block,end.block)
            && self.forces_test(to_test,c.0.block)
            && self.forces_test(c.1.block,end.block)
            && self.forces_test(success,other.block)).then_some(())
    }

    // A handoff after a join can lack a last switch in its linear
    // prefix. Replay the pass directly. The named Some edge must
    // dominate this handoff and every path from it must reach the
    // chosen occurrence before there can be a new test.
    fn pass_after_join(&self, p: &Proven, head: Edge, target: &str, pass: &Cue) -> Option<()> {
        let Fact::Handoff { delivery: d } = &p.fact else { return None };
        let MarkWitness::Point(cut) = p.domain.witness else { return None };
        let at = match d.selector {
            Some(i) => *d.selection.get(i)?,
            None => origin(cut),
        };
        if target != format!("{at:?}") || p.arm.is_some_and(|e| e != head)
            || self.prev.get(&head.1)?.iter().any(|&from| from != head.0 && self.real_edge(from, head.1))
            || !self.setup_dominates(head.1, at) {
            return None;
        }
        // A straight-line last branch cannot witness a complete
        // diamond. In addition to the dominance proof above, prove
        // that the selected edge forces this particular occurrence,
        // and that the iterator reaches any additional test first.
        let Cue::ForPass { test, arrival, item:true, condition } = pass else { return None };
        let gate = (*test,*arrival);
        if !self.real_edge(head.0,head.1) || !self.setup_dominates(*arrival,at)
            || head.0==*test && gate!=head {
            return None;
        }
        self.check_pass(head,at,gate,true,condition.as_deref())?;
        if let Some(label)=condition {
            if !self.setup_dominates(*arrival,head.0) {return None}
            self.test_label(head,label)?;
        }
        Some(())
    }

    // A local label must describe the precise nested expression in
    // which the operation occurs. Re-read it from the HIR owner, then
    // verify its parent, both test sites and the selected side.
    fn nested_test(&self, p:&Proven, expression:u32, yes:bool, edges:[Edge;2])->Option<()>{
        use rustc_hir as hir;
        let owner=self.tcx.local_def_id_to_hir_id(self.mir.source.def_id().as_local()?).owner;
        let hir::Node::Expr(e)=self.tcx.hir_owner_nodes(owner).nodes
            .get(hir::ItemLocalId::from_u32(expression))?.node else{return None};
        let hir::ExprKind::If(test,then,other)=e.kind else{return None};
        let at=match p.domain.witness{
            MarkWitness::Point(Cut::At(x))|MarkWitness::Edge(x,_)=>x,
            _=>return None,
        };
        let point=self.mir.source_info(at).span;
        let arm=if yes {then}else{other?};
        if e.span.from_expansion() || point.is_empty() || !arm.span.contains(point)
            || !self.tcx.hir_parent_iter(e.hir_id).any(|(_,node)|{
                let hir::Node::Expr(outer)=node else{return false};
                matches!(outer.kind,hir::ExprKind::If(_,a,b) if a.span.contains(e.span)
                    || b.is_some_and(|b|b.span.contains(e.span)))
            }){return None}
        let test=match test.kind{hir::ExprKind::DropTemps(t)=>t,_=>test};
        let hir::ExprKind::Binary(op,a,b)=test.kind else{return None};
        (matches!((op.node,yes),(hir::BinOpKind::Or,true)|(hir::BinOpKind::And,false))
            && a.span.contains(self.mir.source_info(edges[0].0).span)
            && b.span.contains(self.mir.source_info(edges[1].0).span)).then_some(())
    }

    // Walk forward independently of the backward frontier search. A
    // third arrival, an inverted switch, or a route into the right
    // operand without first skipping the left exit invalidates the cue.
    fn check_short_circuit(&self, p: &Proven, at: &str, tests: &[Cue;2], edges: [Edge;2]) -> Option<()> {
        let mark=match p.domain.witness{
            MarkWitness::Point(Cut::At(x))=>x,
            MarkWitness::Edge(x,y) if self.real_edge(x,y) && !self.mir[y.block].is_cleanup=>x,
            _=>return None
        };
        if edges[0].1!=edges[1].1 || format!("{:?}",edges[0].1)!=at{return None}
        for (&edge,test) in edges.iter().zip(tests){
            let Cue::Boolean{tested,..}=test else{return None};
            self.test_label(edge,test)?;
            let TerminatorKind::SwitchInt{discr,..}=self.term(edge.0)? else{return None};
            let q=discr.place()?;
            let read=if q.as_local()==Some(tested.id.local){q}else{
                let before=Location{block:edge.0.block,statement_index:edge.0.statement_index.checked_sub(1)?};
                let (dst,Rvalue::Use(Operand::Copy(src)))=self.assignment(before)? else{return None};
                if *dst!=q{return None}
                *src
            };
            if !read.ty(self.mir,self.tcx).ty.is_bool() || self.named(read)?.id!=tested.id
                || self.names.get(&read.as_local()?)?!=&tested.name{return None}
        }
        let [(first,yes),(second,other)]=edges;
        let mut work=vec![(START_BLOCK,0_u8)];
        let mut seen=BTreeSet::new();
        let mut reached=BTreeSet::new();
        while let Some((block,choice))=work.pop(){
            if !seen.insert((block,choice)){continue}
            if block==mark.block{
                reached.insert(choice);
                continue
            }
            let last=self.mir.terminator_loc(block);
            for bb in self.mir[block].terminator().successors(){
                let next=bb.start_location();
                if self.mir[bb].is_cleanup || !self.real_edge(last,next){continue}
                let state=if last==first{
                    if next==yes {1} else {2}
                }else if last==second{
                    if choice!=2{return None}
                    if next==other {3} else {0}
                }else{choice};
                work.push((bb,state))
            }
        }
        (reached==BTreeSet::from([1,3])).then_some(())
    }

    pub(super) fn check_conditions(&self, out: &mut Vec<Proven>, gaps: &mut Vec<Value>) {
        let mut switches = BTreeMap::new();
        for (bb, block) in self.mir.basic_blocks.iter_enumerated() {
            if let TerminatorKind::SwitchInt { ref targets, .. } = block.terminator().kind {
                let test = self.mir.terminator_loc(bb);
                for &to in targets.all_targets() {
                    let target = to.start_location();
                    switches.insert((format!("{test:?}"), format!("{target:?}")), (test, target));
                }
            }
        }
        out.retain(|p|{
            if p.execution.joined_payload && self.check_joined_payload(p).is_none(){
                gaps.push(json!({"reason":"recheck: unproven aggregate delivery","node":p.node,
                    "body":p.domain.body.def_index(),"cue":p.cue}));
                return false
            }
            if let Some(Cue::Frontier{label:Some(ArmLabel::Wildcard),edges,target})=p.cue.as_ref(){
                if matches!(p.fact,Fact::Consumed{..}|Fact::Move{..}){
                    let selected=edges.iter().map(|e|switches.get(e).copied()).collect::<Option<Vec<_>>>();
                    if selected.and_then(|v|self.wildcard_move(p,target,&v)).is_some(){return true}
                    gaps.push(json!({"reason":"recheck: move in wildcard arm","node":p.node,
                        "body":p.domain.body.def_index(),"cue":p.cue}));
                    return false
                }
            }
            if let Some(Cue::Frontier{label:Some(label @ (ArmLabel::ShortCircuit(_)|ArmLabel::Inner{..})),edges,target})=p.cue.as_ref(){
                if let [a,b]=edges.as_slice(){
                    if let (Some(&first),Some(&last))=(switches.get(a),switches.get(b)){
                        let selected=[first,last];
                        let tests=match label{
                            ArmLabel::ShortCircuit(tests) if self.forces_test(START_BLOCK,first.0.block)=>Some(tests),
                            ArmLabel::Inner{tests,expression,yes}=>self.nested_test(p,*expression,*yes,selected).map(|_|tests),
                            _=>None,
                        };
                        if tests.and_then(|t|self.check_short_circuit(p,target,t,selected)).is_some(){return true}
                    }
                }
                gaps.push(json!({"reason":"recheck: short-circuit arm","node":p.node,
                    "body":p.domain.body.def_index(),"cue":p.cue}));
                return false
            }
            if let Some(Cue::Frontier { label: Some(ArmLabel::Pass(pass)), edges, target })=p.cue.as_ref() {
                let head = match edges.as_slice() {
                    [edge] => switches.get(edge),
                    _ => None,
                };
                if head.and_then(|&e| self.pass_after_join(p,e,target,pass)).is_some() {
                    return true
                }
                gaps.push(json!({"reason":"recheck: handoff after join","body":p.domain.body.def_index(),
                    "node":p.node,"cue":p.cue}));
                return false
            }
            if let Some(cue @ Cue::FailedChain{condition,selections})=p.cue.as_ref(){
                if let [Some(a),Some(b),Some(c)]=selections.each_ref().map(|e|switches.get(e).copied()) {
                    if self.check_chain_end(p,*condition,[a,b,c]).is_some(){return true}
                }
                gaps.push(json!({"reason":"recheck: let chain","body":p.domain.body.def_index(),
                    "node":p.node,"cue":cue}));
                return false
            }
            if let Some(cue @ Cue::PassExits{arms,..})=p.cue.as_ref() {
                let edge=|i:usize| {
                    let (from,to,_)=arms.get(i)?;
                    switches.get(&(from.clone(),to.clone())).copied()
                };
                if edge(0).and_then(|a|self.check_alternatives(p,cue,a,edge(1))).is_some(){
                    return true
                }
                gaps.push(json!({"reason":"recheck: alternative paths","body":p.domain.body.def_index(),
                    "node":p.node,"cue":cue}));
                return false
            }
            let (Some(last),Some(cue))=(p.arm,p.cue.as_ref()) else{return true};
            if self.condition_chain(p,last,cue,&switches).is_some(){return true}
            gaps.push(json!({"reason":"recheck: missing path condition","body":p.domain.body.def_index(),"node":p.node,"arm":format!("{last:?}"),"cue":cue}));
            false
        });
    }

    // A may-live bit cannot prove a restriction on all visits.
    // Compute the complement of must-live by propagating paths
    // that lack this loan forward. Issuance resets that bit.
    pub(super) fn may_lack(&self, k: usize) -> Option<BTreeSet<Location>> {
        let (&issue, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
        let region = self.raw.regions.get(&bd.region().as_u32())?;
        let facts = self.bwf.input_facts.as_ref()?;
        let table = self.bwf.location_table.as_ref()?;
        let mut todo = vec![START_BLOCK.start_location()];
        for &(i, p) in &facts.loan_killed_at {
            let at = table.to_location(p);
            if i.index() == k && at != issue {
                if let Some(next) = self.next.get(&at) {
                    todo.extend(next)
                }
            }
        }
        for &p in self.next.keys() {
            if p != issue && !region.contains(&loc(p)) {
                todo.push(p)
            }
        }
        let mut absent = BTreeSet::new();
        while let Some(at) = todo.pop() {
            if !absent.insert(at) || at == issue {
                continue;
            }
            if let Some(next) = self.next.get(&at) {
                todo.extend(next)
            }
        }
        Some(absent)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // An unresolved type parameter may be instantiated with a type
    // that needs no drop. Keep its noun conservative on every exit.
    pub(super) fn resource_type(&self, place: Place<'tcx>) -> bool {
        use rustc_middle::ty::TypeVisitableExt;
        let ty = self.tcx.erase_and_anonymize_regions(place.ty(self.mir, self.tcx).ty);
        ty.needs_drop(self.tcx, self.mir.typing_env(self.tcx)) && !ty.has_param()
    }

    // A retained destructor is not necessarily a lexical scope end.
    // Never label a replacement, projection or unwind as one. Starting
    // at the successful drop, require every continuation to end the
    // slot without any intervening access (arguments have no StorageDead).
    pub(super) fn scope_drops(&self, proofs: &mut [Proven]) {
        for p in proofs {
            let Fact::Drop {
                place,
                decision: DropDecision::Direct,
                scope_resource,
                temporary: false,
                flag: false,
                ..
            } = &mut p.fact
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            let Some(TerminatorKind::Drop {
                place: q,
                replace: false,
                target,
                ..
            }) = self.term(at)
            else {
                continue;
            };
            let Some(l) = q.as_local() else { continue };
            if place.id != PlaceId::local(l)
                || !self.names.contains_key(&l)
                || self.mir[at.block].is_cleanup
            {
                continue;
            }
            let mut cursor = target.start_location();
            let mut checked = false;
            for _ in 0..self.next.len() {
                if self.uses.storage.contains(&(l, cursor))
                    || matches!(self.term(cursor), Some(TerminatorKind::Return))
                {
                    checked = true;
                    break;
                }
                if self
                    .uses
                    .touches
                    .get(&l)
                    .is_some_and(|s| s.contains(&cursor))
                {
                    break;
                }
                let Some([next]) = self.next.get(&cursor).map(Vec::as_slice) else {
                    break;
                };
                cursor = *next;
            }
            if checked {
                *scope_resource = Some(self.resource_type(*q));
                p.evidence
                    .push_str(&format!("; no later access before {cursor:?}"));
            }
        }
    }
}
