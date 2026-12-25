//! Bound the data and the work of one function, including its closures.
//! Only the pass being attempted pays for work. The compiler input and
//! the decision to omit a function survive a retry.
use rustc_borrowck::consumers::PoloniusInput;
use rustc_hir::def_id::LocalDefId;
use rustc_middle::ty::TyCtxt;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub(crate) struct TooLarge;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WhyLeftOut {
    Failed,
    TooLarge,
    Refused(String),
}

#[derive(Default)]
pub(super) struct Function {
    cells: usize,
    omitted: Option<WhyLeftOut>,
}

fn limit<T: std::str::FromStr>(var: &str, default: T) -> T {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

impl Function {
    /// Charge this MIR once, when the provider records it. The estimate
    /// counts the input move paths at every edge plus region constraints.
    pub(super) fn include(&mut self, f: &PoloniusInput) {
        let paths = f.path_is_var.len().saturating_add(f.child_path.len());
        self.cells = self
            .cells
            .saturating_add(f.cfg_edge.len().saturating_mul(paths))
            .saturating_add(f.subset_base.len());
    }

    pub(super) fn omit(&mut self, why: WhyLeftOut) -> bool {
        self.omitted.replace(why).is_none()
    }

    pub(super) fn reason(&self) -> Option<WhyLeftOut> {
        self.omitted.clone().or_else(|| {
            (self.cells > limit("RV3_MAX_WORK", 400_000_000)).then_some(WhyLeftOut::TooLarge)
        })
    }
}

/// States and projection take about a gigabyte at this many cells.
pub(crate) fn bound_cells(columns: usize, instructions: usize) {
    if columns.saturating_mul(instructions) > limit("RV3_MAX_CELLS", 1_200_000) {
        std::panic::panic_any(TooLarge)
    }
}

/// Keep the original cost model, in units of 10 ns, independent of the
/// speed of the machine. Timing is never a reason to omit a function.
#[derive(Clone, Copy)]
pub(crate) enum Work {
    Graph,
    State,
    Reach,
    Values,
    Loans,
    Holds,
}

#[derive(Clone, Copy)]
struct Active {
    body: LocalDefId,
    owner: LocalDefId,
    steps: u64,
    limit: u64,
}
thread_local! {
    static ACTIVE: Cell<Option<Active>> = const { Cell::new(None) };
    static SPENT: RefCell<HashMap<LocalDefId,u64>> = RefCell::new(HashMap::new());
}

impl Work {
    pub(crate) fn charge(self, n: usize) {
        let Some(mut current) = ACTIVE.get() else {
            return;
        };
        let weight: u64 = match self {
            Self::Graph | Self::State | Self::Holds => 10,
            Self::Reach => 1,
            Self::Values => 11,
            Self::Loans => 280,
        };
        current.steps = current
            .steps
            .saturating_add(weight.saturating_mul(n as u64));
        ACTIVE.set(Some(current));
        if current.steps > current.limit {
            std::panic::panic_any(TooLarge)
        }
    }
}

pub(super) fn owner(tcx: TyCtxt<'_>, body: LocalDefId) -> LocalDefId {
    tcx.typeck_root_def_id(body.to_def_id()).expect_local()
}

pub(super) fn start(body: LocalDefId, owner: LocalDefId) {
    finish();
    let steps = SPENT.with_borrow(|s| s.get(&owner).copied().unwrap_or_default());
    let limit = if std::env::var_os("RV3_FACTS").is_some() {
        u64::MAX
    } else {
        limit("RV3_MAX_STEPS", 600_000_000)
    };
    ACTIVE.set(Some(Active {
        body,
        owner,
        steps,
        limit,
    }));
}

pub(crate) fn current() -> Option<LocalDefId> {
    ACTIVE.get().map(|a| a.body)
}

pub(crate) fn finish() {
    if let Some(a) = ACTIVE.take() {
        SPENT.with_borrow_mut(|s| s.insert(a.owner, a.steps));
    }
}

pub(crate) fn restart() {
    ACTIVE.set(None);
    SPENT.with_borrow_mut(HashMap::clear);
}
