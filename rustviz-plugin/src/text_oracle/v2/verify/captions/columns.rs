//! Use a checked header and a specific proven local on the same
//! drawing. Allow the identity of neither end of an arrow to come
//! from its lettering.
use super::*;

struct Entry {
    physical: String,
    printed: String,
    site: Site,
    proof: usize,
}

#[derive(Default)]
pub(in super::super) struct Columns {
    entries: BTreeMap<(u32, Local), Entry>,
    guards: BTreeMap<(u32, Local), Local>,
    copied_into: BTreeMap<(u32, Local), Vec<(String, Local)>>,
}

impl Columns {
    pub(in super::super) fn read(nodes: &[Node<'_, '_>], proofs: &[Proven], first: usize) -> Self {
        let mut columns = Self::default();
        for (i, p) in proofs.iter().enumerate().skip(first) {
            let Fact::Caption {
                label:
                    Label::Column {
                        place,
                        bracket: false,
                        declaration: Some(site),
                        ..
                    },
            } = &p.fact
            else {
                continue;
            };
            if !place.id.projection.is_empty() {
                continue;
            }
            let n = nodes[p.node];
            let (Some(physical), Some(printed)) = (n.attribute("data-rv-var"), n.text()) else {
                continue;
            };
            for guard in &site.guards {
                columns
                    .guards
                    .insert((p.domain.body.def_index(), guard.local), place.id.local);
            }
            columns.entries.insert(
                (p.domain.body.def_index(), place.id.local),
                Entry {
                    physical: physical.to_owned(),
                    printed: printed.to_owned(),
                    site: site.clone(),
                    proof: i,
                },
            );
        }
        if !columns.entries.is_empty() {
            columns.copies(&proofs[first..]);
        }
        columns
    }

    // An end arrow can leave the column of a tuple containing a copy
    // of the reference. The end sentence names the *original* receiver.
    // Join two independently checked facts at the same MIR read. LastUse
    // proves which definition supplied that read, and Copy proves the
    // destination. Neither one proves where the loan ends.
    fn copies(&mut self, proofs: &[Proven]) {
        let mut last = BTreeMap::new();
        for p in proofs {
            let Fact::LastUse { holder, definition } = &p.fact else {
                continue;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            let body = p.domain.body.def_index();
            if holder.ty == Category::SharedRef
                && holder.id.projection.is_empty()
                && self.entries.contains_key(&(body, holder.id.local))
            {
                last.insert((body, at, holder.id.local), definition);
            }
        }
        if last.is_empty() {
            return;
        }
        for p in proofs {
            let Fact::Copy {
                source,
                to: Destination::Place(dest),
                ..
            } = &p.fact
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                continue;
            };
            let body = p.domain.body.def_index();
            let Some(definition) = last.get(&(body, at, source.id.local)) else {
                continue;
            };
            if source.id.projection.is_empty()
                && source.ty == Category::SharedRef
                && dest.ty == Category::SharedRef
                && self.entries.contains_key(&(body, dest.id.local))
                && dest
                    .id
                    .projection
                    .iter()
                    .all(|f| matches!(f, crate::facts::EndProjection::Field(_)))
            {
                self.copied_into
                    .entry((body, source.id.local))
                    .or_default()
                    .push((definition.to_string(), dest.id.local));
            }
        }
    }

    // A loan's index and edge are checked by the caller. For a
    // qualified name insist on the physical key as well as the
    // unqualified label in the token. A disjoint column can have
    // exactly the same label.
    pub(in super::super) fn argument<'a>(
        &self,
        n: Node<'_, '_>,
        p: &'a Proven,
        key: &str,
        handle: &'a str,
    ) -> Option<&'a str> {
        let printed = handle.split(';').find_map(|e| e.strip_prefix(key))?;
        let original = Some(printed);
        if self.entries.is_empty() || n.attribute("data-rv-kind") != Some("arrow") {
            return original;
        }
        let (from, attr) = match key {
            "f=" => (true, "data-rv-var"),
            "t=" => (false, "data-rv-to"),
            _ => return original,
        };
        let place = match &p.fact {
            Fact::End { loan, .. } if from => loan.receiver.as_ref(),
            Fact::End { loan, .. } => Some(&loan.source),
            Fact::Borrow { loan, .. } | Fact::Reserve { loan, .. } if from => Some(&loan.source),
            Fact::Borrow { loan, .. } | Fact::Reserve { loan, .. } => loan.receiver.as_ref(),
            Fact::Signature { input, .. } if from => input.as_ref(),
            Fact::Signature { dest, .. } => Some(dest),
            Fact::Copy { source, .. } if from => Some(source),
            _ => None,
        };
        let Some(place) = place.filter(|q| q.id.projection.is_empty()) else {
            return original;
        };
        let Some(header) = self
            .entries
            .get(&(p.domain.body.def_index(), place.id.local))
        else {
            return original;
        };
        if !header.site.inline {
            return original;
        }
        let physical = n.attribute(attr)?;
        if printed != header.printed || place.name != header.site.name(&header.printed) {
            return None;
        }
        if physical != header.physical {
            let Fact::End { loan, .. } = &p.fact else {
                return None;
            };
            if !from
                || loan.kind != LoanKind::Shared
                || n.attribute("data-rv-loan")?.parse::<usize>().ok()? != loan.index?
            {
                return None;
            }
            let body = p.domain.body.def_index();
            let copies = self.copied_into.get(&(body, place.id.local))?;
            if !copies.iter().any(|(definition, dest)| {
                definition == &loan.issue
                    && self.entries.get(&(body, *dest)).is_some_and(|target| {
                        target.physical == physical && target.printed == printed
                    })
            }) {
                return None;
            }
        }
        Some(place.name.as_str())
    }

    // A single column reused in non-overlapping scopes never names
    // both ends of a transfer. Tie an extra short declaration sentence
    // to the already checked participant. Do not rewrite the action,
    // path, restriction or time of the event.
    pub(in super::super) fn describe(
        &self,
        nodes: &[Node<'_, '_>],
        proofs: &mut Vec<Proven>,
        first: usize,
    ) {
        if self.entries.values().any(|h| h.site.column.is_some()) {
            keep_branch_sides(nodes, proofs, first);
        }
        if self.guards.is_empty() && !self.entries.values().any(|entry| !entry.site.inline) {
            return;
        }
        // A copied loan needs its own heading on the original dot.
        // The emitter never shares those headings across clauses.
        let copied = receiver_order::copied_loans(nodes, proofs, first);
        let mut at = BTreeMap::<_, Vec<_>>::new();
        let mut copied_refs = BTreeMap::<_, BTreeSet<_>>::new();
        for p in &proofs[first..] {
            at.entry(p.node).or_default().push(p);
            // In an arm ending with a shared reference, MIR can copy
            // the local, end its storage, then borrow through the copy.
            // The checked handoff certifies both that read and the
            // exact reborrow that delivered it to the destination.
            let Fact::Handoff { delivery: d } = &p.fact else {
                continue;
            };
            let (
                Some(issue),
                ItemOrigin::Binding {
                    place,
                    mode: Pass::Copy,
                },
                Recipient::Binding { dest, .. },
            ) = (&d.reborrow, &d.origin, &d.destination)
            else {
                continue;
            };
            if d.source_side
                && d.mode == Pass::Copy
                && d.components.is_empty()
                && d.parcel.is_none()
                && !d.extracted
                && d.input.as_ref() == Some(&place.id)
                && place.ty == Category::SharedRef
                && dest.ty == Category::SharedRef
            {
                copied_refs
                    .entry((p.domain.body.def_index(), issue, &dest.id))
                    .or_default()
                    .insert(&place.id);
            }
        }
        let mut handled = BTreeSet::new();
        let mut added = Vec::new();
        for p in proofs.iter().skip(first) {
            let action = match &p.fact {
                Fact::Caption {
                    label: Label::Related { original, .. },
                } => &proofs[*original],
                _ => p,
            };
            let mut describe = |id: &PlaceId| {
                let body = action.domain.body.def_index();
                // A guard slot does not own the value. Its MIR binding
                // explicitly identifies the pattern that would own it.
                let (local, alias) = match &action.fact {
                    Fact::Borrow {
                        usage: Some(BorrowUse::Guard { slot, binding }),
                        ..
                    } if slot == id => {
                        let Some(&owner) = self.guards.get(&(body, slot.local)) else {
                            return;
                        };
                        (owner, Some(binding))
                    }
                    _ => (id.local, None),
                };
                let Some(header) = self.entries.get(&(body, local)) else {
                    return;
                };
                if (header.site.inline && alias.is_none())
                    || matches!(&action.fact, Fact::Access{place,..} if &place.id == id &&
                        place.name == header.site.qualified(&header.printed))
                    || !handled.insert((p.node, body, local))
                {
                    return;
                }
                let Fact::Caption {
                    label: Label::Column { place, hash, .. },
                } = &proofs[header.proof].fact
                else {
                    return;
                };
                // Preserve the ordered insertions into a shared hover.
                // A raised call has its own pointer and needs its own note.
                if shared_call(nodes, &proofs[first..], p, action) {
                    return;
                }
                let label = Label::Declaration {
                    alias: alias.filter(|_| header.site.inline).cloned(),
                    place: place.clone(),
                    hash: *hash,
                    site: header.site.clone(),
                };
                let mut proof = caption(&p.domain, p.node, label, START_BLOCK.start_location());
                proof.evidence = format!(
                    "same binding {:?} in body {body} as column {hash} and action {:?}",
                    place.id, p.domain.witness
                );
                proof.domain = p.domain.clone();
                proof.context = p.context.clone();
                proof.route = p.route.clone();
                proof.order = p.order;
                // Do not split an existing group which shares a path.
                // Keep the action proof and the complete cue intact.
                if !copied.contains(&p.node) {
                    share_path(&mut proof, p, &at[&p.node]);
                }
                added.push(proof);
            };
            for (carrier, _) in &action.execution.carriers {
                describe(&carrier.id)
            }
            match &action.fact {
                Fact::StorageEnd { place, .. }
                | Fact::CheckedUse { place, .. }
                | Fact::Drop { place, .. }
                | Fact::PartTaken { place, .. }
                | Fact::FieldsMoved { place, .. }
                | Fact::Join { place, .. }
                | Fact::ReferenceType { place }
                | Fact::NoPayload { place, .. }
                | Fact::CopyBehavior { subject: place, .. }
                | Fact::IndirectWrite { anchor: place, .. }
                | Fact::WriteThrough { dest: place, .. }
                | Fact::Caption {
                    label: Label::Preparing { place, .. },
                } => describe(&place.id),
                Fact::RegionEnd { certificate } => describe(&certificate.via.id),
                Fact::Relay { passed, mode, .. } => {
                    describe(passed);
                    if let RelayMode::Reborrow { source, .. } | RelayMode::Method { source, .. } =
                        mode
                    {
                        describe(&source.id)
                    }
                }
                Fact::Caption {
                    label: Label::Holding { place, .. },
                } if nodes[p.node].attribute("data-rv-kind") != Some("branch_line") => {
                    describe(&place.id)
                }
                Fact::Access {
                    place,
                    holder,
                    cleanup_holder,
                    ..
                } => {
                    for who in holder.iter().chain(cleanup_holder) {
                        describe(&who.id)
                    }
                    if self
                        .entries
                        .get(&(p.domain.body.def_index(), place.id.local))
                        .is_some_and(|h| {
                            h.site.column.is_some()
                                || place.name != format!("{} from L{}", h.printed, h.site.line)
                        })
                    {
                        describe(&place.id);
                    }
                }
                Fact::Copy { source, to, .. } | Fact::Move { source, to, .. } => {
                    describe(&source.id);
                    if let Destination::Place(target) = to {
                        describe(&target.id)
                    }
                }
                Fact::Consumed {
                    source, recipient, ..
                } => {
                    describe(&source.id);
                    if let Some(dest) = recipient {
                        describe(&dest.id)
                    }
                }
                Fact::TestRead { source } => describe(&source.id),
                Fact::Output { source, dest, .. }
                | Fact::Shadow {
                    prior: source,
                    dest,
                    ..
                } => {
                    describe(&source.id);
                    describe(&dest.id);
                }
                Fact::Store { dest, stored, .. } => {
                    describe(&dest.id);
                    if let Some(stored) = stored {
                        match &stored.source {
                            Supply::Binding(src) | Supply::Shared { through: src } => {
                                describe(&src.id)
                            }
                            Supply::Selection(s) => describe(&s.input.id),
                            Supply::Produced { .. } | Supply::Payload { .. } => {}
                        }
                    }
                }
                Fact::Signature {
                    dest,
                    input,
                    second,
                    ..
                } => {
                    describe(&dest.id);
                    if let Some(src) = input {
                        describe(&src.id)
                    }
                    if let Some((_, src)) = second {
                        describe(&src.id)
                    }
                }
                Fact::Result { dest, .. }
                | Fact::Constant { dest, .. }
                | Fact::Yielded { dest, .. }
                | Fact::Parameter { dest, .. } => describe(&dest.id),
                Fact::GuardView { binding, .. } => describe(&binding.id),
                Fact::LastUse { holder, .. }
                | Fact::DirectLimit { holder, .. }
                | Fact::CallerBoundary { holder, .. } => describe(&holder.id),
                Fact::Reserve { loan, .. }
                | Fact::Borrow { loan, .. }
                | Fact::End { loan, .. }
                | Fact::Duration { loan, .. }
                | Fact::MacroInput { loan, .. }
                | Fact::Activate { loan, .. }
                | Fact::HeldThrough { loan, .. } => {
                    describe(&loan.source.id);
                    if let (Fact::Borrow { .. }, Some(holder)) = (&action.fact, &loan.receiver) {
                        let key = (action.domain.body.def_index(), &loan.issue, &holder.id);
                        if loan.kind == LoanKind::Shared
                            && loan.source.id.projection.as_slice()
                                == [crate::facts::EndProjection::Deref]
                        {
                            if let Some(place) = copied_refs
                                .get(&key)
                                .filter(|set| set.len() == 1)
                                .and_then(|set| set.first())
                            {
                                describe(place);
                            }
                        }
                    }
                    for peer in loan.receiver.iter().chain(&loan.reborrow_through) {
                        describe(&peer.id)
                    }
                    match &action.fact {
                        Fact::End { operand, link, .. } => {
                            if let Some(EndOperand::Component { dest, .. }) = operand {
                                describe(&dest.id)
                            }
                            if let Some(
                                EndLink::Unused { holder, .. } | EndLink::Shared { holder, .. },
                            ) = link
                            {
                                describe(&holder.id)
                            }
                        }
                        Fact::Borrow {
                            usage: Some(BorrowUse::Guard { slot, .. }),
                            ..
                        } => describe(slot),
                        Fact::HeldThrough { holder, .. }
                        | Fact::Borrow {
                            usage: Some(BorrowUse::Returned { holder, .. }),
                            ..
                        } => describe(&holder.id),
                        _ => {}
                    }
                }
                Fact::Handoff { delivery } => {
                    if let Recipient::Binding { dest, .. } = &delivery.destination {
                        describe(&dest.id)
                    }
                    if let ItemOrigin::Binding { place, .. }
                    | ItemOrigin::Borrow { source: place, .. }
                    | ItemOrigin::Projection { part: place, .. } = &delivery.origin
                    {
                        let key = (action.domain.body.def_index(), place.id.local);
                        let qualified = self.entries.get(&key).is_some_and(|h| {
                            source_label(&h.printed, &place.id)
                                .is_some_and(|name| place.name == h.site.qualified(&name))
                        });
                        if !qualified {
                            describe(&place.id)
                        }
                    }
                }
                _ => {}
            }
        }
        proofs.extend(added);
    }
}

// Match the exact proven loan in the same body first. Coordinates
// only decide whether the viewer joins these two targets. They
// never select a binding or loan.
// A call over a dot shares the complete tooltip. Adding a second
// declaration to the short call label would make the UI read a
// second, shorter loan after the dot's full interval. Rely on the
// dot only for the very same action or a verified local release.
fn shared_call(nodes: &[Node<'_, '_>], proofs: &[Proven], p: &Proven, action: &Proven) -> bool {
    let call = nodes[p.node];
    if !call.has_tag_name("use") || call.has_attribute("transform") {
        return false;
    }
    let on_dot = |q: &Proven| {
        let dot = nodes[q.node];
        dot.has_tag_name("circle")
            && dot.parent() == call.parent()
            && !dot.has_attribute("transform")
            && [("data-hash", "data-hash"), ("cx", "x"), ("cy", "y")]
                .iter()
                .all(|&(d, c)| dot.has_attribute(d) && dot.attribute(d) == call.attribute(c))
    };
    // A Related proof was checked against this exact activation
    // (including its loan, receiver and call). The original dot
    // gets the declaration for each of the same loan participants.
    if matches!(action.fact, Fact::Activate { .. }) {
        return on_dot(action);
    }
    let Fact::Borrow { loan, .. } = &p.fact else {
        return false;
    };
    proofs.iter().any(|q| {
        let Fact::End { loan: issued, .. } = &q.fact else {
            return false;
        };
        issued == loan
            && q.domain.body == p.domain.body
            && (p.execution.before_local_end || q.execution.after_issue.is_some())
            && on_dot(q)
    })
}

// Permit the emitter to use the same path heading once, exactly
// when the actions already share that heading. Otherwise the note
// describes only a static declaration.
fn share_path(note: &mut Proven, p: &Proven, group: &[&Proven]) {
    if group.len() < 2 || p.arm.is_none() || p.cue.is_none() {
        return;
    }
    let Some(path) = templates::prefix(p) else {
        return;
    };
    // The declaration site identifies the input, even on a path
    // where the destination receives a different value. Only borrow
    // an existing shared heading if the group really shares it.
    if group[1..].iter().any(|q| svg::separate_receipt(group[0], q)) {
        return;
    }
    if group.iter().any(|q| {
        q.arm != p.arm
            || q.cue != p.cue
            || q.domain.body != p.domain.body
            || templates::prefix(q).as_deref() != Some(&path)
    }) {
        return;
    }
    note.arm = p.arm;
    note.cue.clone_from(&p.cue);
    note.execution.in_arm = p.execution.in_arm;
    note.execution.else_branch = p.execution.else_branch;
    note.execution.while_pass = p.execution.while_pass;
    note.execution.while_exit = p.execution.while_exit;
    // A combined cue may cross an earlier loop. Use the same verified
    // pass or exhaustion label so one heading covers the whole action.
    note.execution.pass_heading = p.execution.pass_heading;
    note.execution.exhausted_loop = p.execution.exhausted_loop;
    if templates::prefix(note).as_deref() != Some(&path) {
        note.arm = None;
        note.cue = None;
        note.execution = Default::default();
    }
}

// The verifier checks the branch caption on the central stroke.
// For a side with that stroke's exact access proof, retain its
// branch caption alongside the availability of the new binding.
fn keep_branch_sides(nodes: &[Node<'_, '_>], proofs: &mut Vec<Proven>, first: usize) {
    let mut arms = BTreeMap::new();
    for p in &proofs[first..] {
        if let Fact::Caption {
            label: label @ Label::Arm { gray: false, .. },
        } = &p.fact
        {
            arms.insert(p.node, (&p.domain, label));
        }
    }
    let mut notes = Vec::new();
    for p in &proofs[first..] {
        let Fact::Caption {
            label: Label::Related { original, .. },
        } = &p.fact
        else {
            continue;
        };
        let center = &proofs[*original];
        let Fact::Access {
            access: Access::BeforeBinding { .. },
            place,
            ..
        } = &center.fact
        else {
            continue;
        };
        let Some(&(
            domain,
            Label::Arm {
                hash,
                branch,
                index,
                subject,
                name,
                arm,
                ..
            },
        )) = arms.get(&center.node)
        else {
            continue;
        };
        if p.domain.body != domain.body
            || subject != &place.id
            || !matches!(
                nodes[p.node].attribute("data-rv-part"),
                Some("side1" | "side2")
            )
        {
            continue;
        }
        let label = Label::Arm {
            hash: *hash,
            branch: *branch,
            index: *index,
            subject: subject.clone(),
            name: name.clone(),
            arm: arm.clone(),
            gray: false,
            inactive: None,
        };
        notes.push(caption(domain, p.node, label, START_BLOCK.start_location()));
    }
    proofs.extend(notes);
}
