//! An early exit can already have a dot for the outer Box while its
//! verified cleanup is waiting for a target on the enclosing brace.
//! Keep the destructor, empty-payload evidence and storage end together.
use super::*;
use crate::facts::EndProjection;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_middle::mir::TerminatorKind;

fn one<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let x = values.next()?;
    values.next().is_none().then_some(x)
}

// A column can denote different bindings in different arms. Require
// both effects of this exact drop and no other occurrence or operation.
fn terminal(
    n: Node<'_, '_>,
    columns: &Columns,
    body: u32,
    id: &PlaceId,
    at: Location,
) -> Option<()> {
    if n.attribute("data-rv-kind")? != "dot"
        || n.attribute("data-rv-event")? != "exit_path_drop"
        || !n.has_tag_name("circle")
        || n.has_children()
        || n.attribute("r")? != "5"
    {
        return None;
    }
    let token = n.attribute("data-rv-mark")?;
    let handle = MarkHandle::parse(token)?;
    if handle.token() != token {
        return None;
    }
    let MarkHandle::Dot {
        body: b,
        hash,
        leg,
        at: points,
        members,
        ..
    } = handle
    else {
        return None;
    };
    let (owner, ids) = columns.get(&hash)?;
    if b != body
        || *owner != body
        || !ids.contains(id)
        || hash != n.attribute("data-hash")?.parse::<u64>().ok()?
        || !leg.0.is_empty()
        || !points.is_empty()
        || members.len() != 1
    {
        return None;
    }
    let mut effects = n.attribute("data-rv-effect")?.split_whitespace();
    let (a, b) = (effects.next()?, effects.next()?);
    let local = id.local;
    let outer = format!("Drop@{at:?}/{local:?}");
    let inner = format!("Drop@{at:?}/(*{local:?})");
    (effects.next().is_none() && (a == outer && b == inner || b == outer && a == inner))
        .then_some(())
}

fn group(
    tcx: TyCtxt<'_>,
    facts: &CrateFacts,
    nodes: &[Node<'_, '_>],
    columns: &Columns,
    proofs: &[verify::Proven],
    index: usize,
) -> Option<(usize, [usize; 3])> {
    let p = &proofs[index];
    let Fact::Drop {
        place,
        decision: DropDecision::BoxDestructor,
        flag: false,
        temporary: false,
        exit: None,
        leg: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(at)) = p.domain().witness else {
        return None;
    };
    let id = &place.id;
    if !id.projection.is_empty() || p.node() < nodes.len() || p.capture().is_some() {
        return None;
    }
    let body = p.domain().body.def_index();
    let dot = one(nodes
        .iter()
        .enumerate()
        .filter_map(|(i, &n)| terminal(n, columns, body, id, at).map(|()| i)))?;
    let arm = p.arm()?;
    let same = |q: &verify::Proven| {
        q.node() >= nodes.len()
            && q.domain().body == p.domain().body
            && q.arm() == Some(arm)
            && q.capture().is_none()
    };
    let (inner,_)=one(proofs.iter().enumerate().filter(|(_,q)|{
        same(q) && q.node()==p.node() && q.domain().witness==p.domain().witness
        && matches!(q.fact(),Fact::NoPayload {place:name,subject,boxed:true,checked:true,..}
            if name.id==*id && subject.local==id.local && subject.projection==[EndProjection::Deref])
    }))?;
    // Only the normal continuation of this MIR drop may carry the
    // storage end. A second destruction or another arm is not a match.
    let def = facts
        .bodies
        .iter()
        .find(|b| b.def_id.index.as_u32() == body)?
        .def_id;
    let mir = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
    let block = &mir.basic_blocks[at.block];
    let TerminatorKind::Drop {
        place: owner,
        target,
        ..
    } = &block.terminator().kind
    else {
        return None;
    };
    if block.is_cleanup
        || at.statement_index != block.statements.len()
        || owner.as_local() != Some(id.local)
    {
        return None;
    }
    let (storage,dead)=one(proofs.iter().enumerate().filter(|(_,q)|{
        same(q) && q.domain().witness==MarkWitness::Point(Cut::At(target.start_location()))
        && matches!(q.fact(), Fact::StorageEnd{place:name,parameter:false,initialized:Some(true)} if name.id==*id)
    }))?;
    if proofs.iter().any(|q| q.node() == dot)
        || proofs.iter().filter(|q| q.node() == p.node()).count() != 2
        || proofs.iter().filter(|q| q.node() == dead.node()).count() != 1
    {
        return None;
    }
    Some((dot, [index, inner, storage]))
}

pub(super) fn targets(
    tcx: TyCtxt<'_>,
    facts: &CrateFacts,
    nodes: &[Node<'_, '_>],
    columns: &Columns,
    proofs: &[verify::Proven],
) -> BTreeMap<usize, usize> {
    let mut targets = BTreeMap::new();
    for i in 0..proofs.len() {
        if let Some((dot, group)) = group(tcx, facts, nodes, columns, proofs, i) {
            for proof in group {
                targets.insert(proof, dot);
            }
        }
    }
    targets
}
