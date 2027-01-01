//! Match the complete pre-elaboration skeleton, up to private local
//! and block numbering. Each block and declaration is opened once.
//! Repeated edges must name the very same block.
use super::*;
use mir::{Place, UnwindAction as U};
use rustc_middle::ty::{self, Ty};
use rustc_span::Span;

struct Reader<'a, 'tcx> {
    file: &'a File,
    body: &'a Body<'tcx>,
    outline: &'a outline::Outline,
    locals: BTreeSet<Local>,
    blocks: BTreeSet<BasicBlock>,
    at: Location,
    schedule: Schedule,
}

fn same(p: Place<'_>, l: Local) -> bool {
    p.as_local() == Some(l)
}

fn last(site: Site) -> Site {
    Site {
        first: site.last,
        start: site.end - 1,
        ..site
    }
}

impl<'a, 'tcx> Reader<'a, 'tcx> {
    fn origin(&self, at: Span, expected: Site, generated: bool) -> Result<()> {
        ensure!(
            self.file.site(at) == Some(expected)
                && if generated {
                    at.ctxt() == self.outline.context
                } else {
                    !at.from_expansion()
                },
            "wrong source at {:?}: {at:?} expected {expected:?}, generated {generated}",
            self.at
        );
        Ok(())
    }

    fn begin(&mut self, bb: BasicBlock, cleanup: bool) -> Result<()> {
        ensure!(
            self.body[bb].is_cleanup == cleanup && self.blocks.insert(bb),
            "unexpected block {bb:?}"
        );
        self.at = Location {
            block: bb,
            statement_index: 0,
        };
        Ok(())
    }

    fn cut(&mut self, p: Point) -> Result<()> {
        ensure!(
            self.schedule.cuts.insert(self.at, p).is_none(),
            "coincident cuts"
        );
        Ok(())
    }

    fn statement(&mut self, site: Site, generated: bool) -> Result<&'a S<'tcx>> {
        let stmt = self.body[self.at.block]
            .statements
            .get(self.at.statement_index)
            .with_context(|| format!("expected instruction at {:?}", self.at))?;
        self.origin(stmt.source_info.span, site, generated)?;
        self.at.statement_index += 1;
        Ok(&stmt.kind)
    }

    fn term(&self, site: Site) -> Result<&'a T<'tcx>> {
        let block = &self.body[self.at.block];
        ensure!(
            self.at.statement_index == block.statements.len(),
            "extra work at {:?}",
            self.at
        );
        self.origin(block.terminator().source_info.span, site, false)?;
        Ok(&block.terminator().kind)
    }

    fn private(
        &mut self,
        local: Local,
        ty: Ty<'tcx>,
        mutable: bool,
        site: Site,
        generated: bool,
    ) -> Result<()> {
        let decl = &self.body.local_decls[local];
        ensure!(
            self.locals.insert(local)
                && !decl.is_user_variable()
                && decl.ty == ty
                && decl.mutability.is_mut() == mutable,
            "wrong scratch {local:?} at {:?}",
            self.at
        );
        self.origin(decl.source_info.span, site, generated)
    }

    fn live(&mut self, ty: Ty<'tcx>, mutable: bool, site: Site, generated: bool) -> Result<Local> {
        let S::StorageLive(local) = *self.statement(site, generated)? else {
            bail!("missing Live")
        };
        self.private(local, ty, mutable, site, generated)?;
        Ok(local)
    }

    fn dead(&mut self, l: Local, site: Site, generated: bool) -> Result<()> {
        ensure!(
            matches!(self.statement(site, generated)?, S::StorageDead(t) if *t == l),
            "wrong Dead {l:?}"
        );
        Ok(())
    }

    fn assign(&mut self, site: Site, generated: bool) -> Result<(Local, &'a Operand<'tcx>)> {
        let S::Assign(a) = self.statement(site, generated)? else {
            bail!("missing assignment")
        };
        let Rvalue::Use(op) = &a.1 else {
            bail!("expected operand")
        };
        Ok((a.0.as_local().context("projected assignment")?, op))
    }

    fn unit(&mut self, site: Site, generated: bool) -> Result<Local> {
        let (l, v) = self.assign(site, generated)?;
        ensure!(
            matches!(v, Operand::Constant(c) if c.const_.ty().is_unit()),
            "expected ()"
        );
        Ok(l)
    }

    fn transfer(&mut self, from: Local, to: Local, site: Site) -> Result<()> {
        let (l, v) = self.assign(site, false)?;
        ensure!(
            to == l && matches!(v, Operand::Move(p) if same(*p,from)),
            "wrong move"
        );
        Ok(())
    }

    fn call(
        &mut self,
        i: usize,
        dest: Local,
        argument: Option<Local>,
    ) -> Result<(BasicBlock, BasicBlock)> {
        let action = &self.outline.syntax.actions[i];
        let T::Call {
            func: Operand::Constant(f),
            args,
            destination,
            target: Some(next),
            unwind: U::Cleanup(unwind),
            call_source: mir::CallSource::Normal,
            fn_span,
        } = self.term(action.call)?
        else {
            bail!("wrong call at {:?}", self.at)
        };
        let ty::FnDef(id, params) = *f.const_.ty().kind() else {
            bail!("helper type")
        };
        self.origin(f.span, action.helper, false)?;
        self.origin(*fn_span, action.call, false)?;
        ensure!(
            id == self.outline.definitions[i] && params.is_empty() && same(*destination, dest),
            "wrong callee or destination"
        );
        match (argument, &**args) {
            (None, []) => (),
            (Some(l), [arg]) => {
                self.origin(arg.span, action.variable, false)?;
                ensure!(
                    matches!(arg.node, Operand::Move(p) if same(p,l)),
                    "call argument"
                );
            }
            _ => bail!("call arity"),
        }
        self.schedule.calls.insert(self.at.block, i);
        Ok((*next, *unwind))
    }

    fn candidate(&mut self, local: Local, site: Site, replacing: bool) -> Result<(BasicBlock, U)> {
        let T::Drop {
            place,
            target,
            unwind,
            replace,
            drop: None,
            async_fut: None,
        } = *self.term(site)?
        else {
            bail!("missing drop at {:?}", self.at)
        };
        ensure!(
            same(place, local) && replace == replacing,
            "wrong candidate"
        );
        if !self.body[self.at.block].is_cleanup {
            self.schedule.drops.insert(self.at.block);
        }
        Ok((target, unwind))
    }

    fn cleanup(&mut self, local: Local, site: Site, target: BasicBlock) -> Result<()> {
        ensure!(
            self.candidate(local, site, false)?
                == (target, U::Terminate(mir::UnwindTerminateReason::InCleanup)),
            "cleanup ladder"
        );
        Ok(())
    }

    fn action(&mut self, i: usize, s: Local, cold: BasicBlock, unit: Ty<'tcx>) -> Result<()> {
        let a = &self.outline.syntax.actions[i];
        let string = self.body.local_decls[s].ty;
        let end = last(a.call);
        match a.kind {
            Operation::Replace => {
                let temp = self.live(string, true, a.call, false)?;
                let (replace, on_error) = self.call(i, temp, None)?;
                ensure!(on_error == cold, "replacement call unwind");
                self.begin(replace, false)?;
                let (put, U::Cleanup(clean)) = self.candidate(s, a.variable, true)? else {
                    bail!("missing replacement cleanup")
                };
                self.begin(clean, true)?;
                self.transfer(temp, s, a.variable)?;
                self.cleanup(temp, end, cold)?;
                self.begin(put, false)?;
                self.schedule.stores.insert(self.at, i);
                self.transfer(temp, s, a.variable)?;
                let (done, unwind) = self.candidate(temp, end, false)?;
                ensure!(unwind == U::Cleanup(cold), "scratch unwind");
                self.begin(done, false)?;
                self.dead(temp, end, false)?;
            }
            Operation::Take => {
                let v = self.live(unit, false, a.call, false)?;
                let w = self.live(string, true, a.variable, false)?;
                self.schedule.moves.insert(self.at, i);
                self.transfer(s, w, a.variable)?;
                let (done, clean) = self.call(i, v, Some(w))?;
                self.begin(clean, true)?;
                self.cleanup(w, end, cold)?;
                self.begin(done, false)?;
                self.dead(w, end, false)?;
                self.dead(v, last(a.statement), false)?;
            }
        }
        Ok(())
    }
}

pub(super) fn read<'tcx>(
    tcx: TyCtxt<'tcx>,
    file: &File,
    b: &Body<'tcx>,
    out: &outline::Outline,
) -> Result<Schedule> {
    let unit = tcx.types.unit;
    let c = Local::from_usize(1);
    let s = Local::from_usize(2);
    let result = mir::RETURN_PLACE;
    let syn = &out.syntax;
    let expr = syn.expression;
    let closing = last(syn.outer);
    let end = last(syn.body);
    let function = file
        .written(b.span)
        .map_err(|_| anyhow::anyhow!("function span"))?;
    ensure!(
        b.arg_count == 2
            && b.var_debug_info.len() == 2
            && b.return_ty().is_unit()
            && b.local_decls[c].ty.is_bool()
            && !b.local_decls[c].mutability.is_mut()
            && b.local_decls[s].mutability.is_mut()
            && lowered::classify(tcx, file, b.local_decls[s].ty, b.span) == Ok(Kind::STRING),
        "roots"
    );
    let env = ty::TypingEnv::post_analysis(tcx, b.source.def_id());
    for l in [c, s] {
        let ty = b.local_decls[l].ty;
        ensure!(
            ty.needs_drop(tcx, env) == (l == s)
                && tcx.type_is_copy_modulo_regions(env, ty) == (l == c),
            "slot traits"
        );
        let name = &out.names[l.index() - 1];
        let mut vars = b
            .var_debug_info
            .iter()
            .filter(|v| matches!(v.value, mir::VarDebugInfoContents::Place(p) if same(p,l)));
        let v = vars.next().context("missing parameter")?;
        ensure!(
            vars.next().is_none()
                && v.composite.is_none()
                && v.name.as_str() == name.name
                && file.token(v.source_info.span, false) == Ok(name.token)
                && !b.local_decls[l].source_info.span.from_expansion(),
            "parameter identity"
        );
    }
    let mut r = Reader {
        file,
        body: b,
        outline: out,
        locals: BTreeSet::from([result, c, s]),
        blocks: BTreeSet::new(),
        at: Location::START,
        schedule: Schedule::default(),
    };
    r.begin(mir::START_BLOCK, false)?;
    r.cut(Point::Before)?;
    let u = if expr == syn.statement {
        result
    } else {
        r.live(unit, false, expr, false)?
    };
    let T::Goto { target: header } = *r.term(expr)? else {
        bail!("entry")
    };
    r.schedule.choices.insert((r.at.block, header), Leg::Entry);
    r.begin(header, false)?;
    r.cut(Point::Test)?;
    let T::FalseUnwind {
        real_target: test,
        unwind: U::Cleanup(cold),
    } = *r.term(expr)?
    else {
        bail!("loop header")
    };
    r.begin(test, false)?;
    let q = r.live(tcx.types.bool, true, syn.test, false)?;
    let (dst, v) = r.assign(syn.test, false)?;
    ensure!(
        dst == q && matches!(v,Operand::Copy(p) if same(*p,c)),
        "test copy"
    );
    let T::SwitchInt {
        discr: Operand::Move(p),
        targets,
    } = r.term(syn.test)?
    else {
        bail!("test switch")
    };
    let Some((0, leave, enter)) = targets.as_static_if() else {
        bail!("test outcomes")
    };
    ensure!(same(*p, q), "wrong test");
    r.schedule.choices.insert((test, enter), Leg::Enter);
    r.schedule.choices.insert((test, leave), Leg::Leave);
    r.begin(enter, false)?;
    r.cut(Point::Body(0))?;
    for i in 0..syn.actions.len() {
        r.action(i, s, cold, unit)?;
        r.cut(Point::Body(i + 1))?;
    }
    // A private () written on each return to the header. Its only
    // occurrence is this write. It has no operand waiting to consume it.
    r.schedule.body_unit = Some(r.at);
    let d = r.unit(syn.body, false)?;
    r.private(d, unit, true, function, false)?;
    r.dead(q, end, true)?;
    ensure!(
        matches!(r.term(expr)?, T::Goto { target } if *target == header),
        "wrong back edge"
    );
    r.schedule.choices.insert((r.at.block, header), Leg::Back);
    r.begin(leave, false)?;
    let z = r.live(unit, false, expr, true)?;
    ensure!(r.unit(expr, true)? == u, "wrong unit destination");
    r.dead(z, end, true)?;
    r.dead(q, end, true)?;
    if u != result {
        r.dead(u, last(syn.statement), false)?;
        ensure!(r.unit(syn.outer, false)? == result, "outward unit");
    }
    r.cut(Point::After)?;
    let (done, U::Cleanup(resume)) = r.candidate(s, closing, false)? else {
        bail!("exit drop")
    };
    r.begin(done, false)?;
    let tail = file
        .range(syn.outer.end, syn.outer.end)
        .context("return span")?;
    ensure!(matches!(r.term(tail)?, T::Return), "return");
    r.begin(cold, true)?;
    r.cleanup(s, closing, resume)?;
    r.begin(resume, true)?;
    ensure!(matches!(r.term(function)?, T::UnwindResume), "resume");
    ensure!(r.blocks.len() == b.basic_blocks.len(), "detached block");
    // The two never destinations are interchangeable. All other
    // locals, and every occurrence, have already been consumed.
    for (l, decl) in b.local_decls.iter_enumerated() {
        if !r.locals.contains(&l) {
            ensure!(
                decl.ty.is_never() && decl.mutability.is_mut() && !decl.is_user_variable(),
                "extra local"
            );
            r.origin(decl.source_info.span, expr, true)?;
        }
    }
    ensure!(
        b.local_decls.len() == r.locals.len() + 2,
        "coercion destinations"
    );
    Ok(r.schedule)
}
