//! D76.4 (vfix2): one Polonius output per body, shared by the fact layer
//! (`body_facts`) and the visitor (`ExprVisitor::polonius`).
//!
//! Both computed `Output::compute(input_facts, Naive, true)` from the same
//! `BodyWithBorrowckFacts` (rustc_utils caches it per body), so a body's
//! Polonius ran twice. The fact layer runs for every body before the
//! visitor walks any, so sharing keeps an output alive from the fact
//! layer's run to the visitor's: a bounded store does that. The fact
//! layer keeps its output here while the store's estimated size stays
//! under `BUDGET`; the visitor takes it out (freeing it) or, for a body
//! that didn't fit, computes it again as before. The output is identical
//! either way: the same input facts (checked by address) and algorithm.
use polonius_engine::{Algorithm, Output};
use rustc_borrowck::consumers::{PoloniusInput, RustcFacts};
use rustc_hir::def_id::LocalDefId;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub(crate) type PoloniusOutput = Output<RustcFacts>;

/// The most the store keeps, by `estimate`'s count (about bytes).
const BUDGET: usize = 512 << 20;

struct Store {
    /// Per body (its `DefIndex`): the input facts' address, the output and
    /// its estimated size.
    outputs: BTreeMap<u32, (usize, Rc<PoloniusOutput>, usize)>,
    size: usize,
}

thread_local! {
    static STORE: RefCell<Store> = const { RefCell::new(Store { outputs: BTreeMap::new(), size: 0 }) };
}

fn key(def_id: LocalDefId) -> u32 {
    def_id.local_def_index.as_u32()
}

fn address(input: &PoloniusInput) -> usize {
    std::ptr::from_ref(input) as usize
}

/// An over-estimate of an output's heap size: its relations' entries,
/// at a few machine words each (hash and B-tree nodes included).
#[expect(clippy::disallowed_methods, reason = "a sum over the maps; order doesn't matter")]
fn estimate(out: &PoloniusOutput) -> usize {
    const ENTRY: usize = 48;
    let nested = out.origin_contains_loan_at.values().map(|m| 1 + m.values().map(|s| 1 + s.len()).sum::<usize>()).sum::<usize>()
        + out.subset.values().map(|m| 1 + m.values().map(|s| 1 + s.len()).sum::<usize>()).sum::<usize>();
    let flat = out.loan_live_at.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.origin_live_on_entry.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.var_live_on_entry.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.var_drop_live_on_entry.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.loan_invalidated_at.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.path_maybe_initialized_on_exit.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.path_maybe_uninitialized_on_exit.values().map(|v| 1 + v.len()).sum::<usize>()
        + out.var_maybe_partly_initialized_on_exit.values().map(|v| 1 + v.len()).sum::<usize>();
    (nested + flat) * ENTRY
}

fn compute(input: &PoloniusInput) -> PoloniusOutput {
    Output::compute(input, Algorithm::Naive, true)
}

/// The fact layer's output for `def_id`: computed, and kept for the
/// visitor if the store has room.
pub(crate) fn for_facts(def_id: LocalDefId, input: &PoloniusInput) -> Rc<PoloniusOutput> {
    let out = Rc::new(compute(input));
    let size = estimate(&out);
    STORE.with_borrow_mut(|store| {
        if store.size + size <= BUDGET {
            if let Some((_, _, old)) = store.outputs.insert(key(def_id), (address(input), Rc::clone(&out), size)) {
                store.size -= old;
            }
            store.size += size;
        }
    });
    out
}

/// The visitor's output for `def_id`: the fact layer's, taken out of the
/// store (it isn't read again), if it was kept for the same input facts;
/// else computed.
pub(crate) fn for_visitor(def_id: LocalDefId, input: &PoloniusInput) -> Rc<PoloniusOutput> {
    let kept = STORE.with_borrow_mut(|store| {
        let (at, out, size) = store.outputs.remove(&key(def_id))?;
        store.size -= size;
        (at == address(input)).then_some(out)
    });
    kept.unwrap_or_else(|| Rc::new(compute(input)))
}
