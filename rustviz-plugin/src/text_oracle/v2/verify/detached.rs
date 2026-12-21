//! The diagram intentionally omits some bodies. For a hidden
//! function, state its parameter drop at a proven call of that exact
//! DefId. A closure's own operations belong to the closure body, never
//! to the enclosing invocation or construction of its future.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{
    def::DefKind, def_id::LocalDefId, CoroutineDesugaring, CoroutineKind, CoroutineSource,
};

impl<'tcx> Compiler<'_, 'tcx> {
    // Rust lowers an async parameter to a constructor operand and
    // a field in the coroutine's environment. Tie them by DefId and
    // aggregate index. The poll function has different arguments.
    pub(super) fn future_parameter(&self,input:Place<'tcx>)->Option<usize>{
        if input.local.index()!=1{return None}
        let [ProjectionElem::Field(field,_)]=&input.projection[..] else{return None};
        self.async_frame()?;
        let def=self.mir.source.def_id();
        let parent=self.tcx.local_parent(def.expect_local());
        let constructor=&crate::portable::get_body_with_borrowck_facts(self.tcx,parent).body;
        let mut fields=constructor.basic_blocks.iter().flat_map(|b|b.statements.iter()).filter_map(|s|{
            let StatementKind::Assign(a)=&s.kind else{return None};
            let Rvalue::Aggregate(kind,ops)=&a.1 else{return None};
            if a.0.as_local()!=Some(RETURN_PLACE) || !matches!(**kind,AggregateKind::Coroutine(id,_) if id==def){return None}
            let p=ops.iter().nth(field.index())?.place()?;
            let arg=p.as_local()?;
            constructor.args_iter().any(|l|l==arg).then_some(arg.index())
        });
        let parameter=fields.next()?;
        fields.next().is_none().then_some(parameter)
    }

    pub(super) fn async_frame(&self) -> Option<String> {
        let def = self.mir.source.def_id().as_local()?;
        if !matches!(
            self.tcx.coroutine_kind(def),
            Some(CoroutineKind::Desugared(
                CoroutineDesugaring::Async,
                CoroutineSource::Fn
            ))
        ) {
            return None;
        }
        let parent = self.tcx.local_parent(def).to_def_id();
        if !self.tcx.asyncness(parent).is_async() {
            return None;
        }
        Some(format!("{}’s future", self.tcx.opt_item_name(parent)?))
    }

    fn before_return(&self, at: Location) -> bool {
        if !self.reachable.contains(&at) {
            return false;
        }
        let mut work = vec![START_BLOCK.start_location()];
        let mut seen = BTreeSet::new();
        while let Some(x) = work.pop() {
            if x == at || !seen.insert(x) {
                continue;
            }
            if matches!(self.term(x), Some(TerminatorKind::Return)) {
                return false;
            }
            work.extend(
                self.next[&x]
                    .iter()
                    .copied()
                    .filter(|&n| self.real_edge(x, n)),
            );
        }
        true
    }

    pub(super) fn detached_drop(
        &self,
        w: &Unplaced,
        visible: &[LocalDefId],
        extra: &mut marks::Extra<'_>,
        at: Location,
        row: usize,
        fact: Fact,
        evidence: String,
        out: &mut Vec<Proven>,
    ) {
        let Fact::Drop {
            place,
            decision,
            scope_resource:None,
            block,
            temporary: false,
            flag: false,
            exit: None,
            leg: None,
        } = fact
        else {
            return;
        };
        if !matches!(
            decision,
            DropDecision::Direct
                | DropDecision::Runtime {
                    how: Lowering::Whole,
                    ..
                }
        ) || !place.id.projection.is_empty()
            || !self.before_return(at)
        {
            return;
        }
        let body = w.base.body.def_index();
        let mut add = |row: usize,
                       frame: String,
                       visit: Option<(u32, (u32, u32))>,
                       future: Option<(u32, (u32, u32), PlaceId, usize)>,
                       place: Named,
                       label: String| {
            let Some(node) = extra.reserve(body, at, row, "dot", "inside_drop", label) else {
                return;
            };
            let mut domain = w.base.clone();
            domain.witness = MarkWitness::Point(Cut::At(at));
            domain.mark = MarkRef::Operand(at);
            let evidence = format!(
                "{evidence}; body {body} before every normal return, {frame}, invocation {visit:?}"
            );
            let decision = DropDecision::Inside {
                frame,
                visit,
                future,
                operation: Box::new(match decision {
                    DropDecision::Direct => DropDecision::Direct,
                    DropDecision::Runtime {
                        ref retained,
                        entry,
                        ref tests,
                        ..
                    } => DropDecision::Runtime {
                        retained: retained.clone(),
                        entry,
                        tests: tests.clone(),
                        how: Lowering::Whole,
                        cleanup: None,
                    },
                    _ => unreachable!(),
                }),
            };
            let fact = Fact::Drop {
                place,
                decision,
                scope_resource:None,
                block,
                temporary: false,
                flag: false,
                exit: None,
                leg: None,
            };
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                fact,
                evidence,
                order: (0, 2, 0),
                arm: None,
                cue: None,
                route: vec![at],
                context: vec![Cut::At(at)],
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            });
        };
        let def = self.mir.source.def_id();
        if self.tcx.def_kind(def) == DefKind::Closure {
            let frame = if self.tcx.is_coroutine(def) {
                let Some(frame) = self.async_frame() else {
                    return;
                };
                frame
            } else {
                "the closure".into()
            };
            let label = format!("{frame} · {}", place.name);
            if self.tcx.is_coroutine(def) {
                let Some(parent)=def.as_local().map(|d|self.tcx.local_parent(d)) else{return};
                // Prove the complete link from a parameter of the
                // async fn into the coroutine slot and thence to
                // the local destroyed by this body.
                let Some(&[init])=self.definitions.get(&place.id.local).map(Vec::as_slice) else{return};
                let Some((assigned,Rvalue::Use(Operand::Move(input))))=self.assignment(init) else{return};
                if assigned.as_local()!=Some(place.id.local) || input.local.index()!=1
                    || self.exposed.contains(&place.id.local){return}
                let Some(parameter)=self.future_parameter(*input) else{return};
                for &id in visible {
                    let caller=&crate::portable::get_body_with_borrowck_facts(self.tcx,id).body;
                    for (bb,data) in traversal::preorder(caller){
                        let term=data.terminator();
                        let TerminatorKind::Call{func,args,destination,target:Some(_),..}=&term.kind else{continue};
                        if data.is_cleanup || !func.const_fn_def().is_some_and(|(f,_)|f==parent.to_def_id())
                            || !matches!(args.get(parameter-1).map(|arg|&arg.node),Some(Operand::Move(_))) {continue}
                        let Some(l)=destination.as_local() else{continue};
                        if !caller.local_decls[l].is_user_variable(){continue}
                        let link=(id.local_def_index.as_u32(),loc(caller.terminator_loc(bb)),PlaceId::new(self.tcx,*destination),parameter);
                        add(self.tcx.row_of(term.source_info.span.source_callsite()).0,frame.clone(),None,Some(link),place.clone(),label.clone());
                    }
                }
            }else{add(row, frame, None, None, place, label)}
            return;
        }
        if !matches!(self.tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn)
            || self.mir.spread_arg.is_some()
        {
            return;
        }
        let arg = place.id.local;
        if !self.mir.args_iter().any(|l| l == arg)
            || self.definitions.contains_key(&arg)
            || self.mir.local_decls[arg].mutability.is_mut()
            || self.exposed.contains(&arg)
        {
            return;
        }
        let Some(name) = self.tcx.opt_item_name(def) else {
            return;
        };
        let i = arg.index();
        for &id in visible {
            let caller = &crate::portable::get_body_with_borrowck_facts(self.tcx, id).body;
            for (bb, data) in traversal::preorder(caller) {
                let t = data.terminator();
                let TerminatorKind::Call {
                    func,
                    args,
                    target: Some(_),
                    ..
                } = &t.kind
                else {
                    continue;
                };
                if data.is_cleanup
                    || t.source_info.span.from_expansion()
                    || !func.const_fn_def().is_some_and(|(item, _)| item == def)
                    || args.len() != self.mir.arg_count
                    || !matches!(args[i - 1].node, Operand::Move(_))
                {
                    continue;
                }
                let point = caller.terminator_loc(bb);
                let mut q = place.clone();
                q.name = format!("parameter {i}");
                let row = self.tcx.row_of(t.source_info.span).0;
                add(
                    row,
                    name.to_string(),
                    Some((id.local_def_index.as_u32(), loc(point))),
                    None,
                    q,
                    format!("{name} · argument {i}"),
                );
            }
        }
    }
}
