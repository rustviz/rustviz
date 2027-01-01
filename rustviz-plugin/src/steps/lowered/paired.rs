//! The exception to uniqueness of a reference definition. Trace the
//! chain on each word. Its first common local has two writes. The
//! shared suffix can begin with a scratch *before* the named holder
//! when the compiler coerces a whole match.
use super::*;
use mir::{Local, Location};

pub(in crate::steps) struct Pair {
    pub holder: usize,
    pub joint: Vec<Local>,
    pub issues: [Location; 2],
    pub owners: [usize; 2],
}

struct Leg {
    owner: usize,
    chain: Vec<(Local, Location)>,
}

fn leg(b: &Body<'_>, roots: &[Root], blocks: &[usize], holder: Local) -> Option<Leg> {
    let mut owner = None;
    let mut last = None;
    let mut seen = BTreeSet::new();
    let mut chain = Vec::new();
    for &n in blocks {
        let block = mir::BasicBlock::from_usize(n);
        for (statement_index, s) in b[block].statements.iter().enumerate() {
            let S::Assign(a) = &s.kind else { continue };
            let destination = a.0.as_local()?;
            if !b.local_decls[destination].ty.is_ref() {
                continue;
            }
            if !seen.insert(destination) {
                return None;
            }
            match &a.1 {
                Rvalue::Ref(_, mir::BorrowKind::Shared, p) if last.is_none() => {
                    let source = p.as_local()?;
                    let slot = roots.iter().position(|v| v.local == source.index())?;
                    if roots[slot].ty != Kind::STRING {
                        return None;
                    }
                    owner = Some(slot);
                }
                Rvalue::Ref(_, mir::BorrowKind::Shared, p)
                    if last == Some(p.local)
                        && matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) => {}
                Rvalue::Use(Operand::Move(p))
                    if last.is_some() && last != Some(holder) && p.as_local() == last => {}
                _ => return None,
            }
            chain.push((
                destination,
                Location {
                    block,
                    statement_index,
                },
            ));
            last = Some(destination);
        }
    }
    let [.., (name, _), (operand, pass)] = chain.as_slice() else {
        return None;
    };
    let T::Call { args, .. } = &b[pass.block].terminator().kind else {
        return None;
    };
    if *name != holder
        || args.len() != 1
        || !matches!(args[0].node,Operand::Move(p) if p.as_local()==Some(*operand))
    {
        return None;
    }
    Some(Leg {
        owner: owner?,
        chain,
    })
}

impl Leg {
    // The lead has two definitions but only one per word. Through
    // that definition all sites must be private to this word.
    fn suffix(&self, lead: Local, other: &[usize]) -> Option<&[(Local, Location)]> {
        let i = self.chain.iter().position(|(l, _)| *l == lead)?;
        if self.chain[..=i]
            .iter()
            .any(|(_, p)| other.contains(&p.block.index()))
        {
            return None;
        }
        Some(&self.chain[i + 1..])
    }
}

pub(super) fn read(
    b: &Body<'_>,
    roots: &[Root],
    normal: &Paths<Vec<usize>>,
    lead: Local,
) -> Option<Pair> {
    let [params @ .., r] = roots else { return None };
    if normal.len() != 2
        || b.arg_count != 3
        || params.len() != b.arg_count
        || params.iter().filter(|p| p.ty == Kind::STRING).count() != 2
        || !params.iter().any(|p| p.ty == Kind::Value(Ground::Bool))
        || r.ty != Kind::Shared(Ground::String)
        || r.mutable
    {
        return None;
    }
    let holder = Local::from_usize(r.local);
    let mut paths = normal.iter();
    let left = &paths.next()?.value;
    let right = &paths.next()?.value;
    let x = leg(b, roots, left, holder)?;
    let y = leg(b, roots, right, holder)?;
    let suffix = x.suffix(lead, right)?;
    if suffix != y.suffix(lead, left)? || suffix.is_empty() {
        return None;
    }
    let joint = std::iter::once(lead)
        .chain(suffix.iter().map(|&(l, _)| l))
        .collect();
    Some(Pair {
        holder: 3,
        joint,
        issues: [x.chain[0].1, y.chain[0].1],
        owners: [x.owner, y.owner],
    })
}
