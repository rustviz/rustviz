//! First dispatch for a child. Separate the position from the form.
//! For example, the same Index can be copied, lent, or refused.
//! These are entrances to readers. The readers still check types,
//! adjustments, the surrounding operation and the written ranges.
use super::{Positions, Role};
use crate::steps::{Check, Reason};
use rustc_hir::{Expr, ExprKind as E};

// Keep the list for the table and the match on rustc's enum together.
// A compiler change cannot quietly supply a default column.
macro_rules! forms {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Form { $($name),+ }

        impl Form {
            fn of(kind: E<'_>) -> Self {
                match kind { $(E::$name(..) => Self::$name),+ }
            }
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$name),+];
        }
    };
}

forms! {
    ConstBlock, Array, Call, MethodCall, Use, Tup,
    Binary, Unary, Lit, Cast, Type, DropTemps,
    Let, If, Loop, Match, Closure, Block,
    Assign, AssignOp, Field, Index, Path, AddrOf,
    Break, Continue, Ret, Become, InlineAsm, OffsetOf,
    Struct, Repeat, Yield, UnsafeBinderCast, Err,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::steps) enum Input {
    Finish,
    // A pattern may inspect a place without taking its value.
    Subject,
    Argument,
    Calculation,
    Field,
    Return,
    Element,
    // The enclosing block passes its consumer to the tail.
    Tail,
    // The semicolon supplies the end of a temporary.
    Statement,
    // Resolution distinguishes a tuple constructor from a call.
    Call,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::steps) enum Entry {
    Body,
    Value(Input),
    Path,
    Prefix,
    Destination,
    Address,
    Condition,
    Receiver,
    Range,
    Terminal,
    Exclude(Reason),
}

impl Positions {
    pub fn entry(&self, e: &Expr<'_>) -> Check<Entry> {
        let edge = self
            .edges
            .get(&e.hir_id)
            .ok_or((Reason::MissingSource, e.span))?;
        Ok(edge.role.entry(Form::of(e.kind)))
    }
    pub fn require(&self, e: &Expr<'_>, reader: Entry) -> Check<()> {
        let actual = self.entry(e)?;
        if let Entry::Exclude(why) = actual {
            return Err((why, e.span));
        }
        if actual != reader {
            return Err((Reason::MissingSource, e.span));
        }
        Ok(())
    }
}

impl Role {
    // No default role. The form check for Value is the exhaustive
    // expression match in written. The other entrances put the
    // parent in charge of reading this child instead.
    fn entry(self, form: Form) -> Entry {
        use Entry::{Exclude, Value};
        use Input as I;
        match self {
            Self::Body if form == Form::Block => Entry::Body,
            Self::Body => Exclude(Reason::Block),
            Self::Initializer if form == Form::Index => Value(I::Element),
            Self::Tail | Self::Semicolon if form == Form::Ret => Entry::Terminal,
            Self::Tail => Value(I::Tail),
            Self::Semicolon if form == Form::MethodCall => Value(I::Statement),
            Self::Condition | Self::Inverted if matches!(form, Form::Let | Form::Unary) => {
                Entry::Condition
            }
            Self::Initializer
            | Self::Statement
            | Self::Semicolon
            | Self::Then
            | Self::Else
            | Self::Condition
            | Self::Inverted
            | Self::Arm
            | Self::Assigned => Value(I::Finish),
            Self::Matched | Self::Tested => Value(I::Subject),
            Self::Returned => Value(I::Return),
            Self::Argument(_) => Value(I::Call),
            Self::MethodArgument(_) | Self::Bound => Value(I::Argument),
            Self::Key if form == Form::Struct => Entry::Range,
            Self::Key => Value(I::Argument),
            Self::Receiver => Entry::Receiver,
            Self::Field | Self::Tuple(_) => Value(I::Field),
            Self::Left | Self::Right | Self::Negated | Self::Increment => Value(I::Calculation),
            Self::Callee | Self::Pointer | Self::Projection | Self::Object
                if form == Form::Path =>
            {
                Entry::Path
            }
            Self::Callee => Exclude(Reason::Call),
            Self::Projection if matches!(form, Form::Unary | Form::Field) => Entry::Prefix,
            Self::Pointer | Self::Projection | Self::Object => Exclude(Reason::Projection),
            Self::Target | Self::UpdateTarget
                if matches!(form, Form::Path | Form::Unary | Form::Field) =>
            {
                Entry::Destination
            }
            Self::Target | Self::UpdateTarget => Exclude(Reason::Projection),
            Self::Address
                if matches!(
                    form,
                    Form::Path
                        | Form::Unary
                        | Form::Index
                        | Form::Field
                        | Form::Call
                        | Form::MethodCall
                ) =>
            {
                Entry::Address
            }
            Self::Address => Exclude(Reason::Projection),
            Self::Guard => Exclude(Reason::Match),
            Self::BreakValue | Self::Yielded | Self::Become => Exclude(Reason::Branch),
            Self::Array(_)
            | Self::Repeated
            | Self::Base
            | Self::Cast
            | Self::Used
            | Self::Ascribed
            | Self::Temporary
            | Self::BinderCast
            | Self::AssemblyIn(_)
            | Self::AssemblyOut(_)
            | Self::AssemblyInOut(_)
            | Self::AssemblySymbol(_) => Exclude(Reason::Expression),
        }
    }
}

// The printed table is compact. Each row gives the route for a
// literal, followed by all columns that differ, in compiler order.
// Exercise every pair, even ones the type checker cannot produce.
#[cfg(test)]
#[test]
fn every_position_and_form_has_the_documented_reader() {
    use std::fmt::Write;
    let mut table = String::new();
    let mut cells = 0;
    for &role in Role::ALL {
        let usual = role.entry(Form::Lit);
        let mut except = Vec::new();
        for &form in Form::ALL {
            let reader = role.entry(form);
            cells += 1;
            if reader != usual {
                except.push(format!("{form:?} → {reader:?}"));
            }
        }
        writeln!(table, "| {role:?} | {usual:?} | {} |", except.join(", ")).unwrap();
    }
    let note = include_str!("../../../steps/75-roles.md");
    let (_, rows) = note.split_once("| --- | --- | --- |\n").unwrap();
    let (printed, _) = rows.split_once("\n##").unwrap();
    assert_eq!(table, printed);
    assert_eq!(cells, 48 * 35);
}
