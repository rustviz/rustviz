//! A single destination supplied on two arms. Derive the need for
//! the common stem from actual reaching definitions, before looking
//! at any return glyph or counting any marks.
use super::*;
use crate::steps::history::{End, Holder, Origin};
use crate::steps::words::EndCause;

struct Tip {
    owner: Slot,
    issue: Site,
    call: Id,
    name: String,
    path: Site,
    operand: Site,
    row: usize,
}

pub(in crate::steps::audit::marks::branch) struct Return {
    pub owners: [Slot; 2],
    pub keys: [Fact; 2],
    pub call: Id,
    pub stem: Sentence,
    pub row: usize,
}

fn tip(f: &Function, v: &mut Visit<'_>, arm: usize, slot: Slot) -> Result<Tip> {
    let h = &v.history;
    let ([turn], [end]) = (h.turns.as_slice(), h.shared.ends.as_slice()) else {
        bail!("wrong number of supplying arms or ends")
    };
    let issue = end.issue;
    let End::Use(u) = end.point else {
        bail!("lost demand before a paired return")
    };
    let Holder::Argument { operand, call } = u.by else {
        bail!("no common call")
    };
    let Action::Read {
        source: input,
        receipt,
        ..
    } = h.events[operand].action
    else {
        bail!("missing input")
    };
    let Action::Borrow { source, access, .. } = h.events[issue].action else {
        bail!("missing fresh address")
    };
    ensure!(
        turn.arm == arm
            && turn.start <= issue
            && issue < receipt
            && issue < turn.end
            && receipt < operand
            && turn.end <= operand
            && h.shared.loans.len() == 1
            && h.shared.references.len() == 1
            && input.slot == slot
            && h.shared
                .references
                .get(&receipt)
                .is_some_and(|r| r.slot == slot && r.origin == Origin::Issue(issue))
            && access.direct_shared(),
        "not a fresh definition in this arm"
    );
    let owner = source.slot;
    let (name, path) = &v.c.calls[&call];
    let key = Fact::ReleaseAt(source.token.start, path.start);
    let id = *v.c.printed.get(&key).context("no return for this issue")?;
    let tr = v.c.transfers.get_mut(&id).context("no returning arrow")?;
    ensure!(
        tr.from == Subject::Call(call)
            && tr.to == Subject::Slot(owner)
            && !tr.moves
            && matches!(&tr.word.claim,Claim::Release{access,still:None,why:EndCause::Call(_),issued,..} if access.direct_shared() && issued.is_empty())
            && tr.word.sites == [*path, source.token, input.token],
        "wrong returning arrow"
    );
    let change = v.c.columns[owner]
        .changes
        .iter_mut()
        .find(|d| d.words.iter().any(|w| w.fact == Fact::Release(0)))
        .context("missing change at alternative end")?;
    let [word] = &mut change.words[..] else {
        bail!("ambiguous change")
    };
    ensure!(
        word.claim == tr.word.claim && word.sites == tr.word.sites && change.row == tr.row,
        "inconsistent release"
    );
    let claim = Claim::SelectedEnd(f.bindings[owner].label.clone());
    tr.word.claim = claim.clone();
    word.claim = claim;
    Ok(Tip {
        owner,
        issue: source.token,
        call,
        name: name.clone(),
        path: *path,
        operand: input.token,
        row: tr.row,
    })
}

pub(super) fn derive(f: &Function, family: &mut Family<'_>) -> Result<Option<Return>> {
    let [a, b] = &mut family.visits[..] else {
        return Ok(None);
    };
    // Exactly two direct supplies, followed by one common, unary
    // use. Other releases have independent arrow or dot obligations.
    let mut holder = None;
    let mut owners = BTreeSet::new();
    for v in [&*a, &*b] {
        let h = &v.history;
        let ([t], [end]) = (h.turns.as_slice(), h.shared.ends.as_slice()) else {
            return Ok(None);
        };
        if h.shared.references.len() != 1 {
            return Ok(None);
        }
        let Some(history::LastUse {
            by: Holder::Argument { operand, call },
            ..
        }) = end.last()
        else {
            return Ok(None);
        };
        let Action::Call { ref args, .. } = h.events[call].action else {
            bail!("missing final call")
        };
        let Action::Read {
            source, receipt, ..
        } = h.events[operand].action
        else {
            return Ok(None);
        };
        let Action::Borrow {
            access,
            source: owner,
            ..
        } = h.events[end.issue].action
        else {
            bail!("no initial issue")
        };
        if !(t.start..t.end).contains(&end.issue)
            || v.c.places.families.contains_key(&owner.slot)
            || owner.slot >= source.slot
            || !access.direct_shared()
            || t.end > operand
            || end.issue >= receipt
            || !h
                .shared
                .references
                .get(&receipt)
                .is_some_and(|r| r.origin == Origin::Issue(end.issue))
            || args.as_slice() != [history::Input::From(operand)]
        {
            return Ok(None);
        }
        if !owners.insert(owner.slot) || *holder.get_or_insert(source) != source {
            return Ok(None);
        }
    }
    let r = holder.context("no tips")?.slot;
    let (first, second) = (tip(f, a, 0, r)?, tip(f, b, 1, r)?);
    ensure!(
        first.name == second.name
            && first.row == second.row
            && first.path == second.path
            && first.operand == second.operand
            && first.issue.start < second.issue.start,
        "different last uses or issue order"
    );
    let anchor = first.path.start;
    let (x, y) = (&first, &second);
    let stem = Sentence::at(
        Fact::OneEnd(anchor, x.issue.start, y.issue.start),
        Claim::OneReturn(x.name.clone()),
        x.path,
    )
    .to(Some(x.operand))
    .to(Some(x.issue))
    .to(Some(y.issue));
    Ok(Some(Return {
        owners: [x.owner, y.owner],
        keys: [
            Fact::ReleaseAt(x.issue.start, anchor),
            Fact::ReleaseAt(y.issue.start, anchor),
        ],
        call: x.call,
        stem,
        row: x.row,
    }))
}
