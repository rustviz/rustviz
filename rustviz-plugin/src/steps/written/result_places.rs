//! Which storage receives the result of a reference call *at return*?
//!
//! Work inside out. A let can supply its own place. An assignment
//! first evaluates its RHS into fresh storage. A coercion also needs
//! a separate input. Blocks and choices pass their place down until
//! one of those boundaries, even through several nested choices.
//! Only the first boundary applies to a call.
use super::*;

#[derive(Default)]
pub(in crate::steps) struct ResultPlaces {
    // Callee token -> names whose lifetimes feed the receiving
    // place in addition to the selected inputs of this call.
    inputs: BTreeMap<usize, BTreeSet<Slot>>,
    choices: BTreeMap<usize, BTreeSet<Slot>>,
}

impl ResultPlaces {
    pub(in crate::steps) fn inputs(&self, path: Site) -> impl Iterator<Item = Slot> + '_ {
        self.inputs.get(&path.start).into_iter().flatten().copied()
    }

    pub(in crate::steps) fn choice(&self, site: Site) -> impl Iterator<Item = Slot> + '_ {
        self.choices.get(&site.start).into_iter().flatten().copied()
    }

    pub(super) fn argument(&mut self, arg: &Expr) {
        if arg.ty.is_reference() {
            let inputs = self.receive(&arg.form, None);
            if matches!(arg.form, Form::Choose { .. }) {
                self.choices.insert(arg.site.start, inputs);
            }
        }
    }

    pub(super) fn receive(&mut self, value: &Form, binding: Option<Slot>) -> BTreeSet<Slot> {
        let mut calls = Vec::new();
        let mut inputs = BTreeSet::new();
        sources(value, &mut inputs, Some(&mut calls));
        if let Some(slot) = binding {
            // All assignments into that binding constrain this call.
            inputs = BTreeSet::from([slot]);
        }
        // For private storage only the alternatives of this expression
        // count. A call alone in a temporary has no other suppliers.
        for path in calls {
            self.inputs.entry(path).or_insert_with(|| inputs.clone());
        }
        inputs
    }
}

// Every alternative can supply an address to a common place, even
// an alternative reached through a coercion. Only the outermost call
// in a tail can write to that place. Its own operands cannot.
fn sources(form: &Form, inputs: &mut BTreeSet<Slot>, mut calls: Option<&mut Vec<usize>>) {
    match form {
        Form::Choose { arms, .. } => {
            for arm in arms {
                if let Some(value) = &arm.body {
                    sources(&value.form, inputs, calls.as_deref_mut());
                }
            }
        }
        Form::Block(b) => {
            if let Some(tail) = &b.tail {
                sources(&tail.form, inputs, calls);
            }
        }
        Form::Call {
            path,
            args,
            selected,
            ..
        } => {
            if let Some(calls) = calls {
                calls.push(path.start);
            }
            for &position in selected {
                sources(&args[position].form, inputs, None);
            }
        }
        Form::Slice(e) => sources(&e.form, inputs, None),
        Form::Read(source) | Form::FieldAddress { source, .. } | Form::Share(source) => {
            inputs.insert(source.slot);
        }
        Form::Borrow { source, access, .. } if access.through => {
            inputs.insert(source.slot);
        }
        _ => (),
    }
}
