//! Choice in a typed application. The two walks establish the two
//! coordinates independently. This relation sees no source, evidence,
//! proposed notice, or decision about the enclosing function.
use crate::steps::words::Notice;

#[derive(Clone, Copy)]
pub(in crate::steps) enum Place {
    Argument,
    Receiver,
    Object,
    Index,
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub(in crate::steps) enum Form {
    Value,
    Reference,
    Unit,
    Part,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::steps) enum Rule {
    Whole,
    Inside,
    Borrowed,
    Stop(Notice),
}

impl Place {
    pub(in crate::steps) fn rule(self, form: Form) -> Rule {
        use Form::*;
        use Notice::{CalculationChoice, IndexChoice, IndexedChoice, ReceiverChoice, UnitArgument};
        use Place::*;
        use Rule::*;
        match (self, form) {
            (Argument | Right, Reference | Value) | (Receiver | Left, Value) => Whole,
            (Argument | Right, Unit) => Stop(UnitArgument),
            (Argument | Right, Part) => Inside,
            (Receiver, Part | Reference | Unit) => Stop(ReceiverChoice),
            // An operator has no written dot.
            (Left, Reference) => Borrowed,
            (Left, Part | Unit) => Stop(CalculationChoice),
            (Object, _) => Stop(IndexedChoice),
            (Index, _) => Stop(IndexChoice),
        }
    }
}

#[cfg(test)]
#[test]
fn a_method_receiver_and_an_operator_have_different_words() {
    use Form::*;
    use Notice::{CalculationChoice, IndexChoice, IndexedChoice, ReceiverChoice, UnitArgument};
    use Place::*;
    use Rule::*;
    let row = |p: Place| [Value, Reference, Unit, Part].map(|f| p.rule(f));
    for p in [Argument, Right] {
        assert_eq!(row(p), [Whole, Whole, Stop(UnitArgument), Inside]);
    }
    assert_eq!(
        row(Receiver),
        [
            Whole,
            Stop(ReceiverChoice),
            Stop(ReceiverChoice),
            Stop(ReceiverChoice)
        ]
    );
    assert_eq!(
        row(Left),
        [
            Whole,
            Borrowed,
            Stop(CalculationChoice),
            Stop(CalculationChoice)
        ]
    );
    assert_eq!(row(Index), [Stop(IndexChoice); 4]);
    assert_eq!(row(Object), [Stop(IndexedChoice); 4]);
}
