//! What one can do with a place, from its cell in the state table: whether
//! it has a value, which loans restrict it, whether its reference is still
//! in use. Lines are drawn from it, and texts told from it.
use super::schema::LentKind;
use super::semantics::LoanKind;
use super::table::{Init, RowCell};
use serde::Serialize;

/// What a student reads off a stroke: whether the place has a value (and
/// how surely), whether part of it is gone, which kinds of loan restrict
/// it, and whether the reference it holds is still in use. Loan ids are not
/// part of it: a new loan of the same kind keeps the same permissions.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Permission {
    pub init: Init,
    pub partial: bool,
    pub shared: bool,
    pub mutable: bool,
    pub reference_live: Option<bool>,
    /// K7 (lfH): a two-phase borrow's reservation restricts the place:
    /// until the call starts it can be read but not written, moved or
    /// mutably borrowed again (E0499/E0506), as under a shared loan. The
    /// stroke's style reads it (`single::state_of`), as the title does.
    /// It is no part of the permission's identity (`PartialEq`): where a
    /// reservation starts and activates is the loan's own boundaries, and
    /// a reservation inside one statement (`v.push(x)`) adds none.
    pub reserved: bool,
}

impl PartialEq for Permission {
    fn eq(&self, other: &Self) -> bool {
        (self.init, self.partial, self.shared, self.mutable, self.reference_live)
            == (other.init, other.partial, other.shared, other.mutable, other.reference_live)
    }
}
impl Eq for Permission {}

/// A place's drawn state, as the row planner compares it (`DrawKey`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Drawn {
    pub init: Init,
    pub partial: bool,
    pub lent: Vec<(usize, &'static str)>,
    pub reference_live: Option<bool>,
    /// The loans its value keeps borrowed (`Cell::holds`).
    pub holds: Vec<usize>,
}

impl Drawn {
    pub(crate) fn of(cell: RowCell<'_>) -> Self {
        let (init, partial, lent, reference_live, holds) = match cell {
            Ok(cell) => (cell.init, cell.parts.is_some(), &cell.lent, cell.reference_live(), cell.holds.clone()),
            Err(cell) => (cell.init, !cell.absent.is_empty() || !cell.maybe_absent.is_empty(), &cell.lent,
                cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty()), cell.holds.iter().copied().collect()),
        };
        // (A loan of a strict part of a reference's referent restricts that
        // part, not the reference: its stroke keeps its style, #1073. The
        // loan stays in the key, so the stroke still splits where it starts
        // or ends; `permission` doesn't count it.)
        let kind = |l: &crate::facts::schema::Lent| if !l.referent_part { l.kind.as_str() } else {
            match l.kind {
                LentKind::Shared => "part:shared",
                LentKind::Mut => "part:mut",
                LentKind::Unique => "part:unique",
                LentKind::Reserved => "part:reserved",
            }
        };
        Self { init, partial, lent: lent.iter().map(|l| (l.loan, kind(l))).collect(), reference_live, holds }
    }

    pub(crate) fn has_value(&self) -> bool {
        self.init.has_value()
    }

    pub(crate) fn permission(&self) -> Permission {
        Permission {
            init: self.init, partial: self.partial,
            // (A closure's unique capture, `kind == "unique"`, excludes every
            // other use as a mutable loan does: rustc's E0501.)
            shared: self.lent.iter().any(|(_, kind)| LoanKind::from_fact(kind) == LoanKind::Shared),
            reserved: self.lent.iter().any(|(_, kind)| LoanKind::from_fact(kind) == LoanKind::Reserved),
            mutable: self.lent.iter().any(|(_, kind)| LoanKind::from_fact(kind).exclusive()),
            reference_live: self.reference_live,
        }
    }
}

impl Permission {
    pub(crate) fn has_value(&self) -> bool {
        self.init.has_value()
    }
}
