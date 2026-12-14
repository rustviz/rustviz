//! Choose a quantifier on the final, re-solved domain. The renderer
//! supplies a partial, unambiguous vocabulary for the compiler guards.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Suppress,
    Universal,
    Prefix(Vec<String>),
    Complement(Vec<String>),
    May,
}

pub(crate) fn phrase(s: &Support, pred: &Predicate, words: impl Fn(Guard) -> Option<String>) -> Form {
    use Form::*;
    let Some((_, domain)) = &s.origin else { return Suppress };
    if domain.view == View::Borrowck {
        return if !s.atoms.is_empty() && s.atoms.iter().all(|a| s.checker_asserts(a.obs, pred)) {
            Universal
        } else {
            Suppress
        };
    }
    if domain.view != View::Runtime || s.yes.is_empty() && s.maybe.is_empty() {
        return Suppress;
    }
    if !s.maybe.is_empty() || !s.unknown.is_empty() || s.cutoffs + s.invalid + s.irreducible != 0 {
        return May;
    }
    if s.yes.len() == s.atoms.len() {
        return Universal;
    }

    // Try only common literals, shortest first. Recheck each
    // conjunction, including the negative side of an exception.
    for exception in [false, true] {
        let mut inverse;
        let side = if exception {
            inverse = s.clone();
            std::mem::swap(&mut inverse.yes, &mut inverse.no);
            &inverse
        } else {
            s
        };
        let Some(&first) = side.yes.first() else { continue };
        let candidates: Vec<_> = side.atoms[first]
            .guards
            .iter()
            .copied()
            .filter_map(|g| {
                if !matches!(
                    g,
                    Guard::Edge { epoch: Epoch::Outside, value: BranchValue::Case(_) | BranchValue::Otherwise, .. }
                ) || !side.yes.iter().all(|&i| side.atoms[i].guards.contains(&g))
                {
                    return None;
                }
                Some((g, words(g)?))
            })
            .collect();
        let accept = |indices: &[usize]| {
            let guards: Vec<_> = indices.iter().map(|&i| candidates[i].0).collect();
            // can_name(..., true) additionally requires coverage of
            // every positive atom. Unknown and skipped alternatives
            // cannot silently become the complement.
            if !side.can_name(pred, &guards, true) {
                return None;
            }
            let names = indices.iter().map(|&i| candidates[i].1.clone()).collect();
            Some(if exception { Complement(names) } else { Prefix(names) })
        };
        for i in 0..candidates.len() {
            if let Some(f) = accept(&[i]) {
                return f;
            }
        }
        for i in 0..candidates.len() {
            for j in i + 1..candidates.len() {
                if candidates[i].1 != candidates[j].1 {
                    if let Some(f) = accept(&[i, j]) {
                        return f;
                    }
                }
            }
        }
    }
    May
}
