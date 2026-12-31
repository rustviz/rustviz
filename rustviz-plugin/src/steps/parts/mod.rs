//! A named product is one binding with several independently owned
//! occurrences. See steps/60-parts.md. Neither a list of selectors nor
//! rustc's (sparse) move paths is the inventory of those occurrences.
mod compiler;
mod source;
mod values;

pub(super) use compiler::Proof;

use super::{file::Site, Decision, File, LocalDefId, Trace, TyCtxt};
use serde::Serialize;
use std::collections::BTreeMap;

pub(super) type Slot = usize;

// In this class the root is always the first parameter. A field number
// is an index in its definition, never a position in the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(super) enum Place {
    Root(Slot),
    Field(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Name {
    pub token: Site,
    pub symbol: String,
    pub spelling: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Product {
    pub definition: u32,
    pub title: String,
    pub name: Name,
    pub fields: Vec<Name>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Type {
    Product(u32),
    String,
    Shared,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Binding {
    pub name: Name,
    pub ty: Type,
    pub mutable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Mode {
    Move,
    Borrow,
    Copy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Let {
    pub statement: Site,
    pub mode: Mode,
    pub from: Place,
    // A shorthand selector occupies the destination token too.
    pub base: Site,
    pub selector: Option<Site>,
    pub pattern: bool,
    pub row: usize,
    pub inspection: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Break {
    pub first: usize,
    pub last: usize,
    // Parameter = 0, then one fresh receipt per let.
    pub after: Slot,
    /// An empty body with no physical break has one question at its brace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_brace: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Function {
    pub product: Product,
    pub block: Site,
    pub bindings: Vec<Binding>,
    pub statements: Vec<Let>,
    pub breaks: Vec<Break>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Loan {
    pub field: usize,
    pub holders: Vec<Slot>,
    // Last ForLet of this issue's tree, and first invalidating move.
    pub last: Slot,
    pub loss: Option<Slot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Keeper {
    pub issue: Slot,
    pub holder: Slot,
    pub next: Slot,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Answer {
    pub place: Place,
    pub read: bool,
    pub mutable: bool,
    pub take: bool,
    pub assign: bool,
    pub losses: Vec<Slot>,
    pub keepers: Vec<Keeper>,
    pub demand: Option<Slot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Gap {
    #[serde(flatten)]
    pub at: Break,
    pub answers: Vec<Answer>,
}

// The field at entry identifies the String through a transfer. The
// borrow issue additionally distinguishes two loans of the same String.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Receipt {
    pub from: Place,
    pub mode: Mode,
    pub into: Slot,
    pub field: usize,
    pub issue: Option<Slot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Destruction {
    pub place: Place,
    pub field: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Close {
    pub slot: Slot,
    pub drops: Vec<Destruction>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct History {
    pub receipts: Vec<Receipt>,
    // Indexed by declaration, even for fields with neither a use
    // nor a MovePath. Each entry names that String's final owner.
    pub owners: Vec<Place>,
    pub loans: BTreeMap<Slot, Loan>,
    pub gaps: Vec<Gap>,
    pub closes: Vec<Close>,
}

#[derive(Serialize)]
pub(super) struct Report {
    pub written: Function,
    pub lowered: Result<compiler::Program, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Result<History, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof: Option<Result<compiler::Proof, String>>,
}

fn title(tcx: TyCtxt<'_>, id: rustc_hir::def_id::DefId) -> String {
    let path = tcx.def_path_str(id);
    if matches!(path.as_str(), "String" | "Vec" | "Option" | "Box")
        || rustc_hir::PrimTy::from_name(tcx.item_name(id)).is_some()
    {
        format!("crate::{path}")
    } else {
        path
    }
}

pub(super) fn read(tcx: TyCtxt<'_>, file: &File, def: LocalDefId) -> Option<(Decision, Report)> {
    let written = source::read(tcx, file, def)?;
    let lowered = compiler::read(tcx, file, def).map_err(|e| format!("{e:#}"));
    let decision = match &lowered {
        Ok(p) => written.capacity(p).unwrap_or_else(|| {
            if p.agrees(&written) {
                Decision::Inside
            } else {
                Decision::Unchecked
            }
        }),
        Err(_) => Decision::Unchecked,
    };
    Some((
        decision,
        Report {
            written,
            lowered,
            values: None,
            proof: None,
        },
    ))
}

impl Report {
    pub fn evidence(&mut self, tcx: TyCtxt<'_>, def: LocalDefId, trace: Trace) {
        let result = values::evaluate(&self.written).map_err(|e| format!("{e:#}"));
        if let (Trace::Checked | Trace::Page, Ok(h), Ok(p)) = (trace, &result, &self.lowered) {
            self.proof = Some(compiler::check(tcx, def, p, h).map_err(|e| format!("{e:#}")));
        }
        self.values = Some(result);
    }
}

impl Function {
    fn capacity(&self, p: &compiler::Program) -> Option<Decision> {
        let measured = self.product.title.len();
        if measured > 512 {
            return Some(Decision::TooLarge {
                dimension: "type",
                measured,
                limit: 512,
            });
        }
        let mut rows = BTreeMap::<usize, usize>::new();
        rows.insert(self.bindings[0].name.token.first, 1);
        for stmt in &self.statements {
            *rows.entry(stmt.row).or_default() += 1;
        }
        let (line, transfers) = rows
            .into_iter()
            .max_by_key(|&(i, n)| (n, std::cmp::Reverse(i)))?;
        if transfers > 16 {
            return Some(Decision::Crowded {
                line,
                transfers,
                limit: 16,
            });
        }
        if let Some((dimension, measured, limit)) = p.size.excess() {
            return Some(Decision::TooLarge {
                dimension,
                measured,
                limit,
            });
        }
        let breaks = self
            .breaks
            .iter()
            .fold(0usize, |n, b| n.saturating_add(b.last - b.first + 1));
        let measured = self
            .bindings
            .len()
            .saturating_add(self.product.fields.len())
            .saturating_mul(breaks.saturating_mul(4).saturating_add(1))
            .saturating_mul(
                p.locations
                    .saturating_add(self.bindings.len())
                    .saturating_add(1),
            );
        (measured > 1_200_000).then_some(Decision::TooLarge {
            dimension: "parts",
            measured,
            limit: 1_200_000,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steps::compiler_test::with_compiler;
    #[test]
    fn letters_agree_with_the_compiler() {
        with_compiler("60/letters", |tcx| {
            let file = File::select(tcx, None).unwrap();
            let mut count = 0;
            for def in tcx
                .hir_body_owners()
                .filter(|&d| tcx.def_kind(d) == rustc_hir::def::DefKind::Fn)
            {
                let name = tcx.def_path_str(def);
                let (decision, mut report) =
                    read(tcx, &file, def).unwrap_or_else(|| panic!("missing {name}"));
                let p = report
                    .lowered
                    .as_ref()
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(p.input, report.written, "{name}");
                assert!(decision == Decision::Inside);
                report.evidence(tcx, def, Trace::Checked);
                report
                    .proof
                    .unwrap()
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                count += 1;
            }
            assert_eq!(count, 8);
        })
    }
}

#[cfg(test)]
#[test]
fn read_letters_back_from_both_panels() {
    use crate::steps::{audit, compiler_test::with_compiler, evidence, page};
    for (name, expected) in [("60/letters", 8), ("60/spelling", 6)] {
        with_compiler(name, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut rows = super::read(tcx, &mut file);
            evidence(tcx, &file, &mut rows, Trace::Page);
            let drawn = page::render(&file, &rows);
            assert_eq!(
                drawn.inventory.iter().filter(|e| e.drawn).count(),
                expected,
                "{name}"
            );
            audit::publish(tcx, &file, &rows, drawn).unwrap();
        });
    }
}
