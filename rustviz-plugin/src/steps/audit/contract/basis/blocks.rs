//! Find a place to start a statement by intersecting two sets of
//! bytes. The lexer supplies starts of lines outside tokens. The
//! typed syntax supplies the margins of complete items. Neither set
//! alone suffices, even in a block which emits no instructions.
//! For adjacent items on a row their shared margin supplies
//! exactly one byte, just past the first item's final token.
use super::*;
use written::{Enclosure, Expr, Form, FormatInput, Forwarding, Outgoing, Scope};
mod arms;
mod calls;
mod order;
use order::At;

pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    pub cut: Id,
    pub inline: Option<usize>,
}

#[derive(Default)]
pub(super) struct Syntax {
    pub method_arity: BTreeMap<Id, usize>,
    pub turns: Vec<history::Turn>,
    pub closes: Vec<Close>,
    pub discards: Vec<(Site, Kind)>,
    pub slices: BTreeSet<Id>,
    pub recipients: BTreeMap<Id, Option<Id>>,
    pub breaks: Vec<Break>,
    pub forwarded: BTreeMap<Id, Vec<Forward>>,
}

struct Scan<'a> {
    file: &'a File,
    basis: &'a Basis<'a>,
    program: &'a declarations::Program,
    margins: Vec<(usize, usize)>,
    exits: BTreeMap<(usize, std::cmp::Reverse<usize>), Close>,
    operations: std::iter::Enumerate<std::slice::Iter<'a, Event>>,
    front: Id,
    temporary: Option<Id>,
    next_temporary: Slot,
    result: Syntax,
}

impl Basis<'_> {
    pub(super) fn syntax(&self, file: &File, program: &declarations::Program) -> Result<Syntax> {
        ensure!(
            self.positions.len() == self.events.len() && self.positions.is_sorted(),
            "missing or unordered positions"
        );
        let mut scan = Scan {
            file,
            basis: self,
            program,
            margins: vec![],
            exits: BTreeMap::new(),
            operations: self.events.iter().enumerate(),
            front: 0,
            temporary: None,
            next_temporary: self.f.bindings.len(),
            result: Syntax::default(),
        };
        for slot in 0..self.f.parameters {
            scan.need(At::Enter(slot))?;
        }
        let result = scan.scope(&self.f.body, true, None)?;
        if self.f.result != Kind::UNIT || result.is_some() {
            let k = scan.need(At::Return)?;
            if reference(&self.f.result) {
                scan.deliver(result, k)?;
            }
        }
        ensure!(scan.temporary.is_none(), "undiscarded temporary");
        ensure!(scan.next().is_none(), "extra operation on selected way");
        ensure!(
            scan.result.turns.len() == self.via.len(),
            "extra choice in word"
        );
        scan.lines(file)?;
        scan.result.closes = scan.exits.into_values().collect();
        for block in &scan.result.closes {
            for pair in block.statements.windows(2) {
                let row = pair[0].last;
                if row == pair[1].first {
                    let p = pair[0].end;
                    ensure!(p <= pair[1].start, "overlapping item extents");
                    scan.result.breaks.push(Break {
                        first: row,
                        last: row,
                        inline: Some(p),
                        cut: self.positions.partition_point(|&at| at <= p),
                    });
                }
            }
        }
        scan.result.breaks.sort_by_key(|g| (g.first, g.inline));
        Ok(scan.result)
    }
}

impl Scan<'_> {
    fn lines(&mut self, file: &File) -> Result<()> {
        // Inspect one token stream for the entire body, including
        // nested blocks. The newline must belong to whitespace.
        let body = self.basis.f.body.block;
        let text = fragment(file, body).context("missing body")?;
        self.margins.sort_unstable();
        let mut margins = self.margins.iter().copied().peekable();
        let mut end = body.start;
        let mut row = body.first;
        for token in tokenize(text, FrontmatterAllowed::No) {
            end += token.len as usize;
            while file.lines.get(row).is_some_and(|&p| p <= end) {
                let p = file.lines[row];
                row += 1;
                if token.kind != K::Whitespace {
                    continue;
                }
                while margins.next_if(|&(_, to)| to < p).is_some() {}
                let Some(&(from, _)) = margins.peek() else {
                    return Ok(());
                };
                if p <= from {
                    continue;
                }
                let cut = self.basis.positions.partition_point(|&point| point < p);
                if let Some(prev) = self.result.breaks.last_mut() {
                    if prev.last + 1 == row && prev.cut == cut && file.lines[prev.last - 1] > from {
                        prev.last = row;
                        continue;
                    }
                }
                self.result.breaks.push(Break {
                    first: row,
                    last: row,
                    inline: None,
                    cut,
                });
            }
        }
        Ok(())
    }

    // A test introduces a frame before we visit the selected
    // body. On success that frame ends after the nested blocks.
    // On failure it ends before we even reach the other arm.
    // Order the frames by their actual boundaries in the text.
    fn close(&mut self, frame: Close) -> Result<()> {
        let s = frame.block;
        ensure!(
            self.exits
                .insert((s.end, std::cmp::Reverse(s.start)), frame)
                .is_none(),
            "repeated frame"
        );
        Ok(())
    }

    // One brace can close both the pattern and the temporary
    // it inspected. Include the effects of inner frames only.
    fn end_of_frame(&self, block: Site) -> Id {
        let positions = self.basis.positions;
        let mut i = positions.partition_point(|&p| p < block.end);
        while positions.get(i) == Some(&block.end) {
            if let Action::Retire { slot }
            | Action::Drop {
                cause: Cause::Exit(slot),
                ..
            } = self.basis.events[i].action
            {
                let outer = self.basis.f.bindings[slot].scope;
                if outer.start < block.start && outer.end == block.end {
                    break;
                }
            }
            i += 1;
        }
        i
    }

    fn unpack(
        &mut self,
        plan: &written::Unpack,
        declared: Site,
        scope: Site,
    ) -> Result<Vec<usize>> {
        let f = self.basis.f;
        ensure!(
            plan.mention.is_some() == plan.bindings.is_empty(),
            "missing pattern"
        );
        let mut slots = Vec::new();
        if let Some(pattern) = plan.mention {
            self.need(At::Mention(plan.subject, pattern))?;
        }
        for part in &plan.bindings {
            let slot = part.slot;
            let b = &f.bindings[slot];
            ensure!(
                b.declared == declared
                    && b.scope == scope
                    && part.input.ty == b.ty
                    && (plan.subject.arrival.is_some() || b.token.end <= plan.subject.token.start)
                    && part.input.ungrouped == plan.subject.date()
                    && matches!(part.input.form,
                                    Form::Read{source,..}|Form::Load{source,..}|Form::Share{source,..}
                                    |Form::Borrow{source,forward:None,..} if source==plan.subject.supplying(b.token)),
                "wrong pattern declaration"
            );
            slots.push(slot);
            let supply = self
                .expression(&part.input)?
                .context("absent pattern supply")?;
            let id = self.need(At::Write(
                written::Place::named(slot, b.token),
                part.input.site,
            ))?;
            ensure!(
                matches!(self.basis.events[id].action,Action::Write{input:Input::From(k),..} if k==supply)
                    && self.basis.events[id].row == self.basis.events[supply].row,
                "wrong pattern delivery"
            );
            if reference(&b.ty) {
                self.deliver(Some(supply), id)?;
            }
        }
        Ok(slots)
    }
    fn scope(&mut self, scope: &Scope, outer: bool, delay: Option<Site>) -> Result<Option<Id>> {
        let block = scope.block;
        let f = self.basis.f;
        let mut slots = if outer {
            (0..f.parameters).collect()
        } else {
            Vec::new()
        };
        let mut statements = Vec::new();
        let mut from = block.start + 1;
        for s in &scope.statements {
            self.margins.push((from, s.site.start));
            statements.push(s.site);
            from = s.complete.end;
            match &s.action {
                written::Action::Unpack(plan) => {
                    ensure!(
                        plan.subject.arrival.is_none()
                            && s.site.start <= plan.subject.token.start
                            && plan.subject.token.end <= s.site.end,
                        "pattern subject outside declaration"
                    );
                    slots.extend(self.unpack(plan, s.site, block)?);
                }
                written::Action::Let { slot, value } => {
                    let b = &f.bindings[*slot];
                    ensure!(b.declared == s.site, "different declaration extent");
                    slots.push(*slot);
                    if let Some(e) = value {
                        let supplied = self.expression(e)?;
                        let installed =
                            self.need(At::Write(written::Place::named(*slot, b.token), e.site))?;
                        // A simple let receives the value directly. A
                        // surrounding group can still delay inspection.
                        if matches!(
                            e.form,
                            Form::Read { .. }
                                | Form::Share { .. }
                                | Form::Borrow { .. }
                                | Form::Call { .. }
                                | Form::Element(_)
                                | Form::Load { .. }
                        ) {
                            let source = supplied.context("direct receipt without a supplier")?;
                            ensure!(
                                matches!(self.basis.events[installed].action, Action::Write { input: Input::From(id), .. } if id == source)
                                    && self.basis.events[source].row
                                        == self.basis.events[installed].row,
                                "wrong direct receipt"
                            );
                        }
                        if reference(&b.ty) || matches!(e.form, Form::Element(_)) {
                            self.deliver(supplied, installed)?;
                        }
                        if reference(&b.ty) {
                            let id = self.need(At::Inspect(*slot))?;
                            ensure!(
                                self.basis.events[id].row == e.site.last,
                                "inspection before the end of the initializer"
                            );
                        }
                    } else {
                        self.need(At::Empty(*slot))?;
                    }
                }
                written::Action::Evaluate(e) => {
                    let result = self.expression(e)?;
                    self.recipient(result, None)?;
                    let discarded = if let Some(owner) = self.temporary.take() {
                        ensure!(e.ty == Kind::UNIT, "borrowed temporary outside statement");
                        Some((owner, Kind::STRING))
                    } else if whole(&e.ty) || matches!(e.ty, Kind::Mutable(_)) {
                        Some((result.context("missing statement result")?, e.ty.clone()))
                    } else {
                        None
                    };
                    if let Some((value, ty)) = discarded {
                        let destroy = drops(&ty);
                        let at = self
                            .need(At::Discard { value, destroy })
                            .context("result without a consumer")?;
                        ensure!(
                            self.basis.positions[at] == s.site.end
                                && self.basis.events[at].row == s.site.last,
                            "wrong end of discarded result"
                        );
                        self.next_temporary += usize::from(destroy);
                        self.result.discards.push((s.site, ty));
                    }
                }
            }
        }
        let mut terminal = false;
        let mut result = None;
        if let Some(e) = &scope.tail {
            let site = match scope.enclosure.context("unlocated tail")? {
                Enclosure::Terminal { statement, .. } => {
                    terminal = true;
                    statement
                }
                Enclosure::TailStatement(s) => s,
            };
            self.margins.push((from, site.start));
            statements.push(site);
            from = site.end;
            let delivery = delay.or_else(|| scope.outgoing.map(|_| block));
            result = self.delivered(e, delivery)?;
        }
        // The final edit can terminate a unit tail with a semicolon.
        // There is no reachable edit after an explicit return.
        if !terminal && scope.tail.as_ref().is_none_or(|e| e.ty == Kind::UNIT) {
            self.margins.push((from, block.end - 1));
        }
        ensure!(
            slots.iter().all(|&s| f.bindings[s].scope == block),
            "different declaration block"
        );
        let cut = self.basis.positions.partition_point(|&p| p < block.end);
        self.close(Close {
            arm: false,
            block,
            statements,
            cut,
            slots,
            outer,
        })?;
        if let Some(Outgoing::Reborrow(step)) = scope.outgoing {
            // A function's final reborrow is part of delivering
            // the operand, before Return. In an inner block the
            // adjustment follows its closing operations.
            self.adjust(result, step, if outer { self.front } else { cut })?;
        }
        Ok(result)
    }

    // The operation producing a result is needed at a test or
    // adjustment. Constants have no operation, including the unit of
    // an assignment. No value or slot state is evaluated here.
    fn expression(&mut self, e: &Expr) -> Result<Option<Id>> {
        self.delivered(e, None)
    }

    // A delayed address is received at the outermost adjustment,
    // or at a separate assignment. The other statements in a block
    // still have their own destinations.
    fn delivered(&mut self, e: &Expr, delay: Option<Site>) -> Result<Option<Id>> {
        let value = match &e.form {
            Form::Block(b) => return self.scope(b, false, delay),
            Form::Choose {
                setup,
                test,
                arms,
                negated,
                outgoing,
            } => {
                if let Some(s) = setup {
                    let b = &self.basis.f.bindings[s.slot];
                    let token = written::Place::named(s.slot, b.token);
                    ensure!(
                        b.subject == Some(test.site)
                            && b.declared == test.site
                            && s.input.site == test.site
                            && b.ty == s.input.ty
                            && b.scope.start
                                == match arms[0].label {
                                    history::Label::Let { pattern, .. } =>
                                        self.file
                                            .keyword(e.ungrouped.start, pattern.start, "let")
                                            .context("missing let")?
                                            .start,
                                    _ => e.site.start,
                                }
                            && match &s.input.form {
                                Form::Borrow { forward: None, .. } | Form::Share { .. } =>
                                    !b.mutable
                                        && b.ty.is_reference()
                                        && matches!(test.form,Form::Load{source,field:None} if source==token),
                                Form::Call { .. } | Form::Build { .. } =>
                                    b.mutable
                                        && !b.ty.is_reference()
                                        && test.ty == b.ty
                                        && matches!(test.form,Form::Read{source,field:None} if source==token),
                                _ => false,
                            },
                        "wrong subject slot"
                    );
                    let supplied = self.expression(&s.input)?;
                    let k = self.need(At::Write(token, s.input.site))?;
                    self.deliver(supplied, k)?;
                    let cut = self.end_of_frame(b.scope);
                    self.close(Close {
                        arm: true,
                        outer: false,
                        block: b.scope,
                        slots: vec![s.slot],
                        cut,
                        statements: vec![],
                    })?;
                }
                return self.select(
                    e,
                    test,
                    negated.unwrap_or(test.site),
                    arms,
                    *outgoing,
                    delay,
                );
            }
            Form::Arm { plan, scope, body } => {
                ensure!(
                    scope.end == body.site.end && scope.start < body.site.start,
                    "different arm extent"
                );
                let slots = self.unpack(plan, plan.subject.arrival.unwrap_or(*scope), *scope)?;
                let result = self.delivered(body, delay)?;
                if !slots.is_empty() {
                    let cut = self.end_of_frame(*scope);
                    self.close(Close {
                        block: *scope,
                        statements: vec![],
                        cut,
                        slots,
                        outer: false,
                        arm: true,
                    })?;
                }
                return Ok(result);
            }
            Form::Borrow {
                source,
                field,
                access,
                forward,
            } => {
                let id = self.address(*source, field.as_ref(), *access, source.date().first)?;
                if let Some(step) = forward {
                    self.adjust(Some(id), *step, id + 1)?;
                }
                id
            }
            Form::Read { source, field } | Form::Share { source, field } => {
                let k = self.need(At::Read(*source))?;
                ensure!(
                    self.basis.events[k].row == source.date().first,
                    "wrong read date"
                );
                ensure!(
                    matches!(&self.basis.events[k].action, Action::Read{mode,field:actual,..}
                    if actual==field && matches!(mode,Mode::Share)==matches!(e.form, Form::Share{..})),
                    "wrong read or projected address"
                );
                k
            }
            Form::Element(call) => return self.expression(call),
            Form::Slice(value) => {
                let k = self.expression(value)?.context("missing slice producer")?;
                ensure!(
                    e.ty == Kind::STR
                        && value.ty == Kind::Shared(Ground::String)
                        && self.result.slices.insert(k),
                    "wrong String adjustment"
                );
                k
            }
            Form::BorrowTemporary(value) => {
                let k = self.expression(value)?.context("missing temporary owner")?;
                ensure!(
                    self.temporary.replace(k).is_none() && value.ty == Kind::STRING,
                    "extra temporary owner"
                );
                let place = written::Place::named(self.next_temporary, e.site);
                let id = self.address(
                    place,
                    None,
                    history::Access::SHARED,
                    self.basis.events[k].row,
                )?;
                ensure!(
                    matches!(self.basis.events[id].action,Action::Borrow{receipt,..} if receipt==k),
                    "wrong temporary receipt"
                );
                id
            }
            Form::Load { source, field } => {
                let id = self.need(At::Load(*source, e.ungrouped.end))?;
                ensure!(
                    matches!(&self.basis.events[id].action, Action::Load { field:actual,implicit:false,.. } if actual==field),
                    "wrong load"
                );
                ensure!(
                    self.basis.events[id].row == e.ungrouped.last,
                    "wrong dereference row"
                );
                id
            }
            Form::Build { fields, .. } => {
                for field in fields {
                    self.expression(&field.value)?;
                }
                self.need(At::Build(e.site))?
            }
            Form::Calculate { args, .. } => {
                for arg in args {
                    self.expression(arg)?;
                }
                self.need(At::Compute(e.site))?
            }
            Form::Call { .. } => self.application(e)?,
            Form::Update { target, value, op } => {
                ensure!(value.site.end == e.ungrouped.end, "incomplete update");
                let right = self.operand(value)?;
                let read =
                    self.need(if matches!(target.path, written::TargetPath::Through(_)) {
                        At::Load(target.place, target.place.token.end)
                    } else {
                        At::Read(target.place)
                    })?;
                ensure!(
                    self.basis.events[read].row == value.site.last,
                    "early read of update target"
                );
                use written::TargetPath::*;
                ensure!(
                    match (&target.path, &self.basis.events[read].action) {
                        (
                            Binding,
                            Action::Read {
                                field: None,
                                mode: Mode::Update,
                                ..
                            },
                        ) => true,
                        (
                            Through(field),
                            Action::Load {
                                field: actual,
                                implicit: true,
                                ..
                            },
                        ) => field == actual,
                        (
                            Field(field),
                            Action::Read {
                                field: Some(actual),
                                mode: Mode::Update,
                                ..
                            },
                        ) => field == actual,
                        _ => false,
                    },
                    "wrong update place"
                );
                let operation = self.need(At::Compute(e.site))?;
                let installed = self.store(target, value.site)?;
                ensure!(
                    matches!(&self.basis.events[operation].action,
                    Action::Compute { operator, args, .. }
                    if operator == op && args.as_slice() == [Input::From(read), self.input(right)]),
                    "wrong update operands"
                );
                ensure!(
                    matches!(&self.basis.events[installed].action,
                    Action::Write { input, .. } | Action::Store { input, .. }|Action::WriteField{input,..}
                    if *input == Input::Computed(operation)),
                    "wrong update result"
                );
                return Ok(None);
            }
            Form::Assign { target, value, rhs } => {
                ensure!(
                    rhs.end == e.ungrouped.end
                        && rhs.start <= value.site.start
                        && rhs.end >= value.site.end,
                    "incomplete right operand"
                );
                let supplied = if matches!(value.form, Form::Choose { .. }) && reference(&value.ty)
                {
                    self.delivered(value, Some(value.site))?
                } else {
                    self.operand(value)?
                };
                let installed = self.store(target, *rhs)?;
                if reference(&value.ty) || matches!(value.form, Form::Element(_)) {
                    self.deliver(supplied, installed)?;
                } else {
                    let (Action::Write { input, .. }
                    | Action::Store { input, .. }
                    | Action::WriteField { input, .. }) = &self.basis.events[installed].action
                    else {
                        bail!("missing assignment")
                    };
                    ensure!(*input == self.input(supplied), "wrong assignment supplier");
                }
                return Ok(None);
            }
            Form::Format {
                path,
                definition,
                args,
                format,
            } => {
                let mut actual = Vec::with_capacity(args.len());
                let mut packed = false;
                for (arg, at) in format_sites(args, e.ungrouped) {
                    let k = match arg {
                        FormatInput::Address { source, field } => {
                            let binding = &self.basis.f.bindings[source.slot];
                            packed |= field.is_some() && binding.members.is_empty();
                            self.address(
                                *source,
                                field.as_ref(),
                                history::Access {
                                    kind: history::BorrowKind::Shared,
                                    through: field.is_some() && reference(&binding.ty),
                                },
                                at.last,
                            )?
                        }
                        FormatInput::Scalar(x) => {
                            ensure!(!packed, "packed field loan before computed input");
                            ensure!(
                                scalar(&x.ty) && matches!(x.form, Form::Call { .. }),
                                "wrong format result"
                            );
                            self.expression(x)?.context("missing scalar producer")?
                        }
                    };
                    ensure!(
                        self.basis.positions[k] == at.end,
                        "wrong format operand position"
                    );
                    actual.push(Input::From(k));
                }
                if !args.is_empty() {
                    let i = self.need(At::Complete)?;
                    ensure!(
                        self.basis.events[i].row == e.ungrouped.last
                            && self.basis.positions[i] == e.site.end,
                        "wrong format completion"
                    );
                }
                let k = self.need(At::Call(*path))?;
                ensure!(
                    self.basis.positions[k] == e.site.end
                        && matches!(&self.basis.events[k].action,Action::Call{path:_,definition:name,args:inputs,result,requires,slice_of:None,range:None,format:Some(read)}
                    if name==definition && inputs==&actual && *result==e.ty && requires.is_empty() && read==format),
                    "wrong formatting call"
                );
                k
            }
            Form::Literal(_) => return Ok(None),
        };
        Ok(Some(value))
    }

    fn address(
        &mut self,
        name: written::Place,
        member: Option<&history::Selection>,
        kind: history::Access,
        dot: usize,
    ) -> Result<Id> {
        let id = self.need(
            if kind.through && matches!(self.basis.f.bindings[name.slot].ty, Kind::Shared(_)) {
                At::Read(name)
            } else {
                At::Address(name)
            },
        )?;
        let event = &self.basis.events[id];
        let ignored =
            kind.through && matches!(self.basis.f.bindings[name.slot].ty, Kind::Shared(_));
        let correct = match &event.action {
            Action::Borrow {
                source,
                field,
                access,
                ..
            } => !ignored && *source == name && field.as_ref() == member && *access == kind,
            Action::Read {
                source,
                field,
                mode: history::Mode::Share,
                ..
            } => {
                ignored
                    && kind.kind == history::BorrowKind::Shared
                    && *source == name
                    && field.as_ref() == member
            }
            _ => false,
        };
        ensure!(correct && event.row == dot, "wrong address or borrow dot");
        Ok(id)
    }

    fn adjust(&mut self, id: Option<Id>, step: Forwarding, cut: Id) -> Result<()> {
        let id = id.context("missing adjusted operand")?;
        ensure!(id < cut, "adjustment before operand");
        let Forwarding { kind, storage } = step;
        self.result
            .forwarded
            .entry(id)
            .or_default()
            .push(Forward { kind, storage, cut });
        Ok(())
    }
}
